# Compiler & Runtime Contract

## Universal Builtins vs Replaceable `std`

The compiler fixes a closed set of universal built-in types and `@` builtins, while the standard library (`mote_std/std`, replaceable via `--std <dir>`) defines their high-level methods and `@lang` bindings:

* **Universal types**: `Int`, `Int8`, `Int16`, `Int32`, `Int64`, `UInt8`, `UInt16`, `UInt32`, `UInt64`, `Float`, `Float32`, `Float64`, `Bool`, `String`, `Null`, `List<T>`, `Array<T>` (`[T]` / `[T; N]`), `Map<K, V>`, `Set<T>`, `Range<T>`, `Stream<T>`, `Span<T>`, `MutSpan<T>`, `StrView`, `Option<T>` (`Some`/`None`), `Result<T, E>` (`Ok`/`Err`), `Error`, `ErrorKind`, `Pointer<T>`, `Task<T>`, `Channel<T>`, `Sender<T>`, `Receiver<T>`, `Mutex<T>`, `Once<T>`, `PortEnd`, `AtomicInt`, `AtomicBool`, `Any`.
* **Prelude functions**: `print`, `println`, `eprint`, `eprintln`, `typeof`.

## Compile-Time Builtins (`@name(...)`)

Evaluated purely during semantic checking / lowering:

* `@typeof(expr)`: static compile-time type token of `expr`.
* `@type_name(T)`: short type name string.
* `@type_info(T)`: returns `std.reflect.TypeInfo`.
* `@fields(T)`: returns `[FieldInfo; N]`.
* `@variants(T)`: returns `[VariantInfo; M]`.
* `@FieldType(T, name)`: static type token of a field.
* `@TypeArg(T, idx)`: static type token of a type argument.
* `@size_of(T)`, `@align_of(T)`, `@is_flat(T)`: layout metrics (`Int`, `Int`, `Bool`).
* `@has_field(T, name)`: static field presence (`Bool`).
* `@field(val, name)`, `@set_field(place, name, val)`: direct static field read/write.
* `@compile_error(msg)`, `@compile_assert(cond, msg)`: static diagnostics.

## Runtime Intrinsics (`@name` / `@__name`)

Operations emitted directly by IR/codegen or calling runtime helpers, with argument count and optimizer effect class (`pure`, `reads`, `writes`, `faults`, `parks`, `io`):

