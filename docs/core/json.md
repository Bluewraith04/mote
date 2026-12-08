# `json`

JSON parsing, compact/pretty formatting, dynamic `Json` DOM values, and compile-time reflection encoding/decoding (`FromJson`, `ToJson`). Pure Mote (`json.value`, `json.parse`, `json.encode`, and `json.decode`, all re-exported at root `json`).

```mote,ignore
import json.{ parse, parse_as, to_text }
let cfg = parse_as<Config>(text)?
...
```

## `Json` DOM (`json.value`)

Dynamic tagged union enum representing any JSON value:
* `Null` — JSON `null`.
* `Boolean(Bool)` — JSON boolean.
* `Integer(Int)` — JSON integer.
* `Real(Float)` — JSON floating-point number.
* `Text(String)` — JSON string.
* `Array(List<Json>)` — JSON array.
* `Object(List<(String, Json)>)` — insertion-ordered JSON object key/value list.

### Accessors, Indexing & Serialization

* `is_null(self) -> Bool` — `true` for `Json.Null`.
* `as_bool(self) -> Bool?` — extracts `Bool` or `null`.
* `as_int(self) -> Int?` — extracts `Int` or `null`.
* `as_float(self) -> Float?` — extracts `Float` from `Real` or widens `Integer`, else `null`.
* `as_text(self) -> String?` — extracts `String` or `null`.
* `at(self, index: Int) -> Json?` — returns element at `index` in `Array`, or `null` if non-array or out of bounds.
* `get(self, key: String) -> Json?` — returns first entry matching `key` in `Object`, or `null`.
* `__getitem__(self, key: String | Int) -> Json?` — subscribes object by `String` key or array by `Int` index (`doc["user"][0]`).
* `decode<T>(self) -> Result<T, StdError>` — reflects `self` into `T` (depth limit `256`); returns `Err(InvalidData)` naming the JSON path (`$...`) on type/range mismatch, missing non-optional field (struct field defaults are ignored), or unsupported types (such as non-`String` map keys, functions, or handles).
* `to_string(self) -> String` — compact single-line JSON string.
* `pretty(self) -> String` — 2-space indented JSON string.

---

## Parsing, Encoding & Decoding

#### `parse(text: String) -> Result<Json, StdError>`
Parses UTF-8 JSON text (`json.parse`, max nesting depth `256`, handles UTF-16 surrogate escapes). Returns `Err(InvalidData)` reporting the byte offset of the first syntax error.
* `text: String` — JSON input string.

#### `encode<T>(value: T) -> Result<Json, StdError>`
Encodes `value` into a `Json` value via reflection (`json.encode`, max depth `256`). Returns `Err(InvalidData)` for non-finite `Float`, `UInt64`, non-`String`-keyed `Map`, or unsupported runtime types.
* `value: T` — Mote value to encode.

#### `to_text<T>(value: T, pretty: Bool = false) -> Result<String, StdError>`
Encodes `value` directly to compact or pretty-printed JSON text (`json.encode`).
* `value: T` — Mote value to encode.
* `pretty: Bool` — `true` for 2-space formatted output, `false` for compact output.

#### `decode<T>(json: Json) -> Result<T, StdError>`
Decodes a `Json` tree into `T` (`json.decode`; free-function wrapper around `json.decode<T>()`).
* `json: Json` — parsed JSON value.

#### `parse_as<T>(text: String) -> Result<T, StdError>`
Parses JSON text and decodes the resulting tree into `T` (`json.decode`).
* `text: String` — JSON input string.

### Traits

* `ToJson` (`json.encode`): declares `fn to_json(self) -> Result<Json, StdError>` with a default body calling `encode(self)`.
* `FromJson` (`json.decode`): declares `fn from_json(json: Json) -> Result<Self, StdError>` with a default body calling `json.decode()`.
