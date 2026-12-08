# `std.array` & Built-in Arrays

Constructors, reductions, scans, searches, and transforms for runtime arrays `[T]` and inline fixed-size arrays `[T; N]`.

```mote,ignore
import std.array.{ linspace, range }
let xs: [Float] = linspace(0.0, 1.0, 5)
...
```

## Array Types

### `[T]`
Heap-allocated GC array with runtime fixed length; reference-aliased on assignment, deep-copied across `spawn`/`Channel` if elements are plain, and coerces zero-copy to `Span<T>` (or `MutSpan<T>` through `var`).

### `[T; N]`
Inline value array of compile-time length `N: Int`; copied on assignment, allowed inside `struct`s, and produces an owned `[T]` copy when sliced (`a[i..j]`).

---

## `std.array` Constructors

#### `zeros(n: Int) -> [Float]`
Creates a `Float` array filled with `0.0`; faults if `n < 0`.
* `n: Int` — number of elements.

#### `ones(n: Int) -> [Float]`
Creates a `Float` array filled with `1.0`; faults if `n < 0`.
* `n: Int` — number of elements.

#### `zeros_int(n: Int) -> [Int]`
Creates an `Int` array filled with `0`; faults if `n < 0`.
* `n: Int` — number of elements.

#### `ones_int(n: Int) -> [Int]`
Creates an `Int` array filled with `1`; faults if `n < 0`.
* `n: Int` — number of elements.

#### `full<T>(n: Int, value: T) -> [T]`
Creates an array of length `n` filled with copies of `value`; faults if `n < 0`.
* `n: Int` — number of elements.
* `value: T` — fill value for every slot.

#### `from_fn<T>(n: Int, f: fn(Int) -> T) -> [T]`
Creates an array of length `n` by calling `f(i)` for `i` in `0..n`; faults if `n < 0`.
* `n: Int` — number of elements.
* `f: fn(Int) -> T` — index initializer closure.

#### `range(start: Int, stop: Int, step: Int = 1) -> [Int]`
Generates stepped integers from `start` up to (excluding) `stop`; faults if `step == 0`.
* `start: Int` — inclusive start value.
* `stop: Int` — exclusive stop boundary.
* `step: Int` — signed step increment (default `1`).

#### `arange(start: Float, stop: Float, step: Float = 1.0) -> [Float]`
Generates stepped floats from `start` up to (excluding) `stop`; faults if `step == 0.0`.
* `start: Float` — inclusive start value.
* `stop: Float` — exclusive stop boundary.
* `step: Float` — signed step increment (default `1.0`).

#### `linspace(start: Float, stop: Float, num: Int) -> [Float]`
Generates `num` evenly spaced floats across `[start, stop]` inclusive; faults if `num < 0`.
* `start: Float` — first endpoint value.
* `stop: Float` — final endpoint value when `num > 1`.
* `num: Int` — total sample count.

#### `logspace(start: Float, stop: Float, num: Int, base: Float = 10.0) -> [Float]`
Generates `num` logarithmically spaced floats equal to `base ** linspace(start, stop, num)`.
* `start: Float` — starting exponent.
* `stop: Float` — ending exponent.
* `num: Int` — sample count.
* `base: Float` — logarithm base (default `10.0`).

---

## `std.array` Generic Free Functions

Each generic function accepts either `[T]` or `[T; N]` (for matching element/output types):

* `all<A>(mask: A) -> Bool`, `any<A>(mask: A) -> Bool`, `none<A>(mask: A) -> Bool` — test boolean masks.
* `all_by<A, E>(xs: A, pred: fn(E) -> Bool) -> Bool`, `any_by(...)`, `none_by(...)` — test predicate over elements.
* `count<A, E>(xs: A, value: E) -> Int`, `count_by<A, E>(xs: A, pred: fn(E) -> Bool) -> Int` — count equal elements or predicate matches.
* `sum<A, E>(xs: A) -> E`, `product<A, E>(xs: A) -> E`, `mean<A, E>(xs: A) -> Float` — numeric reductions (`mean` returns `0.0` if empty).
* `min<A, E>(xs: A) -> E?`, `max<A, E>(xs: A) -> E?`, `argmin<A, E>(xs: A) -> Int?`, `argmax<A, E>(xs: A) -> Int?` — extrema values and indices (`None` if empty).
* `dot<A, E>(a: A, b: A) -> E`, `norm_sq<A, E>(xs: A) -> E` — inner product (`dot` faults if lengths differ) and squared L2 norm.
* `fold<A, E, Acc>(xs: A, init: Acc, f: fn(Acc, E) -> Acc) -> Acc`, `reduce<A, E>(xs: A, f: fn(E, E) -> E) -> E?`, `scan<A, E, U, Out>(xs: A, init: U, f: fn(U, E) -> U) -> Out` — left fold, non-empty reduce, and inclusive prefix scan.
* `find<A, E>(xs: A, pred: fn(E) -> Bool) -> E?`, `find_index<A, E>(xs: A, pred: fn(E) -> Bool) -> Int?`, `index_of<A, E>(xs: A, value: E) -> Int?` — linear element searches.
* `select<M, A>(mask: M, on_true: A, on_false: A) -> A` — elementwise conditional selection (`mask` is `[Bool]` / `[Bool; N]`; faults on length mismatch).
* `map<A, E, U, Out>(xs: A, f: fn(E) -> U) -> Out`, `zip<A, E1, B, E2, Out>(a: A, b: B) -> Out`, `zip_with<A, E1, B, E2, U, Out>(a: A, b: B, f: fn(E1, E2) -> U) -> Out`, `enumerate<A, E, Out>(xs: A) -> Out` — shape-preserving transforms.
* `reverse<A>(xs: A) -> A`, `clamp<A, E>(xs: A, lo: E, hi: E) -> A`, `sort<A>(xs: A) -> A`, `sort_by<A, E>(xs: A, cmp: fn(E, E) -> Int) -> A` — reversed, clamped, and sorted copies.
* `filter<A, E>(xs: A, pred: fn(E) -> Bool) -> [E]`, `concat<A, B, E>(a: A, b: B) -> [E]`, `take<A, E>(xs: A, n: Int) -> [E]`, `drop<A, E>(xs: A, n: Int) -> [E]`, `flatten<A, E>(xss: A) -> [E]` — dynamic `[E]` outputs.

