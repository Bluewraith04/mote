# Concurrency & Synchronization

Mote provides lightweight stackful green tasks (`Task<T>`) scheduled across a lazy work-stealing multi-threaded vthread pool, while keeping `main` permanently on the OS main thread.

## Main-Thread Affinity & Lazy Worker Pool

* `main` always runs directly on the OS main thread and is never moved to or preempted by scheduler workers, so GUI/window libraries and `std.thread.is_main()` remain pinned to the OS main thread across `spawn`, `scope`, `await`, `Channel`, `Mutex`, `sleep`, and `@blocking extern` calls.
* `spawn` and `scope` lazily start the background worker pool on separate OS threads (`BackgroundScheduler`) when first used. Programs that never spawn tasks incur no worker-thread startup or cross-thread GC barrier overhead.

## Tasks (`spawn`, `Task<T>`) & Preemption

* **`spawn { ... }` / `spawn f(args)`**: starts a concurrent task and returns `Task<T>` (covariant in `T`).
* **Cooperative + timed preemption**: safepoint polls in function prologues and loop headers yield CPU time slices after a quantum so CPU-bound loops cannot starve sibling tasks.
* **Methods on `Task<T>`**:
  * `h.await() -> Result<T, StdError>`: parks until completion; returns `Ok(val)`, or `Err(Error(Other, msg))` if the task faulted or was cancelled.
  * `h.await_timeout(ms) -> Result<T, StdError>?`: waits up to `ms` milliseconds; returns `None` on timeout without cancelling the task.
  * `h.cancel()`: requests cooperative cancellation (non-blocking). Cancelled tasks unwind at their next parking operation (`await`, `send`, `recv`, `sleep`), executing enclosing `with` `.close()` handlers and cancelling/awaiting inner `scope` tasks (faulting tasks do NOT unwind `with`).
  * `h.is_ready() -> Bool`: non-blocking completion check.

## Structured Concurrency (`scope { ... }`)

`scope { ... }` waits at its closing brace (and before any `return`, `break`, or `continue` exiting the scope) until every task spawned lexically inside it completes:

```mote,ignore
scope {
    let a = spawn compute(1)
    let b = spawn compute(2)
} // waits for both tasks here
```

* Membership is lexical: a `spawn` inside a closure/lambda is not tied to the outer `scope`. Spawns outside any `scope` are detached (awaited/dropped if main finishes; unhandled detached faults still fail the program on exit).
* **Fault escalation inside `scope`**: if any task inside a `scope` faults and nobody awaits its `Task<T>`:
  * All remaining siblings in that `scope` are cancelled immediately.
  * If the enclosing function returns `Result<_, StdError>`, the closing brace returns `Err(StdError)` (first running outer `with` cleanups).
  * Otherwise, the enclosing task stops with that fault at the scope's end.
* Cancellation does not count as a fault.

## Thread Safety Model & `Send`

Mote forbids unsynchronized shared mutable state across tasks and OS threads. Any value crossing a concurrency boundary—captured by `spawn`, returned from `spawn`, sent on a `Channel<T>`, stored in `Once<T>`, or returned from a `Send` function such as `Mutex.lock`—must be **Sendable**, and mutable `[T]` arrays or `dyn (Trait + Send)` objects are deep-cloned (`detach`) on transfer so tasks never alias mutable heap storage.

### Sendable Types

* **Sendable**: numbers, `Bool`, `Null`, `String`, structs of Sendable fields, immutable `class`es (no `var` fields) with Sendable fields, tuples/unions/optionals/enums/`Result` whose members/payloads are all Sendable, concurrency handles (`Task`, `Sender`, `Receiver`, `Mutex`, `Once`, `AtomicInt`, `AtomicBool`, `PortEnd`), `[T]` and `[T; N]` containing scalar/`String`/nested-plain elements (deep-copied at task/channel boundary), `Send fn(Args) -> Ret` functions/lambdas, `dyn (Trait + Send)`.
* **Not Sendable**: `List`, `Map`, `Set`, `Stream`, `Span`, `MutSpan`, `StrView`, `[T]`/`[T; N]` containing non-plain elements, classes with any `var` field, `Pointer<T>`, `std.mem.Buffer<T>`, non-`Send` function values, unbounded type parameters, `Any`, `dyn Trait` (without `+ Send`).
  * *Off-heap transfer pattern*: raw `Pointer<T>` addresses can be sent across tasks as `UInt64` and reconstructed with `Pointer<T>.from_address(addr)` only when ownership is logically transferred (single writer or disjoint slices, and the owning `Buffer` is kept alive without `close()` until all worker tasks complete).

### `Send` Functions (`Send fn(Args) -> Ret`)

A `Send` function type marks a function or closure that can safely run on another task or inside a `Mutex.lock` critical section:

