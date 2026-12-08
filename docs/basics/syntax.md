# Syntax & Lexical Structure

## Source Encoding

Mote source files are UTF-8 encoded text. Non-UTF-8 files fail package loading with an error naming the file.

## Comments

* `//` starts a single-line comment extending to the newline.
* `/* ... */` starts a block comment. Block comments nest (`/* a /* b */ c */`), so every opening `/*` requires a matching `*/`.
* `///` alone on a line (preceded only by whitespace) is a doc comment attaching to the immediately following item, field, variant, or method. `///` after code on a line and `////` or more slashes are treated as plain comments. A `///` before a statement or end of file emits a warning that it documents nothing.

```mote,ignore
/// Adds one to `n`.
fn inc(n: Int) -> Int { ... }
```

## Identifiers and Keywords

An identifier matches `[a-zA-Z_][a-zA-Z0-9_]*`. A lone `_` is the wildcard pattern and cannot be bound or read as an identifier.

### Reserved Keywords

The lexer reserves 36 words that cannot name variables, functions, types, or fields:

`Self`, `as`, `break`, `class`, `comptime`, `const`, `continue`, `else`, `enum`, `extend`, `extern`, `false`, `fn`, `for`, `from`, `if`, `import`, `in`, `is`, `let`, `match`, `null`, `pub`, `return`, `scope`, `self`, `spawn`, `struct`, `super`, `trait`, `true`, `type`, `var`, `while`, `with`, `yield`.

* Keywords are disallowed after `.` (such as `obj.fn`), with the single exception of `from`, which may name a static or instance method (`Float.from(3)`).
* `::` and `super` are reserved; `super` is accepted only in relative `import` paths (`import super.util`), and `::` has no user syntax.

### Contextual Names

`test`, `Send`, and `_` are ordinary identifiers except in their dedicated syntactic forms:

* `test "name" { ... }` at top level.
* `Send fn(Args) -> Ret` in a function type.
* `_` as a discard/wildcard pattern.

Words such as `impl`, `mut`, and `try` are ordinary identifiers.

## Statement Termination and Line Continuation

Semicolons are optional. Outside brackets (`( )`, `[ ]`, `{ }`), the lexer inserts an implicit statement boundary at a newline when:

1. The previous token can end an expression or jump statement: an identifier, integer/float/string literal, `true`, `false`, `null`, `return`, `break`, `continue`, `yield`, `)`, `]`, `}`, `?`, or `!`.
2. AND the next significant token (skipping whitespace and comments) is NOT `.` or `?.`.

Rules and consequences:

* Trailing binary or assignment operators (`+`, `=`, `,`, etc.) suppress statement termination and continue onto the next line.
* A leading `.` or `?.` on a new line continues the preceding expression, enabling multi-line method chains.
* Inside `( )`, `[ ]`, and `{ }`, newlines are ignored for continuation; `;` may still separate statements on one line.
* A `(` at the start of a new line is never parsed as a function call on the previous expression (for instance, tuple pattern arms `(x, y) => ...` inside `match`).
* `return` and `break` consume an expression if one begins immediately after them (except `}`), even if `return` is followed by an expression on the next line. Keep bare `return` and `break` as the final statement of their block or followed directly by `}`.

```mote,ignore
let xs = items
    .map(f)
    .len()
```

## Integer Literals

* Decimal (`42`), hexadecimal (`0xFF_FF`), binary (`0b1010`), and octal (`0o755`) forms are supported; radix prefixes are strictly lowercase.
* `_` may separate digits anywhere after the prefix.
* Literal magnitude must fit in 128 bits before range checking against the target type.
* Optional type suffixes (`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, optionally preceded by `_`) assign a sized integer type directly (`128u8`, `1_000_i32`). Out-of-range literals for the inferred or annotated type are compile-time errors.

## Float Literals

* Float literals require digits with a fractional `.` followed by digits (`1.5`), or an exponent (`2.5e-3`, `1e6`), optionally followed by `_?f32` or `_?f64` (`1.5f32`).
* `1.max(2)`, `1..2`, and chained tuple indices (`t.0.1`) do not lex as float literals: a `.` after digits only forms a float if followed by digits when the previous token was not `.`.

## String Literals & Interpolation

Strings (`"..."`) are immutable UTF-8 sequences that may span multiple lines. There is no character literal type, no single-quoted token (`'` is a lexer error outside strings), and no raw string prefix syntax.

Escapes recognized inside strings:

* `\0` (NUL byte)
* `\n` (line feed)
* `\r` (carriage return)
* `\t` (tab)
* `\\`, `\'`, `\"`, `\$`
* `\u{...}` (hexadecimal Unicode scalar value)

Any unrecognized escape (such as `\x`) is an error.

* `${expr}` interpolates `expr.to_string()` into the string. Arbitrary expressions, including nested string literals, may appear inside `{ ... }`. Use `\${` to emit literal `${`.

```mote,ignore
let msg = "n=${n + 1}, literal=\${n}"
```

## Operators & Punctuation

Tokens: `+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`, `~`, `!`, `<<`, `>>`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, `??`, `?.`, `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`, `??=`, `->`, `=>`, `::`, `.`, `..`, `..=`, `...`, `@`, `(`, `)`, `[`, `]`, `{`, `}`, `,`, `:`, `;`, `?`.
