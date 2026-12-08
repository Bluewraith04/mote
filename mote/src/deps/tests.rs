use std::fs;
use std::path::{Path, PathBuf};

use mote_packages::testing::Scratch;

use crate::cli::{execute_at, Outcome, FAILED, OK};

fn run(line: &str, dir: &Path, home: &Path) -> Outcome {
    let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
    execute_at(&words, dir, home)
}

/// An app that prints what `gadget` says.
fn app(scratch: &Scratch) -> PathBuf {
    scratch.package("app", "app", &[], &[("main.mote", "import hello from gadget\n\nfn main() {\n    println(hello())\n}\n")])
}

fn manifest_of(dir: &Path) -> String {
    fs::read_to_string(dir.join("mote.toml")).unwrap()
}

#[test]
fn cli_package_writes_the_zip_below_target_and_says_what_it_holds() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let dir = scratch.package("gadget", "gadget", &[], &[("lib.mote", "a"), ("util.mote", "b")]);
    let outcome = run("package", &dir, &home);
    assert_eq!(outcome.code, OK);
    let zip = dir.join("target/gadget-0.1.0.zip");
    assert!(outcome.stdout.starts_with(&format!("wrote {} (3 files, ", mote_packages::shown(&zip))) && outcome.stdout.ends_with(" bytes)\n"), "{}", outcome.stdout);
    assert!(zip.is_file());
}

#[test]
fn cli_package_of_a_directory_without_a_manifest_is_an_error() {
    let scratch = Scratch::new();
    scratch.write("none/src/lib.mote", "");
    let outcome = run("package none", &scratch.dir, &scratch.path("home"));
    assert_eq!(outcome.code, FAILED);
    assert!(outcome.stderr.starts_with("error: no mote.toml in "), "{}", outcome.stderr);
}

#[test]
fn cli_package_names_the_platform_when_the_package_holds_natives_for_it() {
    let scratch = Scratch::new();
    let dir = scratch.package("gadget", "gadget", &[], &[("lib.mote", "a")]);
    scratch.write(&format!("gadget/lib/{}/libgadget.a", mote_packages::host_triple()), "a");
    assert_eq!(run("package", &dir, &scratch.path("home")).code, OK);
    assert!(dir.join(format!("target/gadget-0.1.0-{}.zip", mote_packages::host_triple())).is_file());
}

/// `gadget` at `version`, saying `says`, packed and put in the package cache of `home`.
fn cached_gadget(scratch: &Scratch, home: &Path, version: &str, says: &str, deps: &str) -> Outcome {
    let dir = scratch.package(&format!("gadget-{version}"), "gadget", &[], &[("lib.mote", &format!("pub fn hello() -> String {{\n    return \"{says}\"\n}}\n"))]);
    fs::write(dir.join("mote.toml"), format!("[package]\nname = \"gadget\"\nversion = \"{version}\"\n[dependencies]\n{deps}")).unwrap();
    assert_eq!(run("package", &dir, home).code, OK);
    run(&format!("pkg add {}", dir.join(format!("target/gadget-{version}.zip")).display()), &scratch.dir, home)
}

#[test]
fn cli_pkg_add_then_add_writes_a_caret_entry_and_the_lock_and_the_app_runs_it() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    assert_eq!(cached_gadget(&scratch, &home, "0.1.0", "hello from gadget", ""), Outcome::ok("gadget 0.1.0 added to the package cache\n"));
    let app = app(&scratch);
    assert_eq!(run("add gadget", &app, &home), Outcome::ok("added gadget ^0.1.0 (0.1.0 from the package cache)\n"));
    assert!(manifest_of(&app).ends_with("[dependencies]\ngadget = \"^0.1.0\"\n"), "{}", manifest_of(&app));
    let lock = fs::read_to_string(app.join("mote.lock")).unwrap();
    assert!(lock.contains("gadget = { version = \"0.1.0\", sha256 = \""), "{lock}");
    assert_eq!(run("run", &app, &home), Outcome::ok("hello from gadget\n"));
}

