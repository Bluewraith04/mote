# `tile`

Pure-Mote terminal UI framework combining low-level `View`/`Grid` layout diffing, wide-glyph terminal width calculation, declarative `Element` trees, and interactive `App<S>` event loops on top of `term`.

All submodules (`view`, `text`, `grid`, `render`, `run`, `element`, `elements`, `app`) plus `term.Style` are re-exported at root `tile`, **except** `tile.view.Shape` (import `Shape` from `tile.view` when needed).

```mote,ignore
import tile.{ App, vstack, text, button }
let app = App.new(0, (n) => vstack([text("Count: ${n}"), button("+").on_click((var s) => { s += 1 })]))
...
```

## Views & Sizing (`tile.view`, `tile.text`)

* `Length` enum: `Fixed(Int)`, `Fit`, `Flex(Int)`.
* `Slot(length: Length, view: View)` value `struct`; helpers `fixed(cells: Int, view: View) -> Slot`, `fit(view: View) -> Slot`, `flex(weight: Int, view: View) -> Slot`.
* `Shape` enum (`tile.view` only): `Empty`, `Text`, `Fill`, `Column`, `Row`, `Border`, `Pad`.
* `View(shape: Shape, label: String, style: Style, children: List<Slot>, inner: View?, amount: Int, tag: String)` reference `class`:
  * Constructors: `View.empty()`, `View.text(text: String)`, `View.styled(text: String, style: Style)`, `View.fill(glyph: String, style: Style)`, `View.column(slots: List<Slot>)`, `View.row(slots: List<Slot>)`, `View.border(title: String, inner: View)`, `View.pad(cells: Int, inner: View)`.
  * `tagged(self, name: String) -> View` — returns copy tagged for hit-testing/area lookup.
* `text_width(text: String) -> Int` (`tile.text`) — computes terminal display columns (wide characters count as `2`, combining marks as `0`).

---

## Grid, Rendering & Runner (`tile.grid`, `tile.render`, `tile.run`)

### `Cell` & `Grid`
* `Cell(glyph: String, style: Style)` value `struct` (`glyph == ""` for the trailing column of a wide character).
* `Grid(rows: Int, cols: Int)` reference `class`:
  * `Grid.blank(rows: Int, cols: Int) -> Grid` — fills `rows x cols` with unstyled spaces.
  * `cell(self, row: Int, col: Int) -> Cell` / `__getitem__(self, pos: (Int, Int)) -> Cell` — reads cell at `(row, col)`.
  * `put(var self, row: Int, col: Int, glyph: String, style: Style)` / `__setitem__(var self, pos: (Int, Int), cell: Cell)` — writes one cell.
  * `draw(var self, text: String, style: Style, top: Int, left: Int, height: Int, width: Int)` — draws clipped multiline text.
  * `lines(self) -> List<String>` — strips styles into plain row strings.
  * `diff(self, before: Grid?) -> String` — emits minimal ANSI escape update from `before` (or full redraw when `null` or dimensions changed).

### `Area`, `Painted`, `render` & `run`
* `Area(tag: String, row: Int, col: Int, rows: Int, cols: Int)` value `struct`.
* `Painted(grid: Grid, areas: List<Area>)` reference `class`.
* `render(view: View, rows: Int, cols: Int) -> Grid` / `render_areas(view: View, rows: Int, cols: Int) -> Painted` — lays out and paints `view`.
* `Input` enum: `Key(KeyEvent)`, `Mouse(MouseEvent)`, `Tick`, `Resize(Int, Int)`.
* `Next<S>` enum: `Continue(S)`, `Quit(S)`.
* `Options(tick_ms: Int = 0, mouse: Bool = false, rows: Int = 24, cols: Int = 80)` value `struct`.

#### `run<S>(var terminal: Terminal, initial: S, view: fn(S) -> View, update: fn(S, Input) -> Next<S>, options: Options) -> Result<S, StdError>`
Runs the raw alternate-screen event loop on `terminal` and restores/closes `terminal` on exit or error.
* `terminal: Terminal` — target terminal handle (e.g. `Terminal.stdio()` or PTY slave).
* `initial: S` — starting application state.
* `view: fn(S) -> View` — pure render callback.
* `update: fn(S, Input) -> Next<S>` — state transition function.
* `options: Options` — tick timer, mouse tracking, and fallback size.

---

## Declarative Elements & Apps (`tile.element`, `tile.elements`, `tile.app`)

### `Element` & Constructors
* `ElementKind` enum: `Text`, `Row`, `Column`, `Spacer`, `Fill`.
* `Element` reference `class` (`kind`, `label`, `kids`, `style`, `tag`, `wide`, `tall`, `weight`, `padding`, `spacing`, `framed`, `title`, `click`):
  * Copy-modifiers: `pad(cells: Int)`, `gap(cells: Int)`, `width(cells: Int)`, `height(cells: Int)`, `grow()`, `grow_by(weight: Int)`, `border(title: String)`, `fg(color: Color)`, `bg(color: Color)`, `bold()`, `dim()`, `italic()`, `underline()`, `reverse()`, `id(name: String)`.
  * `on_click<S>(self, run: fn(var S) -> Null) -> Element` — attaches left-click handler (faults at dispatch if app state differs from `S`).
* Element builders (`tile.elements`): `text(label: String)`, `button(label: String)` (padded reverse-video), `vstack(kids: List<Element>)`, `hstack(kids: List<Element>)`, `spacer()`, `fill(glyph: String)`.

### `lay_out` & `App<S>`
* `lay_out(root: Element, rows: Int, cols: Int) -> Painted` — renders `Element` tree with tagged `Area`s.
* `App<S>` immutable copy-builder (mouse enabled by default, no timer):
  * `App.new(state: S, view: fn(S) -> Element) -> App<S>`
  * `on_key(self, key: String, run: fn(var S) -> Null) -> App<S>` — matches `KeyEvent.to_string()`.
  * `quit_on(self, key: String) -> App<S>` / `quit_when(self, done: fn(S) -> Bool) -> App<S>`
  * `every(self, ms: Int, run: fn(var S) -> Null) -> App<S>` — periodic tick callback.
  * `mouse(self, on: Bool) -> App<S>` — toggles terminal mouse reporting.
  * `run(self) -> Result<S, StdError>` — runs on `Terminal.stdio()`.
  * `run_on(self, var terminal: Terminal) -> Result<S, StdError>` — runs on `terminal` (such as a `Pty` slave for tests).
