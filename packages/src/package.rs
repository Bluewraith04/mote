//! A package on disk or in memory, and the set of packages one build uses.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::manifest::{is_name, Manifest, PackageError, Requirement, Source};
use crate::store::{Cached, Lock, Locked, Store, LOCK_FILE};

/// Names no package may take: `std` is the standard library and `prelude` is its prelude module.
pub const RESERVED: [&str; 2] = ["std", "prelude"];

/// Whether no package may take the name: a reserved name, or the name of a core library in `mote_std`.
pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name) || crate::libraries::core_names().iter().any(|found| found == name)
}

/// How deep `src/` may nest.
const MAX_DEPTH: usize = 32;

/// One `.mote` file of a package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// The path below `src/` (or `tests/`) with `/` between names, such as `sub/worker.mote`.
    pub rel: String,
    /// What a diagnostic calls the file.
    pub name: String,
    pub text: String,
}

/// A manifest and the `.mote` files under its `src/` and `tests/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub manifest: Manifest,
    pub dir: PathBuf,
    /// What an error calls the manifest.
    pub manifest_file: String,
    /// Under `src/`, in path order.
    pub files: Vec<SourceFile>,
    /// Under `tests/`, in path order.
    pub tests: Vec<SourceFile>,
}

/// The path as an error or a diagnostic names it: without a leading `./`, using `/`.
pub fn shown(path: &Path) -> String {
    let text = path.display().to_string().replace('\\', "/");
    text.strip_prefix("./").map(str::to_string).unwrap_or(text)
}

fn io(path: &Path, error: std::io::Error) -> PackageError {
    PackageError { file: shown(path), line: 0, key: String::new(), message: format!("cannot read: {error}") }
}

fn bad_file(path: &Path, message: String) -> PackageError {
    PackageError { file: shown(path), line: 0, key: String::new(), message }
}

impl Package {
    /// A package from parts that are not on disk; `dir` names it in errors.
    pub fn new(manifest: Manifest, dir: impl Into<PathBuf>, mut files: Vec<SourceFile>) -> Package {
        let dir = dir.into();
        files.sort_by(|a, b| a.rel.cmp(&b.rel));
        let manifest_file = shown(&dir.join("mote.toml"));
        Package { manifest, dir, manifest_file, files, tests: Vec::new() }
    }

    /// The package with these files as its `tests/`.
    pub fn with_tests(mut self, mut tests: Vec<SourceFile>) -> Package {
        tests.sort_by(|a, b| a.rel.cmp(&b.rel));
        self.tests = tests;
        self
    }

    /// Reads `mote.toml` and every `.mote` file under `src/` and `tests/` of the directory.
    pub fn load(dir: &Path) -> Result<Package, PackageError> {
        let manifest = Manifest::read(&dir.join("mote.toml"))?;
        let (mut files, mut tests) = (Vec::new(), Vec::new());
        for (folder, found) in [("src", &mut files), ("tests", &mut tests)] {
            let path = dir.join(folder);
            if path.is_dir() {
                walk(&path, "", found, 0)?;
            }
        }
        Ok(Package::new(manifest, dir, files).with_tests(tests))
    }
}

fn walk(dir: &Path, rel: &str, files: &mut Vec<SourceFile>, depth: usize) -> Result<(), PackageError> {
    if depth > MAX_DEPTH {
        return Err(bad_file(dir, format!("nested deeper than {MAX_DEPTH} directories")));
    }
    let mut paths: Vec<PathBuf> = fs::read_dir(dir).map_err(|error| io(dir, error))?.map(|entry| entry.map(|entry| entry.path()).map_err(|error| io(dir, error))).collect::<Result<_, _>>()?;
    paths.sort();
    for path in paths {
        let name = path.file_name().and_then(|name| name.to_str()).ok_or_else(|| bad_file(&path, "not a UTF-8 name".into()))?;
        if path.is_dir() {
            if !is_name(name) {
                return Err(bad_file(&path, format!("`{name}` is not a module name: letters, digits and `_`, not starting with a digit")));
            }
            walk(&path, &format!("{rel}{name}/"), files, depth + 1)?;
        } else if let Some(stem) = name.strip_suffix(".mote") {
            if !is_name(stem) {
                return Err(bad_file(&path, format!("`{name}` is not a module name: letters, digits and `_`, not starting with a digit")));
            }
            let text = fs::read_to_string(&path).map_err(|error| io(&path, error))?;
            files.push(SourceFile { rel: format!("{rel}{name}"), name: shown(&path), text });
        }
    }
    Ok(())
}

