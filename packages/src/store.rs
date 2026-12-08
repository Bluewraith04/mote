//! The package cache, `<home>/packages/<name>/<version>/`, and the `mote.lock` that pins a package's cached dependencies.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::archive::{unpack, unpack_tar_gz};
use crate::cache::hash;
use crate::manifest::{is_name, Manifest, PackageError, Requirement, Source, Version};
use crate::native::host_triple;
use crate::package::{is_reserved, shown};
use crate::toml::{self, Value};

/// The lock file beside `mote.toml`.
pub const LOCK_FILE: &str = "mote.lock";

/// What the name of a package archive says: `<name>-<version>[-<triple>].zip` or `.tar.gz`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveName {
    pub name: String,
    pub version: Version,
    /// The platform its natives are for; none for a package without natives.
    pub triple: Option<String>,
    pub tar_gz: bool,
}

/// Reads the name of a package archive file.
pub fn archive_name(file: &str) -> Result<ArchiveName, String> {
    let (stem, tar_gz) = if let Some(stem) = file.strip_suffix(".tar.gz") {
        (stem, true)
    } else if let Some(stem) = file.strip_suffix(".zip") {
        (stem, false)
    } else {
        return Err(format!("`{file}` is not a .zip or .tar.gz file"));
    };
    let wrong = || format!("`{file}` is not named `<name>-<version>[-<triple>]` (such as `markdown-1.2.0-{}.zip`)", host_triple());
    let mut parts = stem.splitn(3, '-');
    let name = parts.next().filter(|name| is_name(name)).ok_or_else(wrong)?;
    let version = parts.next().and_then(|text| text.parse().ok()).ok_or_else(wrong)?;
    let triple = parts.next().map(str::to_string);
    if triple.as_deref() == Some("") {
        return Err(wrong());
    }
    Ok(ArchiveName { name: name.to_string(), version, triple, tar_gz })
}

/// A version of a package in the cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cached {
    pub name: String,
    pub version: Version,
    /// The sha256 of the archive it was added from.
    pub sha256: String,
    pub dir: PathBuf,
}

