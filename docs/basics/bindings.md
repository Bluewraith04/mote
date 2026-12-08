# Bindings, Mutability & Globals

## `let` and `var`

Bindings introduce named values in the current scope and require an initializer expression:

* `let name = expr` (or `let name: T = expr`) binds an immutable name.
* `var name = expr` (or `var name: T = expr`) binds a mutable name.

```mote,ignore
let limit = 10
var count: Int = 0
```

## Deep Immutability and `var` Paths

Reassigning a `let` binding is a compile-time error. In addition, `let` is deep across both value (`struct`) and reference (`class`, collections) types: nothing reachable through a `let` binding, read-only parameter, or `self` method receiver can be mutated.

A mutation — assigning a field (`p.x = ...`), assigning an index (`xs[i] = ...`), calling a `var self` method (`xs.push(...)`), passing an argument to a `var` parameter (`bump(p.x)`), or coercing to a `MutSpan<T>` — requires a valid `var` path:

* The root must be a local `var` binding, a `var` parameter, or a `var self` receiver.
* Every field step along the path (`outer.inner.val`) must itself be declared `var`.
* Index steps on mutable containers (`var xs: List<Box>`) preserve writability for index assignment (`xs[0] = ...`), while intermediate field reads that step through a `let` field halt mutability.

```mote,ignore
var c = Counter()   // root is var
c.inc()             // valid: Counter.inc takes `var self`

let k = c           // another reference to the same object
// k.inc()          // error: `k` is a `let` path, even though `c` can still mutate it
```

The `var`-path rule restricts mutation through that binding path, not the underlying heap object itself: if a `var` alias exists to the same `class` or collection, mutations via the `var` alias remain visible through `let` aliases.

## Scope and Shadowing

A binding is in scope from its declaration until the end of its enclosing block.

* Re-declaring the same name within the same block scope is an error (`let x = 1` followed by `let x = 2` in the same block).
* A nested block (`if`, `while`, `for`, `match` arm, `scope`, `with`), nested `fn`, or lambda may shadow an outer name.

## Destructuring

`let` and `var` accept irrefutable destructuring patterns covering tuples, structs, classes, enums (when single-variant), and nested combinations:

```mote,ignore
let (a, (b, _)) = nested
let Point { x: px, .. } = p
```

* Names introduced inside destructured `let` or `for` patterns are read-only; refutable patterns (such as `let Some(x) = opt`) are rejected — use `if let` or `match`.

## Assignment and Compound Assignment

Assignment is a statement, not an expression (`a = b = c` is a syntax error). Valid assignment targets are:

* A mutable local variable (`x = v`)
* A `var` field along a `var` path (`p.x = v`)
* An indexed place along a `var` path (`xs[i] = v`, or `obj[i] = v` via `__setitem__`)
* A list slice along a `var` path (`xs[a..b] = v`)

Supported compound assignments: `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`, `??=`.

* The target place (including container and index expressions in `xs[f()] += 1`) is evaluated exactly once.
* `x ??= expr` evaluates and assigns `expr` only when `x` is currently `None` (`null`).
* Compound assignment on custom types also dispatches to `__iadd__`..`__ishr__` in-place dunders when defined.

## Module Globals & Start-Up Order

Top-level `let` and `var` declarations create module globals. `pub let` exports a global for read access from other modules as `mod.NAME`.

* Only top-level statements inside the defining module itself may assign or mutate a `var` global. Functions, lambdas, methods, and `spawn` blocks cannot mutate or write through a `var` global (no `var` path inside function bodies).
* Shared mutable runtime state across functions or tasks must use `Mutex<T>`, `AtomicInt`, `AtomicBool`, or message passing over `Channel<T>`.

Start-up initialization runs before `main` (and before any `test` block):

1. Modules initialize in topological import order (`std.prelude` first, dependencies before dependents).
2. Within a module, globals initialize in source order, except that a global reading another global in the same module (directly or through called functions) is ordered after the global it depends on.
3. Cyclic global dependencies are compile-time errors naming the cycle.
4. Destructuring `let (a, b) = expr` initializes as a single step ordered by the globals read in `expr`.
5. Top-level expression/assignment statements run after globals within the module.
6. Tasks started during start-up initialization (directly or indirectly from a global or top-level code) cannot read any `var` global, since top-level code may still mutate it before `main` begins.

## Expression Statements

Any expression may appear as a standalone statement; its return value is discarded (`list.push(1)`, `f()`, `1 + 2`).