/// The packages of one build: the std first, then the dependencies with each before the packages that use it, then the root.
#[derive(Clone, Debug)]
pub struct Packages {
    pub list: Vec<Package>,
    /// Per package, the index of each package it imports by name; the std is not in it.
    pub links: Vec<HashMap<String, usize>>,
    /// The cached packages the build uses, by name: what `mote.lock` should hold.
    pub resolved: Lock,
}

impl Packages {
    /// The set the root reaches through `dependencies`, matched to the packages by name, which are all different; a package of `others` the root does not reach is left out.
    pub fn new(std: Package, others: Vec<Package>, root: Package) -> Result<Packages, PackageError> {
        let mut by_name: HashMap<String, usize> = HashMap::new();
        let mut all = vec![root];
        all.extend(others);
        for (index, package) in all.iter().enumerate() {
            let name = &package.manifest.name;
            if RESERVED.contains(&name.as_str()) {
                return Err(PackageError { file: package.manifest_file.clone(), line: package.manifest.name_line, key: "package.name".into(), message: format!("`{name}` is reserved") });
            }
            if let Some(&first) = by_name.get(name) {
                let other = shown(&all[first].dir);
                return Err(PackageError { file: package.manifest_file.clone(), line: package.manifest.name_line, key: "package.name".into(), message: format!("also the name of the package in {other}") });
            }
            by_name.insert(name.clone(), index);
        }
        let mut order = Vec::new();
        let mut state = vec![Visit::New; all.len()];
        let mut path = Vec::new();
        visit(0, &all, &by_name, &mut state, &mut path, &mut order)?;
        let mut position = vec![usize::MAX; all.len()];
        let mut slots: Vec<Option<Package>> = all.into_iter().map(Some).collect();
        let mut list = vec![std];
        for &old in &order {
            position[old] = list.len();
            list.push(slots[old].take().expect("each package is placed once"));
        }
        let mut links = vec![HashMap::new()];
        for package in &list[1..] {
            let linked = package.manifest.dependencies.iter().map(|dep| (dep.name.clone(), position[by_name[&dep.name]])).collect();
            links.push(linked);
        }
        Ok(Packages { list, links, resolved: Lock::default() })
    }

    /// The root package: the last.
    pub fn root(&self) -> &Package {
        self.list.last().expect("a root")
    }