/// The packages below `<home>/packages`.
#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn at(home: &Path) -> Store {
        Store { root: home.join("packages") }
    }

    fn dir(&self, name: &str, version: &Version) -> PathBuf {
        self.root.join(name).join(version.to_string())
    }

    fn sha_file(&self, name: &str, version: &Version) -> PathBuf {
        self.root.join(name).join(format!("{version}.sha256"))
    }

    /// The cached version, when it is there whole.
    pub fn get(&self, name: &str, version: &Version) -> Option<Cached> {
        let dir = self.dir(name, version);
        let sha256 = fs::read_to_string(self.sha_file(name, version)).ok()?.trim().to_string();
        dir.join("mote.toml").is_file().then(|| Cached { name: name.to_string(), version: *version, sha256, dir })
    }

    /// The cached versions of the package, oldest first.
    pub fn versions(&self, name: &str) -> Vec<Cached> {
        let Ok(entries) = fs::read_dir(self.root.join(name)) else { return Vec::new() };
        let mut found: Vec<Cached> = entries.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<Version>().ok()).filter_map(|version| self.get(name, &version)).collect();
        found.sort_by_key(|cached| cached.version);
        found
    }

    /// The newest cached version the requirement accepts.
    pub fn best(&self, name: &str, requirement: &Requirement) -> Option<Cached> {
        self.versions(name).into_iter().rev().find(|cached| requirement.matches(&cached.version))
    }

    /// Every cached package, by name then version.
    pub fn list(&self) -> Vec<Cached> {
        let Ok(entries) = fs::read_dir(&self.root) else { return Vec::new() };
        let mut names: Vec<String> = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok()).filter(|name| is_name(name)).collect();
        names.sort();
        names.iter().flat_map(|name| self.versions(name)).collect()
    }

    /// Adds the archive at `file` under `name` (else the name in its manifest); also true when that version was already there with the same bytes.
    pub fn add(&self, file: &Path, name: Option<&str>) -> Result<(Cached, bool), String> {
        let file_name = file.file_name().and_then(|name| name.to_str()).ok_or_else(|| format!("{} has no name", shown(file)))?;
        let named = archive_name(file_name)?;
        if let Some(triple) = &named.triple
            && triple != host_triple()
        {
            return Err(format!("{file_name} is built for {triple}; this is {}", host_triple()));
        }
        let bytes = fs::read(file).map_err(|error| format!("cannot read {}: {error}", shown(file)))?;
        let sha256 = hash(&bytes);
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let work = self.root.join(format!(".tmp-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&work);
        let added = self.place(&bytes, &named, &work, name, sha256, file_name);
        let _ = fs::remove_dir_all(&work);
        added
    }

    fn place(&self, bytes: &[u8], named: &ArchiveName, work: &Path, name: Option<&str>, sha256: String, file_name: &str) -> Result<(Cached, bool), String> {
        if named.tar_gz { unpack_tar_gz(bytes, work) } else { unpack(bytes, work) }.map_err(|message| format!("{file_name}: {message}"))?;
        let manifest_file = work.join("mote.toml");
        let text = fs::read_to_string(&manifest_file).map_err(|error| format!("{file_name}: cannot read mote.toml: {error}"))?;
        let manifest = Manifest::parse(&format!("{file_name}: mote.toml"), &text).map_err(|error| error.to_string())?;
        if manifest.name != named.name || manifest.version != named.version {
            return Err(format!("{file_name} holds {} {}, not what its name says", manifest.name, manifest.version));
        }
        if let Some(dep) = manifest.dependencies.iter().find(|dep| matches!(dep.source, Source::Path(_))) {
            return Err(format!("{file_name}: the dependency `{}` is a path; a cached package can only depend on versions", dep.name));
        }
        let name = name.unwrap_or(&manifest.name);
        if !is_name(name) {
            return Err(format!("`{name}` is not a package name: letters, digits and `_`, not starting with a digit"));
        }
        if is_reserved(name) {
            return Err(format!("`{name}` is the name of a standard library; pick another with `--name`"));
        }
        if name != manifest.name {
            let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
            lines[manifest.name_line as usize - 1] = format!("name = \"{name}\"");
            fs::write(&manifest_file, lines.join("\n") + "\n").map_err(|error| format!("cannot write {}: {error}", shown(&manifest_file)))?;
        }
        let version = manifest.version;
        if let Some(have) = self.get(name, &version) {
            if have.sha256 == sha256 {
                return Ok((have, true));
            }
            return Err(format!("{name} {version} is already cached from another archive; remove it first with `mote pkg remove {name}@{version}`"));
        }
        let dest = self.dir(name, &version);
        let _ = fs::remove_dir_all(&dest);
        fs::create_dir_all(self.root.join(name)).map_err(|error| format!("cannot make {}: {error}", shown(&self.root.join(name))))?;
        fs::rename(work, &dest).map_err(|error| format!("cannot make {}: {error}", shown(&dest)))?;
        let sha_file = self.sha_file(name, &version);
        fs::write(&sha_file, format!("{sha256}\n")).map_err(|error| format!("cannot write {}: {error}", shown(&sha_file)))?;
        Ok((Cached { name: name.to_string(), version, sha256, dir: dest }, false))
    }

    /// Removes one version of the package, or every version when none is given; the versions removed.
    pub fn remove(&self, name: &str, version: Option<&Version>) -> Result<Vec<Version>, String> {
        let gone: Vec<Version> = match version {
            Some(version) => self.get(name, version).map(|cached| cached.version).into_iter().collect(),
            None => self.versions(name).into_iter().map(|cached| cached.version).collect(),
        };
        if gone.is_empty() {
            return Err(match version {
                Some(version) => format!("{name} {version} is not in the package cache"),
                None => format!("`{name}` is not in the package cache"),
            });
        }
        for version in &gone {
            let dir = self.dir(name, version);
            fs::remove_dir_all(&dir).map_err(|error| format!("cannot remove {}: {error}", shown(&dir)))?;
            let _ = fs::remove_file(self.sha_file(name, version));
        }
        let _ = fs::remove_dir(self.root.join(name));
        Ok(gone)
    }
}

/// One package pinned by `mote.lock`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Locked {
    pub name: String,
    pub version: Version,
    pub sha256: String,
}

/// The contents of `mote.lock`, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lock {
    pub packages: Vec<Locked>,
}