---

## Methods on `[T]` and `[T; N]`

### Core Access & Views

* `len(self) -> Int`, `is_empty(self) -> Bool` — element count and emptiness check.
* `first(self) -> T?`, `last(self) -> T?` — endpoint elements or `None`.
* `get(self, index: Int) -> T` — read element at `index`; faults with `IndexOutOfRange`.
* `get_or(self, index: Int, fallback: T) -> T` — read element or return `fallback` when out of bounds.
* `set(var self, index: Int, value: T)` — write element at `index`; faults with `IndexOutOfRange`.
* `fill(var self, value: T)` — overwrite all elements with `value`.
* `contains(self, value: T) -> Bool` — test equality membership.
* `slice(self, start: Int, end: Int) -> Span<T>` (on `[T]`, zero-copy) / `-> [T]` (on `[T; N]`, copied).
* `clone(self) -> [T]` / `[T; N]`, `deep_clone(self) -> [T]` / `[T; N]` — shallow vs recursive clone.
* `to_array(self) -> [T]` (on `[T; N]`), `to_list(self) -> List<T>`, `stream(self) -> Stream<T>` — conversions and lazy stream.
* `span(self) -> Span<T>`, `mut_span(var self) -> MutSpan<T>` (on `[T]` only) — create zero-copy views.

### Reductions, Searches & Transforms (Methods)

On `[T]` and `[T; N]` (where numeric constraints `Int*`/`UInt*`/`Float*` or `String` ordering are verified at compile time for `sum`, `product`, `mean`, `dot`, `norm_sq`, `clamp`, `min`, `max`, `argmin`, `argmax`, `sort`):

* `sum(self) -> T`, `product(self) -> T`, `mean(self) -> Float`, `dot(self, other: Self) -> T`, `norm_sq(self) -> T`
* `min(self) -> T?`, `max(self) -> T?`, `argmin(self) -> Int?`, `argmax(self) -> Int?`
* `clamp(self, lo: T, hi: T) -> Self`, `sort(self) -> Self`, `sort_by(self, cmp: fn(T, T) -> Int) -> Self`
* `fold<Acc>(self, init: Acc, f: fn(Acc, T) -> Acc) -> Acc`, `reduce(self, f: fn(T, T) -> T) -> T?`, `scan<U>(self, init: U, f: fn(U, T) -> U) -> [U]` or `[U; N]`
* `find(self, pred: fn(T) -> Bool) -> T?`, `find_index(self, pred: fn(T) -> Bool) -> Int?`, `index_of(self, value: T) -> Int?`, `count(self, value: T) -> Int`, `count_by(self, pred: fn(T) -> Bool) -> Int`, `all_by`, `any_by`, `none_by`
* `map<U>(self, f: fn(T) -> U) -> [U]` or `[U; N]`, `zip<U>(self, other: [U] / [U; N]) -> [(T, U)]` or `[(T, U); N]`, `zip_with<U, R>(self, other, f) -> [R]` or `[R; N]`, `enumerate(self) -> [(Int, T)]` or `[(Int, T); N]`, `reverse(self) -> Self`
* `filter(self, pred: fn(T) -> Bool) -> [T]`, `take(self, n: Int) -> [T]`, `drop(self, n: Int) -> [T]`, plus `concat(self, other: [T]) -> [T]` on `[T]`.

### Mask Methods (`[Bool]` and `[Bool; N]`)

* `all(self) -> Bool` — `true` if every element is `true`.
* `any(self) -> Bool` — `true` if any element is `true`.
* `none(self) -> Bool` — `true` if every element is `false`.
* `select<T>(self, on_true: [T] / [T; N], on_false: [T] / [T; N]) -> [T] / [T; N]` — pick element from `on_true` where mask is `true`, else `on_false`; faults on length mismatch on `[Bool]`.
