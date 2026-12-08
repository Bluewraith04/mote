# Modules, Packages & Tests

## Package Layout

A package is a directory containing `mote.toml` and `src/` (plus optional `tests/` and `lib/`):

* `src/lib.mote`: root module imported when external packages write `import pkg`. Also reachable inside the package via `import .lib`.
* `src/main.mote`: default entry executable file for `mote run` / `mote build`.
* Every `src/<path>.mote` maps to module `<pkg>.<path>` (directories use a sibling `<dir>.mote` file — there is no `mod.mote`).
* Any file or directory under `src/` starting with `_` (such as `_internal.mote`) is package-private: external packages cannot import it directly (though a `pub import` in a public module can re-export symbols from it).
* All source files must be UTF-8 and valid identifier names.

## Imports

Mote supports both path-first (recommended) and name-first import forms, as top-level items:

### Path-First Imports

```mote,ignore
import args.Args
import .helper.compute as calc
import .helper.{ compute, Helper as H }
import std.collections.*
```

* `import mod.path.Item` / `import mod.path.Item as Alias`: binds a single `pub` item (or re-exported submodule) from `mod.path` into scope without braces.
* `import mod.path.{ a, b as c }`: binds listed `pub` items from `mod.path` into scope (`as c` aliases locally).
* `import mod.path.*` or `import mod.path.{ * }`: imports every `pub` item from `mod.path`.
* **Disambiguation**: when `mod.path` both exports a `pub` item named `name` and has a submodule `mod.path.name` (for example `json.parse` vs `std.string`), `import mod.path.name` binds the exported item first and falls back to the submodule when no matching export exists.

### Module and Name-First Imports

