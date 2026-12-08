# Operators & Overloading

## Precedence and Associativity

Listed from loosest (level 1) to tightest (level 16). Binary operators are left-associative unless noted:

1. `??` (optional coalescing — right-associative)
2. `||` (logical OR)
3. `&&` (logical AND)
4. `|` (bitwise OR)
5. `^` (bitwise XOR)
6. `&` (bitwise AND)
7. `==`, `!=` (equality — non-chaining)
8. `<`, `<=`, `>`, `>=` (ordering — non-chaining)
9. `is` (runtime type test)
10. `<<`, `>>` (bitwise shifts)
11. `..`, `..=` (ranges — non-associative)
12. `+`, `-` (additive)
13. `*`, `/`, `%` (multiplicative)
14. `as` (scalar/enum cast)
15. Prefix `-`, `!`, `~`
16. Postfix `.`, `?.`, `( )`, `[ ]`, `?`, `!`

Key interactions:

* Bitwise `&`, `|`, `^` bind looser than `==`/`!=` and `<`/`>` (C precedence): write `(n & 1) == 0`, not `n & 1 == 0`.
* Comparisons and equalities do not chain (`1 < 2 < 3` and `a == b == c` are errors).
* `..` binds looser than `+`, so `0..n + 1` means `0..(n + 1)`, and tighter than comparisons.
* `as` binds looser than prefix `-` (`-a as Int` is `(-a) as Int`) and tighter than `..` (`0..x as Int`).
* A `?` immediately following the target type of `as` belongs to the type (`x as Int?`, which is an error since casts target non-optional scalars).

## Arithmetic and Bitwise Operators

* `+`, `-`, `*`, `/`, `%`, unary `-`: require identical operand types (no implicit numeric promotion). `+` also concatenates two `String` values. Integer overflow and division/remainder by zero fault at runtime.
* `!` (logical NOT) operates on `Bool`; `&&` and `||` short-circuit on `Bool`.
* `&`, `|`, `^`, `~`, `<<`, `>>`: operate on integer types. `>>` performs arithmetic sign-extending shifts on signed types (`Int8`..`Int`) and logical zero-filling shifts on unsigned types (`UInt8`..`UInt64`). Shift amounts >= bit width or < 0 fault with `ShiftOutOfRange`; bits shifted off the top or bottom are discarded without faulting.

## Equality (`==`, `!=`)

* **Value types & structural containers**: scalars (`NaN != NaN`), `String`, `struct` (field-by-field), tuples (element-by-element), `[T; N]`, `[T]`, `List<T>`, `Map<K, V>`, `Set<T>`, `Option<T>`, and `enum` (tag then payload) compare recursively by contents (`Map` and `Set` ignore entry order).
* **Reference objects & handles**: `class` instances, function values/closures, and concurrency handles compare by pointer/object identity.
* **Type rules**: operands must have the same type, except `T?` may compare with `T` or `null`. A variable narrowed from `T?` to `T` may still compare against `null`.
* **`Eq.eq` vs `__eq__`/`__ne__`**: implementing `fn eq(self, other: Self) -> Bool` (or `Eq`) NEVER alters built-in `==`/`!=`. Custom `==` and `!=` behavior is only provided by `__eq__` and `__ne__` dunder methods (which also apply after monomorphization through `T: Eq` bounds).

## Ordering (`<`, `<=`, `>`, `>=`)

Built-in ordering supports all integer/float types and `String` (lexicographic UTF-8 byte comparison). Custom types can overload ordering operators via dunders.

## Type Testing (`is`)

`expr is T` evaluates to `true` if the runtime value of `expr` has concrete type `T`, matched as a whole type (e.g., `x is List<Int>`).

* `T` may be a concrete type, a parenthesized union `x is (Int | String)` (or bare union right after `is`), `T?`, or a generic type parameter `T`.
* Asking `expr is T` for a type `T` that `expr` can statically never hold (including enum variants like `s is Shape.Circle`) is a compile-time error.
* On a `let` binding or parameter, `x is T` narrows `x` to `T` in the guarded branch.

