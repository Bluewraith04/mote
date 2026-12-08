# `pane`

Cross-platform desktop GUI engine backed by SDL3, SDL3_ttf, and Clay (`mote_std/pane/lib/`, `extern "pane"`). Provides typed `Element` trees, direct flat-buffer layout calculation (`lay_out`), a unified MVU application loop (`App<S, M>` and `simple_app<S>`), channel `Waker` wakeups, headless testing windows, and native file dialogs.

All submodules (`theme`, `element`, `elements`, `event`, `layout`, `window`, `app`, `dialog`) are re-exported at root `pane`.

```mote,ignore
import pane.{ App, vstack, h1, button }

enum Msg { Inc }

let app = App.new(
    "Counter",
    0,
    |n| vstack([h1("${n}"), button("+").on_click(Msg.Inc)]),
    |var n, msg| {
        match msg { Inc => { n += 1 } }
        return true
    }
)
```

## Theme (`pane.theme`)

* `Font` enum: `Sans`, `Bold`, `Serif`, `Mono` — embedded DejaVu typeface choices.
* Colour RGBA constants (`Int`, `0xRRGGBBAA`): `ACCENT` (`0x2563ebff`), `INK` (`0x111827ff`), `MUTED` (`0x6b7280ff`), `SURFACE` (`0xf3f4f6ff`), `LINE` (`0xd1d5dbff`), `WHITE` (`0xffffffff`), `GOOD` (`0x16a34aff`), `BAD` (`0xdc2626ff`).

#### `space(steps: Int) -> Int` / `type_size(step: Int) -> Int`
`space` returns `steps * 4` pixels; `type_size` returns modular font pixel height starting at `16` px scaled by `1.25^step`.
* `steps: Int` / `step: Int` — spacing multiplier or typography scale step.

---

## Declarative Elements (`pane.element`, `pane.elements`)

### `ElementKind`, `ClickHandler` & `Style`
* `ElementKind` enum: `Text`, `Row`, `Column`, `Box`, `Spacer`.
* `ClickHandler` enum: `Msg(Any)`, `Action(fn(Any) -> Any)`, `Tap(fn() -> Null)`.
* `Style` value `struct` holding typed layout and paint fields (`width_kind`, `width_val`, `height_kind`, `height_val`, `pad_left`, `pad_top`, `pad_right`, `pad_bottom`, `gap`, `align_x`, `align_y`, `bg`, `text_color`, `radius`, `border_width`, `border_color`, `font_size`, `font_id`, `wrap_none`, `line_height`, `clips`).

### `Element(kind: ElementKind, label: String, kids: List<Element>, style: Style, id_name: String, grows: Bool, outer: Int, click: ClickHandler?, error: String)`
Reference `class` describing a layout node. Every chainable modifier returns a modified copy (`bg`, `color`, and `border` accept `0xRRGGBBAA` integers or CSS colour strings).
* `pad(self, px: Int) -> Element`, `pad_xy(self, across: Int, down: Int) -> Element`, `pad_edges(self, left: Int, top: Int, right: Int, bottom: Int) -> Element` — inner padding in pixels.
* `margin(self, px: Int) -> Element` — outer margin in pixels (clicks inside margin miss).
* `gap(self, px: Int) -> Element` — pixel spacing between children.
* `width(self, px: Int) -> Element`, `height(self, px: Int) -> Element`, `width_pct(self, pct: Int) -> Element`, `height_pct(self, pct: Int) -> Element` — fixed pixel or `0..100` percentage dimensions.
* `grow(self) -> Element` — expands to fill remaining space along parent axis (both axes at root).
* `bg(self, color: Int | String) -> Element`, `color(self, color: Int | String) -> Element`, `radius(self, px: Int) -> Element`, `border(self, px: Int, color: Int | String) -> Element` — box paint and inherited text color.
* `size(self, px: Int) -> Element`, `font(self, face: Font) -> Element`, `bold(self) -> Element`, `serif(self) -> Element`, `mono(self) -> Element`, `line_height(self, px: Int) -> Element` — typography attributes.
* `wrap(self, mode: String) -> Element` (`"words"` or `"none"`), `nowrap(self) -> Element`, `clip(self) -> Element`.
* `align_x(self, align: String) -> Element` (`"left"`, `"center"`, `"right"`), `align_y(self, align: String) -> Element` (`"top"`, `"middle"`, `"bottom"`), `center(self) -> Element`, `middle(self) -> Element`, `left(self) -> Element`, `right(self) -> Element`, `top(self) -> Element`, `bottom(self) -> Element`.
* `id(self, name: String) -> Element` — assigns layout `Area` identifier.
* `on_click<M>(self, msg: M) -> Element` — emits typed message `msg` to `App.update` when clicked.
* `on_action<S>(self, run: fn(var S) -> Null) -> Element` — attaches stateful click callback (for `simple_app`).
* `on_tap(self, run: fn() -> Null) -> Element` — attaches zero-argument click handler.

