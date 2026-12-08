# `std.mem` & `std.types`

Manual off-heap memory operations on `Pointer<T>` and owned `Closeable` off-heap `Buffer<T>` containers. Element operations require `@is_flat(T)` so GC-managed references cannot live outside the collector.

```mote,ignore
import std.mem.Buffer
with buf = Buffer<Float>.zeroed(64) {
    ...
}
```

## `Pointer<T>(address: UInt64)`

Universal 1-word value type holding an untracked 64-bit address (`pub address: UInt64`). Note: `std.types` is an empty compatibility module retained for legacy imports (`Pointer` itself is in the prelude).

* `address: UInt64` — raw unsigned integer memory address.

#### `Pointer.nil<T>() -> Pointer<T>`
Returns a null pointer with `address == 0`.

#### `Pointer.from_address<T>(addr: UInt64) -> Pointer<T>`
Constructs a `Pointer<T>` from an integer address.
* `addr: UInt64` — raw target memory address.

#### `is_null(self) -> Bool`
Returns `true` when `self.address == 0`.

#### `Pointer.alloc<T>(count: Int) -> Pointer<T>`
Allocates `>= 64`-byte-aligned off-heap uninitialized memory for `count` flat `T` elements (requires `@is_flat(T)`). Faults on `count < 0` or OOM; `count == 0` returns null.
* `count: Int` — number of `T` elements to allocate.

#### `realloc(self, new_count: Int) -> Pointer<T>`
Resizes an allocation from `Pointer.alloc`/`realloc` to `new_count` elements, preserving overlapping data and freeing the old block (requires `@is_flat(T)`). Faults on negative count or OOM.
* `new_count: Int` — desired element count (`0` frees `self` and returns null).

#### `free(self)`
Releases an off-heap block obtained from `Pointer.alloc` or `Pointer.realloc` (no-op for null).

#### `offset(self, delta: Int) -> Pointer<T>`
Advances `self` by `delta * stride(T)` bytes (requires `@is_flat(T)`); faults with `NullPointer` if `self` is null.
* `delta: Int` — signed element stride count.

#### `load(self, index: Int = 0) -> T` / `__getitem__(self, index: Int) -> T`
Loads the `T` element at element offset `index` (requires `@is_flat(T)`); faults on null pointer. Bounds are unchecked.
* `index: Int` — element offset from `self` (default `0`).

#### `store(self, value: T, index: Int = 0)` / `__setitem__(var self, index: Int, value: T)`
Writes `value` at element offset `index` (requires `@is_flat(T)`); faults on null pointer.
* `value: T` — value to store.
* `index: Int` — element offset from `self` (`0` default for `.store`).

#### `copy_from(self, src: Pointer<T>, count: Int)`
Copies `count` elements from `src` into `self` cleanly across overlapping ranges (`memmove`; requires `@is_flat(T)`). Faults if `count < 0`, overflow occurs, or either pointer is null when `count > 0`.
* `src: Pointer<T>` — source pointer.
* `count: Int` — element count to copy.

#### `zero(self, count: Int)`
Zero-initializes `count` elements starting at `self` (requires `@is_flat(T)`). Faults if `count < 0`, overflow occurs, or null when `count > 0`.
* `count: Int` — element count to zero.

#### `cast<U>(self) -> Pointer<U>`
Reinterprets the address as `Pointer<U>` without changing the bit value.

---

## `Buffer<T>`

`Closeable` off-heap container owning a 64-byte-aligned block of `@is_flat(T)` elements with bounds and closed-state checks.

### Constructors

#### `Buffer.alloc<T>(count: Int) -> Buffer<T>`
Allocates uninitialized off-heap storage for `count` flat `T` elements (requires `@is_flat(T)`). Faults if `count < 0`.
* `count: Int` — element capacity/length.

#### `Buffer.zeroed<T>(count: Int) -> Buffer<T>`
Allocates zero-initialized off-heap storage for `count` flat `T` elements.
* `count: Int` — element capacity/length.

#### `Buffer.from_array<T>(xs: [T]) -> Buffer<T>`
Allocates a new off-heap buffer and copies elements from `[T]`.
* `xs: [T]` — source array of flat elements.

### Lifecycle & Metadata

* `len(self) -> Int` — active element count (`0` when closed).
* `is_empty(self) -> Bool` — `true` if `len() == 0`.
* `is_closed(self) -> Bool` — `true` after `close()` frees storage.
* `close(self) -> Result<Null, StdError>` — frees off-heap storage atomically (safe to call multiple times; invoked automatically by `with`).
* `as_ptr(self) -> Pointer<T>` — returns backing `Pointer<T>` (faults if closed).
* `realloc(var self, new_count: Int)` — resizes buffer preserving common prefix (faults if closed or negative).

### Element Access & Bulk Operations

* `get(self, index: Int) -> T` / `__getitem__(self, index: Int) -> T` — bounds-checked element load; faults if closed or out of bounds.
* `get_or(self, index: Int, fallback: T) -> T` — returns element or `fallback` if out of bounds; faults if closed.
* `set(var self, index: Int, value: T)` / `__setitem__(var self, index: Int, value: T)` — bounds-checked element store; faults if closed or out of bounds.
* `fill(var self, value: T)` — fills all active elements with `value`.
* `zero(var self)` — zeroes all active element bytes.
* `copy_from(var self, src: Buffer<T>)` — copies elements from `src` (faults if lengths differ or closed).
* `to_array(self) -> [T]` — copies elements into a new GC `[T]` array.

View methods (`span`, `mut_span`, `slice`, `__slice__`, `copy_from_span`) are attached via `extend<T> Buffer<T>` in `std.collections`.

## `Scratch`

Reusable off-heap bump allocator for flat (`@is_flat`) types; `Closeable`, so `with` frees it on scope exit.

* `Scratch.new(initial_bytes: Int = 65536) -> Scratch` — one slab of `initial_bytes` (faults if not positive).
* `alloc<T>(var self, count: Int = 1) -> Pointer<T>` — aligned bump allocation; chains a new slab (at least double the last) when the current one is full. Earlier pointers stay valid.
* `alloc_zeroed<T>(var self, count: Int = 1) -> Pointer<T>` — as `alloc`, zero-filled.
* `mark(self) -> (Int, Int)`, `reset(var self, mark: (Int, Int))` — bookmark the cursor and rewind to it in O(1).
* `clear(var self)` — rewind to the start and keep every slab for reuse.
* `used(self) -> Int` — bytes in use.
* `close(self) -> Result<Null, StdError>` — frees all slabs; later use faults.

`T` must be flat, so the collector never scans a `Scratch` and no GC reference can dangle.

```mote,ignore
with var scratch = Scratch.new() {
    let xs = scratch.alloc<Float32>(1024)
    // ... fill and use xs ...
    scratch.clear()
}
```
