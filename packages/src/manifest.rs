//! `mote.toml` as a typed [`Manifest`].

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use crate::toml::{self, Entry, Table, Value};

/// The entry file when `entry` is not set.
pub const DEFAULT_ENTRY: &str = "src/main.mote";

/// `major.minor.patch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl FromStr for Version {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let mut parts = text.split('.').map(|part| if !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) { part.parse::<u32>().map_err(|_| ()) } else { Err(()) });
        let version = Version { major: parts.next().ok_or(())??, minor: parts.next().ok_or(())??, patch: parts.next().ok_or(())?? };
        if parts.next().is_some() {
            return Err(());
        }
        Ok(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The versions a dependency accepts: `^1.2.3` (or `1.2.3`, `1.2`, `1`) up to the next breaking version, or exactly `=1.2.3`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    pub min: Version,
    /// How many of `major.minor.patch` were written.
    parts: u8,
    exact: bool,
}

impl Requirement {
    /// The caret requirement on `version`.
    pub fn caret(version: Version) -> Requirement {
        Requirement { min: version, parts: 3, exact: false }
    }

    /// Whether the version satisfies the requirement.
    pub fn matches(&self, version: &Version) -> bool {
        if self.exact {
            return *version == self.min;
        }
        let Version { major, minor, patch } = self.min;
        let below = if major > 0 || self.parts == 1 {
            Version { major: major + 1, minor: 0, patch: 0 }
        } else if minor > 0 || self.parts == 2 {
            Version { major: 0, minor: minor + 1, patch: 0 }
        } else {
            Version { major: 0, minor: 0, patch: patch + 1 }
        };
        *version >= self.min && *version < below
    }
}

impl FromStr for Requirement {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let (exact, rest) = match text.trim() {
            rest if rest.starts_with('=') => (true, &rest[1..]),
            rest => (false, rest.strip_prefix('^').unwrap_or(rest)),
        };
        let parts = rest.split('.').count();
        if !(1..=3).contains(&parts) || (exact && parts != 3) {
            return Err(());
        }
        let padded = format!("{rest}{}", ".0".repeat(3 - parts));
        Ok(Requirement { min: padded.parse()?, parts: parts as u8, exact })
    }
}

impl fmt::Display for Requirement {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        let Version { major, minor, patch } = self.min;
        let shown = match self.parts {
            1 => format!("{major}"),
            2 => format!("{major}.{minor}"),
            _ => format!("{major}.{minor}.{patch}"),
        };
        write!(out, "{}{shown}", if self.exact { "=" } else { "^" })
    }
}

/// Where a dependency comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A directory, as written relative to the directory of the manifest.
    Path(String),
    /// A version of the package of that name in the package cache.
    Cache(Requirement),
}

/// A dependency on the package in a directory or the package cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    pub source: Source,
    /// The line of the entry in the manifest.
    pub line: u32,
}

/// The contents of `mote.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: Version,
    /// The oldest `mote` that builds the package.
    pub mote: Option<Version>,
    /// The file the program starts in or the library is imported from, relative to the package.
    pub entry: String,
    pub description: Option<String>,
    pub license: Option<String>,
    pub authors: Vec<String>,
    /// Default optimization level for `mote build` and `mote compile`.
    pub opt_level: Option<String>,
    /// In the order written.
    pub dependencies: Vec<Dependency>,
    /// The line of `name` in the manifest.
    pub name_line: u32,
    mote_line: u32,
}

/// Whether the text is a name the language can write: letters, digits and `_`, not starting with a digit.
pub fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_') && chars.all(|rest| rest.is_ascii_alphanumeric() || rest == '_')
}

/// A package that cannot be read or built: the file, the line (0 when there is none), the key and what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageError {
    pub file: String,
    pub line: u32,
    pub key: String,
    pub message: String,
}

