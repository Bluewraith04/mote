# `log`

Structured leveled logging with key-value fields and pluggable sink functions. Pure Mote (`log.level`, `log.record`, and `log.logger`, all re-exported at root `log`).

```mote,ignore
import log.{ Logger, Level }
let l = Logger.to_stderr("api")
l.info("started", [("port", "8080")])
...
```

## Severity & Records

### `Level`
Severity enum (`Eq`, `Ord`, `Display`): `Debug`, `Info`, `Warn`, `Error`.
* `number(self) -> Int` — severity rank (`0` for `Debug` to `3` for `Error`).
* `eq(self, other: Level) -> Bool` / `compare(self, other: Level) -> Int` — level comparison.
* `to_string(self) -> String` — uppercase name (`"DEBUG"`, `"INFO"`, `"WARN"`, `"ERROR"`).

### `Record(level: Level, logger: String, message: String, fields: List<(String, String)>)`
Reference `class` (`log.record`) carrying one structured log event (does not store a timestamp).
* `level: Level` — severity level.
* `logger: String` — logger name (empty string if unnamed).
* `message: String` — log message string.
* `fields: List<(String, String)>` — key-value structured fields.

#### `format(self) -> String`
Formats `LEVEL [logger: ]message key=value...`, quoting empty values or values containing spaces, `=`, or `"`.

---

## `Logger` (`log.logger`)

Leveled logger routing formatted or custom records to a sink (`priv` fields; default floor `Level.Info`).

#### `Logger.new(name: String, sink: fn(Record) -> Null) -> Logger`
Creates a logger at `Level.Info` forwarding matching `Record` values to `sink`.
* `name: String` — logger identifier.
* `sink: fn(Record) -> Null` — callback receiving emitted `Record`s.

#### `Logger.to_stdout(name: String) -> Logger` / `Logger.to_stderr(name: String) -> Logger`
Creates a logger formatting records via `record.format()` to stdout or stderr respectively.
* `name: String` — logger identifier.

### Methods

* `name(self) -> String` — logger name.
* `level(self) -> Level` — current minimum emitted severity level.
* `set_level(var self, level: Level)` — updates the minimum emitted severity level.
* `enabled(self, level: Level) -> Bool` — `true` if `level >= self.level()`.

#### `log(self, level: Level, message: String, fields: List<(String, String)> = [])`
Emits a `Record` to the sink when `enabled(level)` is `true`.
* `level: Level` — event severity.
* `message: String` — event text.
* `fields: List<(String, String)>` — optional structured `key=value` pairs.

#### `debug(self, message: String, fields: List<(String, String)> = [])` / `info(...)` / `warn(...)` / `error(...)`
Shorthands invoking `log` at `Level.Debug`, `Level.Info`, `Level.Warn`, and `Level.Error`.
* `message: String` — log text.
* `fields: List<(String, String)>` — optional structured pairs.
