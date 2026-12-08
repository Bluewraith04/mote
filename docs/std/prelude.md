# `std.prelude`

Automatically imported into every Mote module without an explicit `import` statement.

```mote,ignore
let xs: List<Int> = ...
println(typeof(xs))
```

## Re-exported Types

* `Result<T, E>` (`Ok`, `Err`) — fallible return enum from [Option & Error](error-option.md).
* `Error`, `ErrorKind` — structured error class and category enum from [Option & Error](error-option.md).
* `Map<K: Key, V>`, `Set<T: Key>` — insertion-ordered hash map and set from [Collections & Views](collections.md).
* `Range<T>` — bounded interval struct `(start, end, inclusive)` from [Collections & Views](collections.md).
* `Span<T>`, `MutSpan<T>` — read-only and mutable zero-copy strided slice views from [Collections & Views](collections.md).
* `StrView` — zero-copy UTF-8 string slice view from [String & Text](string.md).

## Re-exported Functions

* `print<T>(value: T)`, `println<T>(value: T)` — write display text to stdout from [I/O & Time](io-time.md).
* `eprint<T>(value: T)`, `eprintln<T>(value: T)` — write display text to stderr from [I/O & Time](io-time.md).
* `typeof<T>(value: T) -> String` — return runtime type name string from [I/O & Time](io-time.md).

## Compiler Universal Types

Available everywhere as language builtins and extended with methods in `std`:

* Scalars: `Int` (`Int64`), `Int8`, `Int16`, `Int32`, `UInt8`, `UInt16`, `UInt32`, `UInt64`, `Float` (`Float64`), `Float32`, `Bool`, `Null` — see [Math & Numbers](math-numbers.md).
* Text & dynamic: `String` ([String & Text](string.md)), `Any`.
* Optionals: `Option<T>` / `T?` (`Some`, `None`) — see [Option & Error](error-option.md).
* Sequences & iterables: `List<T>`, `[T]`, `[T; N]`, `Stream<T>` — see [Array](array.md) and [Collections & Views](collections.md).
* Pointers: `Pointer<T>` — see [Memory & Pointers](mem.md).
* Concurrency & ports: `Task<T>`, `Channel<T>`, `Sender<T>`, `Receiver<T>`, `Mutex<T>`, `Once<T>`, `PortEnd` ([Concurrency](concurrency.md)), and `AtomicInt`, `AtomicBool` ([Atomics](atomic.md)).
