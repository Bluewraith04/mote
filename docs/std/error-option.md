# `std.error` & `std.option`

The `Error` trait, the `StdError` class, error category types, `Option<T>` (`T?`) helpers, and `Result<T, E>`. All types here (`Error`, `StdError`, `ErrorKind`, `Option`, `Some`, `None`, `Result`, `Ok`, `Err`) are visible everywhere without imports.

```mote,ignore
let r: Result<Int, StdError> = opt.ok_or(StdError.new(NotFound, "missing"))
...
```

## `ErrorKind`

Enum classifying common failure categories:

* `NotFound` — missing entity, file, or resource.
* `PermissionDenied` — insufficient access privileges.
* `InvalidData` — malformed input or syntax.
* `Interrupted` — cancelled or interrupted operation.
* `AlreadyExists` — resource collision on create.
* `WouldBlock` — non-blocking operation cannot proceed immediately.
* `TimedOut` — elapsed timeout expired.
* `Unsupported` — unsupported operation or platform capability.
* `Other` — uncategorized error (used by runtime task fault capture).

## `trait Error`

Any failure value: `to_string(self) -> String` is required; `source(self) -> (dyn Error)?` defaults to `null`. Use `dyn Error` for an error of any concrete type.

#### `with_context<T, E: Error>(result: Result<T, E>, what: String) -> Result<T, dyn Error>`
Wraps `Err(e)` in a `ContextError` carrying `what` and the original error as `source`.

#### `format_error(err: dyn Error) -> String`
Returns `err.to_string()`.

## `ContextError(message: String, cause: dyn Error)`

An error with a context message and its cause (`Error`, `Display`). `to_string()` is `"${message}: ${cause.to_string()}"`; `source()` returns `cause`.

## `StdError(kind: ErrorKind, message: String)`

Immutable `Sendable` class (`Error`, `Display`, `Debug`, `Eq`, `Clone`) carrying a structured failure description. The standard library returns it.

* `kind: ErrorKind` — public category tag.
* `message: String` — public human-readable description.

#### `StdError.new(kind: ErrorKind, message: String) -> StdError`
Constructs a `StdError` with `kind` and `message`.
* `kind: ErrorKind` — failure category.
* `message: String` — description string.

#### `StdError.other(message: String) -> StdError`
Shorthand for `StdError.new(ErrorKind.Other, message)`.
* `message: String` — description string.

#### `context(self, what: String) -> StdError`
Returns a new `StdError` keeping `self.kind` and prepending `what` (`"${what}: ${self.message}"`).
* `what: String` — context label prepended to the message.

#### `to_string(self) -> String` / `debug(self) -> String` / `eq(self, other: StdError) -> Bool` / `clone(self) -> StdError`
Returns `self.message`, `"StdError(...)"`, structural `kind`/`message` equality, or a shallow clone.

#### `std.error.context<T>(result: Result<T, StdError>, what: String) -> Result<T, StdError>`
Maps `Err(e)` via `e.context(what)`, leaving `Ok` untouched.
* `result: Result<T, StdError>` — input result.
* `what: String` — context label to prepend on failure.

---

## `Option<T>` (`T?`)

Universal optional container (`Some(v)` or `None` / `null`).

* `is_some(self) -> Bool` — `true` if `Some`.
* `is_none(self) -> Bool` — `true` if `None`.
* `unwrap(self) -> T` — extract inner value or fault (`"unwrap on None"`).
* `expect(self, message: String) -> T` — extract inner value or fault with `message`.
* `unwrap_or(self, fallback: T) -> T` — extract inner value or return `fallback`.
* `unwrap_or_else(self, make: fn() -> T) -> T` — extract inner value or call `make()`.
* `map<U>(self, change: fn(T) -> U) -> U?` — transform inner value if present.
* `and_then<U>(self, next: fn(T) -> U?) -> U?` — chain optional-producing function.
* `ok_or<E>(self, reason: E) -> Result<T, E>` — convert `Some(v)` to `Ok(v)` or `None` to `Err(reason)`.

---

## `Result<T, E>`

Tagged enum with variants `Ok(T)` and `Err(E)`.

* `Ok(value: T)` — success variant carrying payload `T`.
* `Err(reason: E)` — failure variant carrying payload `E`.
* `is_ok(self) -> Bool` — `true` if `Ok`.
* `is_err(self) -> Bool` — `true` if `Err`.
* `unwrap(self) -> T` — extract `Ok` value or fault (`"unwrap on Err"`).
* `expect(self, message: String) -> T` — extract `Ok` value or fault with `message`.
* `unwrap_or(self, fallback: T) -> T` — extract `Ok` value or return `fallback`.
* `unwrap_or_else(self, make: fn() -> T) -> T` — extract `Ok` value or call `make()`.
* `map<U>(self, change: fn(T) -> U) -> Result<U, E>` — transform `Ok` payload via `change`.
* `map_err<F>(self, change: fn(E) -> F) -> Result<T, F>` — transform `Err` payload via `change`.
* `ok(self) -> T?` — convert `Ok(v)` to `Some(v)` and `Err(_)` to `None`.
* `err(self) -> E?` — convert `Err(e)` to `Some(e)` and `Ok(_)` to `None`.
* `and_then<U>(self, next: fn(T) -> Result<U, E>) -> Result<U, E>` — chain fallible step on `Ok`.
* `or(self, other: Result<T, E>) -> Result<T, E>` — return `self` if `Ok`, else `other`.
* `or_else(self, make: fn() -> Result<T, E>) -> Result<T, E>` — return `self` if `Ok`, else evaluate `make()`.

---

## `std.option.fault<T>(message: String) -> T`

Raises a `Raised` runtime fault with `message` and generic return type `T` (never returns).
* `message: String` — fault message printed on task abort.