* **Captures**: a lambda passed as `Send` cannot capture any `var` binding or any non-Sendable `let` binding. Named module-level functions have no captures.
* **Return type**: both lambdas and named functions used in a `Send` slot must have a **Sendable** return type `Ret`.
* **Why `Mutex.lock` requires `Send`**: `m.lock(|var v| ...)` passes a mutable `var T` into the callback and deep-clones the return value **before** releasing the lock. Requiring `Send fn(var T) -> R` ensures references to `T` cannot escape through captured bindings or non-Sendable return values (like `List`, `Buffer`, or a `var` class) and persist after unlock.
* **Fixing `"a Send function cannot return T"`**: return a Sendable value instead—for example, a scalar, `String`, plain `[T]`, or immutable `struct`/`class`—or copy the needed data out of `List`/`Buffer` before returning.

## Channels (`std.sync.Channel<T>`)

* `Channel<T>(capacity)` returns `(Sender<T>, Receiver<T>)`. Capacity `0` creates an unbuffered rendezvous channel.
* `T` must be Sendable and **non-optional** (`Channel<Int?>` is forbidden because `recv()` returns `None` to signal closure).
* **Move semantics**: capturing a `Sender` or `Receiver` in a `spawn` block **moves** ownership into that task; using it afterward (including in the next iteration of a loop) is a compile error unless cloned via `.clone()` before spawning.
* `tx.send(v)` parks if full and faults if closed; `rx.recv()` parks while empty and returns `None` once closed and drained.
* A channel closes automatically once all `Sender`s are closed or their owning tasks exit.
* Non-blocking/timed variants: `tx.try_send(v)`, `rx.try_recv()`, `rx.recv_timeout(ms)`, `rx.is_closed()`. `for x in rx` and `rx.stream()` drain until closure. `std.sync` also provides `merge(rxs)` and `broadcast(rx, n)`.
* **Deadlock detection**: if all runnable tasks block simultaneously on `send`/`recv`/`await` without external ports, the scheduler fails with `Deadlock`.

## `Mutex<T>`, `Once<T>`, Atomics & Time

* **`Mutex<T>`** (universal): `Mutex(val)` deep-clones `val` into private mutex ownership.
  * `m.lock(|v| { ... })`: acquires lock, passes writable `var T` to a `Send` callback, returns deep-cloned result.
  * **Static non-parking rule**: callbacks passed to `Mutex.lock` (and any function transitively called by them, except detached `spawn`) are statically rejected if they can park (`await`, `send`, `recv`, `sleep`, any nested `Mutex` `lock`/`get`/`set`, `Once.get_or_init`, `for` over `Receiver`/`Stream`).
  * Self-reentrant locking faults; a task faulting inside `lock` leaves the mutex poisoned (`Mutex was left locked...` on subsequent lock).
  * `m.get()` / `m.set(v)` read/replace via `deep_clone`.
* **`Once<T>`** (universal): lazy one-time initialization cell `Once<T>()`. `T` cannot contain interior mutability (`List`/`Map`/`Set`/`[T]`/`var class`/functions/`Stream`). `get_or_init(|| ...)` accepts a `Send` initializer that *may* park; faulting leaves `Once` empty for retry; re-entrant access inside its own initializer faults.
* **`AtomicInt` and `AtomicBool`** (universal): lock-free sequentially consistent atomics (`new`, `load`, `store`, `swap`, `compare_exchange`, plus `fetch_add`/`fetch_sub` which fault on `Int` overflow).
* **`std.task` & `std.time`**: `sleep(ms)` / `sleep(Duration)` parks on the cooperative timer wheel (or OS sleep on `main`/`std.thread`). `Instant.now()` reads the monotonic/scheduler clock; `Duration` supports arithmetic and unit conversions. `await_all(tasks)` collects a `List<Result<T, StdError>>`; `with_timeout(ms, || ...)` spawns and cancels on expiry.

## OS Threads (`std.thread`)

Explicit OS threads, separate from `spawn` tasks. The program's main thread keeps its identity, so window and UI libraries can stay on it while work runs on other threads.

* `start<T>(work: Send fn() -> T) -> Thread<T>` — run `work` on a new OS thread.
* `start_with<T>(config: ThreadConfig, work) -> Result<Thread<T>, StdError>` — as `start` with `ThreadConfig { name: String?, stack_size: Int? }`; a non-positive `stack_size` is an `InvalidData` error.
* `Thread<T>.join(self) -> Result<T, StdError>`, `is_finished(self) -> Bool`.
* `scoped(|scope| { ... })` — `scope.start(work)` threads are all joined before `scoped` returns.
* `available_parallelism() -> Int`, `current_id() -> UInt64`, `is_main() -> Bool`, `yield_now()`, `sleep(ms)`.
* `work` and its result follow the Sendable rules above.

## Actor Ownership Pattern

Keep non-Sendable mutable state (`List`, `Map`, `Buffer`) inside a single dedicated owner task reading requests from a `Channel<Req>` carrying a reply `Sender<Resp>`.
