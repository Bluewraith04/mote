# Optionals, Errors & Faults

## `Option<T>` (`T?`) and `Result<T, E>`

`Option`, `Some`, `None`, `Result`, `Ok`, `Err`, `Error`, `StdError`, and `ErrorKind` are universal prelude items available without imports.

* `T?` (synonym `Option<T>`): represents `Some(v)` or `None` (`null`). Never heap-allocates; reference types use null-pointer representation (`0`), while value types embed a compact inline tag.
* `Result<T, E>`: tagged enum with `Ok(T)` for success and `Err(E)` for recoverable failure.

## Flow Narrowing

Calling a method or accessing a field on `T?` is a compile error unless statically narrowed to `T`:

* `if x != null { ... }` or `if x is T { ... }` narrows `x` inside the `then` branch (and `else` when condition was `x == null`).
* Early-exit guards (`if x == null { return ... }`, `break`, or `continue`) narrow `x` for the remainder of the enclosing block.
* **Limitation**: only immutable `let` bindings and parameters narrow. Mutable `var` locals and struct/class fields never flow-narrow (another reference or method could change them); bind `let v = obj.field` or use `if let Some(v) = ...` instead.

## Propagation (`?`) & Optional Operators

* `e?` on `T?`: unwraps `Some(v)` or early-returns `None` from an enclosing function returning an optional.
* `e?` on `Result<T, E>`: unwraps `Ok(v)` or early-returns `Err(e)` when `E` matches or fits into the enclosing function's error type (including a union error type like `IoErr | ParseErr`). Convert `Option<T>` into `Result<T, E>` via `opt.ok_or(err)?`.
* `e!`: extracts `Some(v)` or `Ok(v)`; faults with `UnwrapFailed` otherwise.
* `a ?? b`: short-circuiting coalesce; yields unwrapped `a`, else evaluates `b`.
* `x ??= v`: evaluates `v` and assigns `x` only when `x` is currently `null`.
* `a?.field` / `a?.method()`: propagates `null` or evaluates the member and returns an optional (`R?`).

### Essential Combinators

Both `Option<T>` and `Result<T, E>` expose `.is_some()`/`.is_none()` (`.is_ok()`/`.is_err()`), `.unwrap()`, `.unwrap_or(d)`, `.unwrap_or_else(f)`, `.map(f)`, `.and_then(f)`, plus `.ok_or(e)` on options and `.or(other)`/`.or_else(f)` on results. See [Option & Error](../std/error-option.md) for exact signatures.

## `Error`, `StdError` and `ErrorKind`

`Error` is a trait for any failure value (`to_string()`, optional `source()`); `dyn Error` holds an error of any type, and `with_context(res, what)` wraps one with a message. `StdError` is the class the standard library returns, an immutable class carrying two public fields:

* `kind: ErrorKind`
* `message: String`

Methods: `StdError.new(kind, msg)`, `StdError.other(msg)`, `.context(prefix)` (produces `"${prefix}: ${self.message}"`), and `.to_string()`. Module function `std.error.context(res, what)` wraps `Err(e)` on a `Result<T, StdError>`.

The 9 `ErrorKind` variants (`NotFound`, `PermissionDenied`, `InvalidData`, `Interrupted`, `AlreadyExists`, `WouldBlock`, `TimedOut`, `Unsupported`, `Other`) are exported into scope through the prelude alongside `Error` and `StdError`.

## Runtime Faults

A fault immediately terminates the active task with a diagnostic (`fault: <message>`) and stack trace (`at file:line:col`, `in fn (file:line)`). Common fault triggers:

* Unwrapping `None` or `Err` with `!` or `.unwrap()` (`UnwrapFailed`)
* Signed/unsigned integer arithmetic overflow, `Int.MIN / -1` (`IntegerOverflow`)
* Integer division or modulo by `0` (`DivideByZero`)
* Negative or `>= width` bit shift (`ShiftOutOfRange`)
* Out-of-bounds array, list, fixed-array, slice, UTF-8 boundary, or buffer access (`IndexOutOfRange`)
* Missing `Map` key in `m[k]` / `m.get(k)`, or explicit `fault(...)` / `@fault(...)` (`Raised`)
* External call returning null into non-optional `Pointer<T>` (`NullPointer`)
* Allocation exceeding `--max-heap` (`MemoryLimit`), call stack limit (`StackDepth`), or scheduler deadlock (`Deadlock`)

Faults cannot be caught with `try`/`catch` inside the failing task (`with` cleanup blocks do NOT run on faults). Instead, isolate faultable work inside `spawn { ... }`: `task.await()` returns `Err(StdError(Other, ...))` to the parent task.
