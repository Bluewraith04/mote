# Collections, Views & Strings

## Sequence Types Compared: `[T; N]` vs `[T]` vs `List<T>` vs `Span<T>`

Mote distinguishes compile-time fixed arrays (`[T; N]`), runtime fixed heap arrays (`[T]`), growable lists (`List<T>`), and zero-copy strided views (`Span<T>` / `MutSpan<T>`):

### `[T; N]` (Inline Fixed-Size Value Array)

* **Memory & Semantics**: inline value type laid out directly inside stack slots, structs, or enclosing arrays without a separate heap allocation or object header. `N` must be a compile-time integer literal or `const` generic parameter (`const N: Int`).
* **Copy vs Alias**: assigning, passing, or returning `[T; N]` **copies** all `N` elements. Writing `b[0] = x` never affects `a` (`var b = a`).
* **Struct / Sendable / Flat rules**: allowed in `struct` fields, Sendable whenever `T` is Sendable, and flat (`@is_flat`) whenever `T` is flat (usable in off-heap `std.mem.Buffer`).
* **Slicing & Filling**: `[v; N]` requires a value-type `v` (evaluated once and copied). Slicing `a[i..j]` allocates and returns an owned `[T]` array copy; `.to_array()` (`a[..]`) converts to `[T]`. Cannot `push` or `pop`.

### `[T]` (Heap-Allocated Fixed-Length Array)

* **Memory & Semantics**: GC-managed heap array (`mote_alloc_array`) with a runtime length fixed at creation (`let a: [Int] = [1, 2, 3]` or `[0; n]`).
* **Copy vs Alias**: reference-aliased on assignment, parameter pass, and return (`var b = a; b[0] = 9` mutates `a[0]`). Disallowed as a `struct` field.
* **Sendability & Slicing**: `[T]` is Sendable only for flat scalar/`String`/nested-plain-array elements and is **deep-copied** when entering/exiting a `spawn` or `Channel`. Slicing `a[i..j]` returns a zero-copy `Span<T>` view.

### `List<T>` (Growable Dynamic List)

* **Memory & Semantics**: GC-managed class wrapping `(length, capacity, backing: [T])`. Unannotated `[1, 2, 3]` literals infer `List<T>`; empty `[]` requires a type annotation.
* **Mutation & Slicing**: reference-aliased; supports `push`, `pop`, `clear`, and range slice replacement `xs[a..b] = val_or_list` (which accepts either a single fill element or a replacement `List<T>` of length `b - a`). Never Sendable directly (use `Mutex` or `to_array()`). Slicing `xs[a..b]` returns a zero-copy `Span<T>`.

### `Span<T>` and `MutSpan<T>` (Zero-Copy Strided Views)

* Defined in `std.collections` and re-exported in the prelude. Both store `(backing, offset, length, step_size)` pointing directly into `[T]`, `List<T>`, `Bytes`, `Buffer<T>`, or `String` bytes (`Span<UInt8>`).
* **Sub-slicing & Stride**: `.slice(a, b)`, `view[a..b..s]`, `.step(k)`, `.reversed()`, `.take(n)`, `.drop(n)`, `.split_at(mid)` adjust offset/length/stride in O(1) without allocating or copying elements.
* **Mutation**: `MutSpan<T>` exposes in-place `.set(i, v)`, `mv[i] = v`, `.fill(v)`, `.swap(i, j)`, `.reverse_in_place()`, and `.copy_from(src)`. Writes modify the underlying owner storage directly. `.to_array()` and `.to_list()` materialize fresh owned copies.

## Owner-to-View Implicit Coercions

Wherever a view parameter, binding, return, or field expects `Span<T>`, `MutSpan<T>`, or `StrView`, Mote implicitly inserts a zero-copy view construction:

* `String` -> `StrView`
* `[T]`, `List<T>`, `std.mem.Buffer<T>`, `MutSpan<T>` -> `Span<T>`
* `std.bytes.Bytes` -> `Span<UInt8>`
* Writable `var` `[T]`, `var List<T>`, `var Buffer<T>` -> `MutSpan<T>`
* Writable `var std.bytes.Bytes` -> `MutSpan<UInt8>`

Converting to `MutSpan<T>` enforces the `var`-path check at compile time (passing a `let` or read-only parameter to a `MutSpan<T>` slot is a compile error). `[T; N]` does not implicitly coerce to `Span<T>` because it is an inline value type rather than a heap handle; call `.to_array()` first.

## `Map<K: Key, V>` and `Set<T: Key>`

* `Map<K, V>` (insertion-ordered open-addressing hash map; literal `{"k": 1}`, constructor `Map<K, V>()`) and `Set<T>` (in `std.collections` & prelude) are mutable GC classes.
* Key types must satisfy the compiler-checked `Key` marker trait:
  * **Allowed by content**: `Int*`, `UInt*`, `Bool`, `String`, `Null`, plus tuples, `[T; N]`, `struct`s, `enum`s, optionals, and unions composed strictly of `Key` types.
  * **Allowed by identity**: `class` instances, function values/closures, tasks, and channel ends.
  * **Forbidden (`Key` error)**: `Float`, `Float32`, `List`, `[T]`, `Map`, `Set`, and any struct/enum/tuple holding them.
* Indexing a missing key (`m[k]` or `m.get(k)`) faults; use `.get_or(k, default)` or `.contains_key(k)`.

## `String`, `StrView`, and `Bytes`

* `String`: immutable UTF-8 text; `.len()`, `.find()`, `.rfind()`, `.slice()`, and `s[a..b]` use **byte indices**. Slicing inside a multi-byte UTF-8 code point faults with `IndexOutOfRange`. `"${expr}"` interpolation calls `.to_string()`.
* `StrView`: value struct (`(Display, Debug, Eq, Ord, Clone)`) in `std.string` & prelude representing a UTF-8 boundary-checked slice over a `String`. `s[a..b]` and `s.slice(a, b)` return `StrView`; `.to_string()` allocates a new owned `String`. Note: stepped string slicing `s[a..b..step]` is disallowed.
* `Bytes` (`std.bytes`): mutable growable `UInt8` class supporting `.push()`, `.pop()`, `.extend(Span<UInt8>)`, `.to_array()`, and UTF-8-validated `.to_string() -> String?`.

## Structural Equality vs Shallow & Deep Cloning

* `==` compares nested collections deeply (`[[1, 2]] == [[1, 2]]` is `true`, regardless of `Map`/`Set` key order).
* `.clone()` copies the top-level container (`List`, `Map`, `Set`, `[T]`): value `struct` elements copy, while mutable `class` references inside remain shared.
* `.deep_clone()` recursively duplicates reachable mutable objects (`class`, `List`, `[T]`, `Map`, `Set`) while sharing immutable `String`s, closures, and handles; on `Map` keys held by identity, hashes/slots are re-indexed for the cloned keys.
