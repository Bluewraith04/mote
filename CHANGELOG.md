# Changelog

## 0.2.2

* Bounds-check and null-check elimination in loops: induction variables survive loop headers, and `Index`/`SetIndex` and `Pointer<T>` accesses that are proven in range or non-null skip their checks.
* `std.simd`: `F32x4`, `F64x2`, `I32x4`, `I64x2`, `I16x8` and `I8x16` over Cranelift `v128`, with operators, comparisons, masks, reductions and bulk array functions.
* `std.mem.Scratch` off-heap bump allocator, and `with_capacity`/`reserve`/`capacity` on `List` and `Bytes`, `with_capacity` on `Map` and `Set`; `Map.clear` and `Set.clear` clear in place.
* `std.thread`: OS threads, scoped threads, and main-thread identity.
* Trait objects: `dyn Trait` and `dyn (Trait + Send)` with `var self` methods and `is` downcasts.
* `@repr(C)` structs passed to `extern` functions as `var s: S`, `Pointer<S>`, or by value, and stateless `extern "C" fn(...) -> R` callbacks. A callback cannot be passed to a `@blocking` extern.
* Function types are written `fn(T) -> R` (and `Send fn(T) -> R`) in place of `(T) -> R`.
* `Error` is a trait; the structured error class is `StdError`. `?` converts an error through a matching `from` method.
* `Mutex.lock` requires the guarded value to be `Send`.
* `prism`: a wgpu-backed core library for compute and rendering. `pane` moves from raylib to vendored SDL3, SDL3_ttf and FreeType, and exposes raw windows and native window handles.
* `[build] opt_level` in `mote.toml` and `--opt` on `run`, `build` and `compile`. `mote run` skips IR optimization by default.
* Package cache: `mote pkg add [--name <name>] <archive>` puts a `.zip` or `.tar.gz` package into `$MOTE_HOME/packages`; `mote pkg list` and `mote pkg remove` manage it. `mote add <name>[@<version>]` writes a caret requirement and pins the exact archive in `mote.lock`. `{ zip = }` dependencies are removed; `{ path = }` stays.
* `mote package` adds the platform to the archive name when the package holds natives for it.
* On Windows every core library with a native has a static `.lib`, so built executables load no Mote DLLs.
* `mote docs` serves the prebuilt book from `$MOTE_HOME/docs` (or `--dir`) with a built-in static server. The book is built with mdBook; `tools/mdoc`, `tools/docs-server` and the `doc` library are removed. `llms-full.txt` comes from `tools/llms-full.sh`.
* `markdown` is no longer a core library.
* `install.sh`/`install.ps1` build the natives by default and take `--skip-natives`, `--skip-docs` and `--skip-lsp` (`-SkipNatives`, `-SkipDocs`, `-SkipLsp`). `compile-std.sh`/`.ps1` are removed; use `tools/build-std-libs.sh`/`.ps1`.
* Build scripts no longer force `--offline`; set `CARGO_NET_OFFLINE=true` to build without the network.
* The tree-sitter grammar parses `fn(...)` types, `extern "C" fn` types and `dyn` types. The Zed extension adds a file icon theme.

## 0.2.1

* Generics on concrete methods (`obj.method<T>()`, static methods, and structs/classes).
* Operator overloading with statically analyzed, auto-inlined dunder methods, reverse dunder fallback, compound assignment laddering, and post-monomorphization `__eq__`/`__ne__` dispatch on generic `T: Eq`.
* Sized array (`[T; N]`) element-wise / SIMD operations, random array initializers, and `std.array` helpers.
* Universal builtin types (`List`, `Array`, `Map`, `Set`, `Range`, `Stream`, `Option`, `Result`, `Error`, `ErrorKind`, `Pointer`, `Task`, `Sender`, `Receiver`, `Mutex`, `Once`, `PortEnd`, `AtomicInt`, `AtomicBool`), `Any`, `comptime`, const generics, `@` builtins (`@type_info`, `@type_name`, `@size_of`, `@align_of`, `@is_flat`, `@typeof`), `extend` blocks, and `extern` declarations.
* Consolidated `mote_std/` core libraries alongside `std`, and full `x86_64-windows` (`x86_64-pc-windows-msvc`) toolchain and native support.
* Path-first imports including single-item imports without braces (`import args.Args`, `import .helper.compute as calc`, `import path.{ a, b }`, `import path.*`).
* Direct single-threaded runtime fast path when no `spawn`, channels, ports, locks, sleep, or blocking externs are reachable.
* Off-heap explicit memory helpers in `std.mem` (`Buffer<T>`, `Pointer<T>` allocation/access guarded by `@is_flat`).
* Restructured zero-copy views (`StrView` in `std.string`, `Span<T>`/`MutSpan<T>` in `std.collections`, zero-copy slicing on `String`/`[T]`/`List<T>`, and Owner-to-View coercions).
* Upgraded Zed extension highlighting (`0.2.1`), outline, interpolation overrides, and `mote-lsp` language server registration.
* Compiler IDE analysis library (`mote-analyzer`) and pure-Mote LSP server (`tools/mote-lsp`, `mote lsp`).
* Rebuilt 58-chapter reference book, pure-Mote documentation compiler (`tools/mdoc`), `mote docs` local server (`docs_server`), and single-file LLM reference guides (`llms.txt`, `llms-full.txt` via `mdoc llms`).
* `mote_std/fs` `File` stdio/`read_exact`/polling `Watcher`, and `mote_std/markdown` footnotes, heading attributes, and alerts extensions.
* Direct `argv[1..]` forwarding in built executables (`std.io.args()`), with test-harness overrides moved to `MOTE_DEV_SCHEDULER_SEED` and `MOTE_DEV_PORT_FEEDS`.
* Cranelift optimization split (`none` for faster JIT startup, `speed_and_size` for AOT), quiet numeric `array_set`/`list_set`, and single-allocation `std.array.arange`.

## 0.2.0

A rewrite of the toolchain on Cranelift. Source written for 0.1 does not build unchanged.

* The compiler is split into crates: parser, checker, intermediate representation and code generation. `mote run` compiles in memory; `mote build` links an executable with the runtime.
* The runtime has a non-moving collector and a work-stealing scheduler for tasks.
* `std` and 25 core libraries are Mote packages. The core libraries are `archive`, `args`, `base64`, `compress`, `crypto`, `date`, `doc`, `env`, `fs`, `json`, `log`, `markdown`, `net`, `pane`, `path`, `process`, `random`, `regex`, `signal`, `sqlite`, `term`, `tile`, `toml`, `uuid` and `yaml`.
* The natives of the core libraries are built when `mote` is installed and embedded in it; no flag or script is needed to use them.
* `net` has sockets, TLS, an HTTP client and server and WebSocket. `Options` has defaults, and headers are `(name, value)` pairs.
* `pane` and `tile` build interfaces from elements and modifiers, for a window and for a terminal.
* A tree-sitter grammar and a Zed extension are in `editors/`.
* Releases carry a source asset with the built natives and a checksum.

Linux on x86_64 only.

## 0.1.3

The last release of the first toolchain, kept on its own tag.