### Constructors (`pane.elements`)
* `text(label: String) -> Element` (`16` px text), `h1(label: String)` (`28` px bold), `h2(label: String)` (`24` px bold), `h3(label: String)` (`20` px bold), `h4(label: String)` (`18` px bold).
* `button(label: String) -> Element` — accent-coloured padded rounded box with centered white text.
* `vstack(kids: List<Element>) -> Element` — vertical column with `8` px gap.
* `hstack(kids: List<Element>) -> Element` — horizontal row with `8` px gap and vertical centering.
* `box(kids: List<Element>) -> Element` — plain row container.
* `spacer() -> Element` — expanding empty spacer.

---

## Events & Layout (`pane.event`, `pane.layout`)

### `Event` & Key Constants
* `Event` enum: `Click(String?, Int, Int, Int)`, `Key(Int)`, `KeyDown(Int, Bool)` (key code, `is_repeat`), `KeyUp(Int)`, `Text(Int)`, `Wheel(Int, Int, Int, Int)`, `MouseMove(Int, Int, Int, Int)` (`x, y, dx*100, dy*100`), `Release(Int, Int, Int)` (`x, y, button`), `Resized(Int, Int)`, `Close`, `Wake`.
* Key constants (`Int`): `KEY_SPACE` (`32`), `KEY_ESCAPE` (`256`), `KEY_ENTER` (`257`), `KEY_TAB` (`258`), `KEY_BACKSPACE` (`259`), `KEY_RIGHT` (`262`), `KEY_LEFT` (`263`), `KEY_DOWN` (`264`), `KEY_UP` (`265`), `KEY_LSHIFT` (`340`), `KEY_LCTRL` (`341`), `KEY_LALT` (`342`), `KEY_RSHIFT` (`344`), `KEY_RCTRL` (`345`), `KEY_RALT` (`346`).

### `DrawKind`, `Draw`, `Area`, `Layout` & `BuiltLayout`
* `DrawKind` enum: `Rect`, `Text`, `Border`, `Clip`, `Unclip`.
* `Draw(kind: DrawKind, x: Int, y: Int, w: Int, h: Int, color: Int, radius: Int, border: Int, text: String, size: Int, font: Font)` value `struct`.
* `Area(id: String, x: Int, y: Int, w: Int, h: Int, handler: Int)` value `struct` recording a tagged or clickable element's bounding box.
* `Layout(width: Int, height: Int, areas: List<Area>)` reference `class`:
  * `paint(self, handle: Int)` — renders draw list to OS window handle.
  * `draws(self) -> List<Draw>` — materializes draw commands on demand.
  * `area(self, id: String) -> Area?` — looks up `Area` by `id`.
  * `at(self, x: Int, y: Int) -> String?` — returns topmost (last in document order) `id` containing `(x, y)`.
  * `handler_at(self, x: Int, y: Int) -> Int` — returns topmost 1-based handler index at `(x, y)`, or `0`.
* `BuiltLayout(layout: Layout, handlers: List<ClickHandler>)` reference `class`.

#### `lay_out(root: Element, width: Int, height: Int) -> Result<Layout, StdError>`
Computes layout for an `Element` tree into `width` x `height`; returns `Err(InvalidData)` on invalid modifiers or duplicate `id`s.
* `root: Element` — root element node.
* `width: Int`, `height: Int` — viewport dimensions in pixels.