* `import .helper` (module binding `helper` used as `helper.f()`).
* `import std.iter as it` (binds module under alias `it`).
* `import pane` / `import pane.nav` (imports a dependency's root `lib.mote` or submodule).
* `import name from .helper`, `import { a, b } from .helper`, `import name as alias from .a`, `import * from .helper`.

### Relative Paths & Resolution Rules

* `.` resolves relative to the importing file's directory (`.helper`).
* `..` or `super` moves one directory upward (`..util`, `super.util`).
* Declarations within a module are order-independent (items can call functions or reference types declared later in the file).
* A module cannot import its own package by package name (use relative `.` / `..`), and circular imports between modules are compile-time errors.
* Locally defined names and explicit named imports shadow `{ * }` / `.*` glob imports; two globs exporting the same name error unless they resolve to the exact same underlying definition.

## Visibility (`pub` and Re-Exports)

Module items default to private (visible only inside the same file). Prefix with `pub` (`pub fn`, `pub let`, `pub struct`, `pub class`, `pub enum`, `pub trait`, `pub type`, `pub import`) to export.

* A plain `import` never re-exports; use `pub import` (`pub import .origin.{ A, B }`, `pub import .origin.*`, `pub import .origin as inner`) to build facades.
* A `pub` declaration (`pub fn`, `pub let`, `pub field`, `pub enum` variant, `pub type`) cannot reference a private type in its signature (`pub fn leak(x: Private)` is an error).
* **Cross-module member visibility**: outside its module, code can read `pub` fields and call `pub` methods (plus methods of listed `pub` traits), can **never** directly write fields (`p.x = 1`), and cannot construct literals `Type { ... }` if any field is private.

## Universal Prelude

`prelude` automatically exposes in every module without imports:
* Numeric types (`Int`, `Int8`..`Int64`, `UInt8`..`UInt64`, `Float`, `Float32`, `Float64`), `Bool`, `String`, `Null`
* `Option`, `Some`, `None`, `Result`, `Ok`, `Err`, `Error`, `ErrorKind`
* `List`, `Array`, `Map`, `Set`, `Range`, `Stream`, `Span`, `MutSpan`, `StrView`, `Pointer`
* `Task`, `Channel` (`Sender`, `Receiver`), `Mutex`, `Once`, `PortEnd`, `AtomicInt`, `AtomicBool`
* `print`, `println`, `eprint`, `eprintln`, `typeof`

`std.*` modules live in `mote_std/std/` (`--std <dir>` replaces it with another valid `std` package).

## `mote.toml`, Dependencies & Standard Library

`mote.toml` uses a strict TOML subset (tables, strings, integers, booleans, arrays, inline tables; unsupported TOML constructs or unknown/mistyped keys error with file and line):

* `[package]`: `name` (required; `[a-zA-Z0-9_]+`, cannot be `std`, `prelude`, or any standard library module name unless inside that module itself), `version` (required `major.minor.patch`), `mote` (minimum toolchain version), `entry` (default `src/main.mote`), `description`, `license`, `authors`.
* `[build]`: `opt_level` (`"none"`, `"speed"`, or `"size"`; default optimization level for `mote build` and `mote compile`, ignored by `mote run` and overridden by `--opt`). `mote init` generates `opt_level = "speed"`.
* `[dependencies]`: each entry is either a version requirement on a package in the package cache (`markdown = "^1.2"`, or `{ version = "1.2" }`) or a directory (`{ path = "../dir" }`). Each package is loaded once; dependency cycles error.

### The Package Cache

There is no registry. Packages are archives that you put in the package cache yourself, then depend on by name and version.

```text
mote pkg add markdown-1.2.0-x86_64-linux.zip    # unpacks into $MOTE_HOME/packages/markdown/1.2.0/
mote pkg add --name md markdown-1.2.0.tar.gz    # cached and imported as `md`
mote add markdown                               # markdown = "^1.2.0" in mote.toml, pinned in mote.lock
mote add markdown@1.1                           # the newest cached 1.1.x or later 1.x
mote pkg list
mote pkg remove markdown@1.2.0
```

* An archive is a `.zip` or `.tar.gz` named `<name>-<version>.zip`, or `<name>-<version>-<triple>.zip` when it holds natives (`lib/<triple>/`) for one platform. Its `mote.toml` must hold that name and version, and the triple must be this platform's (`x86_64-linux` or `x86_64-windows`).
* `--name` caches a package under another name. The names of the standard libraries (`std`, `prelude`, `json`, `net`, ...) cannot be used.
* Adding the same archive again does nothing. Adding a different archive with a version that is already cached is an error until the old one is removed.
* A cached package may depend on other cached packages by version, not by path.
* Requirements are caret requirements: `1.2.3` and `^1.2.3` accept `>=1.2.3, <2.0.0`; `0.2.3` accepts `>=0.2.3, <0.3.0`; `=1.2.3` accepts only `1.2.3`.
* `mote.lock`, beside `mote.toml`, records the exact version and the sha256 of the archive of each cached package a build uses. Builds keep a locked version while the requirement accepts it, and fail when the cached archive differs from the one locked. `mote run`, `build`, `test`, `check`, `add` and `remove` keep the file up to date; commit it.
* `mote package` produces a reproducible `target/<name>-<version>.zip` (`-<triple>` added when `lib/<triple>/` exists for this platform), leaving out the top-level `target/` and `deps/`, `rust/target/`, dot-files, and symlinks.
* Unpacking strips a single top-level directory (as `git archive --prefix` and GitHub make) and rejects path traversal, links, a missing top-level `mote.toml`, more than 20,000 files, and more than 512 MiB unpacked.

### Standard Library Modules

Modules in `mote_std/` (overridable via `--std <dir>` and `--core <dir>`) are imported directly by name (`import json`, `import net.http`) without entries in `mote.toml`. Unused modules are omitted from the build; cyclic imports fail.

## Tests, Doc Comments & Attributes

* **`tests/` directory**: files under `tests/` belong only to the root package (`mote check` and `mote test` compile them; `mote run` ignores them even if broken). Test files import `src/` items by package name (`import myapp.{ ... }`) and siblings via `.`/`..`; `src/` cannot import `tests/`.
* **`test "name" { ... }`**: top-level test blocks run with `mote test`. Use `std.test` (`assert`, `assert_eq`, `assert_ne`, `fail`). An assertion failure or fault fails only that test block unless start-up itself faults.
* **Doc comments (`///`)**: attach to items, fields, variants, or methods immediately below; inspectable at compile time via `@type_info(T).doc` / `@fields(T)`.
* **Attributes** (closed set, allowed on top-level items/`test`s, forbidden before fields or methods):
  * `@blocking`: on `extern` functions that may block an OS thread.
  * `@ignore`: on `test` blocks to skip execution (`reported as skipped`).
  * `@stable`: reserved for `std` declarations (error in user code).
