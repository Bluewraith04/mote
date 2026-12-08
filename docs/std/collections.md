# `std.collections`

Dynamic sequences, insertion-ordered hash maps and sets, ranges, streams, and zero-copy strided slice views (`Span<T>`, `MutSpan<T>`). `Map`, `Set`, `Range`, `Span`, and `MutSpan` are re-exported in the prelude.

```mote,ignore
import std.collections.{ set_from, map_from }
var mv: MutSpan<Int> = xs
...
```

## `List<T>`

Growable GC-allocated dynamic sequence (`[1, 2, 3]`). Reference-aliased on assignment; slicing returns `Span<T>`; coerces zero-copy to `Span<T>` / `MutSpan<T>`.

* `List.new<T>() -> List<T>` — construct empty list (`List<T>()`).
* `List.with_capacity(capacity: Int) -> List<T>` — empty list with room for `capacity` elements.
* `capacity(self) -> Int`, `reserve(var self, additional: Int)` — current capacity; grow it so `additional` more pushes do not reallocate.
* `len(self) -> Int`, `is_empty(self) -> Bool` — element count and emptiness.
* `push(var self, value: T)` — append `value`.
* `pop(var self) -> T?` — remove and return last element, else `None`.
* `first(self) -> T?`, `last(self) -> T?` — endpoint elements or `None`.
* `get(self, index: Int) -> T` — element at `index`; faults with `IndexOutOfRange`.
* `get_or(self, index: Int, fallback: T) -> T` — element at `index`, or `fallback` if out of bounds.
* `set(var self, index: Int, value: T)` — replace element at `index`; faults out of bounds.
* `contains(self, value: T) -> Bool` — search via equality.
* `slice(self, start: Int, end: Int) -> Span<T>`, `__slice__(self, start: Int?, end: Int?, inclusive: Bool, step: Int?) -> Span<T>` — zero-copy view over subrange.
* `set_slice(var self, start: Int, end: Int, values: List<T>)` — overwrite `[start, end)` with `values` (faults if lengths or bounds fail). Also handles `xs[a..b] = fill_or_list`.
* `clear(var self)` — reset length to `0`; capacity is kept.
* `clone(self) -> List<T>`, `deep_clone(self) -> List<T>` — shallow copy vs deep recursive copy.
* `to_array(self) -> [T]` — allocate copied `[T]` array.
* `stream(self) -> Stream<T>` — lazy element stream.
* `span(self) -> Span<T>`, `mut_span(var self) -> MutSpan<T>` — full-length zero-copy views.

---

## `Map<K: Key, V>`

Insertion-ordered open-addressing hash map (`{"a": 1}`, `Map<K, V>()`). Keys must satisfy compiler-checked `Key`.

* `Map.new<K: Key, V>() -> Map<K, V>` — construct empty map.
* `Map.with_capacity(capacity: Int) -> Map<K, V>` — empty map with room for `capacity` entries.
* `len(self) -> Int`, `is_empty(self) -> Bool` — active entry count and emptiness.
* `get(self, key: K) -> V` — lookup value; faults with `Raised` (`missing key`) if absent.
* `get_opt(self, key: K) -> V?` — lookup value or return `None` if absent.
* `get_or(self, key: K, fallback: V) -> V` — lookup value or return `fallback`.
* `set(var self, key: K, value: V)` — insert or overwrite `key` with `value` (`m[k] = v`).
* `contains_key(self, key: K) -> Bool` — test key presence.
* `remove(var self, key: K)` — delete key if present.
* `clear(var self)` — remove all entries in place; storage is kept.
* `keys(self) -> List<K>`, `values(self) -> List<V>`, `items(self) -> List<(K, V)>` — copy keys, values, or pairs in insertion order.
* `__eq__(self, other: Map<K, V>) -> Bool` — structural key/value equality ignoring insertion order.
* `clone(self) -> Map<K, V>`, `deep_clone(self) -> Map<K, V>` — shallow vs deep copy (deep clone rehashes keys).

---

## `Set<T: Key>`

Distinct-element collection backed by `Map<T, Null>`. Construct with `Set<T>()`.

* `Set.new<T: Key>() -> Set<T>` — construct empty set.
* `Set.with_capacity(capacity: Int) -> Set<T>` — empty set with room for `capacity` elements.
* `len(self) -> Int`, `is_empty(self) -> Bool` — element count and emptiness.
* `add(var self, value: T)` — insert `value` if absent.
* `remove(var self, value: T)` — delete `value` if present.
* `contains(self, value: T) -> Bool` — membership test.
* `clear(var self)` — empty set.
* `items(self) -> List<T>` — list of elements in insertion order.
* `__eq__(self, other: Set<T>) -> Bool`, `clone(self) -> Set<T>`, `deep_clone(self) -> Set<T>`.

---

## `Range<T>(start: T, end: T, inclusive: Bool)`

Value struct representing `start..end` (`inclusive = false`) or `start..=end` (`inclusive = true`).
* `start: T` — lower bound value.
* `end: T` — upper bound value.
* `inclusive: Bool` — whether `end` is included.

---

## `Stream<T>` (Extended Methods)

* `next(var self) -> T?` — advance generator/stream and yield next value or `None`.
* `collect(var self) -> List<T>` — exhaust stream into a `List<T>`.

---

## `Span<T>`

Read-only zero-copy strided view over `[T]`, `List<T>`, `Bytes`, `Buffer<T>`, or UTF-8 string bytes (`Span<UInt8>`).

### Construction

* `Span.empty<T>() -> Span<T>` — empty span.
* `Span.from_array<T>(xs: [T]) -> Span<T>`, `Span.from_list<T>(xs: List<T>) -> Span<T>`, `Span.from_buffer<T>(buf: Buffer<T>) -> Span<T>` (requires `@is_flat(T)`; faults if `buf` is closed).
* `Span.from_string_bytes(s: String, start: Int, len: Int) -> Span<UInt8>` — zero-copy view over raw UTF-8 bytes of `s`.

