# Types & Numbers

## Primitive Types

* `Int` (`Int64`): signed 64-bit integer (`-9223372036854775808` to `9223372036854775807`).
* `Float` (`Float64`): 64-bit IEEE 754 floating-point number.
* `Bool`: `true` or `false`.
* `String`: immutable UTF-8 text (heap/static object).
* `Null`: unit type inhabited solely by `null`.

## Sized Numeric Types

* Signed integers: `Int8`, `Int16`, `Int32`, `Int64` (alias for `Int`).
* Unsigned integers: `UInt8`, `UInt16`, `UInt32`, `UInt64`.
* Floating-point: `Float32`, `Float64` (alias for `Float`).

Unsuffixed integer literals default to `Int` and unsuffixed float literals default to `Float` unless context expects another scalar numeric type. Suffixes (`1u8`, `-5i16`, `2.5f32`) override inference directly. A literal outside its type's range is a compile-time error.

## Numeric Conversions & Arithmetic Safety

Mote performs **no implicit numeric conversions** (not even `Int8` to `Int` or `Int` to `Float`). Operands of binary operators must have identical types.

* **Scalar casts (`expr as T`)**:
  * Integer -> integer: two's-complement wrap/truncate or sign/zero extension.
  * Float -> integer: saturates to target bounds (`NaN` becomes `0`).
  * Integer -> float: round to nearest.
  * `Bool` -> integer: `true` becomes `1`, `false` becomes `0`.
* **Checked/explicit integer arithmetic methods** (all signed/unsigned integer types):
  * Built-in `+`, `-`, `*`, `/`, `%`, `<<`, `>>` fault in all builds on overflow (`IntegerOverflow`), division/remainder by zero (`DivideByZero`), `Int.MIN / -1`, and shift counts `>= width` or `< 0` (`ShiftOutOfRange`).
  * Integer methods provide non-faulting alternatives: `wrapping_*`, `checked_*` (returns `T?`), `saturating_*`, and `overflowing_*` (returns `(T, Bool)`) across `add`, `sub`, `mul`, `neg`, `shl`, `shr`. Note: `wrapping_shl`/`wrapping_shr` mask shift count modulo width; `checked_shl`/`checked_shr` and `overflowing_shl`/`overflowing_shr` report only shift counts outside width, not shifted-out bits.
* **Division and Float formatting**: integer `/` truncates toward zero, and `%` keeps the sign of the dividend. `Float` uses IEEE 754 division (`inf`, `-inf`, `NaN`). Shortest round-trip printing includes `.0` for whole numbers.
* **Static `from` conversions**: richer non-cast conversions use overloaded static methods named `from` (`Float.from(3)`, `String.from(42)`, user `Meters.from(v)`). Only `from` may be overloaded on parameter type; it can only be called directly on the type (`T.from(v)`), never on an instance or taken as a function value. Fallible conversions use distinct names returning `Result<T, StdError>` (such as `parse_int`).

## Nullable Types (`T?`)

`T?` is shorthand for `Option<T>`: either `Some(v)` or `None` (`null`). Reference and pointer optionals use null-pointer representation; scalar and value optionals use zero-allocation tagged layout. `T??` is distinct from `T?`. A bare value of type `T` lifts implicitly to `T?`.

## Union Types (`A | B`)

A union holds a value of any listed member type at runtime while preserving that value's type tag.

* Order is irrelevant and duplicates flatten (`Int | String | Int` equals `String | Int`).
* Unions are never inferred automatically from mixed literals (`[1, "a"]` requires an explicit annotation).
* Optional syntax cannot attach to one member (`Int | String?` is an error); write `(Int | String)?`.
* `A | B` exposes only `==`, `!=`, and `.to_string()`. Accessing fields, methods, or operators requires narrowing via `is` or `match`.
* Parenthesize unions inside lambda parameters (`|x: (Int | String)| ...`), function return/member types (`((Int) -> Int) | String`), and type patterns; `|` binds looser than `->`.

## `Any`

`Any` is an open dynamic box pairing any value with its runtime `TypeId`. Narrow an `Any` via `x is T`, `match` (requiring a `_` catch-all), or `x.to<T>() -> T?`.

## Tuples

`(A, B)` is a structural value type. Two tuples with the same arity and member types are identical types. `()` is the empty tuple (unit/zero bytes), `(A,)` is a 1-tuple, and `(A)` is grouping equal to `A`.

* Elements are accessed by position index (`t.0`, `t.1`).
* Tuples have no methods other than compiler-supported `==`, `!=`, and `.to_string()`.

## Function Types

* `fn(A, B) -> R`: function taking `A`, `B` and returning `R` (functions omitting `->` return `Null`).
* `fn(var A) -> R`: marks a writable parameter slot. A read-only `fn(A) -> R` fits a `fn(var A) -> R` slot, not vice versa.
* `Send fn(A) -> R`: marks a function value safe to cross task or `Mutex.lock` boundaries (its return type `R` must be Sendable; lambdas must also capture no `var` and only Sendable values—see [Concurrency & Synchronization](../advanced/concurrency.md)).

## Type Aliases & `Self`

* `type Name = T` and `type Pair<T> = (T, T)` declare transparent aliases (may be `pub type`). Recursive alias cycles, wrong arity, or constructing through an alias (`Alias()`) are errors.
* `Self` inside a `trait`, `struct`, `class`, `enum`, or `extend` block refers to the implementing or declaring type.

## Variance and Assignability

* **Covariant built-ins**: `Stream<T>` and `Task<T>` are covariant (`Stream<Int>` fits `Stream<Int | String>`).
* **Invariant generics**: `List<T>`, `Map<K, V>`, `Set<T>`, `[T]`, `[T; N]`, `Span<T>`, `MutSpan<T>`, `Buffer<T>`, `Pointer<T>`, `Sender<T>`, `Receiver<T>`, `Mutex<T>`, `Once<T>`, and user generic types are invariant.

A value of type `A` assigns to expected type `B` when any holds:

* `A == B`.
* `B` is `T?` and `A` is `Null` or fits `T`.
* `B` is a union and `A` fits a member, or `A` is a union whose members all fit `B`, or `B` is `Any`.
* Both are `Stream` or `Task` with fitting elements.
* Both are function types with equal arity, contravariant parameter compatibility, covariant result compatibility (any result fits `Null` return), and `Send` requirement respected.
* `A` has an implicit zero-copy owner-to-view coercion to `B` (`String -> StrView`, heap arrays/lists/`Buffer`/`Bytes`/`MutSpan` -> `Span<T>`, writable `var` heap containers -> `MutSpan<T>`).

## Type Parameters & Runtime `typeof`

* Inside a generic body, an unbounded type parameter `T` is opaque: it can be assigned, returned, compared to `null` (when `T?`), and passed to other unconstrained functions, nothing more (`+` or `.to_string()` requires trait bounds).
* `typeof(expr)` returns the runtime type name as a `String` (`List<Int>`, user types as `package.module.Type`, and for unions/`Any`, the runtime tag of the held value). Compile-time `@typeof(expr)` yields a static type token usable in type positions and `@type_info(...)`.