impl Lock {
    /// The lock of the package in `dir`; empty when it has none.
    pub fn read(dir: &Path) -> Result<Lock, PackageError> {
        let path = dir.join(LOCK_FILE);
        let file = shown(&path);
        let fail = |line: u32, message: String| PackageError { file: file.clone(), line, key: String::new(), message };
        let Ok(text) = fs::read_to_string(&path) else { return Ok(Lock::default()) };
        let root = toml::parse(&text).map_err(|syntax| fail(syntax.line, syntax.message))?;
        let mut packages = Vec::new();
        for entry in &root {
            let Value::Table(table) = &entry.value else { return Err(fail(entry.line, format!("`{}` is not a table", entry.key))) };
            if entry.key != "packages" {
                return Err(fail(entry.line, format!("unknown table `{}`", entry.key)));
            }
            for item in table {
                let wrong = || fail(item.line, format!("`{}` needs `version` and `sha256`; delete {LOCK_FILE} to make it again", item.key));
                let Value::Table(fields) = &item.value else { return Err(wrong()) };
                let field = |key: &str| fields.iter().find(|field| field.key == key).and_then(|field| if let Value::Str(text) = &field.value { Some(text.clone()) } else { None });
                let version = field("version").and_then(|text| text.parse().ok()).ok_or_else(wrong)?;
                let sha256 = field("sha256").ok_or_else(wrong)?;
                packages.push(Locked { name: item.key.clone(), version, sha256 });
            }
        }
        packages.sort();
        Ok(Lock { packages })
    }

    pub fn get(&self, name: &str) -> Option<&Locked> {
        self.packages.iter().find(|locked| locked.name == name)
    }

    /// The text of the file.
    pub fn text(&self) -> String {
        let mut out = String::from("# Written by mote: the exact cached packages this package builds with.\n\n[packages]\n");
        for locked in &self.packages {
            out.push_str(&format!("{} = {{ version = \"{}\", sha256 = \"{}\" }}\n", locked.name, locked.version, locked.sha256));
        }
        out
    }