impl fmt::Display for PackageError {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        write!(out, "{}", self.file)?;
        if self.line > 0 {
            write!(out, ":{}", self.line)?;
        }
        if self.key.is_empty() {
            write!(out, ": {}", self.message)
        } else {
            write!(out, ": `{}`: {}", self.key, self.message)
        }
    }
}

impl std::error::Error for PackageError {}

struct Reader<'a> {
    file: &'a str,
}

impl Reader<'_> {
    fn fail<T>(&self, line: u32, key: &str, message: impl Into<String>) -> Result<T, PackageError> {
        Err(PackageError { file: self.file.to_string(), line, key: key.to_string(), message: message.into() })
    }

    fn string(&self, entry: &Entry, key: &str) -> Result<String, PackageError> {
        match &entry.value {
            Value::Str(text) => Ok(text.clone()),
            other => self.fail(entry.line, key, format!("expected a string, found {}", other.kind())),
        }
    }

    fn version(&self, entry: &Entry, key: &str) -> Result<Version, PackageError> {
        let text = self.string(entry, key)?;
        text.parse().or_else(|()| self.fail(entry.line, key, format!("`{text}` is not a version: expected `major.minor.patch`")))
    }

    fn requirement(&self, entry: &Entry, key: &str) -> Result<Requirement, PackageError> {
        let text = self.string(entry, key)?;
        text.parse().or_else(|()| self.fail(entry.line, key, format!("`{text}` is not a version requirement: expected `1.2.3`, `^1.2`, or `=1.2.3`")))
    }

    fn name(&self, entry: &Entry, key: &str, text: &str) -> Result<(), PackageError> {
        if !is_name(text) {
            return self.fail(entry.line, key, format!("`{text}` is not a name: letters, digits and `_`, not starting with a digit"));
        }
        Ok(())
    }

    fn entry_path(&self, entry: &Entry, key: &str, text: &str) -> Result<(), PackageError> {
        let path = Path::new(text);
        let inside = path.is_relative() && path.components().all(|part| matches!(part, std::path::Component::Normal(_)));
        if !inside || path.extension().is_none_or(|extension| extension != "mote") {
            return self.fail(entry.line, key, format!("`{text}` is not a path to a `.mote` file inside the package"));
        }
        Ok(())
    }

    fn package(&self, table: &Table, line: u32) -> Result<Manifest, PackageError> {
        let mut name = None;
        let mut name_line = 0;
        let mut version = None;
        let mut mote = None;
        let mut mote_line = 0;
        let mut entry_text = None;
        let mut description = None;
        let mut license = None;
        let mut authors = Vec::new();
        for entry in table {
            let key = format!("package.{}", entry.key);
            match entry.key.as_str() {
                "name" => {
                    let text = self.string(entry, &key)?;
                    self.name(entry, &key, &text)?;
                    name = Some(text);
                    name_line = entry.line;
                }
                "version" => version = Some(self.version(entry, &key)?),
                "mote" => {
                    mote = Some(self.version(entry, &key)?);
                    mote_line = entry.line;
                }
                "entry" => {
                    let text = self.string(entry, &key)?;
                    self.entry_path(entry, &key, &text)?;
                    entry_text = Some(text);
                }
                "description" => description = Some(self.string(entry, &key)?),
                "license" => license = Some(self.string(entry, &key)?),
                "authors" => authors = self.strings(entry, &key)?,
                _ => return self.fail(entry.line, &key, "unknown key"),
            }
        }
        let Some(name) = name else { return self.fail(line, "package.name", "missing") };
        let Some(version) = version else { return self.fail(line, "package.version", "missing") };
        Ok(Manifest { name, version, mote, entry: entry_text.unwrap_or_else(|| DEFAULT_ENTRY.to_string()), description, license, authors, opt_level: None, dependencies: Vec::new(), name_line, mote_line })
    }

    fn strings(&self, entry: &Entry, key: &str) -> Result<Vec<String>, PackageError> {
        let Value::Array(items) = &entry.value else { return self.fail(entry.line, key, format!("expected an array, found {}", entry.value.kind())) };
        items
            .iter()
            .map(|item| match item {
                Value::Str(text) => Ok(text.clone()),
                other => self.fail(entry.line, key, format!("expected strings, found {}", other.kind())),
            })
            .collect()
    }

    fn build(&self, table: &Table) -> Result<Option<String>, PackageError> {
        let mut opt_level = None;
        for entry in table {
            let key = format!("build.{}", entry.key);
            match entry.key.as_str() {
                "opt_level" => {
                    let level = self.string(entry, &key)?;
                    if !matches!(level.as_str(), "none" | "speed" | "size") {
                        return self.fail(entry.line, &key, format!("`{level}` is not an optimization level: expected `none`, `speed`, or `size`"));
                    }
                    opt_level = Some(level);
                }
                _ => return self.fail(entry.line, &key, "unknown key"),
            }
        }
        Ok(opt_level)
    }

    fn dependencies(&self, table: &Table) -> Result<Vec<Dependency>, PackageError> {
        let mut found = Vec::new();
        for entry in table {
            let key = format!("dependencies.{}", entry.key);
            self.name(entry, &key, &entry.key)?;
            let source = match &entry.value {
                Value::Str(_) => Source::Cache(self.requirement(entry, &key)?),
                Value::Table(fields) => {
                    let mut found_source = None;
                    for field in fields {
                        let at = format!("{key}.{}", field.key);
                        let source = match field.key.as_str() {
                            "path" => {
                                let text = self.string(field, &at)?;
                                if text.is_empty() {
                                    return self.fail(field.line, &at, "the path is empty");
                                }
                                Source::Path(text)
                            }
                            "version" => Source::Cache(self.requirement(field, &at)?),
                            "zip" => return self.fail(field.line, &at, "zip dependencies are gone: put the zip in the package cache with `mote pkg add <file>`, then `mote add <name>`"),
                            _ => return self.fail(field.line, &at, "unknown key: only `path` and `version` are read"),
                        };
                        if found_source.replace(source).is_some() {
                            return self.fail(field.line, &key, "give `path` or `version`, not both");
                        }
                    }
                    let Some(source) = found_source else { return self.fail(entry.line, &key, "needs `path` or `version`") };
                    source
                }
                other => return self.fail(entry.line, &key, format!("expected a version or a table with `path`, found {}", other.kind())),
            };
            found.push(Dependency { name: entry.key.clone(), source, line: entry.line });
        }
        Ok(found)
    }
}

