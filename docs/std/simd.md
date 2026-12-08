# `std.simd`

Portable 128-bit vector types over Cranelift `v128`. Import with `import std.simd`.

| Type | Lanes | Element |
|---|---|---|
| `F32x4` | 4 | `Float32` |
| `F64x2` | 2 | `Float` |
| `I32x4` | 4 | `Int32` |
| `I64x2` | 2 | `Int` |
| `I16x8` | 8 | `Int16` |
| `I8x16` | 16 | `Int8` |

Each type is a 16-byte value passed in one vector register.

## Construction & Memory

* `splat(x)`, `zero()` — every lane `x`, or `0`.
* `new(a, b, ...)` — one value per lane (`F32x4`, `F64x2`, `I32x4`, `I64x2`).
* `load_array(xs, index = 0)`, `store_array(self, var xs, index = 0)` — lanes from or to `[T]`; faults unless `0 <= index` and `index + lanes <= xs.len()`.
* `load_ptr(ptr, index = 0)`, `store_ptr(self, ptr, index = 0)` — lanes from or to a `Pointer<T>`; faults on `NullPointer`.
* `load_buffer(buf, index = 0)`, `store_buffer(self, var buf, index = 0)` — as above over a `Buffer<T>`.
* `to_array(self) -> [T]` — lanes as a new array.
* `extract(self, lane) -> T`, `replace(self, lane, val) -> Self` — read or replace one lane.

Loads and stores are unaligned, so GC arrays and off-heap pointers both work. Bounds and null checks are removed inside loops that prove them, such as `while i + 4 <= n`.

## Operations

* Operators on every type: `+`, `-`, `*`, unary `-`, `&`, `|`, `^`, `~`. Float types also have `/`. `I8x16` has no `*`.
* `abs`, `min`, `max` on every type; `sqrt` and `fma(self, b, c)` on float types.
* Comparisons `eq`, `lt`, `le`, `gt`, `ge` return a lane mask of the same type.
* `Type.select(mask, if_true, if_false)` — lane-wise choice by mask.
* Reductions `sum()`, `min_lane()`, `max_lane()` return one element.

```mote,ignore
let a = F32x4.new(1.0 as Float32, 2.0 as Float32, 3.0 as Float32, 4.0 as Float32)
let b = F32x4.splat(2.0 as Float32)
let picked = F32x4.select(a.gt(b), a, b)
assert(picked.sum() == (11.0 as Float32))
```

## Bulk Array Functions

Chunked by 4 (`f32`) or 2 (`f64`) lanes with a scalar tail; all fault if the array lengths differ.

* `add_f32`, `sub_f32`, `mul_f32`, `div_f32`, `add_f64`, `sub_f64`, `mul_f64`, `div_f64` — `(a, b, var out)`.
* `fma_f32`, `fma_f64` — `(a, b, c, var out)`.
* `scale_f32`, `scale_f64` — `(a, s, var out)`.
* `dot_f32`, `dot_f64` — `(a, b) -> T`.
* `sum_f32`, `sum_f64` — `(a) -> T`.
