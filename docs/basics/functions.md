# Functions, Lambdas & Generators

## Function Declarations

```mote,ignore
pub fn add(a: Int, b: Int = 0) -> Int {
    return a + b
}
```

* Omitting `-> Ret` gives return type `Null`; control reaching the closing brace implicitly returns `null`.
* Declaring a non-`Null` return type requires an explicit `return` on every control-flow path.
* `fn main()` is the binary entry point (`fn main() -> Int` sets the process exit status; `fn main() -> Result<(), StdError>` prints `error: ...` on `Err` and exits `1`).

## Parameters & `var` Copy-Out

By default, parameters are deeply read-only: mutating fields, indexing mutably, or calling `var self` methods on a parameter or anything reached through it is an error, even for reference `class`es and collections.

`var name: T` marks a mutable parameter:

* Mutating `var` heap objects (`class`, `List`, `[T]`, `MutSpan`) or fields modifies the caller's object/place. Reassigning or mutating a `var` scalar or `struct` parameter copies the final value back into the caller's writable `var` place on return.
* Calling a `var` parameter with a writable `var` path requires no call-site marker (`bump(count)`). Passing a temporary rvalue expression (`bump(1 + 2)`) evaluates into a callee-local scratch value without caller writeback.
* A `var` parameter cannot specify a default value.
* A function with `var` parameters requires an explicit `(var T) -> R` type when stored as a function value.

## Defaults, Named Arguments & Variadics

* **Default values (`name: T = expr`)**: must appear after all required parameters (`...`). Default expressions cannot reference other parameters and are evaluated per omitted call.
* **Named arguments (`f(arg=val)`)**: positional arguments must come before named ones; named arguments may appear in any order and skip earlier defaulted parameters. Supported on direct calls to named functions, methods, and type constructors (`T(...)`), but disallowed on function values, lambdas, variadic calls, enum variants, and builtins.
* **Variadic (`...xs: T`)**: valid only as the final parameter, without a default, packing 0+ trailing arguments into a `List<T>` on direct calls. Calling via a function variable expects a single `List<T>` argument (`f([1, 2])`).

## Lambdas & Captures

```mote,ignore
let inc = |n: Int| n + 1
let add = |a: Int, b: Int| -> Int { return a + b }
```

* Parameter types are inferred from expected function types or written inline; omitted parameter types with no context are errors.
* Block lambdas (`|...| { ... }`) return explicitly via `return`.
* Lambda parameters are read-only unless written `|var x: T|` or matched against an expected `(var T) -> R` signature.
* Parenthesize union types inside lambda signatures: `|x: (Int | String)| ...`.
* **Capture semantics**:
  * Captured `var` local variables are boxed into a shared heap cell so reads and writes inside the lambda and the enclosing scope observe the same storage.
  * Captured `let` bindings and parameters are captured by value: `struct` values copy at capture time; `class` and collection handles share identity.
  * A lambda is `Send` only if it captures no `var`, every captured binding is Sendable, and its return type is Sendable. Named module-level functions qualify as `Send` when their return type is Sendable (see [Concurrency & Synchronization](../advanced/concurrency.md)).

## Nested Functions

A `fn` statement may appear inside a function or block body. It can reference earlier local bindings (not later ones) and call itself recursively, but cannot declare generic type parameters, defaults, or variadic parameters, and all parameter types must be explicit.

## Methods & Receivers

Methods are `fn` items declared inside `struct`, `class`, `enum`, or `extend` blocks:

* `self`: read-only instance receiver. Calling mutating operations inside `self` methods is an error (`enum` allows only `self` or static methods).
* `var self`: mutable instance receiver. Calling a `var self` method requires a valid `var` path at the call site.
* No `self`: static/associated method called as `Type.method(...)`.
* Methods may declare their own method-level type parameters `<U>` alongside their owner type's `<T>`. A field and method cannot share a name (for `enum`, a method cannot share a variant's name).

## Generators (`-> Stream<T>`)

A function declared `-> Stream<T>` whose body uses `yield` compiles into a resumable heap state machine returning a lazy `Stream<T>`:

```mote,ignore
fn count(n: Int) -> Stream<Int> {
    for i in 0..n { yield i }
}
```

* Execution of the generator body begins only on `.next()`, `.collect()`, or `for` iteration.
* `return` inside a generator takes no value and terminates the stream (`return val` is an error).
* `yield` cannot appear inside a lambda, nested `fn`, `with` block, or `scope` block (since abandoned streams would leave resources/tasks unclosed).
* Reading a `Stream` from within its own active execution faults.
