# `std.math` & Numeric Extensions

Mathematical constants and floating-point math (`std.math`), numeric arithmetic helpers (`std.numeric`), and trait/method extensions for `Bool` (`std.numbers`), signed integers (`std.numbers`, `std.signed`), unsigned integers (`std.unsigned`), and floats (`std.float`).

```mote,ignore
import std.math.{ PI, sqrt, atan2 }
let r = 255u8.saturating_add(10u8)
...
```

## `std.math`

### Constants

* `PI: Float` (`3.141592653589793`) — Archimedes' constant.
* `E: Float` (`2.718281828459045`) — Euler's number.

### Functions

* `sqrt(x: Float) -> Float` — square root.
* `floor(x: Float) -> Float` — largest integral float `<= x`.
* `ceil(x: Float) -> Float` — smallest integral float `>= x`.
* `round(x: Float) -> Float` — nearest integer rounding half away from zero.
* `pow(x: Float, y: Float) -> Float` — `x` raised to power `y`.
* `exp(x: Float) -> Float` — `e ** x`.
* `ln(x: Float) -> Float` — natural logarithm.
* `log10(x: Float) -> Float` — base-10 logarithm.
* `sin(x: Float) -> Float`, `cos(x: Float) -> Float`, `tan(x: Float) -> Float` — trigonometric functions (radians).
* `atan2(y: Float, x: Float) -> Float` — four-quadrant arctangent of `y / x`.

---

## `Bool` (`std.numbers`)

Implements `Display`, `Debug`, `Eq`, `Clone`:

* `eq(self, other: Bool) -> Bool`
* `clone(self) -> Bool`
* `to_string(self) -> String` / `debug(self) -> String` — `"true"` or `"false"`.

---

## Signed & Unsigned Integers (`std.numbers`, `std.signed`, `std.unsigned`)

Applies identically to `Int` (`Int64`), `Int8`, `Int16`, `Int32`, `UInt8`, `UInt16`, `UInt32`, `UInt64`. All implement `Display`, `Debug`, `Eq`, `Ord`, `Clone`.

### Core Methods

* `eq(self, other: Self) -> Bool` — equality check.
* `compare(self, other: Self) -> Int` — returns `-1`, `0`, or `1`.
* `abs(self) -> Self` (signed types only: `Int`, `Int8`, `Int16`, `Int32`) — absolute value (faults on `MIN`).
* `min(self, other: Self) -> Self`, `max(self, other: Self) -> Self` — minimum / maximum of two values.
* `clone(self) -> Self` — identity copy.
* `to_string(self) -> String`, `debug(self) -> String` — decimal string representation.
* `Int.from(x: Float) -> Int`, `Int.from(x: Bool) -> Int` — saturating scalar conversion (`x as Int`).

### Overflow-Aware Arithmetic

Operations covered across `{add, sub, mul}` (param `other: Self`), `{shl, shr}` (param `bits: Int`), and unary `neg(self)`:

* **`wrapping_add` / `wrapping_sub` / `wrapping_mul` / `wrapping_neg` / `wrapping_shl` / `wrapping_shr`**: two's-complement wrap; shifts mask `bits` modulo bit width (`bits & (width - 1)`) into a single hardware shift with no call or branch.
* **`checked_add` / `checked_sub` / `checked_mul` / `checked_neg` / `checked_shl` / `checked_shr` -> `Self?`**: returns `None` on signed/unsigned overflow or when shift `bits < 0 || bits >= width`.
* **`saturating_add` / `saturating_sub` / `saturating_mul` / `saturating_neg` / `saturating_shl` / `saturating_shr`**: clamps at type `MIN` / `MAX` on overflow (`saturating_shl`/`shr` saturate when result or shift count overflows).
* **`trailing_zeros(self) -> Int` / `leading_zeros(self) -> Int` / `count_ones(self) -> Int`**: hardware bit-scan (`ctz` / `clz` / `popcnt`); `trailing_zeros` and `leading_zeros` on `0` return the type's bit width (`8`/`16`/`32`/`64`).
* **`overflowing_add` / `overflowing_sub` / `overflowing_mul` / `overflowing_neg` / `overflowing_shl` / `overflowing_shr` -> `(Self, Bool)`**: returns `(wrapped_value, did_overflow)`.

---

## Floating-Point (`Float`, `Float32` in `std.float`)

Both `Float` (`Float64`) and `Float32` implement `Display`, `Debug`, `Eq`, `Ord`, `Clone`:

* `eq(self, other: Self) -> Bool` — IEEE equality (`NaN != NaN`).
* `compare(self, other: Self) -> Int` — ordering comparison (`-1`, `0`, `1`).
* `abs(self) -> Self`, `min(self, other: Self) -> Self`, `max(self, other: Self) -> Self`
* `is_nan(self) -> Bool` — `true` if `NaN`.
* `is_infinite(self) -> Bool` — `true` if `+inf` or `-inf`.
* `to_string(self) -> String`, `debug(self) -> String`, `clone(self) -> Self`
* `Float.from(x: Int) -> Float`, `Float.from(x: Float32) -> Float`
* `Float32.from(x: Int) -> Float32`, `Float32.from(x: Float) -> Float32`

---

## `std.numeric`

Width-generic helpers used by numeric method implementations:

* `to_string<T>(n: T) -> String` — decimal/float formatting for any numeric type `T`.
* `wrapping_{add,sub,mul,neg,shl,shr}<T>(...) -> T`
* `checked_{add,sub,mul,neg,shl,shr}<T>(...) -> T?`
* `saturating_{add,sub,mul,neg,shl,shr}<T>(...) -> T`
* `overflowing_{add,sub,mul,neg,shl,shr}<T>(...) -> (T, Bool)`
* `float_to_int(x: Float) -> Int` — saturating truncation (`0` for `NaN`).