impl Manifest {
    /// Reads the manifest in `text`; `file` names it in an error.
    pub fn parse(file: &str, text: &str) -> Result<Manifest, PackageError> {
        let reader = Reader { file };
        let root = toml::parse(text).or_else(|syntax| reader.fail(syntax.line, "", syntax.message))?;
        let mut manifest = None;
        let mut opt_level = None;
        let mut dependencies = Vec::new();
        for entry in &root {
            let Value::Table(table) = &entry.value else { return reader.fail(entry.line, &entry.key, format!("expected a table, found {}", entry.value.kind())) };
            match entry.key.as_str() {
                "package" => manifest = Some(reader.package(table, entry.line)?),
                "build" => opt_level = reader.build(table)?,
                "dependencies" => dependencies = reader.dependencies(table)?,
                other => return reader.fail(entry.line, other, "unknown table"),
            }
        }
        let Some(mut manifest) = manifest else { return reader.fail(1, "package", "missing") };
        manifest.opt_level = opt_level;
        manifest.dependencies = dependencies;
        Ok(manifest)
    }

    /// Reads the file at `path`.
    pub fn read(path: &Path) -> Result<Manifest, PackageError> {
        let file = crate::package::shown(path);
        match std::fs::read_to_string(path) {
            Ok(text) => Manifest::parse(&file, &text),
            Err(error) => Err(PackageError { file, line: 0, key: String::new(), message: format!("cannot read: {error}") }),
        }
    }

