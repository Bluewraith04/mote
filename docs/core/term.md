# `term`

Terminal raw mode, ANSI screen and SGR color/style escapes, keyboard/mouse input decoding, TTY queries, and pseudo-terminals (`Pty`). Backed by native code in `mote_std/term/lib/` (`extern "term"`).

All submodules (`key`, `mouse`, `event`, `input`, `screen`, `style`, `terminal`, `pty`) are re-exported at root `term`.

```mote,ignore
import term.{ Terminal, Color, paint }
with tty = Terminal.stdio() {
    tty.print(paint("OK").fg(Color.Green).bold())?
    ...
}
```

## Keys, Mouse & Input (`term.key`, `term.mouse`, `term.event`, `term.input`)

* `Key` enum (`Display`): `Char(String)`, `Enter`, `Tab`, `BackTab`, `Backspace`, `Escape`, `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PageUp`, `PageDown`, `Insert`, `Delete`, `Function(Int)`.
* `KeyEvent(key: Key, ctrl: Bool, alt: Bool, shift: Bool)` value `struct` (`Display`, formats e.g. `"Ctrl+Shift+Enter"`).
* `MouseKind` enum (`Display`): `Press`, `Release`, `Drag`, `Move`, `ScrollUp`, `ScrollDown`.
* `MouseEvent(kind: MouseKind, button: Int, row: Int, col: Int, ctrl: Bool, alt: Bool, shift: Bool)` value `struct` (`Display`).
* `Event` enum (`Display`): `Key(KeyEvent)`, `Mouse(MouseEvent)`.

#### `decode_input(bytes: [UInt8]) -> (Event?, Int)`
Decodes the leading escape sequence in `bytes` (`term.input`), returning `(event, bytes_consumed)` (`bytes_consumed == 0` when incomplete; `event == null` when unrecognized).
* `bytes: [UInt8]` — buffered terminal input bytes.

---

## Screen & Styling (`term.screen`, `term.style`)

### ANSI Screen Helpers (`term.screen`)
* `clear_screen() -> String`, `clear_line() -> String` — erase screen+home or current line.
* `move_to(row: Int, col: Int) -> String` — 0-based cursor positioning escape.
* `hide_cursor() -> String`, `show_cursor() -> String` — cursor visibility escapes.
* `enter_alternate_screen() -> String`, `leave_alternate_screen() -> String` — alternate screen buffer escapes.
* `enable_mouse() -> String`, `disable_mouse() -> String` — SGR mouse tracking escapes.

### `Color`, `Style` & `StyledSpan` (`term.style`)
* `Color` enum: `Default`, `Black`, `Red`, `Green`, `Yellow`, `Blue`, `Magenta`, `Cyan`, `White`, `Indexed(Int)`, `Rgb(Int, Int, Int)`.
* Raw SGR helpers: `fg(color: Color) -> String`, `bg(color: Color) -> String`, `bold() -> String`, `dim() -> String`, `italic() -> String`, `underline() -> String`, `reverse() -> String`, `reset_style() -> String`.
* `Style(fg: Color = Color.Default, bg: Color = Color.Default, bold: Bool = false, dim: Bool = false, italic: Bool = false, underline: Bool = false, reverse: Bool = false)` value `struct` (`Eq`):
  * `codes(self) -> String` — reset plus SGR sequence.
  * `__add__(self, overlay: Style) -> Style` — merges non-default colors and ORs flags.
* `StyledSpan(text: String, look: Style)` value `struct` (`Display`):
  * Construct via `paint(text: String) -> StyledSpan` and chain `.fg(color)`, `.bg(color)`, `.bold()`, `.dim()`, `.italic()`, `.underline()`, `.reverse()`.
  * `to_string(self) -> String` — formats `text` wrapped with `look.codes()` and `reset_style()`.

---

## `Terminal` & `Pty` (`term.terminal`, `term.pty`)

### `Size(rows: Int, cols: Int)`
Value `struct` holding terminal dimensions in character cells.

### `Terminal`
`Closeable` terminal controller (`priv` fields; `close()` restores saved termios if `raw()` was called, leaving descriptors open).
* `Terminal.stdio() -> Terminal` — terminal bound to fd `0` and fd `1`.
* `Terminal.on(input: Int, output: Int) -> Terminal` — terminal on explicit descriptors.
* `is_tty(self) -> Bool` — `true` if `input` fd refers to a TTY.
* `size(self) -> Result<Size, StdError>` — reads terminal rows/cols (`Err(Unsupported)` if not a TTY).
* `raw(self) -> Result<Null, StdError>` — enables raw mode idempotently, saving original termios for `close()`.
* `write(self, text: String) -> Result<Null, StdError>` / `print(self, span: StyledSpan) -> Result<Null, StdError>` — writes UTF-8 text or formatted `StyledSpan`.
* `clear(self) -> Result<Null, StdError>`, `goto(self, row: Int, col: Int) -> Result<Null, StdError>`, `cursor(self, visible: Bool) -> Result<Null, StdError>`, `alternate_screen(self, on: Bool) -> Result<Null, StdError>`, `mouse(self, on: Bool) -> Result<Null, StdError>`.
* `read_event(var self, timeout_ms: Int) -> Result<Event?, StdError>` — decodes next `Event` (`timeout_ms < 0` blocks indefinitely; `Ok(null)` on timeout; `Err(Other)` on EOF).
* `close(self) -> Result<Null, StdError>` — restores termios idempotently.

### `Pty`
`Closeable` pseudo-terminal master/slave pair (`priv` handles; `close()` closes both fds idempotently).
* `Pty.open() -> Result<Pty, StdError>` — allocates a new PTY pair.
* `terminal(self) -> Terminal` — returns a `Terminal` attached to the slave descriptor.
* `send(self, text: String) -> Result<Null, StdError>` — writes bytes into the master side.
* `read(self, timeout_ms: Int) -> Result<String, StdError>` — reads slave output up to `timeout_ms` (`Ok("")` on timeout/EOF; `Err(InvalidData)` on invalid UTF-8).
* `resize(self, rows: Int, cols: Int) -> Result<Null, StdError>` — updates PTY window dimensions.
* `close(self) -> Result<Null, StdError>` — closes slave and master descriptors idempotently.
