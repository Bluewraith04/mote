# Standard Library

`mote_std/` holds Mote's standard library modules (`std` alongside `archive` through `yaml`). Every module is directly importable by name without a `[dependencies]` entry in `mote.toml`. Unused modules are excluded from compilation, and cyclic imports between modules are compile-time errors.

Override the standard library root on any command with `--std <dir>` or `--core <dir>` (see [Modules, Packages & Tests](../basics/modules.md) and [CLI & Toolchain](../advanced/cli.md)).

## Implementation Backends

* **Pure Mote**: `args`, `base64`, `date`, `json`, `log`, `path`, `tile`, `uuid`.
* **Native OS bindings (`lib/build.sh`)**: `env`, `fs`, `pane`, `process`, `random`, `signal`, `term`.
* **Rust native crates (`rust/Cargo.toml`)**: `archive`, `compress`, `crypto`, `prism`, `regex`, `sqlite`, `toml`, `yaml`.
* **Hybrid (`lib/build.sh` + `rust/Cargo.toml`)**: `net` (`extern "net"` sockets and `extern "nettls"` TLS).

Native shared/static artifacts live in `mote_std/<name>/lib/<triple>/` (built locally via `tools/build-std-libs.sh` or `tools/build-std-libs.ps1`) and follow the search and linking rules in [FFI, Native Linking & Ports](../advanced/ffi.md).

## Module Index

### CLI, Environment & System
* [args](args.md) — reflection-driven CLI flag parsing and usage text generation.
* [env](env.md) — process environment variables and working directory control.
* [fs](fs.md) — blocking file descriptors, whole-file I/O, metadata, and directory traversal.
* [path](path.md) — pure `/`-separated path normalization, splitting, joining, and `Path` values.
* [process](process.md) — child process spawning, stdio piping, signal control, and exit status.
* [signal](signal.md) — POSIX signal subscriptions via channels and signal delivery.

### Data Formats & Text
* [base64](base64.md) — RFC 4648 standard and URL-safe Base64 encoding and decoding.
* [json](json.md) — JSON parser, DOM `Json` enum, formatter, and reflection `encode`/`decode`.
* [regex](regex.md) — compiled regular expressions, named/indexed captures, expansion, and splitting.
* [toml](toml.md) — TOML parser, serializer, `Toml` values, and reflection `encode`/`decode`.
* [yaml](yaml.md) — single/multi-document YAML parser and serializer bridged through `Json`.

### Archives, Compression, Crypto & Randomness
* [archive](archive.md) — Tar, TarGz, and Zip reading, writing, packing, and safe directory extraction.
* [compress](compress.md) — Gzip, Zlib, and Deflate streaming and buffer compression/decompression.
* [crypto](crypto.md) — SHA-2 hashing (`Hash`/`Hasher`), HMAC, HKDF, constant-time equality, and hex codec.
* [random](random.md) — OS CSPRNG bytes/ints and deterministic `xoshiro256++` sampling/arrays.
* [uuid](uuid.md) — UUID parsing, generation (`v4`, `v7`), binary/Base64/hex formatting, and ordering.

### Date, Logging & Database
* [date](date.md) — proleptic Gregorian `Date`, `TimeOfDay`, naive `DateTime`, and `Weekday`.
* [log](log.md) — structured `Level`/`Record` formatting and sink-based `Logger`.
* [sqlite](sqlite.md) — SQLite databases, prepared statements, transactions, streaming, and row decoding.

### Networking & Interfaces
* [net](net.md) — TCP/UDP sockets, TLS 1.2/1.3, RFC 6455 WebSockets, and HTTP/1.1 client/server.
* [pane](pane.md) — desktop GUI layout engine, windowed/headless rendering, routes, and native dialogs.
* [prism](prism.md) — WebGPU (`wgpu`) compute & rendering engine, typed WGSL builder, and swapchain surfaces.
* [term](term.md) — TTY raw mode, ANSI screen/style escapes, input decoding, and PTY pairs.
* [tile](tile.md) — declarative TUI layouts, wide-glyph terminal `Grid` diffing, and event apps.
