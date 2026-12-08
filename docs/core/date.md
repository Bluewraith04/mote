# `date`

Proleptic Gregorian calendar dates, naive wall-clock times, naive timestamps, and ISO weekdays. Pure Mote (`date.weekday`, `date.date`, `date.time`, and `date.datetime`, all re-exported at root `date`).

```mote,ignore
import date.{ Date, DateTime }
let d = Date.parse("2026-11-21")?
let next = d + 7
...
```

## `Weekday` (`date.weekday`)

Enum (`Display`) of ISO weekdays: `Monday`, `Tuesday`, `Wednesday`, `Thursday`, `Friday`, `Saturday`, `Sunday`.

* `number(self) -> Int` — ISO weekday index (`1` for `Monday` through `7` for `Sunday`).
* `to_string(self) -> String` — English weekday name (`"Monday"` .. `"Sunday"`).

---

## `Date` (`date.date`)

Value `struct` (`Eq`, `Ord`, `Display`) storing a proleptic Gregorian date (`priv` representation).

#### `Date.new(year: Int, month: Int, day: Int) -> Date?`
Constructs a `Date`, returning `null` if `month` or `day` is invalid for `year`.
* `year: Int` — calendar year.
* `month: Int` — month (`1..=12`).
* `day: Int` — day of month (`1..=days_in_month(year, month)`).

#### `Date.from_days(days: Int) -> Date`
Constructs the date `days` days after `1970-01-01` (day `0`).
* `days: Int` — signed day offset from Unix epoch.

#### `Date.parse(text: String) -> Result<Date, StdError>`
Parses an ISO `YYYY-MM-DD` date string; returns `Err(InvalidData)` on invalid format or out-of-range calendar date.
* `text: String` — date string formatted `YYYY-MM-DD`.

### Date Inspection & Arithmetic

* `year(self) -> Int`, `month(self) -> Int`, `day(self) -> Int` — calendar components (`month` `1..=12`, `day` `1..=31`).
* `days(self) -> Int` — signed days since `1970-01-01`.
* `weekday(self) -> Weekday` — day of the week.
* `add_days(self, count: Int) -> Date` / `__add__(self, days: Int)` / `__radd__(self, days: Int)` — shifts date by signed day count.
* `days_since(self, earlier: Date) -> Int` / `__sub__(self, other: Date) -> Int` — signed day difference `self - earlier`.
* `eq(self, other: Date) -> Bool`, `compare(self, other: Date) -> Int`, `to_string(self) -> String` (`YYYY-MM-DD`).

#### `is_leap_year(year: Int) -> Bool`
Returns `true` if `year` is a proleptic Gregorian leap year.
* `year: Int` — year to test.

#### `days_in_month(year: Int, month: Int) -> Int`
Returns day count in `month` of `year` (returns `31` for month values outside `2`, `4`, `6`, `9`, `11`).
* `year: Int` — calendar year (used for February).
* `month: Int` — month number (`1..=12`).

---

## `TimeOfDay` (`date.time`)

Value `struct` (`Eq`, `Ord`, `Display`) storing wall-clock time without timezone (`priv` representation).

#### `TimeOfDay.new(hour: Int, minute: Int, second: Int) -> TimeOfDay?`
Constructs a `TimeOfDay`, returning `null` if components are outside `0..=23`, `0..=59`, `0..=59`.
* `hour: Int`, `minute: Int`, `second: Int` — wall-clock components.

#### `TimeOfDay.from_seconds(seconds: Int) -> TimeOfDay`
Constructs time `seconds` after midnight, wrapping modulo `86400`.
* `seconds: Int` — second offset.

#### `TimeOfDay.parse(text: String) -> Result<TimeOfDay, StdError>`
Parses `HH:MM:SS`; returns `Err(InvalidData)` on malformed text or out-of-range fields.
* `text: String` — time string formatted `HH:MM:SS`.

* `hour(self) -> Int`, `minute(self) -> Int`, `second(self) -> Int` — component getters.
* `seconds(self) -> Int` — seconds since midnight (`0..=86399`).
* `eq(self, other: TimeOfDay) -> Bool`, `compare(self, other: TimeOfDay) -> Int`, `to_string(self) -> String` (`HH:MM:SS`).

---

## `DateTime` (`date.datetime`)

Value `struct` (`Eq`, `Ord`, `Display`) pairing `Date` and `TimeOfDay` without timezone offset.

#### `DateTime.new(date: Date, time: TimeOfDay) -> DateTime`
Combines `date` and `time`.
* `date: Date` — calendar date.
* `time: TimeOfDay` — time of day.

#### `DateTime.from_seconds(seconds: Int) -> DateTime`
Constructs timestamp `seconds` after `1970-01-01T00:00:00`.
* `seconds: Int` — signed second offset from Unix epoch.

#### `DateTime.parse(text: String) -> Result<DateTime, StdError>`
Parses `YYYY-MM-DDTHH:MM:SS`; returns `Err(InvalidData)` on malformed text or invalid components.
* `text: String` — ISO-like naive timestamp string.

* `date(self) -> Date`, `time(self) -> TimeOfDay` — date and time components.
* `seconds(self) -> Int` — signed seconds since `1970-01-01T00:00:00`.
* `add_seconds(self, count: Int) -> DateTime` / `__add__(self, seconds: Int)` / `__radd__(self, seconds: Int)` — shifts timestamp by signed seconds.
* `__sub__(self, other: DateTime) -> Int` — signed difference `self - other` in seconds.
* `eq(self, other: DateTime) -> Bool`, `compare(self, other: DateTime) -> Int`, `to_string(self) -> String` (`YYYY-MM-DDTHH:MM:SS`).
