# `yaml`

Single- and multi-document YAML parsing, serialization, and typed reflection `load`/`dump` bridged through `json.Json`. Backed by a Rust native crate (`mote_std/yaml/rust/`) via `extern "yaml"`.

Submodules `yaml.read` and `yaml.write` are re-exported at root `yaml`.

```mote,ignore
import yaml.{ load, dump }
let cfg = load<Config>(yaml_text)?
...
```

## Reading & Decoding (`yaml.read`)

#### `parse_all(text: String) -> Result<List<Json>, StdError>`
Parses all documents in a YAML stream into a list of `json.Json` values; returns `Err(InvalidData)` on syntax error.
* `text: String` — YAML stream string.

#### `parse(text: String) -> Result<Json, StdError>`
Parses a single YAML document (`Ok(Json.Null)` if empty); returns `Err(InvalidData)` on syntax error or when multiple documents are present.
* `text: String` — YAML document string.

#### `load<T>(text: String) -> Result<T, StdError>`
Parses a single YAML document and decodes it into `T` via `json.decode`.
* `text: String` — YAML document string.

---

## Writing & Encoding (`yaml.write`)

#### `to_text(value: Json) -> Result<String, StdError>`
Serializes a `json.Json` value into YAML text; returns `Err(InvalidData)` on serialization error.
* `value: Json` — value to serialize.

#### `to_text_all(values: List<Json>) -> Result<String, StdError>`
Serializes multiple `json.Json` documents separated by `---\n` (returns `""` for an empty list).
* `values: List<Json>` — document sequence.

#### `dump<T>(value: T) -> Result<String, StdError>`
Encodes `value` with `json.encode` and serializes the resulting JSON value to YAML text.
* `value: T` — Mote value to serialize.
