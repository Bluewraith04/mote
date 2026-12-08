//! A package shared as an archive: made by `git archive` or `mote package`, put in the package cache, added to a project, run.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use mote::{execute_at, Outcome};
use mote_packages::testing::Scratch;

fn run(line: &str, dir: &Path, home: &Path) -> Outcome {
    let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
    execute_at(&words, dir, home)
}

/// A library `gadget` whose `hello` says where it came from.
fn gadget(scratch: &Scratch, at: &str) -> PathBuf {
    scratch.package(at, "gadget", &[], &[("lib.mote", "pub fn hello() -> String {\n    return \"hello from gadget\"\n}\n")])
}

fn app(scratch: &Scratch) -> PathBuf {
    scratch.package("app", "app", &[], &[("main.mote", "import { hello } from gadget\n\nfn main() {\n    println(hello())\n}\n")])
}

/// Runs `git` in `dir`; false when git is not installed.
fn git(dir: &Path, args: &[&str]) -> bool {
    let identity = ["-c", "user.name=mote", "-c", "user.email=mote@example.com", "-c", "init.defaultBranch=main", "-c", "commit.gpgsign=false"];
    match Command::new("git").args(identity).args(args).current_dir(dir).output() {
        Ok(output) => {
            assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
            true
        }
        Err(_) => false,
    }
}

/// Commits the package in `dir` to a new repository.
fn commit(dir: &Path) -> bool {
    git(dir, &["init", "-q"]) && git(dir, &["add", "."]) && git(dir, &["commit", "-q", "-m", "gadget"])
}

/// Puts the archive in the cache, adds `gadget` to a new app, and runs it.
fn cache_add_and_run(scratch: &Scratch, archive: &Path, home: &Path) -> PathBuf {
    let added = run(&format!("pkg add {}", archive.display()), &scratch.dir, home);
    assert_eq!(added, Outcome::ok("gadget 0.1.0 added to the package cache\n"));
    let app = app(scratch);
    assert_eq!(run("add gadget", &app, home), Outcome::ok("added gadget ^0.1.0 (0.1.0 from the package cache)\n"));
    assert_eq!(run("run", &app, home), Outcome::ok("hello from gadget\n"));
    app
}

#[test]
fn packages_a_git_archive_of_a_package_is_cached_added_and_run() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let source = gadget(&scratch, "gadget");
    if !commit(&source) {
        eprintln!("skipped: git is not installed");
        return;
    }
    let zip = scratch.path("gadget-0.1.0.zip");
    assert!(git(&source, &["archive", "--format=zip", "-o", zip.to_str().unwrap(), "HEAD"]));
    cache_add_and_run(&scratch, &zip, &home);
}

#[test]
fn packages_a_tar_gz_with_one_top_folder_is_cached_added_and_run() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let source = gadget(&scratch, "gadget");
    if !commit(&source) {
        eprintln!("skipped: git is not installed");
        return;
    }
    let archive = scratch.path("gadget-0.1.0.tar.gz");
    assert!(git(&source, &["archive", "--format=tar.gz", "--prefix=gadget-0.1.0/", "-o", archive.to_str().unwrap(), "HEAD"]));
    cache_add_and_run(&scratch, &archive, &home);
}

#[test]
fn packages_a_package_made_by_mote_package_is_cached_added_run_and_tested() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let source = gadget(&scratch, "gadget");
    assert_eq!(run("package", &source, &home).code, 0);
    let app = cache_add_and_run(&scratch, &source.join("target/gadget-0.1.0.zip"), &home);
    assert_eq!(run("test", &app, &home).code, 0);
}

#[test]
fn packages_the_same_source_in_two_directories_makes_the_same_zip() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let first = gadget(&scratch, "one/gadget");
    let second = gadget(&scratch, "two/gadget");
    run("package", &first, &home);
    run("package", &second, &home);
    assert_eq!(fs::read(first.join("target/gadget-0.1.0.zip")).unwrap(), fs::read(second.join("target/gadget-0.1.0.zip")).unwrap());
}

#[test]
fn packages_a_cached_package_keeps_its_natives_beside_it() {
    let scratch = Scratch::new();
    let home = scratch.path("home");
    let source = gadget(&scratch, "gadget");
    let triple = mote_packages::host_triple();
    scratch.write(&format!("gadget/lib/{triple}/libgadget.so"), "not a real library");
    run("package", &source, &home);
    let archive = source.join(format!("target/gadget-0.1.0-{triple}.zip"));
    assert_eq!(run(&format!("pkg add {}", archive.display()), &scratch.dir, &home).code, 0);
    assert_eq!(fs::read_to_string(home.join(format!("packages/gadget/0.1.0/lib/{triple}/libgadget.so"))).unwrap(), "not a real library");
}
