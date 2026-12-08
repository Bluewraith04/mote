# `process`

Child process configuration, synchronous execution, stdio piping, OS signaling, and exit inspection. Backed by native code in `mote_std/process/lib/` (`extern "process"`).

Submodules `process.stdio`, `process.status`, and `process.command` are re-exported at root `process`.

```mote,ignore
import process.{ command, Stdio }
let out = command("ls").arg("-la").output()?
...
```

## Streams & Status (`process.stdio`, `process.status`)

### `Stdio`
Child stream redirection enum:
* `Inherit` — share parent file descriptor.
* `Piped` — connect a pipe to the child stream.
* `Null` — redirect to `/dev/null` (null device).
* `Merged` — redirect `stderr` into `stdout` (`Merged` is valid only for `stderr`).

### `Status(raw: Int)`
Value `struct` wrapping a raw wait status.
* `raw: Int` — raw status integer (`< 256` exit code; `>= 256` signal `raw - 256`).
* `code(self) -> Int?` — exit status code if normal exit, else `null`.
* `signal(self) -> Int?` — terminating signal number if signaled, else `null`.
* `success(self) -> Bool` — `true` when `raw == 0`.
* `to_string(self) -> String` — `"exit code N"` or `"signal N"`.

### `Output(status: Status, stdout: [UInt8], stderr: [UInt8])`
Reference `class` holding captured child output.
* `status: Status` — child termination status.
* `stdout: [UInt8]` — captured standard output bytes.
* `stderr: [UInt8]` — captured standard error bytes.
* `stdout_string(self) -> String?` / `stderr_string(self) -> String?` — UTF-8 decoded stream text, or `null` if invalid UTF-8.

---

## Commands & Running Children (`process.command`)

#### `command(program: String) -> Command`
Creates a `Command` targeting executable `program` with inherited streams and no arguments.
* `program: String` — executable name or path.

### `Command(program: String, args: List<String>, env: List<(String, String)>, clear_env: Bool, cwd: String, stdin: Stdio, stdout: Stdio, stderr: Stdio)`
Reference `class` whose builder methods each return a modified copy:
* `arg(self, argument: String) -> Command`, `with_args(self, more: List<String>) -> Command` — appends argument(s).
* `set_env(self, name: String, value: String) -> Command` — sets/overrides environment variable in child.
* `without_inherited_env(self) -> Command` — clears inherited parent environment variables.
* `in_dir(self, cwd: String) -> Command` — sets working directory for child.
* `with_stdin(self, stdin: Stdio) -> Command`, `with_stdout(self, stdout: Stdio) -> Command`, `with_stderr(self, stderr: Stdio) -> Command` — configures stream redirection.

#### `start(self) -> Result<Child, StdError>`
Spawns the child process and returns a live `Child` handle. Returns `Err(InvalidData)` if `stdin`/`stdout` uses `Merged` or `program` is empty or contains NUL, or `NotFound`/`PermissionDenied`/`Other` from OS spawn failure.

#### `status(self) -> Result<Status, StdError>`
Starts the process, waits for exit, closes descriptors, and returns `Status`.

#### `output(self) -> Result<Output, StdError>` / `output_with(self, input: [UInt8]) -> Result<Output, StdError>`
Runs with piped streams, feeds `input` (or empty bytes) concurrently into stdin before closing it, collects `stdout`/`stderr`, waits for exit, and returns `Output`.
* `input: [UInt8]` — bytes written to child stdin for `output_with`.

### `Child`
`Closeable` running process handle (`priv` fields; `close()` closes open pipe descriptors idempotently without waiting).
* `id(self) -> Int` — OS process ID (PID).
* `write(self, bytes: [UInt8]) -> Result<Null, StdError>` / `write_string(self, text: String) -> Result<Null, StdError>` — writes to stdin pipe (`Err(InvalidData)` if not piped or closed).
* `close_stdin(self) -> Result<Null, StdError>` — closes stdin pipe sending EOF (`Err(InvalidData)` if closed/not piped).
* `read(self, count: Int) -> Result<[UInt8], StdError>` / `read_stderr(self, count: Int) -> Result<[UInt8], StdError>` — reads up to `count` bytes from stdout or stderr pipe (empty on EOF).
* `read_all(self) -> Result<[UInt8], StdError>` / `read_all_stderr(self) -> Result<[UInt8], StdError>` — reads until pipe EOF.
* `wait(self) -> Result<Status, StdError>` — waits until child exits and caches `Status`.
* `try_wait(self) -> Result<Status?, StdError>` — non-blocking poll returning `Ok(null)` while still running.
* `signal(self, number: Int) -> Result<Null, StdError>` / `kill(self) -> Result<Null, StdError>` — sends OS signal `number` (or `SIGKILL` `9`) unless already waited.
* `close(self) -> Result<Null, StdError>` — closes open pipe descriptors idempotently without reaping the process.
