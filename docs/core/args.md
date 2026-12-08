# `args`

Reflection-driven command-line flag and positional argument parser and usage formatter. Pure Mote (`args.flag`, `args.parse`, `args.record`, and `args.usage`, re-exported at root `args`).

```mote,ignore
import args.{ flag, parse }
let opts = parse<Config>(["--port", "8080"], [flag("port").short("p")])?
...
```

## Flag Metadata (`args.flag`)

### `Flag(name: String, short_name: String, help_text: String, default_text: String?, is_positional: Bool)`
Value `struct` overriding CLI parsing and help rendering for one target record field.
* `name: String` — exact record field name.
* `short_name: String` — single-character short option (`-x`), or empty if none.
* `help_text: String` — custom description overriding the field's `///` doc comment.
* `default_text: String?` — textual default value shown and used when omitted.
* `is_positional: Bool` — `true` if parsed positionally rather than as `--<name>`.

#### `flag(field: String) -> Flag`
Constructs a default `Flag` override for `field`.
* `field: String` — target struct/class field name.

#### `short(self, letter: String) -> Flag`
Returns a copy of `self` with short flag `-<letter>`.
* `letter: String` — single option character.

#### `help(self, text: String) -> Flag`
Returns a copy of `self` with custom help text.
* `text: String` — help description string.

#### `default_to(self, text: String) -> Flag`
Returns a copy of `self` with textual default fallback `text`.
* `text: String` — default value text parsed when flag is omitted.

#### `positional(self) -> Flag`
Returns a copy of `self` marked as a positional argument.

---

## Parsing & Usage (`args.parse`, `args.usage`)

#### `help_requested(words: List<String>) -> Bool`
Returns `true` if `--help` or `-h` appears before `--` in `words`.
* `words: List<String>` — CLI argument list.

#### `parse<T>(words: List<String>, flags: List<Flag> = []) -> Result<T, StdError>`
Parses `words` into struct or class `T` via compile-time reflection (long `--kebab-case` flags, boolean switches, optionals, repeatable lists, unit-only enums, integers, floats, strings). Returns `Err(InvalidData)` on unsupported types, unknown/duplicate flags, invalid/missing values, or unexpected positionals.
* `words: List<String>` — CLI arguments to parse.
* `flags: List<Flag>` — optional per-field `Flag` metadata overrides.

#### `usage<T>(program: String, flags: List<Flag> = []) -> Result<String, StdError>`
Formats synopsis, type doc comment, positional arguments, and options help text for `T`. Returns `Err(InvalidData)` if `T` is not a struct/class or has unsupported field types.
* `program: String` — executable name shown in synopsis.
* `flags: List<Flag>` — optional per-field `Flag` metadata overrides.

---

## Record Trait Helpers (`args.record`)

### `Args`
Trait allowing a record type `T` to embed its own CLI metadata:
* `fn flags() -> List<Flag>` — returns per-field overrides (default implementation returns `[]`).

#### `parse_args<T: Args>(words: List<String>) -> Result<T, StdError>`
Parses `words` into `T` using `T.flags()`.
* `words: List<String>` — CLI arguments to parse.

#### `from_env<T: Args>() -> Result<T, StdError>`
Parses process arguments (`std.io.args()`) into `T` using `T.flags()`.

#### `help_wanted() -> Bool`
Returns `true` if `std.io.args()` contains `--help` or `-h` before `--`.

#### `from_env_or_help<T: Args>(program: String) -> Result<T?, StdError>`
Prints formatted usage and returns `Ok(null)` when help is requested; otherwise parses `std.io.args()` into `T`.
* `program: String` — executable name passed to usage generation.

#### `usage_text<T: Args>(program: String) -> Result<String, StdError>`
Formats usage text for `T` using `T.flags()`.
* `program: String` — executable name shown in synopsis.