#### `lay_out_with_handlers(root: Element, width: Int, height: Int) -> Result<BuiltLayout, StdError>`
Same as `lay_out`, also returning the indexed `ClickHandler` table.

---

## Windows, Apps & Dialogs (`pane.window`, `pane.app`, `pane.dialog`)

### `Waker`, `NativeHandle` & `Window(width: Int, height: Int, last: Layout?, frames: List<Layout>)`
* `NATIVE_WIN32` (`1`), `NATIVE_X11` (`2`), `NATIVE_WAYLAND` (`3`) — OS window handle kind constants.
* `NativeHandle(kind: Int, display: Int, window: Int, pixel_width: Int, pixel_height: Int)` value `struct` for GPU surface creation (`prism.Device.surface`).
* `Waker` immutable Sendable `class`: `wake(self) -> Bool` pushes `Event.Wake` into the window's port.
* `Window` reference `class` managing an OS or headless window (`close()` is idempotent; does not implement `Closeable`):
  * `Window.open(width: Int, height: Int, title: String) -> Result<Window, StdError>` — opens an OS window (one live window at a time; `Err(Other)` on failure).
  * `Window.open_raw(width: Int, height: Int, title: String) -> Result<Window, StdError>` — opens an OS window without an SDL 2D renderer, for external GPU swapchain rendering (`prism.Surface`).
  * `Window.headless(width: Int, height: Int) -> Window` — creates an offscreen test window storing rendered layouts in `frames` and accepting injected events.
  * `native_handle(self) -> NativeHandle?` — returns the native OS handle and framebuffer pixel size (`null` for headless or closed windows).
  * `waker(self) -> Waker` — returns a Sendable waker for this window.
  * `inject(self, event: Event) -> Bool` — queues a synthetic event (`false` if closed or queue full).
  * `present(var self, shown: Layout)` — paints `shown` or pushes it to `frames` and updates `last`.
  * `next(var self) -> Event?` — waits (OS) or polls (headless) for the next event, updating `width`/`height` on `Resized`; returns `null` when closed or when a headless queue is empty.
  * `poll(var self) -> Event?` — non-blocking event drain (always `try_recv()`), updating `width`/`height` on `Resized`; returns `null` when none is pending or closed.
  * `set_relative_mouse(var self, on: Bool) -> Bool` — captures the cursor and reports relative `MouseMove` deltas (hides cursor while enabled; `false` on headless/closed windows).
  * `close(var self)` — closes window handle if open.

### `App<S, M>` & `simple_app<S>`
Immutable copy-builder running a typed MVU application (`800` x `600` default):
* `App.new(title: String, state: S, view: fn(S) -> Element, update: fn(var S, M) -> Bool) -> App<S, M>` — creates MVU app builder.
* `simple_app<S>(title: String, state: S, view: fn(S) -> Element) -> App<S, Null>` — creates app without a message enum (using `on_action` / `on_tap`).
* `size(self, width: Int, height: Int) -> App<S, M>` — sets window dimensions.
* `on_key(self, code: Int, run: fn(var S) -> Null) -> App<S, M>` — attaches key handler.
* `on_event(self, run: fn(var S, Event) -> Bool) -> App<S, M>` — attaches raw event hook (return `false` to exit).
* `poll(self, source: fn() -> M?) -> App<S, M>` — registers non-blocking message poller drained after events / `Wake`.
* `quit_on(self, code: Int) -> App<S, M>` — exits loop when key `code` is pressed.
* `quit_when(self, done: fn(S) -> Bool) -> App<S, M>` — exits after any event when `done(state)` returns `true`.
* `run(self) -> Result<S, StdError>` — opens an OS window, runs until exit, closes window, and returns final state.
* `run_in(self, var window: Window) -> Result<S, StdError>` — runs in an existing/headless `Window` until exit or injected event exhaustion.

### Dialogs (`pane.dialog`)
#### `open_file_dialog(title: String, filter_ext: String) -> String?` / `save_file_dialog(title: String, filter_ext: String, default_name: String) -> String?`
Opens a blocking native file picker returning the chosen path, or `null` if cancelled or unsupported.
* `title: String` — dialog window title.
* `filter_ext: String` — extension filter without leading dot (or `""`).
* `default_name: String` — suggested filename for `save_file_dialog`.
