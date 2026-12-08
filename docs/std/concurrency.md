# `std.sync`, `std.task`, `std.stream` & `std.port`

Tasks, channels, mutexes, one-time cells, and native-to-Mote ports. `Task`, `Channel`, `Sender`, `Receiver`, `Mutex`, `Once`, `Stream`, and `PortEnd` are available everywhere without imports; helper functions live in `std.sync`, `std.task`, and `std.port`.

```mote,ignore
import std.sync.Channel
import std.task.sleep
let (tx, rx) = Channel<Int>(4)
...
```

## Channels & Sync Primitives (`std.sync`)

### `Channel<T>`
Factory struct for bounded or rendezvous MPMC channels. `T` must be Sendable and non-optional.

#### `Channel.new<T>(buffer: Int) -> (Sender<T>, Receiver<T>)` / `Channel<T>(buffer)`
Creates a connected channel pair; `buffer == 0` creates a rendezvous channel. Faults if `buffer < 0`.
* `buffer: Int` — queue capacity (`>= 0`).

### `Sender<T>`
* `send(self, value: T)` — sends `value` (deep-copied for arrays), parking while buffer is full; faults if channel is closed.
* `try_send(self, value: T) -> Bool` — non-blocking send; returns `false` if full or closed.
* `close(self)` — closes this sender handle (channel closes once all `Sender`s close/exit).
* `clone(self) -> Sender<T>` — duplicates sender handle referencing the same channel.

### `Receiver<T>`
* `recv(self) -> T?` — parks while empty and returns `Some(val)`, or `None` once closed and drained.
* `recv_timeout(self, ms: Int) -> T?` — waits up to `ms` ms; returns `None` on timeout or closed channel (`is_closed()` distinguishes).
* `try_recv(self) -> T?` — non-blocking pop (`None` if empty or closed).
* `is_closed(self) -> Bool` — `true` once channel is closed and drained.
* `close(self)` — closes receiver side immediately.
* `clone(self) -> Receiver<T>` — duplicates receiver handle.
* `stream(self) -> Stream<T>` — yields incoming messages until closure.

### `Mutex<T>`
Mutual-exclusion cell owning a `deep_clone` of `T`. Always Sendable (`T` cannot hold functions or `Stream`).

* `Mutex.new<T>(value: T) -> Mutex<T>` / `Mutex(value)` — creates mutex holding `deep_clone(value)`.
* `lock<R>(self, work: Send fn(var T) -> R) -> R` — acquires exclusive access, passes writable `var T` to a non-parking `Send` closure, deep-clones `result` before unlocking, and returns the copy. Faults on re-entrancy or prior lock poisoning.
* `get(self) -> T` — returns `deep_clone` snapshot under lock.
* `set(self, value: T)` — replaces stored value with `deep_clone(value)` under lock.

### `Once<T>`
Lazy one-time initialization cell. `T` must contain no interior mutability (`List`/`Map`/`Set`/`[T]`/`var class`/functions/`Stream`).

* `Once.new<T>() -> Once<T>` / `Once<T>()` — creates an empty cell.
* `get_or_init(self, init: Send fn() -> T) -> T` — computes and stores `init()` on first call (parking allowed); returns cached value to all callers. Faults on re-entrant use inside `init`.

### `std.sync` Functions

#### `merge<T>(rxs: List<Receiver<T>>) -> Receiver<T>`
Spawns forwarders fanning messages from every receiver in `rxs` into a single output `Receiver<T>` that closes when all inputs close.
* `rxs: List<Receiver<T>>` — source receivers.

#### `broadcast<T>(rx: Receiver<T>, n: Int) -> List<Receiver<T>>`
Fans every message received from `rx` out to `n` independent `Receiver<T>` subscribers.
* `rx: Receiver<T>` — source receiver consumed by broadcast task.
* `n: Int` — number of subscriber receivers.

---

## Tasks (`std.task`)

### `Task<T>`
Covariant handle to a task spawned via `spawn { ... }`.

* `await(self) -> Result<T, StdError>` — parks until completion (`Ok(val)` or `Err(error)` on fault/cancel).
* `await_timeout(self, ms: Int) -> Result<T, StdError>?` — waits up to `ms` ms; returns `None` on timeout without cancelling.
* `cancel(self)` — requests cooperative cancellation at the task's next park point; never blocks caller.
* `is_ready(self) -> Bool` — returns `true` once task has finished or cancelled.

#### `sleep(ms: Int)`
Parks the calling task for `ms` milliseconds on the scheduler timer wheel.
* `ms: Int` — sleep duration in milliseconds.

#### `await_all<T>(tasks: List<Task<T>>) -> List<Result<T, StdError>>`
Awaits every task in `tasks` sequentially in list order and returns their results.
* `tasks: List<Task<T>>` — list of task handles to await.

#### `with_timeout<T>(ms: Int, work: Send fn() -> T) -> Result<T, StdError>?`
Spawns `work`, awaits up to `ms` ms, cancels `work` on timeout returning `None`, or returns `Some(result)`.
* `ms: Int` — timeout duration in milliseconds.
* `work: Send fn() -> T` — Sendable zero-arg closure to run concurrently.

---

## Streams (`std.stream`)

`Stream<T>` methods (`next(var self) -> T?` and `collect(var self) -> List<T>`) are implemented in `std.collections`; `std.stream` is a marker module keeping the namespace valid.

---

## Ports (`std.port`)

### `PortMode`
Enum configuring native push backpressure behavior:
* `Queue(Int)` — FIFO queue holding up to `n` buffered `[UInt8]` payloads.
* `Latest` — single-slot buffer retaining only the newest unread message.

### `Port`
#### `Port.open(mode: PortMode) -> (PortEnd, Receiver<[UInt8]>)`
Opens a native-to-Mote byte-array channel returning a C-ABI `PortEnd` (`MotePort *`) and a Mote `Receiver<[UInt8]>`.
* `mode: PortMode` — buffering discipline (`PortMode.Queue(n)` or `PortMode.Latest`).