    /// Loads the root in `dir` and the packages its dependencies lead to, each once; a version dependency is taken from the package cache of `home`, as `mote.lock` pins it when the pin still fits.
    pub fn load(dir: &Path, std: Package, home: Option<&Path>) -> Result<Packages, PackageError> {
        let mut all = vec![Package::load(dir)?];
        let mut seen: HashSet<PathBuf> = HashSet::new();
        seen.insert(canonical(dir, &all[0].manifest_file, 0, "")?);
        let store = home.map(Store::at);
        let lock = Lock::read(dir)?;
        let mut chosen: HashMap<String, Locked> = HashMap::new();
        let mut at = 0;
        while at < all.len() {
            let (file, base) = (all[at].manifest_file.clone(), all[at].dir.clone());
            for dep in all[at].manifest.dependencies.clone() {
                let key = format!("dependencies.{}", dep.name);
                let fail = |message: String| PackageError { file: file.clone(), line: dep.line, key: key.clone(), message };
                let real = match &dep.source {
                    Source::Path(path) => canonical(&base.join(path), &file, dep.line, &key)?,
                    Source::Cache(requirement) => {
                        if let Some(used) = chosen.get(&dep.name) {
                            if !requirement.matches(&used.version) {
                                return Err(fail(format!("needs {requirement}, but {} {} is in the build", dep.name, used.version)));
                            }
                            continue;
                        }
                        let store = store.as_ref().ok_or_else(|| fail("no mote home: set MOTE_HOME or HOME".to_string()))?;
                        let cached = from_cache(store, &lock, &dep.name, requirement).map_err(fail)?;
                        chosen.insert(dep.name.clone(), Locked { name: dep.name.clone(), version: cached.version, sha256: cached.sha256 });
                        canonical(&cached.dir, &file, dep.line, &key)?
                    }
                };
                if !seen.insert(real.clone()) {
                    continue;
                }
                let loaded = Package::load(&real)?;
                if loaded.manifest.name != dep.name {
                    return Err(PackageError { file, line: dep.line, key, message: format!("the package there is named `{}`", loaded.manifest.name) });
                }
                all.push(loaded);
            }
            at += 1;
        }
        let root = all.remove(0);
        let mut packages = Packages::new(std, all, root)?;
        let mut resolved: Vec<Locked> = chosen.into_values().collect();
        resolved.sort();
        packages.resolved = Lock { packages: resolved };
        Ok(packages)
    }

    /// Applies in-memory unsaved buffer overlays (updating existing files or inserting new modules).
    pub fn apply_overlays(&mut self, overlays: &HashMap<PathBuf, String>) {
        if overlays.is_empty() {
            return;
        }
        let normalized_overlays: Vec<(PathBuf, &String)> = overlays.iter().map(|(p, text)| (canonical_or_normalized(p), text)).collect();
        for package in &mut self.list[1..] {
            let pkg_raw = package.dir.clone();
            let pkg_canon = canonical_or_normalized(&pkg_raw);
            for (path, text) in &normalized_overlays {
                let rel_path = path.strip_prefix(&pkg_canon).or_else(|_| path.strip_prefix(&pkg_raw));
                let Ok(sub) = rel_path else { continue };
                let parts: Vec<String> = sub.components().filter_map(|c| match c {
                    std::path::Component::Normal(s) => s.to_str().map(str::to_string),
                    _ => None,
                }).collect();
                if parts.len() < 2 {
                    continue;
                }
                let in_tests = match parts[0].as_str() {
                    "src" => false,
                    "tests" => true,
                    _ => continue,
                };
                let rest = &parts[1..];
                let Some(last) = rest.last() else { continue };
                let Some(stem) = last.strip_suffix(".mote") else { continue };
                if !is_name(stem) || rest[..rest.len() - 1].iter().any(|dir| !is_name(dir)) {
                    continue;
                }
                let rel = rest.join("/");
                let bucket = if in_tests { &mut package.tests } else { &mut package.files };
                if let Some(existing) = bucket.iter_mut().find(|f| f.rel == rel) {
                    existing.text = (*text).clone();
                } else {
                    bucket.push(SourceFile { rel, name: shown(path), text: (*text).clone() });
                    bucket.sort_by(|a, b| a.rel.cmp(&b.rel));
                }
            }
        }
    }
}

fn canonical_or_normalized(path: &Path) -> PathBuf {
    let mut stack: Vec<std::path::Component<'_>> = Vec::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if matches!(stack.last(), Some(std::path::Component::Normal(_))) {
                    stack.pop();
                }
            }
            other => stack.push(other),
        }
    }
    let clean: PathBuf = stack.iter().collect();
    let mut tail: Vec<String> = Vec::new();
    let mut cur = clean.as_path();
    loop {
        if let Ok(real) = fs::canonicalize(cur) {
            let mut out = real;
            for seg in tail.into_iter().rev() {
                out.push(seg);
            }
            return out;
        }
        let Some(name) = cur.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
            return clean;
        };
        tail.push(name);
        let Some(parent) = cur.parent() else {
            return clean;
        };
        cur = parent;
    }
}

