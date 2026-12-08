# `path`

Pure string-based `/`-separated path manipulation and `Path` value type. Never accesses the filesystem. Pure Mote (`path.parts`, `path.names`, and `path.path`, re-exported at root `path`).

```mote,ignore
import path.{ Path, normalize }
let p = Path.new("/var/log") / "app.log"
...
```

## Path Functions (`path.parts`, `path.names`)

#### `is_absolute(path: String) -> Bool`
Returns `true` if `path` starts with a root prefix (`/` or drive root).
* `path: String` — path string.

#### `join(a: String, b: String) -> String`
Appends `b` beneath `a` with `/`; returns `b` unchanged if `b` is absolute or `a` is empty.
* `a: String` — base path.
* `b: String` — child component or path.

#### `split(path: String) -> List<String>`
Splits `path` into components, placing the root prefix first when absolute.
* `path: String` — path string.

#### `normalize(path: String) -> String`
Strips empty and `.` segments and collapses `..` where possible (empty result normalizes to `"."`).
* `path: String` — path string.

#### `parent(path: String) -> String?`
Returns `path` without its final component, or `null` for root, empty strings, or single relative names.
* `path: String` — path string.

#### `file_name(path: String) -> String?`
Returns the final component of `path`, or `null` for root, empty strings, or trailing `..`.
* `path: String` — path string.

#### `extension(path: String) -> String?`
Returns the substring after the last `.` in `file_name(path)`, or `null` if none, leading-only dot (e.g. `".env"`), or trailing dot.
* `path: String` — path string.

#### `relative_to(path: String, base: String) -> String?`
Computes the relative path from `base` to `path` if `path` lies beneath `base` (`"."` when equal), else returns `null`.
* `path: String` — target path.
* `base: String` — ancestor path.

---

## `Path` (`path.path`)

Value `struct` (`Eq`, `Display`) wrapping a raw path string (`eq` compares normalized paths).

* `Path.new(raw: String) -> Path` — wraps `raw` string.
* `__div__(self, sub: String | Path) -> Path` — `/` operator joining `sub` beneath `self`.
* `eq(self, other: Path) -> Bool` / `__eq__(self, other: Path) -> Bool` — normalized path equality.
* `is_absolute(self) -> Bool`, `normalize(self) -> Path`, `split(self) -> List<String>`, `parent(self) -> Path?`, `file_name(self) -> String?`, `extension(self) -> String?`, `relative_to(self, base: Path) -> Path?`, `to_string(self) -> String`.
