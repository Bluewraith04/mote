# `fs`

Filesystem metadata, blocking descriptor-backed `File` I/O, whole-file convenience helpers, and directory operations. Backed by `@blocking` native functions in `mote_std/fs/lib/` (`extern "fs"`).

Submodules `fs.metadata`, `fs.file`, and `fs.dir` (plus `FileKind` and `Metadata`) are re-exported at root `fs`.

```mote,ignore
import fs.{ File, read_string, write_string }
with f = File.open("data.txt")? {
    ...
}
```

## Metadata (`fs.metadata`)

### `FileKind`
Filesystem entry type enum:
* `File` — regular file.
* `Directory` — directory.
* `Symlink` — symbolic link.
* `Other` — socket, FIFO, device, or unknown entry.

### `Metadata(kind: FileKind, size: Int, modified: Int, mode: Int)`
Value `struct` holding filesystem stat fields.
* `kind: FileKind` — entry kind.
* `size: Int` — byte size.
* `modified: Int` — last modification time in nanoseconds since `1970-01-01T00:00:00Z`.
* `mode: Int` — OS permission/mode bits.

* `is_file(self) -> Bool` — `true` if `kind == FileKind.File`.
* `is_dir(self) -> Bool` — `true` if `kind == FileKind.Directory`.
* `is_symlink(self) -> Bool` — `true` if `kind == FileKind.Symlink`.

#### `metadata(path: String) -> Result<Metadata, StdError>`
Queries `Metadata` for `path`, following symbolic links.
* `path: String` — target filesystem path.

#### `link_metadata(path: String) -> Result<Metadata, StdError>`
Queries `Metadata` for `path` without following a trailing symlink (`lstat`).
* `path: String` — target filesystem path.

#### `exists(path: String) -> Bool` / `is_file(path: String) -> Bool` / `is_dir(path: String) -> Bool`
Follows symlinks and returns whether `path` exists, resolves to a regular file, or resolves to a directory.
* `path: String` — target filesystem path.

---

## Files (`fs.file`)

### `Origin`
Seek reference position enum for `File.seek`:
* `Start` — offset relative to byte `0`.
* `Current` — offset relative to the current cursor.
* `End` — offset relative to file end.

### `File`
`Closeable` OS file descriptor wrapper (`priv` handle; does not close automatically on GC drop—close explicitly or with `with`).

* `File.open(path: String) -> Result<File, StdError>` — opens an existing file read-only.
* `File.create(path: String) -> Result<File, StdError>` — creates or truncates a file write-only (mode `0644`).
* `File.create_new(path: String) -> Result<File, StdError>` — atomically creates a new file write-only (mode `0644`); returns `Err(AlreadyExists)` if it exists.
* `File.append(path: String) -> Result<File, StdError>` — opens or creates a file for append writes (mode `0644`).
* `File.stdin() -> Result<File, StdError>` / `File.stdout() -> Result<File, StdError>` / `File.stderr() -> Result<File, StdError>` — wraps standard stream descriptors without closing the underlying OS descriptors on `close()`.

#### `read_into(self, buffer: [UInt8]) -> Result<Int, StdError>`
Reads up to `buffer.len()` bytes into `buffer`, returning bytes read (`0` at EOF).
* `buffer: [UInt8]` — destination byte slice buffer.

#### `read(self, count: Int) -> Result<[UInt8], StdError>`
Reads up to `count` bytes into a new array (empty array at EOF).
* `count: Int` — maximum bytes to read.

#### `read_exact(self, count: Int) -> Result<[UInt8], StdError>`
Reads exactly `count` bytes across short reads, returning `Err(Other)` on premature EOF.
* `count: Int` — exact byte count to read.

#### `read_all(self) -> Result<[UInt8], StdError>` / `read_string(self) -> Result<String, StdError>`
Reads all remaining bytes until EOF; `read_string` returns `Err(InvalidData)` on invalid UTF-8.

#### `write(self, bytes: [UInt8]) -> Result<Null, StdError>` / `write_string(self, text: String) -> Result<Null, StdError>`
Writes all `bytes` or UTF-8 bytes of `text` to the descriptor.
* `bytes: [UInt8]` / `text: String` — payload to write.

