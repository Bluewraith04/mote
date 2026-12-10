# Memory, GC & Off-Heap Pointers

## Non-Moving Immix Garbage Collector

Heap-allocated Mote objects (`class`, `String`, `[T]`, `List<T>`, closures, `Box`, and concurrency handles) live in a non-moving Immix collector:

* **Allocation fast path**: small objects bump-allocate inside thread-local Immix blocks and call the runtime only when acquiring a new block. Objects are zero-initialized on allocation. Large objects go directly to the large-object space (`FLAG_LARGE`). Static string constants and non-capturing closures reside in static data (`FLAG_STATIC`) and are never scanned or collected.
* **Safepoints & stack maps**: compiler-emitted prologue and loop-header polls check the task context's `poll` word (`Entry::Poll`). Cranelift emits exact stack maps at every call site so the collector traces live `Ref` slots precisely without moving objects.
* **Object headers**: every heap object begins with an 8-byte header holding its 32-bit `TypeId` and flags (`FLAG_LARGE`, `FLAG_FINALIZE`, `FLAG_STATIC`). No barrier is required on pointer stores.
* **Controls**: `--max-heap <size>` enforces a hard memory cap (`MemoryLimit` fault on exhaustion); `--mem-stats` prints collection count and peak heap usage on exit.

## Value Layout vs Heap Objects

* **Inline values**: scalars (`Int*`, `UInt*`, `Float*`, `Bool`, `Null`), `Pointer<T>`, `struct`, `enum` (recursive payloads boxed), tuples, `[T; N]`, optionals (null-pointer for refs/pointers, tag+payload otherwise), and unions (`16`-byte `TypeId + payload` pair) live in registers or stack slots and pass by value.
* **Heap objects**: `class` instances, `[T]`, `List<T>`, `String`, closures, and handles travel as 8-byte references.

## Flat Types (`@is_flat(T)`)

`@is_flat(T)` evaluates at compile time to `true` only when `T` contains **zero GC-managed references or boxes**:

* **Flat**: `Int*`, `UInt*`, `Float*`, `Bool`, `Null`, `Pointer<U>`, `[U; N]` where `U` is flat, `U?` where `U` is flat, tuples of flat types, `struct`s whose fields are all flat, and `enum`s whose variant payloads are all flat.
* **Non-flat**: `String`, `[U]`, `List`, `Map`, `Set`, `Any`, unions (`A | B`), function types, `class`es (including `Buffer<T>` and concurrency handles), and unresolved type parameters.

## Off-Heap `Pointer<T>`

`Pointer<T>` is a universal 1-word value type carrying one field, `pub address: UInt64`, which the GC never traces or collects. A pointer is only an address: it never owns, allocates, or frees memory. Memory comes from `std.mem.alloc`, a `Buffer<T>`, a `Scratch`, or a native library:

```mote,ignore
import std.mem

var p = mem.alloc<Float>(64)
p[0] = 1.0
...
mem.free(p)
```

* **Type safety for handles**: the type parameter `T` distinguishes pointer types (`Pointer<Db>` cannot pass where `Pointer<Stmt>` is expected) even when `T` is an empty/opaque FFI tag struct.
* **Manual allocation (`std.mem`)**: `mem.alloc<T>(count)` / `mem.resize(ptr, count)` / `mem.free(ptr)` are backed by system allocation aligned to `max(align_of(T), 64)` bytes (64-byte cache-line / SIMD alignment). Counts `< 0` fault with `IndexOutOfRange`; `0` frees/returns null; OOM faults with `MemoryLimit`. They require `@is_flat(T)` so GC pointers cannot be hidden off-heap.
* **Pointer operations**:
  * `.offset(delta)` advances by `delta * stride(T)` (where `stride(T) = align_up(size(T), align(T))`), faulting with `NullPointer` if null.
  * `.load(index = 0)`, `p[i]`, `.store(val, index = 0)`, `p[i] = val` (requiring `var self`), `.copy_from(src, count)` (overlap-safe `memmove`), and `.zero(count)` fault on null pointers (`NullPointer`). Raw `Pointer<T>` accesses are **not** bounds-checked for element counts and do not protect against use-after-free or double-free.
  * `.nil()`, `.from_address(u64)`, `.is_null()`, and `.cast<U>()` convert addresses cleanly without element access constraints.

## `std.mem.Buffer<T>` (Owned Safe Off-Heap Container)

`Buffer<T>` (`class Buffer<T>: (Closeable)`) wraps an off-heap `>= 64`-byte-aligned block for `@is_flat(T)` elements with full length tracking, bounds checks, closed-state tracking, and deterministic `with` cleanup:

```mote,ignore
import std.mem.Buffer

with buf = Buffer<Float>.zeroed(1024) {
    var mv: MutSpan<Float> = buf
    mv[0] = 3.5
    ...
} // frees off-heap memory deterministically; invisible to GC scans
```

* `.uninit(n)`, `.zeroed(n)`, `.from_array(xs)`, `.close()` (idempotent via atomic flag swap; faults on access after close), `.resize(n)`, `.len()`, `.is_empty()`, `.is_closed()`, `.get(i)`, `.get_or(i, d)`, `.set(i, v)`, `b[i]`, `b[i] = v`, `.fill(v)`, `.zero()`, `.copy_from(other)`, `.to_array()`, `.as_ptr() -> Pointer<T>`.
* Coerces zero-copy to `Span<T>` (or `MutSpan<T>` through a `var` path) and slices with `b[a..b]` or `.slice(a, b)` for tight numeric loops without allocating GC arrays.