    /// An error when the package needs a newer `mote` than `toolchain`.
    pub fn check_toolchain(&self, file: &str, toolchain: &Version) -> Result<(), PackageError> {
        match self.mote {
            Some(needed) if needed > *toolchain => Err(PackageError { file: file.to_string(), line: self.mote_line, key: "package.mote".into(), message: format!("needs mote {needed}, this is {toolchain}") }),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = "[package]\nname = \"pane\"\nversion = \"0.1.0\"\n";

    fn error(text: &str) -> String {
        Manifest::parse("mote.toml", text).expect_err("an invalid manifest").to_string()
    }

    #[test]
    fn manifest_reads_every_field() {
        let text = "[package]\nname = \"pane\"\nversion = \"1.2.3\"\nmote = \"0.2.0\"\nentry = \"src/lib.mote\"\ndescription = \"Windows\"\nlicense = \"MIT\"\nauthors = [\"Ada\", \"Bo\"]\n\n[dependencies]\nwire = { path = \"../wire\" }\ntile = { path = \"tile\" }\nnav = \"1.0\"\ngrid = { version = \"=2.0.1\" }\n";
        let manifest = Manifest::parse("mote.toml", text).unwrap();
        assert_eq!(manifest.name, "pane");
        assert_eq!(manifest.version, Version { major: 1, minor: 2, patch: 3 });
        assert_eq!(manifest.mote, Some(Version { major: 0, minor: 2, patch: 0 }));
        assert_eq!(manifest.entry, "src/lib.mote");
        assert_eq!(manifest.description.as_deref(), Some("Windows"));
        assert_eq!(manifest.license.as_deref(), Some("MIT"));
        assert_eq!(manifest.authors, ["Ada", "Bo"]);
        assert_eq!(
            manifest.dependencies,
            [
                Dependency { name: "wire".into(), source: Source::Path("../wire".into()), line: 11 },
                Dependency { name: "tile".into(), source: Source::Path("tile".into()), line: 12 },
                Dependency { name: "nav".into(), source: Source::Cache("1.0".parse().unwrap()), line: 13 },
                Dependency { name: "grid".into(), source: Source::Cache("=2.0.1".parse().unwrap()), line: 14 },
            ]
        );
        assert_eq!(manifest.name_line, 2);
    }

    #[test]
    fn manifest_with_only_a_name_and_a_version_takes_the_defaults() {
        let manifest = Manifest::parse("mote.toml", MINIMAL).unwrap();
        assert_eq!(manifest.entry, DEFAULT_ENTRY);
        assert_eq!(manifest.mote, None);
        assert_eq!(manifest.description, None);
        assert_eq!(manifest.license, None);
        assert_eq!(manifest.authors, Vec::<String>::new());
        assert_eq!(manifest.opt_level, None);
        assert_eq!(manifest.dependencies, Vec::new());
    }

    #[test]
    fn manifest_reads_the_std_manifest() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mote_std/std/mote.toml");
        let manifest = Manifest::read(&path).unwrap();
        assert_eq!((manifest.name.as_str(), manifest.entry.as_str()), ("std", "src/lib.mote"));
    }

    #[test]
    fn manifest_error_names_the_file_the_line_and_the_key() {
        let wrong = "[package]\nname = \"pane\"\nversion = 3\n";
        let found = Manifest::parse("pane/mote.toml", wrong).unwrap_err();
        assert_eq!((found.file.as_str(), found.line, found.key.as_str()), ("pane/mote.toml", 3, "package.version"));
        assert_eq!(found.to_string(), "pane/mote.toml:3: `package.version`: expected a string, found an integer");
    }

    #[test]
    fn manifest_syntax_error_names_the_file_and_the_line() {
        let found = Manifest::parse("mote.toml", "[package\n").unwrap_err();
        assert_eq!(found.to_string(), "mote.toml:1: expected `]`");
    }

    #[test]
    fn manifest_missing_parts_are_errors() {
        assert_eq!(error(""), "mote.toml:1: `package`: missing");
        assert_eq!(error("[package]\nversion = \"1.0.0\"\n"), "mote.toml:1: `package.name`: missing");
        assert_eq!(error("[package]\nname = \"a\"\n"), "mote.toml:1: `package.version`: missing");
        assert_eq!(error(&format!("{MINIMAL}[dependencies]\nwire = {{}}\n")), "mote.toml:5: `dependencies.wire`: needs `path` or `version`");
    }

    #[test]
    fn manifest_unknown_keys_and_tables_are_errors() {
        assert_eq!(error(&format!("{MINIMAL}edition = \"2026\"\n")), "mote.toml:4: `package.edition`: unknown key");
        assert_eq!(error(&format!("{MINIMAL}[run]\n")), "mote.toml:4: `run`: unknown table");
        assert_eq!(error(&format!("{MINIMAL}[dependencies]\nwire = {{ path = \"w\", git = \"x\" }}\n")), "mote.toml:5: `dependencies.wire.git`: unknown key: only `path` and `version` are read");
    }

    #[test]
    fn manifest_values_of_the_wrong_type_are_errors() {
        assert_eq!(error(&format!("{MINIMAL}authors = \"Ada\"\n")), "mote.toml:4: `package.authors`: expected an array, found a string");
        assert_eq!(error(&format!("{MINIMAL}authors = [1]\n")), "mote.toml:4: `package.authors`: expected strings, found an integer");
        assert_eq!(error("package = 1\n"), "mote.toml:1: `package`: expected a table, found an integer");
        assert_eq!(error(&format!("{MINIMAL}[dependencies]\nwire = 1\n")), "mote.toml:5: `dependencies.wire`: expected a version or a table with `path`, found an integer");
    }

    #[test]
    fn manifest_names_versions_and_paths_are_checked() {
        assert_eq!(error("[package]\nname = \"1pane\"\nversion = \"1.0.0\"\n"), "mote.toml:2: `package.name`: `1pane` is not a name: letters, digits and `_`, not starting with a digit");
        assert_eq!(error("[package]\nname = \"a\"\nversion = \"1.0\"\n"), "mote.toml:3: `package.version`: `1.0` is not a version: expected `major.minor.patch`");
        assert_eq!(error("[package]\nname = \"a\"\nversion = \"1.0.0-rc1\"\n"), "mote.toml:3: `package.version`: `1.0.0-rc1` is not a version: expected `major.minor.patch`");
        assert_eq!(error(&format!("{MINIMAL}entry = \"../x.mote\"\n")), "mote.toml:4: `package.entry`: `../x.mote` is not a path to a `.mote` file inside the package");
        assert_eq!(error(&format!("{MINIMAL}entry = \"/x.mote\"\n")), "mote.toml:4: `package.entry`: `/x.mote` is not a path to a `.mote` file inside the package");
        assert_eq!(error(&format!("{MINIMAL}entry = \"src/main\"\n")), "mote.toml:4: `package.entry`: `src/main` is not a path to a `.mote` file inside the package");
        assert_eq!(error(&format!("{MINIMAL}[dependencies]\nwire = {{ path = \"\" }}\n")), "mote.toml:5: `dependencies.wire.path`: the path is empty");
    }

    #[test]
    fn manifest_a_zip_dependency_is_an_error_and_a_path_is_not_also_a_version() {
        assert_eq!(error(&format!("{MINIMAL}[dependencies]\nwire = {{ zip = \"deps/wire.zip\" }}\n")), "mote.toml:5: `dependencies.wire.zip`: zip dependencies are gone: put the zip in the package cache with `mote pkg add <file>`, then `mote add <name>`");
        assert_eq!(error(&format!("{MINIMAL}[dependencies]\nwire = {{ path = \"w\", version = \"1.0\" }}\n")), "mote.toml:5: `dependencies.wire`: give `path` or `version`, not both");
        assert_eq!(error(&format!("{MINIMAL}[dependencies]\nwire = \"1.x\"\n")), "mote.toml:5: `dependencies.wire`: `1.x` is not a version requirement: expected `1.2.3`, `^1.2`, or `=1.2.3`");
    }

    #[test]
    fn manifest_requirements_accept_up_to_the_next_breaking_version() {
        let accepts = |requirement: &str, version: &str| requirement.parse::<Requirement>().unwrap().matches(&version.parse().unwrap());
        assert!(accepts("1.2.3", "1.2.3") && accepts("^1.2.3", "1.9.0") && !accepts("1.2.3", "2.0.0") && !accepts("1.2.3", "1.2.2"));
        assert!(accepts("0.2.3", "0.2.9") && !accepts("0.2.3", "0.3.0"));
        assert!(accepts("0.0.3", "0.0.3") && !accepts("0.0.3", "0.0.4"));
        assert!(accepts("1", "1.7.0") && accepts("0", "0.9.0") && !accepts("0", "1.0.0"));
        assert!(accepts("0.0", "0.0.7") && !accepts("0.0", "0.1.0"));
        assert!(accepts("=1.2.3", "1.2.3") && !accepts("=1.2.3", "1.2.4"));
        assert!("=1.2".parse::<Requirement>().is_err() && "1.2.3.4".parse::<Requirement>().is_err() && "".parse::<Requirement>().is_err());
        assert_eq!(["1.2.3", "^1.2", "=0.1.0", "2"].map(|text| text.parse::<Requirement>().unwrap().to_string()), ["^1.2.3", "^1.2", "=0.1.0", "^2"]);
    }

    #[test]
    fn manifest_reads_build_opt_level_and_rejects_bad_values() {
        for level in ["none", "speed", "size"] {
            let text = format!("{MINIMAL}[build]\nopt_level = \"{level}\"\n");
            let manifest = Manifest::parse("mote.toml", &text).unwrap();
            assert_eq!(manifest.opt_level.as_deref(), Some(level));
        }
        assert_eq!(error(&format!("{MINIMAL}[build]\nopt_level = \"fast\"\n")), "mote.toml:5: `build.opt_level`: `fast` is not an optimization level: expected `none`, `speed`, or `size`");
        assert_eq!(error(&format!("{MINIMAL}[build]\nopt_level = 1\n")), "mote.toml:5: `build.opt_level`: expected a string, found an integer");
        assert_eq!(error(&format!("{MINIMAL}[build]\nunknown = true\n")), "mote.toml:5: `build.unknown`: unknown key");
    }

    #[test]
    fn manifest_a_missing_file_is_an_error_naming_it() {
        let found = Manifest::read(Path::new("/nonexistent/mote.toml")).unwrap_err();
        assert_eq!((found.file.as_str(), found.line), ("/nonexistent/mote.toml", 0));
        assert!(found.to_string().starts_with("/nonexistent/mote.toml: cannot read: "), "{found}");
    }

    #[test]
    fn manifest_needing_a_newer_mote_is_an_error_at_the_key() {
        let text = format!("{MINIMAL}mote = \"0.3.0\"\n");
        let manifest = Manifest::parse("mote.toml", &text).unwrap();
        let toolchain = Version { major: 0, minor: 2, patch: 0 };
        assert_eq!(manifest.check_toolchain("mote.toml", &toolchain).unwrap_err().to_string(), "mote.toml:4: `package.mote`: needs mote 0.3.0, this is 0.2.0");
        assert_eq!(manifest.check_toolchain("mote.toml", &Version { major: 0, minor: 3, patch: 0 }), Ok(()));
        assert_eq!(Manifest::parse("mote.toml", MINIMAL).unwrap().check_toolchain("mote.toml", &toolchain), Ok(()));
    }

    #[test]
    fn manifest_versions_compare_by_number_not_by_text() {
        let low: Version = "0.9.0".parse().unwrap();
        let high: Version = "0.10.0".parse().unwrap();
        assert!(low < high);
        assert_eq!(high.to_string(), "0.10.0");
    }
}
