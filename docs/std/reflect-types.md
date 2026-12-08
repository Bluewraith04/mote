# `std.reflect`

Compile-time type metadata types and static reflection helpers backing derived `Display`, `Debug`, and `Clone`.

```mote,ignore
import std.reflect.{ Kind, show, debug_text }
const info = @type_info(Point)
...
```

## Types

### `Kind`
Enum categorizing every type kind in `@type_info(T).kind`:
* `Null`, `Bool`, `Int`, `Float`, `String`
* `Tuple`, `Array`, `FixedArray`, `List`, `Map`, `Set`
* `Optional`, `Union`, `Any`, `Function`
* `Handle` (`Task`, `Sender`, `Receiver`, `Mutex`, `Once`, `AtomicInt`, `AtomicBool`, `PortEnd`, `Pointer`)
* `Class`, `Struct`, `Enum`

### `Shape`
Enum classifying enum variant payloads in `@variants(T)[i].shape`:
* `Unit` — no payload (`Empty`).
* `Tuple` — positional payload (`Circle(Int)`).
* `Named` — struct-like named fields (`Rect { w: Int, h: Int }`).

### `TypeInfo(name: String, kind: Kind, is_pub: Bool, size: Int, align: Int, field_count: Int, variant_count: Int, doc: String)`
Struct returned by compile-time `@type_info(T)`:
* `name: String` — fully qualified type name (e.g. `app.main.Point`, `List<Int>`).
* `kind: Kind` — type classification.
* `is_pub: Bool` — `true` if the underlying declaration is `pub`.
* `size: Int` — ABI value size in bytes (`8` for heap references).
* `align: Int` — ABI alignment in bytes (`1`, `2`, `4`, or `8`).
* `field_count: Int` — number of fields on a struct/class/tuple.
* `variant_count: Int` — number of variants on an enum/union.
* `doc: String` — joined `///` doc comments attached to the declaration.

### `FieldInfo(name: String, type_name: String, index: Int, is_var: Bool, is_pub: Bool, has_default: Bool, doc: String)`
Struct returned as elements of `@fields(T)`:
* `name: String` — field name (or stringified tuple index).
* `type_name: String` — rendered field type name.
* `index: Int` — zero-based declaration order index.
* `is_var: Bool` — `true` if declared `var`.
* `is_pub: Bool` — `true` if declared `pub`.
* `has_default: Bool` — `true` if the field declares a default expression.
* `doc: String` — joined `///` doc comments attached to the field.

### `VariantInfo(name: String, index: Int, shape: Shape, field_count: Int)`
Struct returned as elements of `@variants(T)`:
* `name: String` — variant identifier.
* `index: Int` — zero-based discriminant index.
* `shape: Shape` — `Unit`, `Tuple`, or `Named`.
* `field_count: Int` — number of payload fields (`0` for `Unit`).

---

## Functions

#### `show<T>(value: T) -> String`
Compile-time specialized `Display` formatter (`String` unquoted cleanly at top level; nested values formatted as `Point(x: 1, y: 2)`, lists as `[...]`, quoted strings inside aggregates).
* `value: T` — value to format.

#### `debug_text<T>(value: T) -> String`
Compile-time specialized `Debug` formatter (`Point { x: 1, y: 2 }`, quoted strings, empty unit/fieldless types cleanly formatted).
* `value: T` — value to debug-format.

#### `duplicate<T>(value: T) -> T`
Compile-time specialized shallow `Clone` helper producing a structural copy of value types (`struct`, `enum`, tuple) or a shallow field-copied `class` instance (referenced child objects remain shared).
* `value: T` — value to duplicate.
