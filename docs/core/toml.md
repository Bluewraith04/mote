# `toml`

TOML document parsing, serialization, dynamic `Toml` values, JSON conversion, and reflection `encode`/`decode` (`ToToml`, `FromToml`). Backed by a Rust native crate (`mote_std/toml/rust/`) via `extern "toml"`.

Submodules `toml.parse` and `toml.convert` plus `Toml` are re-exported at root `toml`.

```mote,ignore
import toml.{ parse_as, encode }
let cfg = parse_as<Config>(manifest_text)?
...
```

## `Toml` DOM

Tagged union enum representing any TOML value (available at root `toml.Toml`):
* `Table(List<(String, Toml)>)` — key/value TOML table.
* `Array(List<Toml>)` — TOML array.
* `Text(String)` — string value.
* `Integer(Int)` — 64-bit signed integer.
* `Real(Float)` — floating-point number.
* `Boolean(Bool)` — boolean.
* `Datetime(String)` — RFC 3339 / TOML date-time text.

### Inspection, Indexing & Serialization

* `as_bool(self) -> Bool?`, `as_int(self) -> Int?`, `as_float(self) -> Float?` (also widens `Integer`), `as_text(self) -> String?`, `as_datetime(self) -> String?` — typed extractors or `null`.
* `at(self, index: Int) -> Toml?` — array element at `index`, or `null`.
* `get(self, key: String) -> Toml?` — table entry matching `key`, or `null`.
* `__getitem__(self, key: String | Int) -> Toml?` — table lookup by `String` or array indexing by `Int`.
* `to_json(self) -> Json` — converts into `json.Json` (tables become objects; datetimes become `Json.Text`).
* `decode<T>(self) -> Result<T, StdError>` — decodes into `T` via `to_json().decode<T>()`.
* `to_text(self) -> Result<String, StdError>` — serializes a `Table` to compact TOML; returns `Err(InvalidData)` if not a `Table` or serialization fails.
* `pretty(self) -> Result<String, StdError>` — serializes a `Table` with multi-line formatted arrays; returns `Err(InvalidData)` on failure.

---

## Parsing & Reflection Conversion (`toml.parse`, `toml.convert`)

#### `parse(text: String) -> Result<Toml, StdError>`
Parses TOML document text into `Toml.Table`; returns `Err(InvalidData)` reporting syntax location on error.
* `text: String` — TOML document text.

#### `parse_as<T>(text: String) -> Result<T, StdError>`
Parses TOML text and decodes directly into `T`.
* `text: String` — TOML document text.

#### `encode<T>(value: T) -> Result<Toml, StdError>`
Reflects `value` via `json.encode` into `Toml` (null table fields are omitted; returns `Err(InvalidData)` for null values in arrays or top-level).
* `value: T` — Mote value to encode.

#### `decode<T>(value: Toml) -> Result<T, StdError>`
Decodes `Toml` into `T` (`Datetime` entries read as `String`).
* `value: Toml` — parsed TOML value.

### Traits

* `ToToml`: defines `fn to_toml(self) -> Result<Toml, StdError>` (default implementation delegates to `encode(self)`).
* `FromToml`: defines `fn from_toml(value: Toml) -> Result<Self, StdError>` (default implementation delegates to `value.decode()`).
