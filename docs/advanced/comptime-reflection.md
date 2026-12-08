# Compile-Time Evaluation & Reflection

Mote supports compile-time constant evaluation (`const`), compile-time code execution (`comptime`), integer const generics (`<const N: Int>`), and static type reflection (`std.reflect`) without procedural macros or runtime type reflection tables.

## `const` and `comptime` Constructs

* **`const NAME [: Type] = expr`**: top-level (optionally `pub`) or statement-level compile-time constant evaluated during semantic analysis. Fixed-size array lengths (`[Int; LEN]`) accept constant expressions and `const` parameters.
* **`comptime { ... }`**: block expression or statement executed purely at compile time using an AST interpreter (budget: 100,000 steps per evaluation).
* **`comptime if cond { ... } else { ... }`**: compile-time conditional in statement or expression position. Only the taken branch is lowered and type-checked for the enclosing body, allowing type-dependent specialization inside generics (`comptime if @is_flat(T) { ... } else { @compile_error(...) }`).
* **`comptime for item in @fields(T) { ... }`** / **`@variants(T)`**: unrolls at compile time over a constant sequence of `FieldInfo` or `VariantInfo` values.

```mote,ignore
comptime for f in @fields(T) {
    @set_field(val, f.name, @field(val, f.name) + delta)
}
```

## Static Reflection & Layout Builtins

Inside a generic function, all reflection builtins resolve against the concrete monomorphized type `T` at zero runtime cost:

* **`@typeof(expr)`**: static type operator (evaluated as a type token usable in annotations `let y: @typeof(x) = ...`, `const T = @typeof(x)`, or reflection queries `@type_info(@typeof(x))`). Unlike runtime `typeof(val)` (which returns a `String` naming the dynamic value inside unions/`Any`), `@typeof(x)` produces a compile-time type.
* **`@type_name(T)`**: returns short source name as `String` (such as `"List<Int>"`).
* **`@type_info(T)`**: returns a `std.reflect.TypeInfo` struct containing `name` (full qualified name like `"app.main.Pair<Int, String>"`), `kind` (`std.reflect.Kind`), `is_pub`, `size`, `align`, `field_count`, `variant_count`, and `doc` (the attached `///` doc comments joined by newlines).
* **`@fields(T)`**: returns constant array `[FieldInfo; N]` for a struct, class, or tuple (`name`, `type_name`, `index`, `is_var`, `is_pub`, `has_default`, `doc`).
* **`@variants(T)`**: returns constant array `[VariantInfo; M]` for an enum (`name`, `index`, `shape`: `Shape.Unit` / `Shape.Tuple` / `Shape.Named`, `field_count`).
* **`@FieldType(T, "field")`**: yields the compile-time type of field `"field"` on `T`.
* **`@TypeArg(T, i)`**: yields the `i`-th generic, tuple, or union type argument of `T`.
* **`@size_of(T)`**: ABI byte size of a value of type `T`.
* **`@align_of(T)`**: ABI alignment of `T` in bytes (`1`, `2`, `4`, or `8`).
* **`@is_flat(T)`**: `Bool` indicating whether `T` is pure inline value data containing zero GC-managed heap references, strings, classes, lists, or closure boxes (required by off-heap `Pointer<T>` and `std.mem.Buffer<T>`).
* **`@has_field(T, "field")`**: compile-time `Bool` indicating whether `T` declares that field.
* **`@field(value, name_expr)`**: reads field `name_expr` (constant `String`) from `value` without dynamic lookup.
* **`@set_field(place, name_expr, new_val)`**: mutates field `name_expr` on a writable `var` path.
* **`@compile_error(msg)`**: aborts compilation with `msg` if reached during compilation (including untaken `comptime if` branches only if reached).
* **`@compile_assert(cond, msg)`**: fails compilation if compile-time `cond` evaluates `false`.

## `std.reflect` Helpers

`std.reflect` defines the `Kind`, `Shape`, `TypeInfo`, `FieldInfo`, and `VariantInfo` types along with compile-time derived formatting/cloning helpers (`show(v)`, `debug_text(v)`, `duplicate(v)`).

* Derived `Display`, `Debug`, and `Clone` use these helpers directly as default trait methods on structs, classes, and enums without code generation or annotations.
* Writing custom derived traits uses the same mechanism: define a `trait` with default methods calling `comptime if`, `comptime for`, `@type_info`, `@fields`, `@field`, and `@compile_error`.
