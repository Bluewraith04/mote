//! Stateful workspace and single-file analysis session with overlay caching.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use mote_base::{DiagnosticSink, Interner, SourceMap};
use mote_packages::{
    build, core_packages, default_home, shown, standard, Graph, Manifest, Package, Packages,
    SourceFile,
};
use mote_semantics::{check, resolve_with_ide, ModuleId, Program};

/// Cached compilation artifacts for the active project or standalone file.
pub struct CheckedState {
    pub package_root: Option<PathBuf>,
    pub interner: Interner,
    pub sink: DiagnosticSink,
    pub map: SourceMap,
    pub program: Program,
    /// Maps `SourceMap` display names (`SourceFile.name`) to normalized disk paths.
    pub name_to_path: HashMap<String, PathBuf>,
    /// Maps normalized disk paths to semantic `ModuleId`s.
    pub path_to_module: HashMap<PathBuf, ModuleId>,
    /// Maps semantic `ModuleId`s to normalized disk paths.
    pub module_to_path: HashMap<ModuleId, PathBuf>,
    /// Ordered user / overlay file paths belonging to this workspace (excluding `std`).
    pub workspace_paths: Vec<PathBuf>,
    /// Importable top-level package names (`std`, core libraries, and manifest dependencies).
    pub available_packages: Vec<String>,
}

/// Manages open file overlays, cached `std` / core packages, and on-demand semantic analysis.
#[derive(Default)]
pub struct Analyzer {
    root: Option<PathBuf>,
    mote_std: Option<PathBuf>,
    std_cache: Option<Package>,
    core_cache: Vec<Package>,
    core_loaded: bool,
    overlays: HashMap<PathBuf, String>,
    last_focus: Option<PathBuf>,
    state: Option<CheckedState>,
}

