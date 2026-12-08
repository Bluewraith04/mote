# Getting Started

Mote compiles packages through Cranelift either into memory for immediate JIT execution (`mote run`, `mote test`) or into relocatable object files and native executables (`mote compile`, `mote build`, `mote install`). Memory is managed by a non-moving Immix garbage collector with safepoint stack maps, paired with a work-stealing vthread scheduler that automatically drops multi-thread synchronization overhead on single-threaded execution paths.

## Creating a Program

Create a new binary package in a directory (named after the directory, with non-alphanumeric characters normalized to `_`):

```bash
mote init hello
cd hello
```

This creates `mote.toml` and `src/main.mote`:

```mote
fn main() {
    println("Hello, world!")
}
```

* Initialize the current directory instead: `mote init .`
* Create a library package (`src/lib.mote` instead of `src/main.mote`): `mote init --lib mylib`

## Checking, Running, Building, Testing

Run these commands anywhere inside a package directory (they search upward for `mote.toml`):

* `mote check [dir]`: Parse, resolve, type-check, and evaluate `comptime` across `src/` and `tests/` without running code.
* `mote run [file] [-- args...]`: JIT-compile and run `main()` of `src/main.mote` (or `package.entry`, or a specified `file` under `src/`). Ignores `tests/`.
* `mote compile [dir]`: Emit a relocatable object file to `target/<name>.o` containing start-up initialization and `main`.
* `mote build [dir]`: Compile and link a standalone native executable at `target/<name>` (`target/<name>.exe` on Windows), copying any unarchived shared libraries into `target/lib/`.
* `mote install [package]`: Link the executable into `$MOTE_HOME/bin/<name>` (`~/.mote/bin/<name>` by default) from the current package, a directory, or a package `.zip`.
* `mote test [--filter text] [dir]`: Compile and run every `test "name" { ... }` block across `src/` and `tests/`.
* `mote docs [--port 3000]`: Serve this documentation from `$MOTE_HOME/docs` at `http://127.0.0.1:3000/` from any working directory.
* `mote lsp`: Launch the compiler-backed Mote language server over stdio (standalone `mote-lsp` binary; wired by `editors/zed`).

Override the standard library on disk for any build/run/check/test command with `--std <dir>` and `--core <dir>`.

## Documentation Index

### Basics

* [Syntax & Lexical Structure](basics/syntax.md) — UTF-8 files, comments, keywords, statement endings, literals, string interpolation.
* [Types & Numbers](basics/types.md) — Primitives, sized integers/floats, `as` casts, overflow modes, unions, `Any`, tuples, function types, variance, coercions.
* [Bindings, Mutability & Globals](basics/bindings.md) — Deep `let` immutability, `var` paths, shadowing, destructuring, compound assignment, global startup order.
* [Operators & Overloading](basics/operators.md) — Precedence, structural vs identity `==`, `is`, `?`, `!`, `??`, `?.`, indexing, slicing, dunder overloading.
* [Control Flow & Patterns](basics/control-flow.md) — Statement vs value `if` and `match`, `if let`/`while let`, `for` iterables, exhaustive patterns, guards, `with` cleanup.
* [Functions, Lambdas & Generators](basics/functions.md) — Parameters, `var` copy-out, defaults, named args, variadics, captures, methods, `Stream<T>` generators.
* [Structs, Classes, Enums & Extend](basics/data-types.md) — Value `struct` vs reference `class`, field rules, construction, tagged/constant `enum`, visibility, `extend`.
* [Optionals, Errors & Faults](basics/optionals-errors.md) — `T?`, flow narrowing, `Result<T, E>`, `?` error propagation, `ErrorKind`, run-time faults.
* [Collections, Views & Strings](basics/collections.md) — `[T; N]` vs `[T]` vs `List<T>`, zero-copy `Span<T>`/`MutSpan<T>`/`StrView`, owner-to-view coercions, `Map`, `Set`, `Bytes`, `String`.
* [Modules, Packages & Tests](basics/modules.md) — Directory layout, `import` forms, `pub` visibility, `mote.toml`, the package cache, standard library modules, tests and attributes.

### Advanced

* [Generics & Traits](advanced/generics-traits.md) — Type and const parameters, inference, monomorphization, traits, nominal vs structural bounds, derived traits.
* [Compile-Time Evaluation & Reflection](advanced/comptime-reflection.md) — `const`, `comptime` blocks/branches/loops, `@type_info`, `@fields`, `@variants`, `@field`, `@set_field`, `std.reflect`.
* [Concurrency & Synchronization](advanced/concurrency.md) — Single-threaded fast path, vthreads, `Task<T>`, `scope`/`spawn`, cancellation, Sendable rules, `Channel`, `Mutex`, `Once`, atomics, virtual time.
* [Memory, GC & Off-Heap Pointers](advanced/memory-pointers.md) — Non-moving Immix GC, safepoints, stack maps, `@is_flat`, `Pointer<T>`, `std.mem.Buffer<T>`.
* [FFI, Native Linking & Ports](advanced/ffi.md) — `extern` blocks, `@blocking`, library search order, static archives and `mote_init_*`, C ABI types, `Port` channels.
* [Compiler & Runtime Contract](advanced/contract.md) — Universal builtins, runtime intrinsics, effect classes, fault kinds, reproducible builds and debug info.
* [CLI & Toolchain](advanced/cli.md) — Every `mote` subcommand, built executable argument forwarding, and environment variables.

