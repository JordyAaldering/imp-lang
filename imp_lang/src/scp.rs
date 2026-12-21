//! # Scanning and parsing (`SCP`)
//!
//! Turns the source text into the parse form. The lexer produces tokens with byte-offset spans and
//! interns every identifier as a `Ustr`; a recursive-descent parser with operator precedence
//! builds the `ast::ParseProgram`, giving every expression, statement, parameter and fundef a span.
//!
//! **Runs:** after `RD`, before `CTP`. **Input:** the source text.
//! **Output:** `ast::ParseProgram`, with an empty `shape_prelude` in every fundef.
//! **Establishes:** every `Tuple` and every tuple return type has at least two elements, and
//! every tuple pattern has at least two elements: `let (a, b) = e;` is one `ParseLet` with a
//! tuple pattern, which `LOWER` expands (Q76). Every partition has one
//! index variable: an index vector `[i, j] < ub` is expanded. An intrinsic declaration becomes
//! a fundef with parameters `arg0`, `arg1`, ... whose body is a single `Intrinsic`, with a
//! rank-0 scalar type on every parameter and on the result.
//!
//! ## Examples
//!
//! ```imp
//! let y = a + b * c;           // add(a, mul(b, c))
//! let x = arr[iv];             // sel(iv, arr)
//! let s = fold(0, +, arr);    // fold(0, |__scp1, __scp2| add(__scp1, __scp2), arr)
//! let t = fold(0i32, |a, b| (a + b) % m, arr);  // a closure with two parameters
//! let w = while(0, |i| i < n, |i| i + 1);  // two closures with one parameter each
//! fn f(i32[d>0:shp] a)         // Rank::Var { name: d, min: 1 }: at least one axis
//! fn g(i32 x) -> (i32, i32[_]) { (x, [x]) }  // a tuple result (Q49)
//! let p = g(x).1;              // Proj { tuple: g(x), index: 1 }
//! let (i32 a, _) = g(x);       // ParseLet { pat: Tuple [i32 a, _], rhs: g(x) } (Q76)
//! let usize t = n;             // ParseLet { pat: Binder usize t, rhs: n }
//! intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";  // fn sqrt(f64 arg0) -> f64 { intrinsic "llvm.sqrt"(arg0) -> f64 }
//! [e : [i, j] < ub]            // [let i = @selVxA([0], __scp1); let j = @selVxA([1], __scp1); e : __scp1 < ub]
//! ```
//!
//! ## Edge cases
//!
//! - Binary and unary operators and selection are sugar for calls (`add`, `neg`, `sel`).
//!   Comparisons do not chain: `a < b < c` is an error.
//! - `d>k:shp` stores `min: k + 1` (Q68). `d>=k:shp` is an error.
//! - `i32[]` is the same type as `i32` (atp-segments Q18).
//! - `intrinsic` is a keyword. Every type of an intrinsic declaration is a rank-0 scalar of a
//!   base type, and the string goes through `LlvmOp::parse`; each error is at the offending
//!   type or string. A string has no escapes and ends on its line.
//! - `_` is a wildcard in a type pattern; elsewhere it is an ordinary name to the parser, which
//!   `LOWER` treats as binding nothing.
//! - A closure `|params| body` is parsed only as the function argument of `fold` or `while`;
//!   `|` elsewhere is an error. A parameter is a binder (`name` or `type name`) or a tuple
//!   pattern `(a, usize b, _)`. A fold closure has exactly two binders, a while closure
//!   exactly one parameter. An expression body ends at the `,` or `)` that ends the argument;
//!   a body starting with `{` is a block.
//! - `while` takes exactly three arguments. A bare `while` function must be a name: `g`
//!   becomes `|__scpN| g(__scpN)`; an operator or primitive is an error.
//! - A bare fold function (a name, operator or primitive) becomes a closure with two fresh
//!   parameters `__scpN` (Q13, Q14), all at the span of the bare name. `||` there is the
//!   operator `or`. A `(` after it is an error: the hole syntax was removed.
//! - `(e)` is grouping; its span covers the parentheses. `(a, b)` is a tuple, an ordinary
//!   expression to the parser: `(x, y) + 1` and `g((x, y))` parse, and `TI` rejects them (Q76).
//!   `-> (T)` is an error.
//! - `t.N` with an unsuffixed integer `N` is a projection, binding as tightly as selection.
//!   `t.0.1` is an error, because the lexer reads `0.1` as a real; `(t.0).1` is not. An index
//!   with a leading zero (`t.01`) is an error, as in Rust.
//! - Every assignment starts with `let` (Q74); a type annotation precedes the
//!   name (`let i32[_] y = x;`). A result followed by `=`, `,` or `:` (`y = x;`, `a, b = g(x);`,
//!   `y: i32 = x;`) is reported as a missing `let` at the result; before `,` the message adds
//!   that a tuple result needs parentheses, since `{ a, b }` is likelier a missing `(`. `let` is
//!   a keyword.
//! - `let (a, b) = e;` with two or more binders is one `ParseLet` with a tuple pattern, each
//!   binder carrying its annotation (`let (i32 a, b) = e;`); its span covers the type and the
//!   name. `LOWER` expands it (Q76). A binder's name may be `_`, which `LOWER` treats as
//!   binding nothing. `(a)` is an error. The old forms `let a, b = e;` and `let y: T = e;` are
//!   errors that name the new form.
//! - A partition's index vector of names, `[i, j] < ub` or `lb <= [i, j] < ub`, expands into a
//!   fresh index variable (from the same counter) and one `let` per name at the start of the
//!   body, selecting that axis with `@selVxA`; each `let` has the span of its name. `[] < ub`
//!   adds no `let`s. A repeated name or a non-name element is an error.
//! - `[` starts an array literal or a comprehension. After `[`, a statement, or a `:` after the
//!   first expression, makes a comprehension; `[]`, `,` or `]` an array literal. The choice is made
//!   once, so `[a, b : i < n]` is an error.
//! - The lexer reads a whole word before deciding whether it is a keyword, so `iffy`,
//!   `fold_sum` and `boolean` are names.
//! - `-` in prefix position whose next token is a signed integer or real literal is part of the
//!   constant (Q73), so `-2147483648i32` is `i32::MIN`. `x - 1i32` stays a subtraction, and
//!   `-x` and `-(1i32)` stay `neg` calls.
//! - `-` in prefix position whose next token is an unsigned literal (`-1u32`, and a bare `-1`,
//!   which is `usize`) is an error (Q73). `x - 1u32` and `x - 1` stay subtractions.
//! - An integer literal that does not fit its type, after its sign, is an error.
//!
//! ## Implementation
//!
//! `lexer.rs` scans on demand; `parser.rs` peeks one token and never backtracks. An item of a
//! body is a statement iff it starts with `let` or `debug_print`; otherwise it is the result.
//! After a `(`, the first expression is parsed once: a `,` makes it a tuple, a `)` a grouping;
//! either then continues as the left operand of any operators after it. `operator.rs` holds the
//! precedence table.
//! Parsing stops at the first error, which is returned as one diagnostic.

mod lexer;
mod operator;
mod parser;

use crate::{ast::ParseProgram, diag::Diagnostic, driver::Ctx};

pub fn scanparse(src: &str, _ctx: &Ctx) -> Result<ParseProgram, Vec<Diagnostic>> {
    parser::Parser::new(src)
        .parse_program()
        .map_err(|d| vec![d])
}
