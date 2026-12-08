# CLI & Toolchain

All commands search upward from the current working directory for `mote.toml` unless noted.

## Exit Codes

* `0`: success (`OK`).
* `1`: build error, check error, failing test, fault, or `main() -> Result<(), E>` returning `Err`. If `fn main() -> Int` succeeds, its return value becomes the exit code.
* `2`: invalid CLI arguments or unknown command/flag (`USAGE`).

## Commands

* **`mote init [dir] [--lib]`**: creates a package in `dir` (default `.`), deriving `package.name` from the directory name. `--lib` generates `src/lib.mote` instead of `src/main.mote`. Refuses if `mote.toml` exists; preserves pre-existing source files.
* **`mote check [dir] [--std <dir>] [--core <dir>]`**: parses, resolves imports, checks types, evaluates `const`/`comptime`, and checks `tests/` without generating or running code.
* **`mote run [file] [--std <dir>] [--core <dir>] [--opt <level>] [--workers <n>] [--max-heap <size>] [--mem-stats] [-- args...]`**: JIT-compiles via Cranelift and runs `main()` of `package.entry` or an explicit `src/...` file (ignores `tests/`).
  * `--opt <level>`: Cranelift optimization level: `none`, `speed`, or `size` (default `none`; ignores `[build] opt_level`). `none` skips IR optimization for fastest startup; `speed`/`size` enable both IR optimization and Cranelift optimization.
  * `--workers <n>`: sets OS scheduler worker threads (`>= 1`).
  * `--max-heap <size>`: caps GC heap (`K`, `M`, `G` suffixes = powers of 1024; exceeding triggers `MemoryLimit`).
  * `--mem-stats`: prints collection count and peak heap usage to stderr on exit.
  * `-- args...`: forwards remaining arguments to `std.io.args()`.
* **`mote test [dir] [--std <dir>] [--core <dir>] [--filter <text>] [--workers <n>] [--max-heap <size>]`**: runs start-up once per package test run, then executes all matching `test "name" { ... }` blocks across `src/` and `tests/`, printing per-test results (`ok`, `FAILED`, `skipped`) and failing output.
* **`mote compile [dir] [--std <dir>] [--core <dir>] [--opt <level>]`**: compiles start-up and `main` into a reproducible relocatable object file `target/<name>.o`. `--opt <level>` (`none`, `speed`, or `size`) overrides `[build] opt_level` in `mote.toml` (fallback `size`).
* **`mote build [dir] [--std <dir>] [--core <dir>] [--opt <level>]`**: links `target/<name>.o`, any matching static FFI archives, and the embedded runtime into native executable `target/<name>` (`target/<name>.exe` on Windows), copying unarchived shared libraries into `target/lib/`. `--opt <level>` (`none`, `speed`, or `size`) overrides `[build] opt_level` in `mote.toml` (fallback `size`).
* **`mote install [package] [--std <dir>] [--core <dir>]`**: links the binary from the current package, a path, or a `.zip` package into `$MOTE_HOME/bin/<name>` (and copies bundled shared libraries into `$MOTE_HOME/bin/lib/`).
* **`mote lsp`**: spawns the standalone `mote-lsp` JSON-RPC language server over standard input and output.
* **`mote package [dir]`**: archives the package into a reproducible `target/<name>-<version>.zip` (`-<triple>` added when it holds natives for this platform), leaving out `target/`, `deps/`, `rust/target/`, dot-files, and symlinks.
* **`mote pkg add [--name <name>] <file>`**: puts a `<name>-<version>[-<triple>].zip` or `.tar.gz` package into the package cache (`$MOTE_HOME/packages/<name>/<version>/`), under `--name` when given. Standard library names are refused.
* **`mote pkg list`** / **`mote pkg remove <name>[@<version>]`**: list the cached packages, or remove one version (or every version) of one.
* **`mote add <name>[@<version>]`** / **`mote add <dir>`**: adds a cached package as a caret version requirement (the newest cached version when none is given) and pins it in `mote.lock`, or adds a package directory as a relative `path` entry. Names the dependencies of the package that the cache lacks.
* **`mote remove <name>`**: removes dependency `<name>` from `mote.toml` and `mote.lock`.
* **`mote docs [--port <n>] [--dir <dir>]`**: serves the built documentation site (`$MOTE_HOME/docs`, `MOTE_DOCS`, or `--dir <dir>`) as static files on `127.0.0.1:<port>` (default `3000`) until stopped. It runs no Mote code.
* **`mote help [command]`** / **`-h`** / **`--help`**: prints command list or per-command flag usage.
* **`mote version`** / **`-V`** / **`--version`**: prints the toolchain version (`0.2.2`).

## Built Executables

Executables produced by `mote build` and `mote install` forward all command-line arguments directly to `std.io.args()`.

## Environment Variables

* `MOTE_HOME`: overrides `~/.mote` (`mote_std/`, `docs/`, `bin/`, `packages/`, `cache/`).
* `MOTE_DOCS`: overrides `$MOTE_HOME/docs` as the documentation site `mote docs` serves.
* `MOTE_LSP`: overrides the `mote-lsp` executable path run by `mote lsp` (defaults to `$MOTE_HOME/bin/mote-lsp`, alongside `mote`, or `PATH`).
* `CC`: selects C compiler driver used by `mote build` on Linux (defaults to `cc`, preferring `mold` or `lld` when found on `PATH`).
