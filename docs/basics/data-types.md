# Structs, Classes, Enums & Extend

## `struct` vs `class` Identity and Memory Semantics

Mote separates inline value aggregates (`struct`) from heap-allocated identity objects (`class`):

### `struct` (Value Type)

* **Storage & Copying**: laid out inline in locals, registers/stack slots, arrays, or containing structs/classes. Assigning, passing, returning, or placing a `struct` into a collection copies its value independently.
* **Equality**: built-in `==` and `!=` compare recursively field-by-field.
* **Allowed Fields**: restricted strictly to deeply immutable/value-safe types so copying never creates unexpected shared mutation through a struct:
  * Allowed: scalars, `String`, other `struct`s, `enum`s, tuples, optionals, `[T; N]`, immutable `class`es (no `var` fields), `Task`, `Sender`, `Receiver`, `Mutex`, `Once`, `AtomicInt`, `AtomicBool`, `PortEnd`, `Pointer<T>`.
  * Disallowed (compile error): `List<T>`, `Map<K, V>`, `Set<T>`, `[T]`, any `class` containing `var` fields, or recursive self-inclusion (`struct Node { next: Node? }`).
* **Mutability**: `struct` fields can still be marked `var` (allowing in-place mutation of the owner's `var` copy or `var self` methods) without aliasing external holders.

### `class` (Reference Type)

* **Storage & Aliasing**: heap-allocated GC object with a 64-bit header; bindings hold references. Copying a binding creates an alias pointing to the same object.
* **Equality**: built-in `==` and `!=` compare object identity (same allocation), unless overridden with `__eq__`/`__ne__`.
* **Allowed Fields**: any type, including `List`, `Map`, `Set`, `[T]`, `var` classes, and direct or mutually recursive references (`next: Node?`).
* **Immutability & Sendability**: a `class` with zero `var` fields (whose field types are all Sendable) is Sendable across `spawn` and channels. Even with `var` fields, a `let` binding or read-only parameter prevents mutation through that path.

## Fields and Defaults

Field syntax inside `struct` and `class`: `pub? (let|var)? name: Type (= default)?`.

* Fields and methods may appear in any order, separated strictly by newlines (never commas).
* Fields default to private and immutable (`let`).
* Field defaults are evaluated on each literal/default construction, in module scope (`self` and sibling fields are not in scope inside a default expression).

## Construction Forms

* **Struct literal**: `Type { field: val, shorthand, ..base }`. Every field without a default must be provided (fields with the same name as a local variable may use shorthand `Point { x, y }`). `..base` copies omitted fields and must appear first.
* **Call constructor**: `Type(args)` invokes static `Type.new(args)` if defined (including generic `Type<T>(args)`).
* **Default constructor**: if no `new` method exists and every field has a default value, `Type()` constructs a default instance evaluating each default expression.
* **Condition head disambiguation**: after `if`, `while`, `for`, or `match` headers, `Name { x: ...`, `Name { x, ...`, and `Name { ..base }` parse as struct literals; `Name { }` and `Name { x }` parse as the block body. Wrap in `(Name { ... })` when ambiguous.

## `enum`

Enums define closed tagged unions of unit, tuple, or struct variants (separated by newlines or commas), followed optionally by methods:

```mote,ignore
enum Shape: (Display) {
    Circle(Float)
    Rect { w: Float, h: Float }
    Empty

    pub fn is_empty(self) -> Bool { ... }
}
```

* Enum methods only take `self` or no receiver (`var self` is forbidden). A method cannot share a variant's name.
* Variant literals require qualification (`Shape.Circle(1.0)`) unless expected type context identifies the enum (`let s: Shape = Circle(1.0)`). Unit variants are never called (`Empty`, not `Empty()`), and struct variants do not accept `..base`.
* Recursive enum payloads (`Node(Tree, Tree)`) are automatically boxed on the heap; structural `==` compares tag then payload.
* **C-style integer enums**: if every variant is a unit variant assigned a distinct integer literal (`Low = 1, High = 10`), `e as Int` (or any integer type that fits every constant) converts the variant to its constant (no reverse cast `Int as Enum`).
* Choose `enum` for named variants with distinct payload shapes or methods; choose unions (`A | B`) to combine existing independent types without wrapping.

## Cross-Module Member Visibility

* Another module may read `pub` fields and call `pub` methods (plus methods of listed `pub` traits).
* Another module can **never** directly assign any field (`p.x = 1` outside the defining module is an error); external mutation must go through a `pub fn ...(var self)` method.
* Constructing a struct/class with a literal `Type { ... }` outside its defining module is disallowed if the type contains any private field — expose a `pub fn new(...)` constructor instead.

## `extend` Blocks

`extend [<params>] Target [: (Traits)] { methods... }` adds inherent methods and/or trait conformances to any type (built-ins like `String`, `[T]`, `[T; N]`, `Int`, `List<T>`, `Pointer<T>`, or user structs/classes/enums):

```mote,ignore
extend<T, const N: Int> [T; N] {
    pub fn len(self) -> Int { return N }
}
```

* Multiple `extend` blocks may attach methods to the same type across modules, including matching specific instantiations (`extend [Bool]`, `extend<const N: Int> [Bool; N]`).
* Trait conformance checks, default method derivation, and orphan rules apply on `extend` blocks just as on type declarations.
