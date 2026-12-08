# FFI, Native Linking & Ports

Mote interfaces directly with C-ABI shared and static libraries via `extern "lib" { ... }` blocks and asynchronous `Port` channels.

## `extern` Declarations

```mote,ignore
extern "sqlite3" {
    pub fn sqlite3_open(path: String, var db: Pointer<Db>?) -> Int32
    @blocking
    pub fn sqlite3_step(stmt: Pointer<Stmt>) -> Int32
}
```

* Library names allow letters, digits, `_`, `-`, `.`, and `+`; path separators inside `"lib"` are compile-time errors.
* Declarations inside `extern` cannot have Mote bodies, cannot declare generic or variadic parameters, and cannot be methods.
* **Dead-code pruning**: an `extern` function never called (directly or through a function reference from reachable code/globals/top-level statements) is never linked and triggers no missing-library or missing-symbol error.
* **`@blocking`**: marks an `extern` function that may block or perform slow syscalls; at runtime the call executes on a dedicated blocking helper thread so other vthreads continue scheduling. Non-`@blocking` functions run directly on the calling worker thread.

## Library Resolution & AOT Linking

Search order for a declared library `<name>` (`<triple>` is `x86_64-linux` on Linux or `x86_64-windows` on Windows; `<shared>` is `lib<name>.so` on Linux or `<name>.dll` on Windows):

1. `<declaring_package>/lib/<triple>/<shared>`
2. Other packages in reverse topological order (root package back to `std`) under `lib/<triple>/<shared>`
3. System dynamic loader fallback (`dlopen` / `LoadLibrary` by system name)

If two packages resolve the same library name to different files on disk, compilation reports an error at the second declaration.

### `mote build` (AOT Static vs Dynamic Linking)

* **Static archive linking**: if a static archive (`lib<name>.a` on Linux, `<name>.lib` on Windows) sits beside the resolved `<shared>` library in `lib/<triple>/`, `mote build` links the archive statically into the executable (archives on Linux must be position-independent; symbols bind directly in native slots without runtime `dlopen`).
* **Bundled shared libraries**: if no archive exists beside `<shared>`, `mote build` and `mote install` copy `<shared>` into a `lib/` directory alongside the generated executable, which loads that local copy before system paths at startup.
* **Initialization hook (`mote_init`)**: before `main` executes, the runtime calls `void mote_init(const MoteHost *)` for dynamically loaded libraries if exported, or `void mote_init_<name>(const MoteHost *)` (non-alphanumeric characters normalized to `_`) as a weak/alternatename symbol for statically linked archives.

## Mote-to-C ABI Type Mapping

* `Int8`/`Int16`/`Int32`/`Int` <-> `int8_t`/`int16_t`/`int32_t`/`int64_t` (narrow integers passed sign-extended).
* `UInt8`/`UInt16`/`UInt32`/`UInt64` <-> `uint8_t`/`uint16_t`/`uint32_t`/`uint64_t` (narrow integers passed zero-extended).
* `Float32`, `Float` <-> `float`, `double`.
* `Bool` <-> `uint8_t` (`0` / nonzero on return).
* `Null` result -> `void` (`Null` parameters are disallowed).
* `String` parameter -> temporary NUL-terminated `const char *` copied for the duration of the call and freed automatically upon return.
* `String` result -> C `const char *` copied out into a new GC `String` without freeing the C pointer (`NULL` yields `""`).
* `[Scalar]` / `[Scalar; N]` parameter -> expands into two consecutive C arguments: `(const ElemType *ptr, int64_t len)` (array parameters only; cannot be returned). Since Mote's Immix GC is non-moving, the backing data pointer stays valid during non-parking calls.
* `Pointer<T>` <-> `T *` (`NULL` returned into non-optional `Pointer<T>` faults with `NullPointer`).
* `Pointer<T>?` <-> nullable `T *` (`None` passes `NULL`, `NULL` returns `None`).
* `var p: Scalar | Bool | Pointer<T> | Pointer<T>?` parameter -> passes C pointer to a scratch cell (`T *`), writing the final value back to the caller variable upon return (`var` strings and arrays are disallowed).
* `PortEnd` parameter -> `MotePort *` handle (parameter only).
* `@repr(C)` struct: `var s: S` and `Pointer<S>` -> `S *`; `S` by value as a parameter or a result -> passed as C passes it (see below).
* `extern "C" fn(...) -> R` -> C function pointer (see below).