#[test]
fn cli_add_with_a_version_takes_the_newest_it_accepts_and_replaces_the_entry() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    cached_gadget(&scratch, &home, "0.1.0", "old gadget", "");
    cached_gadget(&scratch, &home, "0.2.0", "new gadget", "");
    let app = app(&scratch);
    assert_eq!(run("add gadget@0.1", &app, &home), Outcome::ok("added gadget ^0.1 (0.1.0 from the package cache)\n"));
    assert_eq!(run("run", &app, &home), Outcome::ok("old gadget\n"));
    assert_eq!(run("add gadget", &app, &home), Outcome::ok("added gadget ^0.2.0 (0.2.0 from the package cache)\n"));
    assert_eq!(manifest_of(&app).matches("gadget = ").count(), 1);
    assert_eq!(run("run", &app, &home), Outcome::ok("new gadget\n"));
    assert_eq!(run("add gadget@3", &app, &home).stderr, "error: no version of `gadget` matching ^3 in the package cache; add one with `mote pkg add <file>`\n");
}

#[test]
fn cli_add_a_directory_writes_a_path_entry_relative_to_the_project() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    scratch.package("gadget", "gadget", &[], &[("lib.mote", "pub fn hello() -> String {\n    return \"from a directory\"\n}\n")]);
    let app = app(&scratch);
    assert_eq!(run("add ../gadget", &app, &home), Outcome::ok("added gadget 0.1.0 (../gadget)\n"));
    assert!(manifest_of(&app).contains("gadget = { path = \"../gadget\" }"));
    assert!(!app.join("mote.lock").exists());
    assert_eq!(run("run", &app, &home), Outcome::ok("from a directory\n"));
}

#[test]
fn cli_add_keeps_the_rest_of_the_manifest_and_adds_after_the_last_entry() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    cached_gadget(&scratch, &home, "0.1.0", "hi", "");
    let app = app(&scratch);
    scratch.package("wire", "wire", &[], &[("lib.mote", "")]);
    fs::write(app.join("mote.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nwire = { path = \"../wire\" }\n\n").unwrap();
    run("add gadget", &app, &home);
    assert_eq!(manifest_of(&app), "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nwire = { path = \"../wire\" }\ngadget = \"^0.1.0\"\n\n");
    let bare = scratch.package("bare", "bare", &[], &[("main.mote", "")]);
    fs::write(bare.join("mote.toml"), "[package]\nname = \"bare\"\nversion = \"0.1.0\"\n").unwrap();
    run("add gadget", &bare, &home);
    assert_eq!(manifest_of(&bare), "[package]\nname = \"bare\"\nversion = \"0.1.0\"\n\n[dependencies]\ngadget = \"^0.1.0\"\n");
}

#[test]
fn cli_pkg_add_and_add_name_the_dependencies_the_cache_lacks() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let said = cached_gadget(&scratch, &home, "0.1.0", "hi", "wire = \"0.3\"\n");
    assert_eq!(said, Outcome::ok("gadget 0.1.0 added to the package cache\ngadget needs wire ^0.3, which is not in the package cache; add it with `mote pkg add <file>`\n"));
    let added = run("add gadget", &app(&scratch), &home);
    assert!(added.stdout.ends_with("gadget needs wire ^0.3, which is not in the package cache; add it with `mote pkg add <file>`\n"), "{}", added.stdout);
}

#[test]
fn cli_add_refuses_what_is_not_a_package() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let app = app(&scratch);
    scratch.write("notes.txt", "x");
    let not_either = run("add ../notes.txt", &app, &home);
    assert_eq!(not_either.code, FAILED);
    assert!(not_either.stderr.ends_with("is not a package directory, and `../notes.txt` is not a package name\n"), "{}", not_either.stderr);
    assert_eq!(run("add ../gadget-0.1.0.zip", &app, &home).stderr, "error: ../gadget-0.1.0.zip is an archive: put it in the package cache with `mote pkg add ../gadget-0.1.0.zip`, then `mote add <name>`\n");
    assert_eq!(run("add gadget", &app, &home).stderr, "error: no version of `gadget` in the package cache; add one with `mote pkg add <file>`\n");
    assert_eq!(run("add .", &app, &home).stderr, "error: `app` is this package\n");
    let std_named = scratch.package("std_like", "std", &[], &[]);
    assert!(run(&format!("add {}", std_named.display()), &app, &home).stderr.contains("`std` is not a package name"));
    assert!(!manifest_of(&app).contains("gadget"));
}