/// The cached version of `name` to build with: the one `mote.lock` pins when the requirement accepts it, else the newest the requirement accepts.
fn from_cache(store: &Store, lock: &Lock, name: &str, requirement: &Requirement) -> Result<Cached, String> {
    if let Some(locked) = lock.get(name).filter(|locked| requirement.matches(&locked.version)) {
        let cached = store.get(name, &locked.version).ok_or_else(|| format!("{name} {} (from {LOCK_FILE}) is not in the package cache; add it with `mote pkg add <file>`", locked.version))?;
        if cached.sha256 != locked.sha256 {
            return Err(format!("the cached {name} {} is not the archive {LOCK_FILE} pins; add that archive again, or delete {LOCK_FILE} to use this one", locked.version));
        }
        return Ok(cached);
    }
    store.best(name, requirement).ok_or_else(|| format!("no cached version of `{name}` matches {requirement}; add one with `mote pkg add <file>`"))
}

fn canonical(path: &Path, file: &str, line: u32, key: &str) -> Result<PathBuf, PackageError> {
    fs::canonicalize(path).map_err(|_| PackageError { file: file.to_string(), line, key: key.to_string(), message: format!("no package at {}", shown(path)) })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    Open,
    Done,
}

/// Places the package after everything it depends on; a dependency cycle is an error at the dependency that closes it.
fn visit(index: usize, all: &[Package], by_name: &HashMap<String, usize>, state: &mut [Visit], path: &mut Vec<usize>, order: &mut Vec<usize>) -> Result<(), PackageError> {
    state[index] = Visit::Open;
    path.push(index);
    for dep in &all[index].manifest.dependencies {
        let key = format!("dependencies.{}", dep.name);
        let Some(&target) = by_name.get(&dep.name) else {
            return Err(PackageError { file: all[index].manifest_file.clone(), line: dep.line, key, message: "no such package".into() });
        };
        match state[target] {
            Visit::New => visit(target, all, by_name, state, path, order)?,
            Visit::Open => {
                let start = path.iter().position(|&member| member == target).expect("an open package is on the path");
                let mut names: Vec<&str> = path[start..].iter().map(|&member| all[member].manifest.name.as_str()).collect();
                names.push(all[target].manifest.name.as_str());
                return Err(PackageError { file: all[index].manifest_file.clone(), line: dep.line, key, message: format!("dependency cycle {}", names.join(" -> ")) });
            }
            Visit::Done => {}
        }
    }
    path.pop();
    state[index] = Visit::Done;
    order.push(index);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{pkg, std_package, Scratch};

    fn names(packages: &Packages) -> Vec<&str> {
        packages.list.iter().map(|package| package.manifest.name.as_str()).collect()
    }

    fn error_of(result: Result<Packages, PackageError>) -> String {
        result.expect_err("an error").to_string()
    }

    #[test]
    fn graph_packages_are_ordered_std_first_each_dependency_before_its_dependents_and_the_root_last() {
        let (app, pane, wire, tile) = (pkg("app", &["pane", "tile"], &[]), pkg("pane", &["wire"], &[]), pkg("wire", &[], &[]), pkg("tile", &["wire"], &[]));
        let packages = Packages::new(pkg("std", &[], &[]), vec![tile, pane, wire], app).unwrap();
        assert_eq!(names(&packages), ["std", "wire", "pane", "tile", "app"]);
        assert_eq!(packages.root().manifest.name, "app");
    }

    #[test]
    fn graph_links_give_each_package_the_index_of_each_dependency_it_names() {
        let packages = Packages::new(pkg("std", &[], &[]), vec![pkg("wire", &[], &[]), pkg("pane", &["wire"], &[])], pkg("app", &["pane"], &[])).unwrap();
        assert_eq!(names(&packages), ["std", "wire", "pane", "app"]);
        assert!(packages.links[0].is_empty());
        assert!(packages.links[1].is_empty());
        assert_eq!(packages.links[2], HashMap::from([("wire".to_string(), 1)]));
        assert_eq!(packages.links[3], HashMap::from([("pane".to_string(), 2)]));
    }

    #[test]
    fn graph_a_package_the_root_does_not_reach_is_left_out() {
        let packages = Packages::new(pkg("std", &[], &[]), vec![pkg("unused", &[], &[])], pkg("app", &[], &[])).unwrap();
        assert_eq!(names(&packages), ["std", "app"]);
    }

    #[test]
    fn graph_two_packages_with_one_name_are_an_error_at_the_second() {
        let other = pkg("app", &[], &[]);
        let result = Packages::new(pkg("std", &[], &[]), vec![other], pkg("app", &[], &[]));
        assert_eq!(error_of(result), "/work/app/mote.toml:2: `package.name`: also the name of the package in /work/app");
    }

    #[test]
    fn graph_the_names_std_and_prelude_are_reserved() {
        let std_named = Packages::new(pkg("std", &[], &[]), Vec::new(), pkg("std", &[], &[]));
        assert_eq!(error_of(std_named), "/work/std/mote.toml:2: `package.name`: `std` is reserved");
        let prelude_dep = Packages::new(pkg("std", &[], &[]), vec![pkg("prelude", &[], &[])], pkg("app", &["prelude"], &[]));
        assert_eq!(error_of(prelude_dep), "/work/prelude/mote.toml:2: `package.name`: `prelude` is reserved");
    }

    #[test]
    fn graph_a_dependency_that_is_not_given_is_an_error_at_its_line() {
        let result = Packages::new(pkg("std", &[], &[]), Vec::new(), pkg("app", &["pane"], &[]));
        assert_eq!(error_of(result), "/work/app/mote.toml:5: `dependencies.pane`: no such package");
    }

    #[test]
    fn graph_a_dependency_cycle_is_an_error_at_the_dependency_that_closes_it() {
        let result = Packages::new(pkg("std", &[], &[]), vec![pkg("a", &["b"], &[]), pkg("b", &["a"], &[])], pkg("app", &["a"], &[]));
        assert_eq!(error_of(result), "/work/b/mote.toml:5: `dependencies.a`: dependency cycle a -> b -> a");
        let itself = Packages::new(pkg("std", &[], &[]), Vec::new(), pkg("app", &["app"], &[]));
        assert_eq!(error_of(itself), "/work/app/mote.toml:5: `dependencies.app`: dependency cycle app -> app");
    }

    #[test]
    fn graph_load_reads_the_manifest_and_every_mote_file_under_src_in_path_order() {
        let scratch = Scratch::new();
        let dir = scratch.package("app", "app", &[], &[("main.mote", "m"), ("b/z.mote", "z"), ("b/a.mote", "a"), ("a.mote", "a")]);
        scratch.write("app/src/notes.txt", "not a module");
        scratch.write("app/tests/t.mote", "under tests");
        scratch.write("app/tests/sub/u.mote", "deeper");
        scratch.write("app/tests/notes.txt", "not a module");
        let package = Package::load(&dir).unwrap();
        let rels: Vec<&str> = package.files.iter().map(|file| file.rel.as_str()).collect();
        assert_eq!(rels, ["a.mote", "b/a.mote", "b/z.mote", "main.mote"]);
        let tests: Vec<(&str, &str)> = package.tests.iter().map(|file| (file.rel.as_str(), file.text.as_str())).collect();
        assert_eq!(tests, [("sub/u.mote", "deeper"), ("t.mote", "under tests")]);
        assert_eq!(package.tests[1].name, shown(&dir.join("tests/t.mote")));
        assert_eq!(package.files[3].text, "m");
        assert_eq!(package.files[3].name, shown(&dir.join("src/main.mote")));
        assert_eq!(package.manifest.name, "app");
    }

    #[test]
    fn graph_names_in_errors_and_diagnostics_have_no_leading_dot_slash() {
        assert_eq!(shown(Path::new("./src/main.mote")), "src/main.mote");
        assert_eq!(shown(Path::new("./")), "");
        assert_eq!(shown(Path::new("a/./b")), "a/./b");
        assert_eq!(shown(Path::new("../x")), "../x");
        assert_eq!(shown(Path::new("/abs/x")), "/abs/x");
    }

    #[test]
    fn graph_load_a_package_with_no_src_has_no_files() {
        let scratch = Scratch::new();
        let dir = scratch.package("app", "app", &[], &[]);
        assert_eq!(Package::load(&dir).unwrap().files, Vec::new());
    }

    #[test]
    fn graph_load_a_source_file_that_is_not_utf8_is_an_error_naming_the_file() {
        let scratch = Scratch::new();
        let dir = scratch.package("app", "app", &[], &[("main.mote", "")]);
        std::fs::write(dir.join("src/main.mote"), [0xff, 0xfe, 0x41]).unwrap();
        let found = Package::load(&dir).unwrap_err();
        assert_eq!(found.file, shown(&dir.join("src/main.mote")));
        assert!(found.message.starts_with("cannot read: ") && found.message.contains("UTF-8"), "{found}");
    }

    #[test]
    fn graph_load_a_directory_without_a_manifest_is_an_error_naming_the_file() {
        let scratch = Scratch::new();
        let found = Package::load(&scratch.path("empty")).unwrap_err();
        assert_eq!(found.file, shown(&scratch.path("empty/mote.toml")));
        assert!(found.message.starts_with("cannot read: "), "{found}");
    }

    #[test]
    fn graph_load_a_file_or_directory_that_is_not_a_module_name_is_an_error() {
        let scratch = Scratch::new();
        let dir = scratch.package("app", "app", &[], &[("my-file.mote", "")]);
        let found = Package::load(&dir).unwrap_err().to_string();
        assert_eq!(found, format!("{}: `my-file.mote` is not a module name: letters, digits and `_`, not starting with a digit", shown(&dir.join("src/my-file.mote"))));
        let nested = scratch.package("nested", "nested", &[], &[("a-b/x.mote", "")]);
        assert!(Package::load(&nested).unwrap_err().to_string().contains("`a-b` is not a module name"));
    }

    #[test]
    fn graph_load_follows_path_dependencies_and_loads_each_package_once() {
        let scratch = Scratch::new();
        let app = scratch.package("app", "app", &[("pane", "../pane"), ("tile", "../tile")], &[("main.mote", "")]);
        scratch.package("pane", "pane", &[("wire", "../wire")], &[("lib.mote", "")]);
        scratch.package("tile", "tile", &[("wire", "../wire/../wire")], &[("lib.mote", "")]);
        scratch.package("wire", "wire", &[], &[("lib.mote", "")]);
        let packages = Packages::load(&app, std_package(), None).unwrap();
        assert_eq!(names(&packages), ["std", "wire", "pane", "tile", "app"]);
        assert_eq!(packages.root().dir, app);
    }

    #[test]
    fn graph_load_a_dependency_with_another_name_is_an_error_at_its_line() {
        let scratch = Scratch::new();
        let app = scratch.package("app", "app", &[("pane", "../other")], &[]);
        scratch.package("other", "other", &[], &[]);
        let found = Packages::load(&app, std_package(), None).unwrap_err();
        assert_eq!(found.to_string(), format!("{}:5: `dependencies.pane`: the package there is named `other`", shown(&app.join("mote.toml"))));
    }

    #[test]
    fn graph_load_a_dependency_directory_that_is_missing_is_an_error_at_its_line() {
        let scratch = Scratch::new();
        let app = scratch.package("app", "app", &[("pane", "../gone")], &[]);
        let found = Packages::load(&app, std_package(), None).unwrap_err();
        assert_eq!((found.line, found.key.as_str()), (5, "dependencies.pane"));
        assert!(found.message.starts_with("no package at "), "{found}");
    }

    #[test]
    fn graph_load_a_dependency_cycle_on_disk_is_an_error() {
        let scratch = Scratch::new();
        let app = scratch.package("app", "app", &[("a", "../a")], &[]);
        scratch.package("a", "a", &[("b", "../b")], &[]);
        scratch.package("b", "b", &[("a", "../a")], &[]);
        let found = Packages::load(&app, std_package(), None).unwrap_err();
        let real = fs::canonicalize(scratch.path("b")).unwrap();
        assert_eq!(found.to_string(), format!("{}:5: `dependencies.a`: dependency cycle a -> b -> a", shown(&real.join("mote.toml"))));
    }

    /// Puts version `version` of a package named `name` with these dependency lines into the cache of `home`.
    fn cache(scratch: &Scratch, home: &Path, name: &str, version: &str, deps: &str) -> Cached {
        let dir = scratch.path(&format!("src-{name}-{version}"));
        scratch.write(&format!("src-{name}-{version}/mote.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n[dependencies]\n{deps}"));
        scratch.write(&format!("src-{name}-{version}/src/lib.mote"), version);
        let packed = crate::archive::pack(&dir).unwrap();
        let file = scratch.path(&packed.file);
        fs::write(&file, packed.bytes).unwrap();
        Store::at(home).add(&file, None).unwrap().0
    }

    /// An app whose `[dependencies]` holds these lines.
    fn app(scratch: &Scratch, deps: &str) -> PathBuf {
        scratch.write("app/mote.toml", &format!("[package]\nname = \"app\"\nversion = \"0.1.0\"\n[dependencies]\n{deps}"));
        scratch.write("app/src/main.mote", "");
        scratch.path("app")
    }

    #[test]
    fn cache_a_version_dependency_is_the_newest_cached_version_it_accepts() {
        let scratch = Scratch::new();
        let home = scratch.path("home");
        for version in ["1.0.0", "1.3.0", "2.0.0"] {
            cache(&scratch, &home, "widget", version, "");
        }
        let packages = Packages::load(&app(&scratch, "widget = \"1.0\"\n"), std_package(), Some(&home)).unwrap();
        assert_eq!(names(&packages), ["std", "widget", "app"]);
        assert_eq!(packages.list[1].files[0].text, "1.3.0");
        assert_eq!(packages.resolved.packages.iter().map(|locked| format!("{} {}", locked.name, locked.version)).collect::<Vec<_>>(), ["widget 1.3.0"]);
    }

    #[test]
    fn cache_the_lock_pins_a_version_while_the_requirement_accepts_it() {
        let scratch = Scratch::new();
        let home = scratch.path("home");
        let old = cache(&scratch, &home, "widget", "1.0.0", "");
        cache(&scratch, &home, "widget", "1.3.0", "");
        let dir = app(&scratch, "widget = \"1\"\n");
        Lock { packages: vec![Locked { name: "widget".into(), version: old.version, sha256: old.sha256.clone() }] }.write(&dir).unwrap();
        assert_eq!(Packages::load(&dir, std_package(), Some(&home)).unwrap().list[1].files[0].text, "1.0.0");
        app(&scratch, "widget = \"1.3\"\n");
        assert_eq!(Packages::load(&dir, std_package(), Some(&home)).unwrap().list[1].files[0].text, "1.3.0");
    }

    #[test]
    fn cache_a_lock_the_cache_cannot_meet_is_an_error() {
        let scratch = Scratch::new();
        let home = scratch.path("home");
        let cached = cache(&scratch, &home, "widget", "1.0.0", "");
        let dir = app(&scratch, "widget = \"1\"\n");
        let manifest = shown(&dir.join("mote.toml"));
        Lock { packages: vec![Locked { name: "widget".into(), version: cached.version, sha256: "other".into() }] }.write(&dir).unwrap();
        assert_eq!(Packages::load(&dir, std_package(), Some(&home)).unwrap_err().to_string(), format!("{manifest}:5: `dependencies.widget`: the cached widget 1.0.0 is not the archive mote.lock pins; add that archive again, or delete mote.lock to use this one"));
        Lock { packages: vec![Locked { name: "widget".into(), version: "1.2.0".parse().unwrap(), sha256: "x".into() }] }.write(&dir).unwrap();
        assert_eq!(Packages::load(&dir, std_package(), Some(&home)).unwrap_err().to_string(), format!("{manifest}:5: `dependencies.widget`: widget 1.2.0 (from mote.lock) is not in the package cache; add it with `mote pkg add <file>`"));
    }

    #[test]
    fn cache_the_dependencies_of_a_cached_package_come_from_the_cache_too() {
        let scratch = Scratch::new();
        let home = scratch.path("home");
        cache(&scratch, &home, "cable", "0.2.1", "");
        cache(&scratch, &home, "widget", "1.0.0", "cable = \"0.2\"\n");
        let packages = Packages::load(&app(&scratch, "widget = \"1\"\n"), std_package(), Some(&home)).unwrap();
        assert_eq!(names(&packages), ["std", "cable", "widget", "app"]);
        assert_eq!(packages.links[2], HashMap::from([("cable".to_string(), 1)]));
        assert_eq!(packages.resolved.packages.len(), 2);
    }

    #[test]
    fn cache_two_requirements_on_one_name_must_agree() {
        let scratch = Scratch::new();
        let home = scratch.path("home");
        cache(&scratch, &home, "cable", "0.2.1", "");
        cache(&scratch, &home, "cable", "0.3.0", "");
        let widget = cache(&scratch, &home, "widget", "1.0.0", "cable = \"0.3\"\n");
        let found = Packages::load(&app(&scratch, "cable = \"0.2\"\nwidget = \"1\"\n"), std_package(), Some(&home)).unwrap_err();
        assert_eq!(found.to_string(), format!("{}:5: `dependencies.cable`: needs ^0.3, but cable 0.2.1 is in the build", shown(&widget.dir.join("mote.toml"))));
    }

    #[test]
    fn cache_no_home_and_no_matching_version_are_errors_at_the_entry() {
        let scratch = Scratch::new();
        let home = scratch.path("home");
        cache(&scratch, &home, "widget", "1.0.0", "");
        let dir = app(&scratch, "widget = \"2\"\n");
        let manifest = shown(&dir.join("mote.toml"));
        assert_eq!(Packages::load(&dir, std_package(), None).unwrap_err().to_string(), format!("{manifest}:5: `dependencies.widget`: no mote home: set MOTE_HOME or HOME"));
        assert_eq!(Packages::load(&dir, std_package(), Some(&home)).unwrap_err().to_string(), format!("{manifest}:5: `dependencies.widget`: no cached version of `widget` matches ^2; add one with `mote pkg add <file>`"));
    }

    #[test]
    fn apply_overlays_updates_existing_and_adds_unsaved_files() {
        let scratch = Scratch::new();
        let app = scratch.package("app", "app", &[], &[("main.mote", "fn main() {}")]);
        let mut packages = Packages::load(&app, std_package(), None).unwrap();
        let mut overlays = HashMap::new();
        overlays.insert(app.join("src/main.mote"), "fn main() { println(1) }".to_string());
        overlays.insert(app.join("src/extra.mote"), "pub fn two() -> Int { return 2 }".to_string());
        overlays.insert(app.join("tests/t1.mote"), "test \"a\" {}".to_string());
        packages.apply_overlays(&overlays);
        let root = packages.root();
        assert_eq!(root.files.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["extra.mote", "main.mote"]);
        assert_eq!(root.files[1].text, "fn main() { println(1) }");
        assert_eq!(root.files[0].text, "pub fn two() -> Int { return 2 }");
        assert_eq!(root.tests[0].rel, "t1.mote");
    }
}
