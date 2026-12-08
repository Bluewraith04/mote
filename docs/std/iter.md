# `std.iter`

Functional operations over `List<T>`; each transformation allocates and returns a new `List`.

```mote,ignore
import std.iter.{ map, filter, sort }
let ys = filter(map(xs, |n| n * 2), |n| n > 0)
...
```

#### `range(n: Int) -> List<Int>`
Returns `[0, 1, ..., n - 1]` (empty if `n <= 0`).
* `n: Int` — exclusive upper bound.

#### `map<T, U>(xs: List<T>, change: fn(T) -> U) -> List<U>`
Applies `change` to every element of `xs`.
* `xs: List<T>` — input list.
* `change: fn(T) -> U` — mapping function.

#### `flat_map<T, U>(xs: List<T>, change: fn(T) -> List<U>) -> List<U>`
Maps each element via `change` and flattens the resulting lists into one `List<U>`.
* `xs: List<T>` — input list.
* `change: fn(T) -> List<U>` — list-producing mapping function.

#### `filter<T>(xs: List<T>, keep: fn(T) -> Bool) -> List<T>`
Returns elements of `xs` for which `keep` returns `true`.
* `xs: List<T>` — input list.
* `keep: fn(T) -> Bool` — filter predicate.

#### `find<T>(xs: List<T>, test: fn(T) -> Bool) -> T?`
Returns the first element satisfying `test`, or `None`.
* `xs: List<T>` — input list.
* `test: fn(T) -> Bool` — search predicate.

#### `find_index<T>(xs: List<T>, test: fn(T) -> Bool) -> Int?`
Returns the index of the first element satisfying `test`, or `None`.
* `xs: List<T>` — input list.
* `test: fn(T) -> Bool` — search predicate.

#### `any<T>(xs: List<T>, test: fn(T) -> Bool) -> Bool`
Returns `true` if any element satisfies `test` (short-circuits).
* `xs: List<T>` — input list.
* `test: fn(T) -> Bool` — element predicate.

#### `all<T>(xs: List<T>, test: fn(T) -> Bool) -> Bool`
Returns `true` if every element satisfies `test` (short-circuits).
* `xs: List<T>` — input list.
* `test: fn(T) -> Bool` — element predicate.

#### `fold<T, A>(xs: List<T>, start: A, step: fn(A, T) -> A) -> A`
Left-folds `xs` starting from accumulator `start`.
* `xs: List<T>` — input list.
* `start: A` — initial accumulator value.
* `step: fn(A, T) -> A` — fold combiner function.

#### `sum(xs: List<Int>) -> Int`
Returns the sum of all `Int` elements in `xs` (faults on overflow).
* `xs: List<Int>` — list of integers to sum.

#### `reverse<T>(xs: List<T>) -> List<T>`
Returns a new list with elements in reverse order.
* `xs: List<T>` — input list.

#### `take<T>(xs: List<T>, n: Int) -> List<T>`
Returns up to the first `n` elements of `xs` (faults if `n < 0`).
* `xs: List<T>` — input list.
* `n: Int` — maximum count to take.

#### `enumerate<T>(xs: List<T>) -> List<(Int, T)>`
Returns `(index, element)` pairs for `xs`.
* `xs: List<T>` — input list.

#### `contains<T: Eq>(xs: List<T>, value: T) -> Bool`
Tests membership of `value` in `xs` using `==`.
* `xs: List<T>` — input list.
* `value: T` — target value.

#### `sort_by<T>(xs: List<T>, less: fn(T, T) -> Bool) -> List<T>`
Stable merge sort returning a new sorted list ordered by `less(a, b)`.
* `xs: List<T>` — input list.
* `less: fn(T, T) -> Bool` — strict less-than comparator (`true` when first arg precedes second).

#### `sort<T: Ord>(xs: List<T>) -> List<T>`
Stable ascending sort using `Ord.compare`.
* `xs: List<T>` — input list of ordered elements.
