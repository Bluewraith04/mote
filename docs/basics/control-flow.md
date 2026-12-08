# Control Flow & Patterns

## `if`, `else if`, `else`

Conditions must have type `Bool`; truthy coercions from integers or nullables do not exist. Braces `{ ... }` are mandatory on every branch.

* **Statement `if`**: executes statement blocks sequentially; `else` is optional.
* **Value `if`**: in expression position (`let x = if cond { a } else { b }`), `else` is required, every branch must hold exactly one expression, and branch types unify (a `null` branch lifts a `T` branch to `T?`).

### `if let` and `while let`

Both `if` (statement and value forms) and `while` accept `let pattern = expr`:

```mote,ignore
if let Some(x) = opt { ... }
while let Some(job) = queue.pop() { ... }
```

Names bound by `pattern` are read-only and live only inside the branch/loop body.

## Loops: `while`, `for`, `break`, `continue`

* `while cond { ... }` repeats while `cond` is `true`.
* `break` exits the innermost loop with no value (`break expr` is an error); `continue` jumps to the next iteration of the innermost loop.
* `for pattern in iterable { ... }` binds an irrefutable, read-only `pattern` on each element. Supported iterables:
  * Ranges (`0..n`, `0..=n`, integer bounds; outside `[ ]`, both endpoints of a range are required)
  * `List<T>`, `[T]`, `[T; N]`, `Span<T>`, `MutSpan<T>`
  * `Receiver<T>` (consumes messages until the channel closes and drains)
  * `Stream<T>` (pulls yielded items lazily until completion)
  * Any custom type providing a zero-arg `stream(self) -> Stream<T>` (or `stream(var self)`) method

`Map`, `Set`, plain `struct`s, and `class`es are not directly iterable; iterate `.keys()`, `.values()`, or `.items()`.

## `match`

`match subject { pattern [if guard] => body ... }` checks arms top-to-bottom. Each arm body is either a single statement or a `{ ... }` block; commas between arms are not needed.

* **Value `match`**: in expression position, each arm has a single expression and all arms must unify to a common result type.
* **Exhaustiveness**: every `match` (statement or value) must statically cover all possible values of `subject`:
  * `enum`: every variant or a catch-all arm.
  * `Bool`: `true` and `false` (or catch-all).
  * Union `A | B`: type patterns covering every member (or catch-all).
  * `T?`: `Some(...)` and `None`/`null` (or catch-all).
  * Other types (`Int`, `String`, tuples, etc.): a catch-all arm (`_` or a bare variable name, or a tuple/struct pattern whose fields are all catch-alls).

## Patterns

Patterns appear in `match` arms, `if let`/`while let` (refutable allowed), and `let`/`var`/`for` (must be irrefutable). Binding-only positions (`let`/`var`/`for`) disallow literals, or-patterns, and top-level `name: Type` patterns.

* **Wildcard (`_`)**: matches any value, binds nothing.
* **Variable binding (`name`)**: matches any value and binds read-only `name`. Inside a `match` on an `enum`, a bare name matching a unit variant matches that variant; an uppercase bare name that is not a variant of the enum is a compile-time error (prevents typo bugs).
* **Literal**: `Int` (including negative `-1`), `String`, `Bool`, `null`. `Float` literals are not valid patterns.
* **Range (`a..b`, `a..=b`)**: matches integer literals in range (`Float` ranges are disallowed in patterns).
* **Tuple (`(p, q)`)**: matches tuple elements positionally (`(p)` groups a single pattern).
* **Enum variant**: unit `None`/`Shape.Empty`, tuple `Some(x)`/`Circle(r)`, or struct `Named { x, .. }`. Qualification is optional when the subject type is that enum (`Circle(r)` vs `Shape.Circle(r)`).
* **Struct / Class**: `Point { x, y: py, .. }`. Without `..`, every field must be listed (same as `let` destructuring).
* **Type pattern (`name: T`, `_: T`)**: matches runtime type `T` inside an optional, union, or `Any` (parenthesize unions: `_: (Int | String)`). An impossible type pattern is an error.
* **`@` binding (`whole @ pattern`)**: matches `pattern` and simultaneously binds the whole matched value to `whole`.
* **Or-pattern (`p | q`)**: matches if either sub-pattern matches; all alternatives must bind identical variable names with identical types.
* **Guards (`pattern if cond => ...`)**: matches only when `cond` evaluates `true` using the bound variables. Guarded arms never contribute to exhaustiveness.

## `return` and `yield`

* `return expr` exits the enclosing function. Functions with an explicit return type must `return` on every control-flow path (there is no implicit last-expression return).
* Bare `return` returns `null` and is valid only when the return type is `Null` (omitted) or inside a `-> Stream<T>` generator to terminate the stream.
* `yield expr` pauses a `-> Stream<T>` generator and emits the next element.

## `with` Resource Cleanup

`with name = expr { ... }` binds an immutable resource whose type exposes a visible `close(self)` method taking no additional arguments (`var self` is rejected; the return value of `close()`, such as `Result<Null, StdError>`, is discarded).

```mote,ignore
with file = fs.open(path)? {
    ...
} // guarantees file.close() runs here
```

* `close()` runs deterministically exactly once on every normal or abrupt exit from the block: falling off the closing brace, `return`, `break`, `continue`, `?` early return, or task cancellation (innermost `with` closed first). It does not run if the task aborts via an unrecovered fault.
* Each `with` binds one resource; nest `with` blocks for multiple resources.

## Blocks and Nested `fn`

* Standalone `{ ... }` blocks inside a function are syntax errors; `{ ... }` only forms the body of functions, control constructs, `scope`, and `with`.
* Local `fn` statements may appear inside function bodies; they can see bindings declared before them and call themselves recursively, though they cannot declare generics, default values, or variadics.
