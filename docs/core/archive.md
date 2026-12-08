# `archive`

Tar, gzipped tar, and Zip archive reading, writing, directory packing, and directory extraction. Uses a Rust native crate (`mote_std/archive/rust/`) via `extern "archive"` and imports `compress`, `fs`, and `path`.

Submodules `archive.entry`, `archive.codec`, and `archive.directory` are re-exported at the `archive` package root.

```mote,ignore
import archive.{ Format, Entry, read, write }
let bytes = write(Format.Zip, [Entry.file("hello.txt", "hi".bytes())])?
...
```

## Types

### `Format`
Archive container format enum (`archive.entry`):
* `Tar` — uncompressed POSIX/USTAR tar archive.
* `TarGz` — gzip-compressed tar archive.
* `Zip` — Zip archive.

### `EntryKind`
Archive member kind enum (`archive.entry`):
* `File` — regular file.
* `Directory` — directory entry.
* `Symlink` — symbolic link targeting another path.
* `Hardlink` — hard link targeting another archive member.

### `Entry(path: String, kind: EntryKind, mode: Int, mtime: Int, target: String, data: [UInt8])`
Reference `class` (`archive.entry`) representing one archive member. Construct directly with `Entry { ... }` or via `Entry.file`, `Entry.directory`, or `Entry.symlink`.
* `path: String` — archive-relative path.
* `kind: EntryKind` — member kind.
* `mode: Int` — Unix permission bits.
* `mtime: Int` — modification timestamp in seconds since `1970-01-01T00:00:00Z`.
* `target: String` — link target path (empty string for non-links).
* `data: [UInt8]` — file payload bytes (empty for non-files).

#### `Entry.file(path: String, data: [UInt8]) -> Entry`
Creates a `File` entry with mode `0644` (`420`) and `mtime` `0`.
* `path: String` — archive member path.
* `data: [UInt8]` — file contents.

#### `Entry.directory(path: String) -> Entry`
Creates a `Directory` entry with mode `0755` (`493`) and `mtime` `0`.
* `path: String` — directory path inside the archive.

#### `Entry.symlink(path: String, target: String) -> Entry`
Creates a `Symlink` entry with mode `0777` (`511`) and `mtime` `0`.
* `path: String` — symlink path inside the archive.
* `target: String` — symlink target string.

#### `with_mode(self, mode: Int) -> Entry`
Returns a copy of `self` with updated permission bits.
* `mode: Int` — Unix mode bits.

#### `with_mtime(self, mtime: Int) -> Entry`
Returns a copy of `self` with updated modification timestamp.
* `mtime: Int` — seconds since Unix epoch.

#### `text(self) -> String?`
Decodes `self.data` as UTF-8, returning `null` if invalid UTF-8.

---

## Codec & Directory Functions

#### `read(format: Format, bytes: [UInt8], limit: Int = -1) -> Result<List<Entry>, StdError>`
Decodes all archive entries in order (`archive.codec`). Returns `Err(InvalidData)` on malformed archives or when unpacked content exceeds `limit`.
* `format: Format` — container format (`Tar`, `TarGz`, or `Zip`).
* `bytes: [UInt8]` — raw archive bytes.
* `limit: Int` — maximum decoded payload bytes (unpacked tar limit for `TarGz`, or `-1` for unlimited).

#### `write(format: Format, entries: List<Entry>) -> Result<[UInt8], StdError>`
Encodes `entries` into archive bytes (`archive.codec`). Returns `Err(InvalidData)` on invalid paths, non-symlink links in `Zip`, or compression failure.
* `format: Format` — target container format.
* `entries: List<Entry>` — entries to encode in order.

#### `extract(format: Format, bytes: [UInt8], directory: String, limit: Int = -1) -> Result<Int, StdError>`
Extracts files and directories from `bytes` under `directory` and returns the written file count (`archive.directory`). Skips links, ignores `mode`/`mtime`, and returns `Err(InvalidData)` if any entry path starts with `/` or contains `..`.
* `format: Format` — container format.
* `bytes: [UInt8]` — raw archive bytes.
* `directory: String` — destination root directory.
* `limit: Int` — maximum extracted byte limit (`-1` for unlimited).

#### `pack(format: Format, directory: String) -> Result<[UInt8], StdError>`
Recursively packs regular files and directories under `directory` into archive bytes with sorted relative paths (`archive.directory`), omitting symlinks and special files.
* `format: Format` — target container format.
* `directory: String` — source directory to archive.