### Standard Library

* [Overview](core/index.md) — auto-discovery, `--std`/`--core`, and native vs pure-Mote modules.
* [std.prelude & Scope](std/prelude.md) — universal builtins and automatic re-exports.
* [std.array & Built-in Arrays](std/array.md) — constructors, reductions, searches, and transforms for `[T]` and `[T; N]`.
* [std.atomic](std/atomic.md) — lock-free `AtomicInt` and `AtomicBool`.
* [std.bytes](std/bytes.md) — growable `Bytes` buffer and UTF-8 byte decoding.
* [std.collections](std/collections.md) — `List<T>`, `Map<K, V>`, `Set<T>`, `Range<T>`, `Stream<T>`, `Span<T>`, `MutSpan<T>`.
* [std.error & std.option](std/error-option.md) — `Error`, `ErrorKind`, `Option<T>`, `Result<T, E>`, and `fault`.
* [std.io & std.time](std/io-time.md) — console I/O, `read_line`, CLI args, `Duration`, `Instant`, `sleep`.
* [std.iter](std/iter.md) — functional list combinators and sorting.
* [std.math & Numbers](std/math-numbers.md) — trig/exp functions and wrapping/checked/saturating/overflowing arithmetic.
* [std.mem & std.types](std/mem.md) — off-heap `Pointer<T>` primitives and `Closeable` `Buffer<T>`.
* [Concurrency & Ports](std/concurrency.md) — `Channel`, `Sender`, `Receiver`, `Mutex`, `Once`, `Task`, `Port` (`std.sync`/`task`/`port`).
* [std.reflect](std/reflect-types.md) — compile-time `TypeInfo`, `FieldInfo`, `VariantInfo`, `show`, `debug_text`, `duplicate`.
* [std.string & std.text](std/string.md) — `String`, zero-copy `StrView`, string combinators, and parsers.
* [std.test & std.traits](std/test-traits.md) — test assertions and `Display`, `Debug`, `Eq`, `Ord`, `Clone`, `Closeable`, `Key`.
* [archive](core/archive.md) — Tar, TarGz, and Zip archive codec and directory pack/extract.
* [args](core/args.md) — reflection-driven CLI parsing and usage generation.
* [base64](core/base64.md) — standard and URL-safe Base64 encoding and decoding.
* [compress](core/compress.md) — Gzip, Zlib, and Deflate buffer and streaming codecs.
* [crypto](core/crypto.md) — SHA-2 hashing, HMAC, HKDF, constant-time equality, and hex codec.
* [date](core/date.md) — proleptic Gregorian `Date`, `TimeOfDay`, `DateTime`, and `Weekday`.
* [env](core/env.md) — process environment variables and working directory.
* [fs](core/fs.md) — blocking files, whole-file helpers, metadata, and directories.
* [json](core/json.md) — JSON parser, `Json` DOM, formatting, and reflection codec.
* [log](core/log.md) — leveled structured `Record` logging and sinks.
* [net](core/net.md) — TCP/UDP sockets, TLS 1.2/1.3, WebSockets, and HTTP/1.1 client/server.
* [pane](core/pane.md) — desktop GUI layout engine, windows, routes, and native file dialogs.
* [path](core/path.md) — pure `/`-separated path operations and `Path` value type.
* [prism](core/prism.md) — WebGPU (`wgpu`) compute & rendering engine, typed WGSL builder, and swapchain surfaces.
* [process](core/process.md) — child processes, stdio pipes, signals, and captured output.
* [random](core/random.md) — OS CSPRNG, `Random` (`xoshiro256++`), distributions, and array helpers.
* [regex](core/regex.md) — compiled regex matching, named captures, expansion, and splitting.
* [signal](core/signal.md) — POSIX signal subscriptions and process signaling.
* [sqlite](core/sqlite.md) — SQLite databases, prepared statements, transactions, and row decoding.
* [term](core/term.md) — TTY raw mode, ANSI escapes, styles, input decoding, and PTYs.
* [tile](core/tile.md) — declarative TUI layouts, grid diffing, and interactive terminal apps.
* [toml](core/toml.md) — TOML parser, serializer, `Toml` values, and reflection codec.
* [uuid](core/uuid.md) — RFC 9562 UUID `v4`/`v7` generation, parsing, and formatting.
* [yaml](core/yaml.md) — single/multi-document YAML parsing and typed serialization.