    /// Writes the lock beside the manifest in `dir`, or removes the file when the lock is empty; true when the file changed.
    pub fn write(&self, dir: &Path) -> Result<bool, String> {
        let path = dir.join(LOCK_FILE);
        let old = fs::read_to_string(&path).ok();
        if self.packages.is_empty() {
            return match old {
                Some(_) => fs::remove_file(&path).map(|()| true).map_err(|error| format!("cannot remove {}: {error}", shown(&path))),
                None => Ok(false),
            };
        }
        let text = self.text();
        if old.as_deref() == Some(text.as_str()) {
            return Ok(false);
        }
        fs::write(&path, text).map(|()| true).map_err(|error| format!("cannot write {}: {error}", shown(&path)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::pack;
    use crate::testing::Scratch;

    /// Writes `<name>-<version>.zip` of a package with these manifest lines after `version`.
    fn archive(scratch: &Scratch, name: &str, version: &str, extra: &str) -> PathBuf {
        let dir = scratch.path(&format!("src-{name}-{version}"));
        scratch.write(&format!("src-{name}-{version}/mote.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n{extra}"));
        scratch.write(&format!("src-{name}-{version}/src/lib.mote"), &format!("pub fn v() -> String {{ return \"{version}\" }}\n"));
        let packed = pack(&dir).unwrap();
        let file = scratch.path(&packed.file);
        fs::write(&file, packed.bytes).unwrap();
        file
    }

    #[test]
    fn store_reads_archive_names() {
        let named = archive_name("markdown-1.2.0-x86_64-linux.tar.gz").unwrap();
        assert_eq!(named, ArchiveName { name: "markdown".into(), version: "1.2.0".parse().unwrap(), triple: Some("x86_64-linux".into()), tar_gz: true });
        assert_eq!(archive_name("pg-0.1.0.zip").unwrap().triple, None);
        assert!(archive_name("pg.zip").unwrap_err().contains("is not named `<name>-<version>[-<triple>]`"));
        assert!(archive_name("pg-1.0.zip").is_err() && archive_name("my-pkg-1.0.0.zip").is_err() && archive_name("pg-1.0.0-.zip").is_err());
        assert_eq!(archive_name("pg-1.0.0.tar").unwrap_err(), "`pg-1.0.0.tar` is not a .zip or .tar.gz file");
    }

    #[test]
    fn store_adds_lists_finds_and_removes_versions() {
        let scratch = Scratch::new();
        let store = Store::at(&scratch.path("home"));
        for version in ["1.0.0", "1.4.0", "2.0.0"] {
            let (cached, already) = store.add(&archive(&scratch, "wire", version, ""), None).unwrap();
            assert!(!already);
            assert_eq!(cached.dir, scratch.path(&format!("home/packages/wire/{version}")));
        }
        let listed: Vec<String> = store.list().iter().map(|cached| format!("{} {}", cached.name, cached.version)).collect();
        assert_eq!(listed, ["wire 1.0.0", "wire 1.4.0", "wire 2.0.0"]);
        assert_eq!(store.best("wire", &"1".parse().unwrap()).unwrap().version.to_string(), "1.4.0");
        assert_eq!(store.best("wire", &"=1.0.0".parse().unwrap()).unwrap().version.to_string(), "1.0.0");
        assert!(store.best("wire", &"3".parse().unwrap()).is_none());
        assert_eq!(store.remove("wire", Some(&"1.4.0".parse().unwrap())).unwrap().len(), 1);
        assert_eq!(store.versions("wire").len(), 2);
        assert_eq!(store.remove("wire", None).unwrap().len(), 2);
        assert!(store.list().is_empty() && !scratch.path("home/packages/wire").exists());
        assert_eq!(store.remove("wire", None).unwrap_err(), "`wire` is not in the package cache");
    }

    #[test]
    fn store_adding_the_same_archive_again_is_fine_and_another_with_that_version_is_an_error() {
        let scratch = Scratch::new();
        let store = Store::at(&scratch.path("home"));
        let file = archive(&scratch, "wire", "1.0.0", "");
        let (first, _) = store.add(&file, None).unwrap();
        let (again, already) = store.add(&file, None).unwrap();
        assert!(already);
        assert_eq!(again, first);
        fs::remove_file(&file).unwrap();
        let other = archive(&scratch, "wire", "1.0.0", "description = \"changed\"\n");
        assert_eq!(store.add(&other, None).unwrap_err(), "wire 1.0.0 is already cached from another archive; remove it first with `mote pkg remove wire@1.0.0`");
    }

    #[test]
    fn store_a_name_given_renames_the_cached_package() {
        let scratch = Scratch::new();
        let store = Store::at(&scratch.path("home"));
        let (cached, _) = store.add(&archive(&scratch, "wire", "1.0.0", ""), Some("cable")).unwrap();
        assert_eq!(cached.dir, scratch.path("home/packages/cable/1.0.0"));
        assert_eq!(Manifest::read(&cached.dir.join("mote.toml")).unwrap().name, "cable");
    }

    #[test]
    fn store_refuses_std_names_path_dependencies_other_platforms_and_misnamed_archives() {
        let scratch = Scratch::new();
        let store = Store::at(&scratch.path("home"));
        let wire = archive(&scratch, "wire", "1.0.0", "");
        assert_eq!(store.add(&wire, Some("json")).unwrap_err(), "`json` is the name of a standard library; pick another with `--name`");
        assert_eq!(store.add(&wire, Some("std")).unwrap_err(), "`std` is the name of a standard library; pick another with `--name`");
        assert!(store.add(&wire, Some("no-dash")).unwrap_err().contains("is not a package name"));
        let pathy = archive(&scratch, "pathy", "1.0.0", "[dependencies]\nwire = { path = \"../wire\" }\n");
        assert_eq!(store.add(&pathy, None).unwrap_err(), "pathy-1.0.0.zip: the dependency `wire` is a path; a cached package can only depend on versions");
        let foreign = scratch.path("wire-1.0.0-aarch64-macos.zip");
        fs::copy(&wire, &foreign).unwrap();
        assert!(store.add(&foreign, None).unwrap_err().starts_with("wire-1.0.0-aarch64-macos.zip is built for aarch64-macos"));
        let misnamed = scratch.path("wire-9.9.9.zip");
        fs::copy(&wire, &misnamed).unwrap();
        assert_eq!(store.add(&misnamed, None).unwrap_err(), "wire-9.9.9.zip holds wire 1.0.0, not what its name says");
        assert!(store.list().is_empty());
        assert_eq!(fs::read_dir(scratch.path("home/packages")).unwrap().count(), 0);
    }

    #[test]
    fn lock_round_trips_and_an_empty_lock_has_no_file() {
        let scratch = Scratch::new();
        let dir = scratch.path("app");
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(Lock::read(&dir).unwrap(), Lock::default());
        let lock = Lock { packages: vec![Locked { name: "a".into(), version: "1.0.0".parse().unwrap(), sha256: "ab".into() }, Locked { name: "b".into(), version: "0.2.0".parse().unwrap(), sha256: "cd".into() }] };
        assert!(lock.write(&dir).unwrap());
        assert!(!lock.write(&dir).unwrap());
        assert_eq!(Lock::read(&dir).unwrap(), lock);
        assert!(Lock::default().write(&dir).unwrap());
        assert!(!dir.join(LOCK_FILE).exists());
        fs::write(dir.join(LOCK_FILE), "[packages]\na = { version = \"1.0.0\" }\n").unwrap();
        assert!(Lock::read(&dir).unwrap_err().to_string().ends_with("`a` needs `version` and `sha256`; delete mote.lock to make it again"));
    }
}