impl Analyzer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_root(&mut self, root: Option<&Path>) {
        self.root = root.map(normalize_path);
        self.state = None;
    }

    pub fn set_mote_std(&mut self, dir: Option<&Path>) {
        self.mote_std = dir.map(normalize_path);
        self.std_cache = None;
        self.core_cache.clear();
        self.core_loaded = false;
        self.state = None;
    }

    pub fn update_file(&mut self, path: &Path, text: String) {
        let norm = normalize_path(path);
        self.last_focus = Some(norm.clone());
        self.overlays.insert(norm, text);
        self.state = None;
    }

    pub fn close_file(&mut self, path: &Path) {
        let norm = normalize_path(path);
        self.overlays.remove(&norm);
        if self.last_focus.as_ref() == Some(&norm) {
            self.last_focus = self.overlays.keys().next().cloned();
        }
        self.state = None;
    }

    pub fn overlay(&self, path: &Path) -> Option<&str> {
        self.overlays.get(&normalize_path(path)).map(String::as_str)
    }

    /// Ensures typechecked semantic state covers `focus`, rebuilding only when invalidated.
    pub fn ensure_checked(&mut self, focus: Option<&Path>) -> Option<&CheckedState> {
        let norm_focus = focus.map(normalize_path).or_else(|| self.last_focus.clone());
        let target_pkg = norm_focus.as_deref().and_then(find_package_root).or_else(|| {
            self.root
                .as_ref()
                .filter(|dir| dir.join("mote.toml").is_file())
                .cloned()
        });

        let reusable = if let Some(ref existing) = self.state {
            if let Some(ref f) = norm_focus {
                existing.path_to_module.contains_key(f)
                    || (target_pkg.is_some() && existing.package_root == target_pkg)
            } else {
                true
            }
        } else {
            false
        };
        if !reusable {
            self.state = self.rebuild(norm_focus.as_deref(), target_pkg);
        }
        self.state.as_ref()
    }

    fn ensure_std(&mut self) -> Option<(Package, Vec<Package>)> {
        if !self.core_loaded {
            let home = default_home();
            let dir = self.mote_std.as_deref();
            let std_dir = dir.map(|d| {
                if d.join("mote.toml").is_file() {
                    d.to_path_buf()
                } else {
                    d.join("std")
                }
            });
            if let Ok(std_pkg) = standard(std_dir.as_deref(), home.as_deref()) {
                self.std_cache = Some(std_pkg);
            }
            if let Ok(core) = core_packages(dir, home.as_deref()) {
                self.core_cache = core;
            }
            self.core_loaded = true;
        }
        let std_pkg = self.std_cache.clone()?;
        Some((std_pkg, self.core_cache.clone()))
    }

    fn rebuild(&mut self, focus: Option<&Path>, pkg_root: Option<PathBuf>) -> Option<CheckedState> {
        let (std_pkg, core_pkgs) = self.ensure_std()?;
        let home = default_home();

        let mut single_file_path: Option<PathBuf> = None;
        let mut used_pkg_root = pkg_root.clone();

        let mut packages = if let Some(ref dir) = pkg_root {
            match Packages::load(dir, std_pkg.clone(), home.as_deref()) {
                Ok(pkgs) => pkgs,
                Err(_) => {
                    used_pkg_root = None;
                    let file = focus?;
                    single_file_path = Some(file.to_path_buf());
                    self.standalone_packages(file, std_pkg)?
                }
            }
        } else {
            let file = focus?;
            single_file_path = Some(file.to_path_buf());
            self.standalone_packages(file, std_pkg)?
        };

        packages.apply_overlays(&self.overlays);
        let root_name = packages.root().manifest.name.clone();
        let mut available_packages = vec!["std".to_string()];
        for cp in &core_pkgs {
            if cp.manifest.name != root_name {
                available_packages.push(cp.manifest.name.clone());
            }
        }
        if let Some(root_links) = packages.links.last() {
            for dep_name in root_links.keys() {
                available_packages.push(dep_name.clone());
            }
        }
        available_packages.sort();
        available_packages.dedup();
        packages = match packages.with_core(core_pkgs, true) {
            Ok(with_core) => with_core,
            Err(_) => {
                // Reload cleanly without core libraries if a core library cycle/name clash blocks it.
                if let Some(ref dir) = used_pkg_root {
                    let mut retry = Packages::load(dir, self.std_cache.clone()?, home.as_deref()).ok()?;
                    retry.apply_overlays(&self.overlays);
                    retry
                } else {
                    let file = single_file_path.as_deref()?;
                    self.standalone_packages(file, self.std_cache.clone()?)?
                }
            }
        };

        let Graph {
            input,
            mut interner,
            mut sink,
            map,
            packages: pkg_modules,
        } = build(&packages, true);

        let mut program = resolve_with_ide(input, &mut interner, &mut sink);
        check(&mut program, &mut interner, &mut sink);

        let mut name_to_path = HashMap::new();
        let mut path_to_module = HashMap::new();
        let mut module_to_path = HashMap::new();
        let mut workspace_paths = Vec::new();

        let root_pkg_idx = packages.list.len().saturating_sub(1);
        for (pkg_idx, pkg) in packages.list.iter().enumerate() {
            let Some(pkg_mods) = pkg_modules.get(pkg_idx) else {
                continue;
            };
            if single_file_path.is_some() && pkg_idx == root_pkg_idx {
                if let (Some(disk), Some(sf)) = (single_file_path.as_ref(), pkg.files.first()) {
                    name_to_path.insert(sf.name.clone(), disk.clone());
                    if let Some(mod_idx) = pkg_mods.modules.clone().next() {
                        let mod_id = find_nth_module(&program, mod_idx);
                        if let Some(mod_id) = mod_id {
                            path_to_module.insert(disk.clone(), mod_id);
                            module_to_path.insert(mod_id, disk.clone());
                        }
                    }
                    workspace_paths.push(disk.clone());
                }
                continue;
            }

            let mut mod_lookup: HashMap<(bool, Vec<String>), ModuleId> = HashMap::new();
            for mod_idx in pkg_mods.modules.clone() {
                if let Some(mod_id) = find_nth_module(&program, mod_idx) {
                    let is_test = pkg_mods.tests.contains(&mod_idx);
                    let m_path: Vec<String> = program.modules[mod_id]
                        .path
                        .iter()
                        .map(|&s| interner.resolve(s).to_string())
                        .collect();
                    mod_lookup.insert((is_test, m_path), mod_id);
                }
            }

            let file_iter = pkg
                .files
                .iter()
                .map(|f| (false, f))
                .chain(pkg.tests.iter().map(|t| (true, t)));

            for (is_test, sf) in file_iter {
                let sub = if is_test { "tests" } else { "src" };
                let disk = normalize_path(&pkg.dir.join(sub).join(&sf.rel));
                name_to_path.insert(sf.name.clone(), disk.clone());
                let names: Vec<String> = sf
                    .rel
                    .strip_suffix(".mote")
                    .unwrap_or(&sf.rel)
                    .split('/')
                    .map(str::to_string)
                    .collect();
                let m_path: Vec<String> = if is_test {
                    [pkg.manifest.name.clone(), "tests".to_string()]
                        .into_iter()
                        .chain(names)
                        .collect()
                } else if names.len() == 1 && names[0] == "lib" {
                    vec![pkg.manifest.name.clone()]
                } else if pkg_idx == 0 && names.len() == 1 && names[0] == "prelude" {
                    vec!["prelude".to_string()]
                } else {
                    std::iter::once(pkg.manifest.name.clone())
                        .chain(names)
                        .collect()
                };
                if let Some(&mod_id) = mod_lookup.get(&(is_test, m_path)) {
                    path_to_module.insert(disk.clone(), mod_id);
                    module_to_path.insert(mod_id, disk.clone());
                }
                if pkg_idx > 0
                    && (pkg_idx == root_pkg_idx || self.overlays.contains_key(&disk))
                    && !workspace_paths.contains(&disk)
                {
                    workspace_paths.push(disk);
                }
            }
        }

        Some(CheckedState {
            package_root: used_pkg_root,
            interner,
            sink,
            map,
            program,
            name_to_path,
            path_to_module,
            module_to_path,
            workspace_paths,
            available_packages,
        })
    }

    fn standalone_packages(&self, file: &Path, std_pkg: Package) -> Option<Packages> {
        let norm = normalize_path(file);
        let text = if let Some(overlay) = self.overlays.get(&norm) {
            overlay.clone()
        } else {
            std::fs::read_to_string(&norm).ok()?
        };
        let parent = norm.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
        let manifest = Manifest::parse(
            "scratch.toml",
            "[package]\nname = \"scratch\"\nversion = \"0.1.0\"\n",
        )
        .ok()?;
        let pkg = Package {
            manifest,
            dir: parent.clone(),
            manifest_file: shown(&parent.join("mote.toml")),
            files: vec![SourceFile {
                rel: "main.mote".to_string(),
                name: shown(&norm),
                text,
            }],
            tests: Vec::new(),
        };
        Packages::new(std_pkg, Vec::new(), pkg).ok()
    }
}

fn find_nth_module(program: &Program, idx: usize) -> Option<ModuleId> {
    program.modules.iter().nth(idx).map(|(id, _)| id)
}

/// Searches ancestor directories of `path` for the nearest `mote.toml`.
pub fn find_package_root(path: &Path) -> Option<PathBuf> {
    let mut cur = if path.is_dir() {
        Some(path)
    } else {
        path.parent()
    };
    while let Some(dir) = cur {
        if dir.join("mote.toml").is_file() {
            return Some(normalize_path(dir));
        }
        cur = dir.parent();
    }
    None
}

/// Normalizes `path` cleanly to an absolute/canonical `PathBuf` comparable across platforms.
pub fn normalize_path(path: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return strip_windows_verbatim(canon);
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };
    let mut out = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    None | Some(Component::RootDir | Component::Prefix(_))
                ) {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    strip_windows_verbatim(out)
}

fn strip_windows_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(s) = path.to_str()
            && let Some(stripped) = s.strip_prefix("\\\\?\\")
        {
            return PathBuf::from(stripped);
        }
    }
    path
}
