# `signal`

POSIX signal delivery and channel-based signal subscriptions. Backed by native code in `mote_std/signal/lib/` (`extern "signal"`).

Submodules `signal.signal`, `signal.subscription`, and `signal.control` are re-exported at root `signal`.

```mote,ignore
import signal.{ Signal, subscribe }
with sub = subscribe([Signal.Interrupt, Signal.Terminate])? {
    ...
}
```

## Signals (`signal.signal`)

### `Signal`
Supported POSIX signal enum: `Hangup` (`1`), `Interrupt` (`2`), `Quit` (`3`), `User1` (`10`), `User2` (`12`), `Alarm` (`14`), `Terminate` (`15`), `Child` (`17`), `Continue` (`18`), `WindowChange` (`28`).

#### `number(self) -> Int`
Returns the Linux signal number corresponding to `self`.

---

## Subscriptions & Control (`signal.subscription`, `signal.control`)

### `Subscription`
`Closeable` active signal watcher delivering caught signals onto `signals: Receiver<Signal>`.

* `signals: Receiver<Signal>` — channel receiver delivering caught signals.
* `next(self) -> Signal?` — blocks until the next caught signal arrives, returning `null` after `close()` drains pending items.
* `close(self) -> Result<Null, StdError>` — stops watching signals, drains buffered events, and closes `signals`; returns `Err(Other)` on second close.

#### `subscribe(wanted: List<Signal>) -> Result<Subscription, StdError>`
Registers signal handling for every signal in `wanted` and returns a `Subscription`. Returns `Err(InvalidData)` if `wanted` is empty, or OS `Error` on registration failure.
* `wanted: List<Signal>` — non-empty list of signals to intercept.

#### `pid() -> Int`
Returns the current OS process ID.

#### `send(process: Int, signal: Signal) -> Result<Null, StdError>`
Sends `signal` to PID `process` via `kill`; returns `Err(NotFound | PermissionDenied | Other)` on OS failure.
* `process: Int` — target process ID.
* `signal: Signal` — signal to deliver.
