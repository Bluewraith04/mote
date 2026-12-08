# `env`

Process environment variables and current working directory access. Backed by native code in `mote_std/env/lib/` (`extern "env"`).

Submodules `env.vars` and `env.cwd` are re-exported at root `env`.

```mote,ignore
import env.{ get, get_or, current_dir }
let home = get_or("HOME", "/tmp")
...
```

## Environment Variables (`env.vars`)

### `Env`
Indexable `struct` representing a view of the current process environment.

#### `__getitem__(self, name: String) -> String?`
Delegates to `get(name)` for `env()["NAME"]` subscript lookup.
* `name: String` — environment variable name.

#### `env() -> Env`
Returns an `Env` handle for subscript-based environment lookups (`env()["KEY"]`).

#### `get(name: String) -> String?`
Returns the value of environment variable `name`, or `null` if unset or invalid UTF-8.
* `name: String` — environment variable name.

#### `get_or(name: String, fallback: String) -> String`
Returns the value of `name`, or `fallback` if unset or not valid UTF-8.
* `name: String` — environment variable name.
* `fallback: String` — default string returned when `name` is absent.

#### `has(name: String) -> Bool`
Returns `true` if variable `name` is present in the environment (even when set to `""`).
* `name: String` — environment variable name.

#### `set(name: String, value: String) -> Result<Null, StdError>`
Sets variable `name` to `value` for the current process. Returns `Err(InvalidData)` if `name` is empty, contains `'='`, or the OS call fails.
* `name: String` — variable name.
* `value: String` — variable value.

#### `remove(name: String) -> Result<Null, StdError>`
Removes variable `name` from the process environment (succeeding if absent). Returns `Err(InvalidData)` if `name` is empty, contains `'='`, or the OS call fails.
* `name: String` — variable name.

#### `vars() -> List<(String, String)>`
Returns all UTF-8 `(name, value)` pairs in process environment order.

---

## Working Directory (`env.cwd`)

#### `current_dir() -> Result<String, StdError>`
Returns the current working directory path; returns `Err(Other)` on OS failure or `Err(InvalidData)` if the path is not valid UTF-8.

#### `set_current_dir(path: String) -> Result<Null, StdError>`
Changes the current process working directory to `path`. Returns `Err(NotFound | PermissionDenied | InvalidData | Other)` on failure.
* `path: String` — target directory path.