## Nullables & Error Propagation (`?`, `!`, `??`, `?.`)

* `expr?`: on `T?`, unwraps `Some(v)` or returns `None` from the enclosing optional-returning function. On `Result<T, E>`, unwraps `Ok(v)` or returns `Err(e)` when `E` fits the enclosing function's error type.
* `expr!`: extracts `Some(v)` or `Ok(v)`; faults with `UnwrapFailed` otherwise.
* `a ?? b`: requires optional `a: T?`; yields the unwrapped `T` if present, otherwise evaluates `b` lazily (`T` when `b: T`, or `T?` when `b: T?`).
* `a?.member` / `a?.method(args)`: evaluates `a`; if `null`, short-circuits without evaluating `args` and returns `None` (`null`); otherwise evaluates the member and lifts non-optional return types into `R?` (already-optional members are not double-wrapped). Note: `a?.b.c` calls `.c` on the optional `a?.b`, not on `b`.

## Indexing (`xs[i]`) and Slicing (`xs[a..b]`)

* `xs[i]` indexes `[T; N]`, `[T]`, `List<T>`, `Map<K, V>`, or any type implementing `__getitem__`. Out-of-bounds integer indices fault with `IndexOutOfRange` (negative indices do not wrap from the end); missing map keys fault with `Raised` (`missing key`). `String` cannot be indexed by byte (`s[0]` is a compile error; use `.byte_at(i)` or `.slice(a, b)`).
* `xs[a..b]` (half-open), `xs[a..=b]` (inclusive), `xs[..b]`, `xs[..=b]`, `xs[a..]`, `xs[..]` slice collections:
  * Slicing `List<T>`, `[T]`, `Span<T>`, `MutSpan<T>`, `Buffer<T>`, or `String` produces a **zero-copy view** (`Span<T>`, `MutSpan<T>`, or `StrView`).
  * Slicing `[T; N]` produces an owned `[T]` array copy.
  * Stepped slicing `xs[a..b..step]` requires an explicit end `b` and `step > 0` (forbidden on `String`).
  * Slice assignment `xs[a..b] = v` (`List<T>` only) overwrites the range with either one repeated element or a list of length `b - a`.

## Operator Overloading (Dunders)

Custom `struct` and `class` types can overload operators by defining public/visible methods with matching signatures:

* Binary arithmetic & bitwise (left method, optional reflected `__r*__` fallback if LHS does not match): `__add__`/`__radd__` (`+`), `__sub__`/`__rsub__` (`-`), `__mul__`/`__rmul__` (`*`), `__div__`/`__rdiv__` (`/`), `__rem__`/`__rrem__` (`%`), `__bit_and__`/`__rbit_and__` (`&`), `__bit_or__`/`__rbit_or__` (`|`), `__bit_xor__`/`__rbit_xor__` (`^`), `__shl__`/`__rshl__` (`<<`), `__shr__`/`__rshr__` (`>>`).
* Equality & ordering (with reflected comparisons on RHS when types differ): `__eq__` (`==`), `__ne__` (`!=`), `__lt__`/`__gt__` (`<`, `>`), `__le__`/`__ge__` (`<=`, `>=`).
* Unary prefix: `__neg__` (`-x`), `__not__` (`!x`), `__bit_not__` (`~x`).
* Compound assignment (must take `var self`): `__iadd__`, `__isub__`, `__imul__`, `__idiv__`, `__irem__`, `__ibit_and__`, `__ibit_or__`, `__ibit_xor__`, `__ishl__`, `__ishr__`.
* Subscripting & slicing: `__getitem__(self, idx: K) -> V`, `__setitem__(var self, idx: K, val: V)`, `__slice__(self, start: Int?, end: Int?, inclusive: Bool, step: Int?) -> Out`.

```mote,ignore
struct Vec2 {
    x: Float
    y: Float
    pub fn __add__(self, rhs: Vec2) -> Vec2 { ... }
}
```