#### `seek(self, offset: Int, origin: Origin) -> Result<Int, StdError>`
Moves the file cursor by `offset` relative to `origin` and returns the new offset from start.
* `offset: Int` — signed byte offset.
* `origin: Origin` — `Start`, `Current`, or `End`.

#### `truncate(self, size: Int) -> Result<Null, StdError>`
Resizes the open file to `size` bytes.
* `size: Int` — target byte length.

* `metadata(self) -> Result<Metadata, StdError>` — stats the open descriptor via `fstat`.
* `close(self) -> Result<Null, StdError>` — atomically closes the descriptor; returns `Err(Other)` on second close.

### Whole-File Helpers

Each helper opens, operates, and closes its `File` before returning:
* `read_bytes(path: String) -> Result<[UInt8], StdError>` — reads entire file bytes.
* `read_string(path: String) -> Result<String, StdError>` — reads entire file as UTF-8 (`Err(InvalidData)` if invalid UTF-8).
* `write_bytes(path: String, bytes: [UInt8]) -> Result<Null, StdError>` — creates/truncates `path` and writes `bytes`.
* `write_string(path: String, text: String) -> Result<Null, StdError>` — creates/truncates `path` and writes `text`.
* `append_bytes(path: String, bytes: [UInt8]) -> Result<Null, StdError>` — appends `bytes`, creating `path` if missing.
* `append_string(path: String, text: String) -> Result<Null, StdError>` — appends `text`, creating `path` if missing.

---

## Directories & Path Mutation (`fs.dir`)

#### `list(path: String) -> Result<List<String>, StdError>`
Returns sorted entry names inside `path` excluding `.` and `..`; returns `Err(InvalidData)` if any filename is not valid UTF-8.
* `path: String` — directory path.

#### `create_dir(path: String) -> Result<Null, StdError>` / `create_dir_all(path: String) -> Result<Null, StdError>`
Creates a directory with mode `0755`. `create_dir` requires parent directories to exist; `create_dir_all` creates missing ancestors and succeeds if `path` is already a directory.
* `path: String` — directory path to create.

#### `remove_file(path: String) -> Result<Null, StdError>` / `remove_dir(path: String) -> Result<Null, StdError>` / `remove_all(path: String) -> Result<Null, StdError>`
Unlinks a file/symlink (`remove_file`), removes an empty directory (`remove_dir`), or recursively deletes `path` without following symlinks (`remove_all`).
* `path: String` — target path.

#### `rename(source: String, target: String) -> Result<Null, StdError>`
Renames or moves `source` to `target`.
* `source: String` — existing path.
* `target: String` — destination path.

#### `copy(source: String, target: String) -> Result<Int, StdError>`
Copies file contents from `source` to `target` and returns the byte count written.
* `source: String` — source file path.
* `target: String` — destination file path.

---

## Watching (`fs.watch`)

### `WatchKind`
Filesystem change enum emitted by `Watcher`:
* `Created` — file or symlink appeared.
* `Modified` — entry size, modification time, or `FileKind` changed.
* `Removed` — entry disappeared.

### `WatchEvent(kind: WatchKind, path: String)`
Value `struct` describing a single debounced change.
* `kind: WatchKind` — change category.
* `path: String` — normalized `/` path of the changed entry.

### `Watcher`
`Closeable` polling directory/file watcher (`priv` fields) delivering debounced `WatchEvent` values over a `Receiver<WatchEvent>`.

#### `Watcher.start(roots: List<String>, ignore: List<String> = [".git", "target"], interval_ms: Int = 200, debounce_ms: Int = 100) -> Result<Watcher, StdError>`
Captures an initial baseline snapshot of all `roots` before returning and polls in a background task. Returns `Err(InvalidData)` if `roots` is empty or `Err(NotFound)` if any root does not exist.
* `roots: List<String>` — files or directories to watch.
* `ignore: List<String>` — entry basenames skipped during recursive traversal.
* `interval_ms: Int` — polling interval in ms (minimum `10`).
* `debounce_ms: Int` — quiet window in ms before flushing pending events.

* `events(self) -> Receiver<WatchEvent>` — channel receiver yielding debounced events.
* `next(self) -> WatchEvent?` — blocks until the next event, or `null` once closed.
* `close(self) -> Result<Null, StdError>` — stops the background watcher task and closes the channel (`Err(Other)` on second close).
