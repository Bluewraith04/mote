//! The package commands: `package`, `add`, `remove`, `pkg`, and finding what `install` builds.

use std::fs;
use std::path::{Component, Path, PathBuf};

use mote_packages::{default_home, host_triple, is_name, is_reserved, pack, shown, Cache, Lock, Locked, Manifest, Requirement, Source, Store, Version, LOCK_FILE};

/// Writes `target/<name>-<version>.zip` of the package in `dir` (with `-<triple>` when it holds natives for this platform) and says what it holds.
pub fn package(dir: &Path) -> Result<String, String> {
    let packed = pack(dir).map_err(|error| error.to_string())?;
    let target = dir.join("target");
    fs::create_dir_all(&target).map_err(|error| format!("cannot make {}: {error}", shown(&target)))?;
    let natives = dir.join("lib").join(host_triple());
    let name = match packed.file.strip_suffix(".zip") {
        Some(stem) if natives.is_dir() => format!("{stem}-{}.zip", host_triple()),
        _ => packed.file.clone(),
    };
    let file = target.join(name);
    fs::write(&file, &packed.bytes).map_err(|error| format!("cannot write {}: {error}", shown(&file)))?;
    Ok(format!("wrote {} ({} files, {} bytes)\n", shown(&file), packed.files, packed.bytes.len()))
}

/// The home given, else the default one.
fn home_of(home: Option<&Path>) -> Result<PathBuf, String> {
    home.map(Path::to_path_buf).or_else(default_home).ok_or_else(|| "no mote home: set MOTE_HOME or HOME".to_string())
}

/// The directory a zip file unpacks to in the cache, and the manifest of the package in it.
pub fn unzipped(zip: &Path, home: Option<&Path>) -> Result<(PathBuf, Manifest), String> {
    let bytes = fs::read(zip).map_err(|error| format!("cannot read {}: {error}", shown(zip)))?;
    let dir = Cache::at(&home_of(home)?).extract(&bytes).map_err(|message| format!("{}: {message}", shown(zip)))?;
    let manifest = Manifest::read(&dir.join("mote.toml")).map_err(|error| error.to_string())?;
    Ok((dir, manifest))
}

/// `to` as a path from the directory `from`, both real.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let (from, to): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut path: PathBuf = from[shared..].iter().map(|_| Component::ParentDir).collect();
    path.extend(&to[shared..]);
    path
}

/// The manifest text with the dependency `name` set to `entry`: its line replaced, else added at the end of `[dependencies]`.
fn with_entry(text: &str, manifest: &Manifest, name: &str, entry: &str) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    let line = format!("{name} = {entry}");
    if let Some(found) = manifest.dependencies.iter().find(|dep| dep.name == name) {
        lines[found.line as usize - 1] = &line;
    } else if let Some(header) = lines.iter().position(|text| text.trim() == "[dependencies]") {
        let mut end = lines[header + 1..].iter().position(|text| text.trim_start().starts_with('[')).map_or(lines.len(), |next| header + 1 + next);
        while end > header + 1 && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        lines.insert(end, &line);
    } else {
        if lines.last().is_some_and(|last| !last.trim().is_empty()) {
            lines.push("");
        }
        lines.push("[dependencies]");
        lines.push(&line);
    }
    lines.join("\n") + "\n"
}

/// Sets or drops the lock entry of `name` in the package in `project`.
fn relock(project: &Path, name: &str, locked: Option<Locked>) -> Result<(), String> {
    let mut lock = Lock::read(project).map_err(|error| error.to_string())?;
    lock.packages.retain(|have| have.name != name);
    lock.packages.extend(locked);
    lock.packages.sort();
    lock.write(project).map(|_| ())
}

