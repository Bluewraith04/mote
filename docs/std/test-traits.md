# `std.test` & `std.traits`

Unit test assertions (`std.test`) and core language traits (`std.traits`).

```mote,ignore
import std.test.{ assert_eq, assert_ne }
import std.traits.{ Display, Eq, Ord }
...
```

## `std.test`

Assertion helpers for `test "name" { ... }` blocks; failures abort the running test via `fault`.

#### `assert(condition: Bool, message: String = "assertion failed")`
Fails the active test with `message` if `condition` is `false`.
* `condition: Bool` — expected truth condition.
* `message: String` — failure message (default `"assertion failed"`).

#### `fail(message: String)`
Unconditionally fails the active test with `message`.
* `message: String` — failure message.

#### `assert_eq<T: Eq + Display>(left: T, right: T, message: String = "")`
Fails the active test formatting `${left} != ${right}` (with optional `message`) when `!(left == right)`.
* `left: T` — left operand.
* `right: T` — right operand.
* `message: String` — optional failure message (default `""`).

#### `assert_ne<T: Eq + Display>(left: T, right: T, message: String = "")`
Fails the active test formatting `${left} == ${right}` (with optional `message`) when `left == right`.
* `left: T` — left operand.
* `right: T` — right operand.
* `message: String` — optional failure message (default `""`).

---

## `std.traits`

Core traits recognized by Mote generics, formatting, sorting, and `with` cleanup.

### `Display`
String representation used by `print`/`println`/`"${expr}"`. Provides a compile-time derived default method via `std.reflect.show(self)`.
* `fn to_string(self) -> String`

### `Debug`
Diagnostic representation (`Name { field: val }`). Provides a compile-time derived default method via `std.reflect.debug_text(self)`.
* `fn debug(self) -> String`

### `Eq`
Generic equality bound permitting `a == b` (`T: Eq`). Requires explicit implementation (`fn eq` alone does not alter built-in `==`; define `__eq__`/`__ne__` dunders to customize `==`).
* `fn eq(self, other: Self) -> Bool`

### `Ord`
Total/partial ordering comparator (`-1`, `0`, `1` convention). No derived default.
* `fn compare(self, other: Self) -> Int`

### `Clone`
Duplication trait. Provides a compile-time derived default method via `std.reflect.duplicate(self)`.
* `fn clone(self) -> Self`

### `Closeable`
Resource cleanup contract. `with x = expr { ... }` calls `.close()` on exit (`Closeable` is required when `expr` has generic parameter type `T: Closeable`).
* `fn close(self) -> Result<Null, StdError>`

### `Key`
Compiler-checked marker trait with no methods required for `Map<K: Key, V>` and `Set<T: Key>` keys. Types cannot explicitly list `Key`; the compiler permits scalars (excluding `Float`/`Float32`), `String`, `Null`, classes/handles/functions by identity, and immutable value aggregates composed of valid `Key` types.