### Inspection, Slicing & Materialization

* `len(self) -> Int`, `is_empty(self) -> Bool`, `stride(self) -> Int`
* `get(self, index: Int) -> T`, `get_or(self, index: Int, fallback: T) -> T`, `first(self) -> T?`, `last(self) -> T?`, `__getitem__(self, index: Int) -> T`
* `slice(self, start: Int, end: Int) -> Span<T>`, `subspan(self, start: Int, count: Int) -> Span<T>`, `take(self, n: Int) -> Span<T>`, `drop(self, n: Int) -> Span<T>`, `split_at(self, mid: Int) -> (Span<T>, Span<T>)`
* `step(self, step: Int) -> Span<T>` (faults if `step == 0`; negative step reverses direction), `reversed(self) -> Span<T>`, `__slice__(self, start: Int?, end: Int?, inclusive: Bool, step: Int?) -> Span<T>`
* `eq(self, other: Span<T>) -> Bool`, `__eq__(self, other: Span<T>) -> Bool`, `index_of(self, value: T) -> Int?`, `contains(self, value: T) -> Bool`, `count(self, value: T) -> Int`
* `fold<Acc>(self, init: Acc, f: fn(Acc, T) -> Acc) -> Acc`, `reduce(self, f: fn(T, T) -> T) -> T?`
* `sum(self) -> T` (numeric `T`), `mean(self) -> Float` (numeric `T`), `min(self) -> T?` / `max(self) -> T?` (numeric or `String` `T`)
* `to_array(self) -> [T]`, `to_list(self) -> List<T>`, `to_string(self) -> String`, `stream(self) -> Stream<T>`

---

## `MutSpan<T>`

Mutable zero-copy strided view over `var [T]`, `var List<T>`, `var Bytes`, or `var Buffer<T>`. Implicitly coerces to `Span<T>`.

* **Constructors**: `MutSpan.from_array(var xs)`, `MutSpan.from_list(var xs)`, `MutSpan.from_buffer(var buf)` (requires `@is_flat(T)`).
* **Read / View**: `as_span(self) -> Span<T>`, plus `len`, `is_empty`, `stride`, `get`, `get_or`, `first`, `last`, `__getitem__`, `eq`, `__eq__`, `contains`, `index_of`, `count`, `fold`, `reduce`, `sum`, `mean`, `min`, `max`, `to_array`, `to_list`, `to_string`, `stream`.
* **In-place Mutation**:
  * `set(var self, index: Int, value: T)`, `__setitem__(var self, index: Int, value: T)`
  * `fill(var self, value: T)`
  * `swap(var self, i: Int, j: Int)`
  * `reverse_in_place(var self)`
  * `copy_from(var self, src: Span<T>)` — copies `src` elements into `self`; faults if lengths differ.
* **Sub-views** (preserving mutability): `slice(start, end) -> MutSpan<T>`, `subspan(start, count) -> MutSpan<T>`, `take(n)`, `drop(n)`, `split_at(mid) -> (MutSpan<T>, MutSpan<T>)`, `step(step)`, `reversed()`, `__slice__(...) -> MutSpan<T>`.

---

## `Buffer<T>` View Extensions

Defined in `std.collections` for `std.mem.Buffer<T>`:

* `span(self) -> Span<T>`, `mut_span(var self) -> MutSpan<T>`
* `slice(self, start: Int, end: Int) -> Span<T>`, `__slice__(...) -> Span<T>`
* `copy_from_span(var self, src: Span<T>)` — copies elements from `src` into buffer.

---

## Set & Map Functions

#### `set_from<T: Key>(items: List<T>) -> Set<T>`
Constructs a `Set<T>` containing the distinct items from `items`.
* `items: List<T>` — source list of elements.

#### `union<T: Key>(a: Set<T>, b: Set<T>) -> Set<T>`
Returns a new set containing elements from `a` or `b`.
* `a: Set<T>` — first set.
* `b: Set<T>` — second set.

#### `intersection<T: Key>(a: Set<T>, b: Set<T>) -> Set<T>`
Returns a new set containing elements present in both `a` and `b`.
* `a: Set<T>` — first set.
* `b: Set<T>` — second set.

#### `difference<T: Key>(a: Set<T>, b: Set<T>) -> Set<T>`
Returns a new set containing elements present in `a` and absent from `b`.
* `a: Set<T>` — base set.
* `b: Set<T>` — set of elements to exclude.

#### `map_from<K: Key, V>(pairs: List<(K, V)>) -> Map<K, V>`
Constructs a `Map<K, V>` from `(key, value)` pairs; later duplicate keys overwrite earlier ones.
* `pairs: List<(K, V)>` — key-value tuples.

#### `merge<K: Key, V>(a: Map<K, V>, b: Map<K, V>) -> Map<K, V>`
Returns a new map combining `a` and `b`, with keys in `b` overriding `a`.
* `a: Map<K, V>` — base map.
* `b: Map<K, V>` — overriding map.

#### `map_values<K: Key, V, U>(m: Map<K, V>, change: fn(V) -> U) -> Map<K, U>`
Returns a new map preserving keys of `m` with values transformed by `change`.
* `m: Map<K, V>` — input map.
* `change: fn(V) -> U` — value mapping function.

#### `filter_keys<K: Key, V>(m: Map<K, V>, keep: fn(K) -> Bool) -> Map<K, V>`
Returns a new map containing only entries whose keys satisfy `keep`.
* `m: Map<K, V>` — input map.
* `keep: fn(K) -> Bool` — key predicate.
