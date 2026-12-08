# `std.io` & `std.time`

Console I/O, program arguments/exit, monotonic instants, durations, and timed parking.

```mote,ignore
import std.io.{ read_line, args }
import std.time.{ Instant, Duration, sleep }
let t0 = Instant.now()
...
```

## `std.io`

`print`, `println`, `eprint`, `eprintln`, and `typeof` are re-exported in `std.prelude`.

#### `print<T>(value: T)`
Writes `value.to_string()` (or structural format for collections/aggregates) to stdout without a trailing newline.
* `value: T` — value to format and write.

#### `println<T>(value: T)`
Writes `value` followed by `\n` to stdout.
* `value: T` — value to format and write.

#### `eprint<T>(value: T)`
Writes `value` to stderr without a trailing newline (not captured by `mote run` output strings).
* `value: T` — value to write to stderr.

#### `eprintln<T>(value: T)`
Writes `value` followed by `\n` to stderr.
* `value: T` — value to write to stderr.

#### `typeof<T>(value: T) -> String`
Returns the runtime type name of `value` (`List<Int>`, `app.main.Point`, or active union/`Any` member name).
* `value: T` — value to inspect.

#### `read_line() -> String?`
Reads one line from stdin with its line ending stripped, blocking the worker thread until available; returns `None` on EOF.

#### `args() -> [String]`
Returns the user CLI arguments passed after `--` to `mote run` or an AOT executable.

#### `exit(code: Int)`
Terminates the process immediately with exit status `code`.
* `code: Int` — OS exit code.

---

## `std.time`

### `Duration(ns: Int)`
Value struct (`Ord`, `Display`, `Debug`, `Eq`, `Clone`) storing a non-negative nanosecond span. Display formats whole units concisely (`1s`, `250ms`, `7us`, `9ns`).

* `ns: Int` — nanosecond count (private field).
* `Duration.from_nanos(n: Int) -> Duration`, `from_micros(n: Int)`, `from_millis(n: Int)`, `from_secs(n: Int)` — construct from unit scale.
* `as_nanos(self) -> Int`, `as_micros(self) -> Int`, `as_millis(self) -> Int`, `as_secs(self) -> Int` — truncate to unit scale.
* `add(self, other: Duration) -> Duration` / `__add__` — add two durations.
* `sub(self, other: Duration) -> Duration` / `__sub__` — saturating subtraction (clamps at `0`).
* `mul(self, times: Int) -> Duration` / `__mul__` / `__rmul__` — scale duration by integer multiplier.
* `__div__(self, by: Int) -> Duration` — divide duration nanoseconds by `by` (faults on `0`).
* `compare(self, other: Duration) -> Int` — ordering comparison (`-1`, `0`, `1`).
* `eq(self, other: Duration) -> Bool` / `__eq__(self, other: Duration) -> Bool`, `clone(self) -> Duration`, `debug(self) -> String`.
* `to_string(self) -> String` — compact unit formatting.

### `Instant(ns: Int)`
Value struct (`Ord`, `Debug`, `Eq`, `Clone`) representing a point on the scheduler/monotonic clock.

* `ns: Int` — nanosecond timestamp (private field).
* `Instant.now() -> Instant` — read current clock timestamp.
* `elapsed(self) -> Duration` — duration between `self` and `Instant.now()`.
* `since(self, earlier: Instant) -> Duration` — span `self - earlier`, clamping to `0` if `earlier > self`.
* `add(self, span: Duration) -> Instant` / `__add__` / `__radd__` — advance instant by `span`.
* `__sub__(self, earlier: Instant) -> Duration` — compute `self.since(earlier)`.
* `compare(self, other: Instant) -> Int` — ordering comparison.
* `eq(self, other: Instant) -> Bool` / `__eq__(self, other: Instant) -> Bool`, `clone(self) -> Instant`, `debug(self) -> String`.

#### `std.time.sleep(span: Duration)`
Parks the current task for `span` rounded up to the next millisecond on the scheduler timer wheel. (Aliased relative to `std.task.sleep(ms)` if both are imported.)
* `span: Duration` — wait duration.
