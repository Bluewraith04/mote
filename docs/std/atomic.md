# `std.atomic`

Sequentially consistent lock-free atomic cells. `AtomicInt` and `AtomicBool` are Sendable universal handle types available without imports; their methods are attached in `std.atomic`.

```mote,ignore
let done = AtomicInt(0)
let prev = done.fetch_add(1)
...
```

## `AtomicInt(value: Int)`

Atomic 64-bit signed integer handle.

* `value: Int` — initial 64-bit integer state passed to `AtomicInt(value)` or `AtomicInt.new(value)`.

#### `AtomicInt.new(value: Int) -> AtomicInt`
Creates a new atomic integer initialized to `value`.
* `value: Int` — initial value.

#### `load(self) -> Int`
Reads and returns the current value with sequential consistency.

#### `store(self, value: Int)`
Writes `value` with sequential consistency.
* `value: Int` — value to store.

#### `swap(self, value: Int) -> Int`
Atomically replaces the stored value with `value` and returns the previous value.
* `value: Int` — replacement value.

#### `compare_exchange(self, expected: Int, value: Int) -> Bool`
Atomically sets the stored value to `value` only if the current value equals `expected`, returning whether the exchange occurred.
* `expected: Int` — expected current value.
* `value: Int` — new value if matched.

#### `fetch_add(self, by: Int) -> Int`
Atomically adds `by` and returns the previous value; faults with `IntegerOverflow` if `prev + by` overflows `Int`.
* `by: Int` — signed addend.

#### `fetch_sub(self, by: Int) -> Int`
Atomically subtracts `by` and returns the previous value; faults with `IntegerOverflow` if `prev - by` overflows `Int`.
* `by: Int` — signed subtrahend.

---

## `AtomicBool(value: Bool)`

Atomic boolean flag handle.

* `value: Bool` — initial boolean state passed to `AtomicBool(value)` or `AtomicBool.new(value)`.

#### `AtomicBool.new(value: Bool) -> AtomicBool`
Creates a new atomic boolean initialized to `value`.
* `value: Bool` — initial flag.

#### `load(self) -> Bool`
Reads and returns the current boolean with sequential consistency.

#### `store(self, value: Bool)`
Writes `value` with sequential consistency.
* `value: Bool` — boolean to store.

#### `swap(self, value: Bool) -> Bool`
Atomically replaces the stored flag with `value` and returns the prior flag.
* `value: Bool` — replacement flag.

#### `compare_exchange(self, expected: Bool, value: Bool) -> Bool`
Atomically writes `value` if current value equals `expected`, returning `true` if updated.
* `expected: Bool` — expected current value.
* `value: Bool` — new value if matched.
