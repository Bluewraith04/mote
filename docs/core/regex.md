# `regex`

Compiled Rust `regex` engine with named and indexed captures, template expansion, splitting, and replacement. Backed by a Rust native crate (`mote_std/regex/rust/`) via `extern "regex"`.

Submodules `regex.span` and `regex.regex` are re-exported at root `regex`.

```mote,ignore
import regex.Regex
with re = Regex.new("([a-z]+)=([0-9]+)")? {
    ...
}
```

## Matches & Captures (`regex.span`, `regex.regex`)

### `Match(start: Int, end: Int, text: String)`
Value `struct` holding a matched UTF-8 byte range and substring.
* `start: Int` — inclusive start byte offset.
* `end: Int` — exclusive end byte offset.
* `text: String` — matched substring.

### `Captures`
Reference `class` holding group matches from one regex match (`priv` fields).
* `len(self) -> Int` — number of capture groups including group `0`.
* `group(self, index: Int) -> Match?` — `Match` for group `index`, or `null` if unmatched or out of bounds.
* `get(self, index: Int) -> String?` — matched text of group `index`, or `null`.
* `named(self, name: String) -> String?` — matched text of named capture group `name`, or `null`.
* `__getitem__(self, key: Int | String) -> String?` — looks up capture text by `Int` index or `String` group name (`caps["id"]`, `caps[1]`).
* `whole(self) -> Match` — full match (`group(0)`).

#### `expand(self, template: String) -> String`
Expands capture references `$1`, `${1}`, `$name`, `${name}` (unmatched groups expand to `""`) and `$$` to literal `$`.
* `template: String` — replacement template string.

---

## `Regex` (`regex.regex`)

`Closeable` compiled regular expression handle (`priv` native handle; call `close()` or wrap in `with`). Every matching method faults if called after `close()`.

#### `Regex.new(pattern: String) -> Result<Regex, StdError>`
Compiles `pattern` using Rust `regex` syntax (linear-time matching; no backreferences or lookaround). Returns `Err(InvalidData)` on invalid pattern syntax.
* `pattern: String` — regular expression pattern.

### Inspection & Matching Methods

* `pattern(self) -> String` — original pattern string.
* `group_names(self) -> List<String>` — group names in order (`""` for unnamed; index `0` is the whole match).
* `is_match(self, text: String) -> Bool` — `true` if `pattern` matches anywhere in `text`.
* `captures_from(self, text: String, start: Int) -> Captures?` — first match with groups starting at or after UTF-8 byte offset `start`.
* `captures(self, text: String) -> Captures?` — first match with groups from byte `0`.
* `find(self, text: String) -> Match?` — first match `Match` span.
* `captures_all(self, text: String) -> List<Captures>` — all non-overlapping matches with groups.
* `find_all(self, text: String) -> List<Match>` — all non-overlapping `Match` spans.

#### `replace(self, text: String, template: String) -> String` / `replace_all(self, text: String, template: String) -> String`
Replaces the first match (`replace`) or every non-overlapping match (`replace_all`) in `text` using `Captures.expand(template)`.
* `text: String` — input string.
* `template: String` — replacement template supporting `$1`, `${name}`, and `$$`.

#### `split(self, text: String) -> List<String>`
Splits `text` around non-overlapping matches (ignoring zero-width matches at string boundaries).
* `text: String` — input string to split.

* `close(self) -> Result<Null, StdError>` — frees compiled native handle; returns `Err(Other)` on second close.