Tuples, structs without `@repr(C)`, classes (other than `Pointer<T>`), unions, enums, fixed-array returns, and non-pointer optionals cannot cross the `extern` boundary directly.

## `@repr(C)` Structs

```mote,ignore
@repr(C)
struct Packet {
    var tag: UInt8
    var count: Int32
    weight: Float
    flags: [UInt8; 4]
}

extern "demo" {
    fn fill(var p: Packet) -> Float
    fn read(p: Pointer<Packet>, other: Pointer<Packet>?) -> Int32
}
```

* `@repr(C)` is allowed only on a non-generic, non-empty `struct`.
* Every field is an integer, float, `Bool` (1-byte `_Bool`), `Pointer<T>`, `Pointer<T>?`, a fixed array of those, or another `@repr(C)` struct.
* Layout follows C rules on x86_64: fields in order, each aligned to its own alignment, size padded to the struct alignment.
* `var s: S` passes `S *` and writes the final contents back to the caller variable on return.
* `Pointer<S>` and `Pointer<S>?` pass `S *` as for any other pointer.
* Both forms work in `@blocking` externs.
* `S` by value, as a parameter or a result, follows the platform C ABI: on System V, up to 16 bytes in registers by eightbyte (`Float32` pairs in one `XMM`), larger in memory; on Windows x64, sizes 1, 2, 4 and 8 in one integer register, others by pointer to a copy.
* A by-value struct is an error in a `@blocking` extern and in an `extern "C" fn` callback; use `var s: S` or `Pointer<S>` there.

## `extern "C" fn` Callbacks

```mote,ignore
extern "demo" {
    fn sort_i32(ptr: Pointer<Int32>, len: Int, cmp: extern "C" fn(Pointer<Int32>, Pointer<Int32>) -> Int32)
}

sort_i32(ptr, 4, |a, b| a.load(0) - b.load(0))
```

* `extern "C" fn(P1, P2) -> R` is a stateless C function pointer; a Mote function or lambda coerces to it.
* A lambda to a callback type captures nothing; capturing is a compile-time error.
* Parameters and the result use the C types above (including `var s: S` for `@repr(C)` structs); `String`, `[T]` and classes are errors.
* The call goes through a generated C-ABI trampoline that finds the current thread's context and calls the Mote function.
* A callback cannot cross a `@blocking` extern: its helper thread is not a Mote thread, so the declaration is an error.
* A callback must run on a Mote thread (main thread, scheduler worker, or `std.thread`); on any other thread the program prints a fatal message and aborts.
* A fault inside a callback prints its diagnostic and stops the program; it never unwinds through C frames.
* A callback value can be called from Mote code.

## Native Ports (`std.port.Port`)

`Port.open(mode)` returns `(PortEnd, Receiver<[UInt8]>)` for asynchronous push events from native C/Rust/Zig threads (such as network I/O or UI callbacks):

* `PortMode.Queue(n)`: buffers up to `n` messages in FIFO order.
* `PortMode.Latest`: retains only the newest unread message when full.

Native code uses the `MoteHost` function table passed to `mote_init` (defined in `mote_abi` / `abi/mote.h`):

* `port_push(MotePort *, const uint8_t *, int64_t len) -> int32_t`: thread-safe non-blocking push (`0` queued, `1` full, `2` closed).
* `port_close(MotePort *)`: releases this sender handle.
* `fd_wait(int32_t fd, int32_t interest, int64_t timeout_ms) -> int32_t`: blocks the calling helper thread (`@blocking` extern) waiting on descriptor readiness (`interest` `0` read / `1` write -> returns `0` ready, `1` timeout, `2` invalid/error).
