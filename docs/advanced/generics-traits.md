# Generics & Traits

## Type and Const Parameters

Generic type parameters `<T, U>` and constant integer parameters `<const N: Int>` apply to functions, methods, `struct`s, `class`es, `enum`s, `trait`s, `type` aliases, and `extend` blocks:

```mote,ignore
struct Pair<A, B> { first: A, second: B }
fn zeros<const N: Int>() -> [Int; N] { ... }
```

### Type Inference & Checking Rules

* Call-site type arguments infer left-to-right from value arguments, then fall back to expected return/assignment context. A `null` argument provides no type constraint.
* Type arguments cannot be left unconstrained (`none()` when `T` only appears in the return type requires `none<Int>()` or a type annotation); omitted arguments are never guessed.
* Struct/class/enum literals infer type arguments identically from field/payload values (`Pair { first: 1, second: "a" }` infers `Pair<Int, String>`).
* Generic function values (`let f: fn(Int) -> Int = id`) instantiate from expected function type; explicit type syntax on function values without calling (`id<Int>`) is invalid.
* Inside a generic declaration, unconstrained type parameters are opaque: assign, return, compare optional `T?` to `null`, or pass to unconstrained slots; all other operations require trait bounds.

## Monomorphization & Limits

Mote compiles generics by **monomorphization**: every reachable concrete instantiation receives specialized IR and native machine code with zero boxed virtual-dispatch overhead.

* Unreachable generic bodies are not instantiated (`fn f<T>(x: T)` is type-checked generically, then compiled only for concrete calls reachable from `main`, `test`, globals, or top-level statements).
* Recursive polymorphic expansion (such as `f((x, x))`) is bounded at a nesting depth of 32 instantiations before emitting an error.

## Traits

A `trait` declares required method signatures and optional default method bodies (`Self` names the implementing type):

```mote,ignore
pub trait Convert<T> {
    fn convert(self) -> T
    fn pair(self) -> (T, T) { ... }
}
```

### Nominal Listing vs Structural Satisfaction

Mote has **no `impl` blocks** and **no class inheritance**:

* **Nominal listing (`struct T: (A, B)`, `class C: (A)`, `enum E: (A)`)**:
  * Copies any default method implementations the type does not override.
  * Automatically exports the trait's methods (`pub`) when implemented on the type.
  * Validates at compile time that every required method exists with matching receiver, parameter types, and return type (`Self` substituted).
* **Structural bound satisfaction**: a type that does not list a trait still satisfies a generic bound `U: Shape` if it exposes visible methods matching all required signatures of `Shape` (without inheriting default implementations).
* **Generic traits**: traits accept type parameters (`trait Convert<T>`), checked on bounds (`U: Convert<Int>`) and listed conformances (`struct A: (Convert<Int>)`). Default methods may reference the trait's type parameters.

### `extend` Blocks and Trait Conformance

`extend` blocks can also attach trait conformances and methods to built-in or user types, including generic patterns (`extend<T> List<T>`, `extend<const N: Int> [Bool; N]`).

## Trait Objects (`dyn Trait`)

`dyn Trait` is a value of any type that satisfies `Trait`, dispatched at run time through a vtable instead of monomorphized:

```mote,ignore
trait Describable { fn describe(self) -> String }

let items: List<dyn Describable> = [42, Small { x: 7 }, Holder { label: "ok" }, "hi"]
for item in items { println(item.describe()) }
```

* A value coerces to `dyn Trait` at typed bindings, parameters, returns, and collection elements; `expr as dyn Trait` gives a hint when inference needs one.
* A `dyn Trait` is two words: a vtable pointer and a data word. References (`class`, `String`, `[T]`, `List`) and scalars are stored directly; multi-word structs, enums and tuples are boxed on coercion.
* `x is Concrete` tests the underlying type and narrows `x` to it.
* `var self` methods work on `var` bindings and parameters (`var c: dyn Counter`). A value type is boxed when coerced to a `dyn` whose trait has a `var self` method, so mutation is never lost to a copy.
* A trait is usable as `dyn` only if every method takes `self` or `var self`, has no generic parameters, and does not mention `Self` outside the receiver; otherwise the error names the method.
* `dyn Trait` is not `Send`. Use `dyn (Trait + Send)` to cross `spawn`, channels or `std.thread`; the coercion site checks the concrete type.
* The collector traces the data word through the vtable's type id; no object header changes.

## Trait Bounds

* Function/method bounds (`fn f<T: Ord + Display>(x: T)`) and type-level bounds (`class Set<T: Key>`) are checked at every instantiation site (signatures, struct literals, fields, annotations, and method calls).
* Static trait methods (declared without `self`) are called via the type parameter inside generic bodies (`T.make()` under `T: Maker`).

## Standard Language Traits

Defined in `std.traits` (imported explicitly when referenced in bounds or conformances):

* `Display`: `fn to_string(self) -> String`. Has a compile-time default via `std.reflect.show(self)`; formats structs/classes as `Name(field: val)` and is used by `print`/`println`/`"${expr}"`.
* `Debug`: `fn debug(self) -> String`. Has a compile-time default via `std.reflect.debug_text(self)`; formats as `Name { field: val }` and tuple payloads as `Variant(val)`.
* `Clone`: `fn clone(self) -> Self`. Has a compile-time default via `std.reflect.duplicate(self)` (copies struct/enum values or allocates a shallow field copy of classes while sharing referenced child objects).
* `Eq`: `fn eq(self, other: Self) -> Bool` (no default). Note: implementing `Eq.eq` never alters built-in `==`; `T: Eq` permits `a == b`, and post-monomorphization dispatch automatically routes `==`/`!=` on concrete types to `__eq__`/`__ne__` dunders if defined.
* `Ord`: `fn compare(self, other: Self) -> Int` (returns negative/`0`/positive; no default). Implemented for numbers and `String` (`Bool` intentionally omits `Ord`).
* `Closeable`: `fn close(self) -> Result<Null, StdError>` (no default). Note: `with name = expr` checks generically for `T: Closeable` or concretely for any visible `close(self)` method.
* `Key`: compiler-enforced marker trait (cannot be listed explicitly). Permits types valid as `Map`/`Set` keys.

Note that derived `Display` and `Debug` inspect a type's fields structurally using `@fields` / `@variants`, bypassing custom `to_string` methods on nested field types unless manually overridden.