* **I/O & System**: `print` (1, io), `println` (1, io), `eprint` (1, io), `eprintln` (1, io), `sys_read_line` (0, io), `sys_args` (0, reads), `sys_exit` (1, io), `sys_now` (0, io), `port_open` (1, writes).
* **Types & Faults**: `type_tag` (1, pure), `fault` (1, faults), `index_out_of_range` (0, faults), `deep_clone` (1, reads), `hash_of` (1, pure), `key_eq` (2, pure), `equal_of` (2, reads).
* **Numbers & Math**: `float_is_nan` (1, pure), `float_is_infinite` (1, pure), `float_to_int` (1, pure), `num_to_string` (1, pure), `num_{wrapping,checked,saturating,overflowing}_{add,sub,mul,shl,shr}` (2, pure) and `_neg` (1, pure), `math_sqrt` / `math_floor` / `math_ceil` / `math_round` / `math_exp` / `math_ln` / `math_log10` / `math_sin` / `math_cos` / `math_tan` (1, pure), `math_pow` / `math_atan2` (2, pure).
* **Strings**: `parse_int` (1, pure), `parse_float` (1, pure), `string_len` (1, pure), `string_concat` (2, pure), `string_replace` (3, pure), `string_slice` (3, faults), `string_byte_at` (2, faults), `string_is_boundary` (2, pure), `string_to_upper` (1, pure), `string_to_lower` (1, pure), `string_trim` (1, pure), `string_repeat` (2, faults), `string_find` (2, pure), `string_rfind` (2, pure), `string_split` (2, pure), `string_bytes` (1, pure), `string_from_bytes` (1, pure).
* **Lists**: `list_new` (0, pure), `list_len` (1, reads), `list_push` (2, writes), `list_pop` (1, writes), `list_get` (2, reads+faults), `list_set` (3, writes+faults), `list_clear` (1, writes), `list_contains` (2, reads), `list_slice` (3, reads+faults), `list_set_slice` (4, writes+faults), `list_clone` (1, reads).
* **Arrays & Vector Ops**: `array_len` (1, pure), `array_get` (2, reads+faults), `array_set` (3, writes+faults), `array_contains` (2, reads), `array_slice` (3, reads+faults), `array_clone` (1, reads), `mask_all` / `mask_any` / `mask_none` (1, pure), `array_all_by` / `array_any_by` / `array_none_by` / `array_count` / `array_count_by` (2, reads), `array_sum` / `array_product` / `array_mean` / `array_norm_sq` (1, pure), `array_min` / `array_max` / `array_argmin` / `array_argmax` (1, reads), `array_dot` (2, reads+faults), `array_fold` / `array_scan` / `array_select` (3, reads / reads+faults), `array_reduce` / `array_find` / `array_find_index` / `array_index_of` / `array_map` / `array_filter` / `array_zip` / `array_concat` / `array_take` / `array_drop` / `array_sort_by` (2, reads), `array_zip_with` / `array_clamp` (3, reads), `array_reverse` / `array_enumerate` / `array_flatten` / `array_sort` (1, reads).
* **Streams & Tasks**: `stream_next` (1, writes+parks), `task_await` (1, parks), `task_await_timeout` (2, parks), `task_cancel` (1, writes), `task_is_ready` (1, reads), `spawn_call` (1, writes), `task_view` (2, reads), `task_value` (1, reads), `sleep` (1, parks).
* **Channels, Sync & Atomics**: `channel_new` (1, faults), `sender_send` (2, writes+parks), `sender_try_send` (2, writes), `sender_close` (1, writes), `sender_clone` (1, writes), `receiver_recv` (1, writes+parks), `receiver_recv_timeout` (2, writes+parks), `receiver_try_recv` (1, writes), `receiver_is_closed` (1, reads), `receiver_close` (1, writes), `receiver_clone` (1, writes), `mutex_new` (1, pure), `mutex_take` (1, writes+faults+parks), `mutex_put` (2, writes+faults), `once_new` (0, pure), `once_begin` (1, writes+faults+parks), `once_finish` (2, writes), `once_value` (1, reads+faults), `atomic_int_new` / `atomic_bool_new` (1, pure), `atomic_int_load` / `atomic_bool_load` (1, reads), `atomic_{int,bool}_{store,swap}` (2, writes), `atomic_{int,bool}_compare_exchange` (3, writes), `atomic_int_fetch_{add,sub}` (2, writes+faults).
* **Off-Heap Pointers**: `ptr_null` (0, pure), `ptr_from_addr` (1, pure), `ptr_alloc` (1, writes+faults), `ptr_realloc` (2, writes+faults), `ptr_free` (1, writes), `ptr_offset` (2, faults), `ptr_load` (2, reads+faults), `ptr_store` (3, writes+faults), `ptr_copy` (3, writes+faults), `ptr_zero` (2, writes+faults), `ptr_cast` (1, pure).

## Fault Kinds

The 10 ABI fault variants and default messages:

* `IntegerOverflow`: `integer overflow`
* `DivideByZero`: `division by zero`
* `ShiftOutOfRange`: `shift out of range`
* `IndexOutOfRange`: `index out of range`
* `UnwrapFailed`: `unwrapped a missing value`
* `NullPointer`: `external library returned a null pointer`
* `Raised`: runtime message passed by `std` or `@fault(msg)`
* `MemoryLimit`: `memory limit reached`
* `StackDepth`: `call stack too deep`
* `Deadlock`: `deadlock: every task waits`

A fault prints `fault: <message>` followed by `  at <file>:<line>:<col>` and caller stack frames (`  in <function> (<file>:<line>)`, innermost first; inlined helpers attribute to the caller frame).

## Object Builds & Debug Information

* `mote compile` and `mote build` produce deterministic byte-identical outputs regardless of source directory path.
* Object files embed the `TypeTable`, `FaultTable`, `MetaTable`, `LinkTable`, `MOTEDBUG` debug table, and standard DWARF `.debug_line` tables usable by `gdb`, `addr2line`, and `perf`.
