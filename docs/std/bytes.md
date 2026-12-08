# `std.bytes`

Growable byte buffer (`Bytes`), reference-aliased on assignment and coercing zero-copy to `Span<UInt8>` or `MutSpan<UInt8>`.

```mote,ignore
import std.bytes.Bytes
var buf = Bytes.from_string("ab")
buf.push(99u8)
...
```

## `Bytes(items: List<UInt8>)`

Mutable class holding an ordered sequence of `UInt8` bytes. `Bytes()` constructs an empty buffer (default fields). Supports `b[i]`, `b[i] = byte`, and content equality `a == b`.

* `items: List<UInt8>` — underlying byte storage (private field).

#### `Bytes.new() -> Bytes`
Constructs an empty `Bytes` buffer.

#### `Bytes.with_capacity(capacity: Int) -> Bytes`
Constructs an empty `Bytes` buffer with room for `capacity` bytes.

#### `capacity(self) -> Int`, `reserve(var self, additional: Int)`
Current capacity; grow it so `additional` more bytes fit without reallocating.

#### `Bytes.from_array(bytes: [UInt8]) -> Bytes`
Constructs a `Bytes` buffer copying bytes from a `[UInt8]` array.
* `bytes: [UInt8]` — initial bytes.

#### `Bytes.from_string(text: String) -> Bytes`
Constructs a `Bytes` buffer holding a copy of the UTF-8 bytes of `text`.
* `text: String` — source UTF-8 string.

#### `len(self) -> Int`
Returns the byte count.

#### `is_empty(self) -> Bool`
Returns `true` when `len() == 0`.

#### `get(self, index: Int) -> UInt8` / `__getitem__(self, index: Int) -> UInt8`
Reads the byte at `index`; faults with `IndexOutOfRange` if out of bounds.
* `index: Int` — zero-based byte index.

#### `set(var self, index: Int, value: UInt8)` / `__setitem__(var self, index: Int, value: UInt8)`
Writes `value` at `index`; faults with `IndexOutOfRange` if out of bounds.
* `index: Int` — zero-based byte index.
* `value: UInt8` — byte value to store.

#### `__eq__(self, other: Bytes) -> Bool`
Compares byte contents with `other`.
* `other: Bytes` — buffer to compare against.

#### `push(var self, value: UInt8)`
Appends one byte to the end.
* `value: UInt8` — byte to append.

#### `pop(var self) -> UInt8?`
Removes and returns the trailing byte, or `None` if empty.

#### `extend(var self, bytes: Span<UInt8>)`
Appends all bytes from a read-only byte span (accepts `[UInt8]`, `List<UInt8>`, `Buffer<UInt8>`, `Bytes`, `MutSpan<UInt8>` implicitly).
* `bytes: Span<UInt8>` — byte view to append.

#### `append(var self, other: Bytes)`
Appends all bytes from `other`.
* `other: Bytes` — source buffer to copy from.

#### `clear(var self)`
Removes all bytes from the buffer.

#### `slice(self, start: Int, end: Int) -> Bytes`
Allocates a new `Bytes` buffer copying bytes in `[start, end)`. Faults if bounds are invalid.
* `start: Int` — inclusive start byte index.
* `end: Int` — exclusive end byte index.

#### `clone(self) -> Bytes`
Returns an independent copy of the byte buffer.

#### `to_array(self) -> [UInt8]`
Copies the buffer into a new `[UInt8]` array.

#### `to_string(self) -> String?`
Validates UTF-8 and returns a `String`, or `None` if the bytes are not valid UTF-8.

#### `span(self) -> Span<UInt8>`
Returns a zero-copy read-only `Span<UInt8>` view backed by this buffer.

#### `mut_span(var self) -> MutSpan<UInt8>`
Returns a zero-copy mutable `MutSpan<UInt8>` view backed by this buffer.

#### `stream(self) -> Stream<UInt8>`
Returns a lazy stream yielding each byte in order.