/// Adds `what` (relative to `cwd`) as a dependency of the package in `project`: a package directory, or `<name>[@<version>]` from the package cache.
pub fn add(project: &Path, cwd: &Path, what: &str, home: Option<&Path>) -> Result<String, String> {
    if what.ends_with(".zip") || what.ends_with(".tar.gz") {
        return Err(format!("{what} is an archive: put it in the package cache with `mote pkg add {what}`, then `mote add <name>`"));
    }
    let root_file = project.join("mote.toml");
    let text = fs::read_to_string(&root_file).map_err(|error| format!("cannot read {}: {error}", shown(&root_file)))?;
    let root = Manifest::parse(&shown(&root_file), &text).map_err(|error| error.to_string())?;
    let given = cwd.join(what);
    let (name, entry, said, cached) = if given.join("mote.toml").is_file() {
        let real_project = fs::canonicalize(project).map_err(|error| format!("cannot read {}: {error}", shown(project)))?;
        let real = fs::canonicalize(&given).map_err(|error| format!("cannot read {}: {error}", shown(&given)))?;
        let manifest = Manifest::read(&real.join("mote.toml")).map_err(|error| error.to_string())?;
        let path = shown(&relative(&real_project, &real));
        let path = if path.is_empty() { ".".to_string() } else { path };
        (manifest.name.clone(), format!("{{ path = \"{path}\" }}"), format!("{} ({path})", manifest.version), None)
    } else {
        let (name, wanted) = match what.split_once('@') {
            Some((name, text)) => (name, Some(text.parse::<Requirement>().map_err(|()| format!("`{text}` is not a version requirement: expected `1.2.3`, `^1.2`, or `=1.2.3`"))?)),
            None => (what, None),
        };
        if !is_name(name) {
            return Err(format!("{} is not a package directory, and `{name}` is not a package name", shown(&given)));
        }
        let store = Store::at(&home_of(home)?);
        let found = match &wanted {
            Some(requirement) => store.best(name, requirement),
            None => store.versions(name).pop(),
        };
        let Some(found) = found else {
            let which = wanted.as_ref().map(|requirement| format!(" matching {requirement}")).unwrap_or_default();
            return Err(format!("no version of `{name}`{which} in the package cache; add one with `mote pkg add <file>`"));
        };
        let requirement = wanted.unwrap_or_else(|| Requirement::caret(found.version));
        let locked = Locked { name: name.to_string(), version: found.version, sha256: found.sha256.clone() };
        (name.to_string(), format!("\"{requirement}\""), format!("{requirement} ({} from the package cache)", found.version), Some((locked, found.dir)))
    };
    if !is_name(&name) || is_reserved(&name) {
        return Err(format!("`{name}` is not a package name"));
    }
    if name == root.name {
        return Err(format!("`{name}` is this package"));
    }
    fs::write(&root_file, with_entry(&text, &root, &name, &entry)).map_err(|error| format!("cannot write {}: {error}", shown(&root_file)))?;
    let mut out = format!("added {name} {said}\n");
    if let Some((locked, dir)) = cached {
        relock(project, &name, Some(locked))?;
        out.push_str(&missing_of(&dir, home)?);
    }
    Ok(out)
}

/// A line for each version dependency of the package in `dir` that the package cache cannot meet.
fn missing_of(dir: &Path, home: Option<&Path>) -> Result<String, String> {
    let manifest = Manifest::read(&dir.join("mote.toml")).map_err(|error| error.to_string())?;
    let store = Store::at(&home_of(home)?);
    let mut out = String::new();
    for dep in &manifest.dependencies {
        if let Source::Cache(requirement) = &dep.source
            && store.best(&dep.name, requirement).is_none()
        {
            out.push_str(&format!("{} needs {} {requirement}, which is not in the package cache; add it with `mote pkg add <file>`\n", manifest.name, dep.name));
        }
    }
    Ok(out)
}

/// Removes the dependency `name` from the manifest and the lock of the package in `project`.
pub fn remove(project: &Path, name: &str) -> Result<String, String> {
    let file = project.join("mote.toml");
    let text = fs::read_to_string(&file).map_err(|error| format!("cannot read {}: {error}", shown(&file)))?;
    let manifest = Manifest::parse(&shown(&file), &text).map_err(|error| error.to_string())?;
    let Some(dep) = manifest.dependencies.iter().find(|dep| dep.name == name) else { return Err(format!("`{name}` is not a dependency")) };
    let mut lines: Vec<&str> = text.lines().collect();
    lines.remove(dep.line as usize - 1);
    fs::write(&file, lines.join("\n") + "\n").map_err(|error| format!("cannot write {}: {error}", shown(&file)))?;
    if project.join(LOCK_FILE).is_file() {
        relock(project, name, None)?;
    }
    Ok(format!("removed {name}\n"))
}

/// `mote pkg add [--name <name>] <file>`, `mote pkg list`, and `mote pkg remove <name>[@<version>]`.
pub fn pkg(action: &str, target: Option<&str>, name: Option<&str>, cwd: &Path, home: Option<&Path>) -> Result<String, String> {
    let store = Store::at(&home_of(home)?);
    let needs = |what: &str| target.ok_or_else(|| format!("`mote pkg {action}` needs <{what}>"));
    if name.is_some() && action != "add" {
        return Err("`--name` goes with `mote pkg add`".to_string());
    }
    match action {
        "add" => {
            let file = cwd.join(needs("file")?);
            let (cached, already) = store.add(&file, name)?;
            let said = if already { "is already in the package cache" } else { "added to the package cache" };
            Ok(format!("{} {} {said}\n", cached.name, cached.version) + &missing_of(&cached.dir, home)?)
        }
        "list" => {
            if target.is_some() {
                return Err("`mote pkg list` takes no argument".to_string());
            }
            Ok(store.list().iter().map(|cached| format!("{} {}\n", cached.name, cached.version)).collect())
        }
        "remove" => {
            let target = needs("name")?;
            let (name, version) = match target.split_once('@') {
                Some((name, text)) => (name, Some(text.parse::<Version>().map_err(|()| format!("`{text}` is not a version: expected `major.minor.patch`"))?)),
                None => (target, None),
            };
            let gone = store.remove(name, version.as_ref())?;
            Ok(gone.iter().map(|version| format!("removed {name} {version} from the package cache\n")).collect())
        }
        other => Err(format!("`mote pkg` has no action `{other}`: use add, list, or remove")),
    }
}

#[cfg(test)]
mod tests;
