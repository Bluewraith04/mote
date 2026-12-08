# `std.string` & `std.text`

Zero-copy UTF-8 string views (`StrView` in `std.string`, re-exported in the prelude), owned `String` methods (`std.text`), string combinators, and numeric parsers. All byte offsets and lengths count UTF-8 bytes; slicing inside multi-byte code points faults with `IndexOutOfRange`.

```mote,ignore
import std.string.{ parse_int, join }
let v: StrView = "  hello  ".slice(2, 7)
...
```

## `String` Methods (`std.text`)

`String` implements `Display`, `Debug`, `Eq`, `Ord`, `Clone`:

* `eq(self, other: String) -> Bool`, `compare(self, other: String) -> Int` (lexicographic UTF-8 bytes), `clone(self) -> String`, `debug(self) -> String`, `to_string(self) -> String`
* `len(self) -> Int`, `is_empty(self) -> Bool` — byte length and emptiness check.
* `concat(self, other: String) -> String` — concatenates `self + other`.
* `replace(self, target: String, replacement: String) -> String` — replaces every occurrence of `target` (`""` returns `self` unchanged).
* `slice(self, start: Int, end: Int) -> StrView` / `__slice__(...) -> StrView` — zero-copy UTF-8 boundary-checked view (`s[a..b]`); faults if indices leave bounds or split a code point.
* `to_upper(self) -> String`, `to_lower(self) -> String`, `trim(self) -> String` — case conversion and whitespace trimming returning new strings.
* `repeat(self, count: Int) -> String` — repeats `count` times; faults on negative count or exceeding the 64 MiB limit (`MemoryLimit`).
* `contains(self, needle: String) -> Bool`, `starts_with(self, prefix: String) -> Bool`, `ends_with(self, suffix: String) -> Bool`
* `find(self, needle: String) -> Int?`, `rfind(self, needle: String) -> Int?` — first/last byte index or `None`.
* `split(self, separator: String) -> List<String>` — splits on `separator` (`""` yields individual UTF-8 code points).
* `byte_at(self, index: Int) -> UInt8` — reads byte at `index`; faults out of bounds.
* `view(self) -> StrView` — full-string zero-copy `StrView`.
* `byte_span(self) -> Span<UInt8>` — zero-copy raw byte view.
* `bytes(self) -> [UInt8]` — copies UTF-8 bytes into a `[UInt8]` array.
* `String.from_bytes(bytes: Span<UInt8>) -> String?` — validates UTF-8 and allocates a `String`, or `None` if invalid.
* `String.from(x: Int) -> String`, `String.from(x: Float) -> String`, `String.from(x: Bool) -> String`

---

## `StrView` (`std.string`)

Value struct (`Display`, `Debug`, `Eq`, `Ord`, `Clone`) borrowing a UTF-8 boundary-aligned slice `(source: String, start: Int, length: Int)`. `String` coerces implicitly to `StrView`.

### Construction & Inspection

* `StrView.of(s: String) -> StrView` — zero-copy view of entire string.
* `StrView.slice_of(s: String, start: Int, end: Int) -> StrView` — boundary-checked zero-copy sub-view; faults if bounds or code-point boundaries fail.
* `len(self) -> Int`, `is_empty(self) -> Bool` — byte count in the view.
* `byte_at(self, index: Int) -> UInt8` — byte at view-relative index.
* `as_bytes(self) -> Span<UInt8>` — zero-copy byte span for the slice.

### Zero-Copy Trimming, Searching & Iteration

* `slice(self, start: Int, end: Int) -> StrView`, `__slice__(...) -> StrView` — sub-view (`v[a..b]`; stepped slicing is disallowed and faults).
* `trim_start(self) -> StrView`, `trim_end(self) -> StrView`, `trim(self) -> StrView` — strips ASCII whitespace zero-copy.
* `starts_with(self, prefix: StrView) -> Bool`, `ends_with(self, suffix: StrView) -> Bool`
* `strip_prefix(self, prefix: StrView) -> StrView?`, `strip_suffix(self, suffix: StrView) -> StrView?` — returns sub-view without prefix/suffix if present.
* `find(self, needle: StrView) -> Int?`, `rfind(self, needle: StrView) -> Int?`, `contains(self, needle: StrView) -> Bool` — byte offset searches relative to `self`.
* `split(self, sep: StrView) -> Stream<StrView>` — lazy zero-copy stream of split segments (`""` splits into UTF-8 code points).
* `split_once(self, sep: StrView) -> (StrView, StrView)?`, `rsplit_once(self, sep: StrView) -> (StrView, StrView)?` — splits on first/last occurrence of `sep`.
* `lines(self) -> Stream<StrView>` — lazy stream of lines stripping `\n` and `\r\n`.

### Comparison & Conversion

* `eq(self, other: StrView) -> Bool` / `__eq__(self, other: StrView) -> Bool`, `eq_str(self, other: String) -> Bool`
* `compare(self, other: StrView) -> Int`, `clone(self) -> StrView`
* `bytes(self) -> [UInt8]` — copies UTF-8 bytes of the slice into a `[UInt8]` array.
* `to_lower(self) -> String`, `to_upper(self) -> String`, `replace(self, target: StrView, replacement: StrView) -> String`, `repeat(self, count: Int) -> String` — case conversion, replacement, and repetition returning owned `String`s.
* `parse_int(self) -> Result<Int, StdError>`, `parse_float(self) -> Result<Float, StdError>` — numeric parsing on the view.
* `to_string(self) -> String` / `debug(self) -> String` — allocates an owned `String` for the slice.

---

## `std.string` Free Functions

All `StrView` parameters accept both `String` and `StrView` transparently via implicit owner-to-view coercion.

#### `join(parts: Span<String>, separator: StrView) -> String`
Joins `parts` separated by `separator` into a new `String`.
* `parts: Span<String>` — strings to join (accepts `[String]`, `List<String>`, `Span<String>`, `MutSpan<String>`).
* `separator: StrView` — delimiter inserted between elements.

#### `lines(s: StrView) -> List<String>`
Collects lines of `s` (handling both `\n` and `\r\n`) into an owned `List<String>`.
* `s: StrView` — input text.

#### `is_blank(s: StrView) -> Bool`
Returns `true` if `s` is empty or contains only ASCII whitespace.
* `s: StrView` — input text.

#### `pad_start(s: StrView, width: Int, pad: StrView) -> String`
Prepends `pad` repeatedly until the resulting byte length reaches at least `width` (returns `s.to_string()` unchanged if `pad` is empty).
* `s: StrView` — input text.
* `width: Int` — target minimum byte length.
* `pad: StrView` — padding string prepended per step.

#### `parse_int(s: StrView) -> Result<Int, StdError>`
Parses a signed decimal integer (`InvalidData` `Error` on whitespace or invalid characters).
* `s: StrView` — input integer string.

#### `parse_float(s: StrView) -> Result<Float, StdError>`
Parses a decimal/exponential float (`".5"`, `"inf"`, `"NaN"` supported; `InvalidData` `Error` otherwise).
* `s: StrView` — input float string.