#[test]
fn cli_remove_deletes_the_entry_and_its_lock_line() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    cached_gadget(&scratch, &home, "0.1.0", "hi", "");
    let app = app(&scratch);
    run("add gadget", &app, &home);
    assert_eq!(run("remove gadget", &app, &home), Outcome::ok("removed gadget\n"));
    assert!(!manifest_of(&app).contains("gadget"));
    assert!(!app.join("mote.lock").exists());
    assert_eq!(run("remove gadget", &app, &home).stderr, "error: `gadget` is not a dependency\n");
}

#[test]
fn cli_pkg_lists_renames_and_removes_cached_packages() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    cached_gadget(&scratch, &home, "0.1.0", "hi", "");
    let file = scratch.path("gadget-0.1.0/target/gadget-0.1.0.zip");
    assert_eq!(run(&format!("pkg add {}", file.display()), &scratch.dir, &home), Outcome::ok("gadget 0.1.0 is already in the package cache\n"));
    assert_eq!(run(&format!("pkg add --name widget {}", file.display()), &scratch.dir, &home), Outcome::ok("widget 0.1.0 added to the package cache\n"));
    assert_eq!(run(&format!("pkg add --name json {}", file.display()), &scratch.dir, &home).stderr, "error: `json` is the name of a standard library; pick another with `--name`\n");
    assert_eq!(run("pkg list", &scratch.dir, &home), Outcome::ok("gadget 0.1.0\nwidget 0.1.0\n"));
    assert_eq!(run("pkg remove widget@0.1.0", &scratch.dir, &home), Outcome::ok("removed widget 0.1.0 from the package cache\n"));
    assert_eq!(run("pkg remove widget", &scratch.dir, &home).stderr, "error: `widget` is not in the package cache\n");
    assert_eq!(run("pkg list", &scratch.dir, &home), Outcome::ok("gadget 0.1.0\n"));
    assert_eq!(run("pkg show", &scratch.dir, &home).stderr, "error: `mote pkg` has no action `show`: use add, list, or remove\n");
    assert_eq!(run("pkg list --name x", &scratch.dir, &home).stderr, "error: `--name` goes with `mote pkg add`\n");
}

#[test]
fn cli_install_links_a_package_directory_into_the_bin_of_the_home() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let tool = scratch.package("tool", "tool", &[], &[("main.mote", "fn main() {\n    println(\"from the tool\")\n}\n")]);
    let outcome = run("install", &tool, &home);
    assert_eq!(outcome.code, OK, "{}", outcome.stderr);
    let exe = home.join(format!("bin/tool{}", std::env::consts::EXE_SUFFIX));
    assert_eq!(outcome.stdout, format!("installed {}\n", mote_packages::shown(&exe)));
    let ran = std::process::Command::new(&exe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "from the tool\n");
}

#[test]
fn cli_install_of_a_zip_builds_it_from_the_cache() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let tool = scratch.package("tool", "tool", &[], &[("main.mote", "fn main() {\n    println(\"packed tool\")\n}\n")]);
    assert_eq!(run("package", &tool, &home).code, OK);
    let outcome = run("install tool/target/tool-0.1.0.zip", &scratch.dir, &home);
    assert_eq!(outcome.code, OK, "{}", outcome.stderr);
    let ran = std::process::Command::new(home.join("bin/tool")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "packed tool\n");
}

#[test]
fn cli_install_of_a_library_is_an_error_and_writes_nothing() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let lib = scratch.package("lib", "lib", &[], &[("lib.mote", "pub fn f() {}\n")]);
    let outcome = run("install", &lib, &home);
    assert_eq!(outcome.code, FAILED);
    assert!(!home.join("bin/lib").exists());
}
