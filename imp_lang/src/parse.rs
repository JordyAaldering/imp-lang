//! # Scanning and parsing (`parse`)
//!
//! Turns the source text into the parse form. The lexer produces tokens with byte-offset spans and
//! interns every identifier as a `Ustr`; a recursive-descent parser with operator precedence
//! builds the `ast::ParseProgram`, giving every expression, statement, parameter and fundef a span.
//!
//! **Runs:** after `read`, before `lower`. **Input:** the source text.
//! **Output:** `ast::ParseProgram`.
//! **Establishes:** every `Tuple` and every tuple return type has at least two elements, and
//! every tuple pattern has at least two elements. A function that overloads an operator is named
//! by its symbol (`+`) and has as many parameters as the operator has operands; `a + b` is a
//! `Call` to `+`. `let (a, b) = e;` is one `ParseLet` with a
//! tuple pattern, which `lower` expands. Every partition has one
//! index variable: an index vector `[i, j] < ub` is expanded. An intrinsic declaration becomes
//! a fundef with parameters `arg0`, `arg1`, ... whose body is a single `Intrinsic`, with a
//! rank-0 scalar type on every parameter and on the result. There is at most one export statement,
//! whose list is not empty; without one, the program has `ParseExport::All`.
//!
//! ## Implementation
//!
//! `lexer.rs` scans on demand and yields a `LexError` for a malformed token, which the parser
//! reports when it consumes that token. A number literal is `<digits>[.<digits>][<exponent>]` with
//! an optional suffix, where `<exponent>` is `(e|E)[+|-]<digits>`. An `e` or `E` starts an exponent
//! only when a digit follows it, possibly after a sign; otherwise it starts a name. A literal with
//! a fraction or an exponent is real: it takes a float suffix (`f32`, `f64`) or none, and an
//! integer suffix on it, or a value that is not finite in its type, is a `LexError`. `parser.rs`
//! peeks one token and never backtracks. An item of a body is a statement iff it starts with `let`
//! or `debug_print`; otherwise it is the result. After a `(`, the first expression is parsed once:
//! a `,` makes it a tuple, a `)` a grouping; either then continues as the left operand of any
//! operators after it, as does an array literal, comprehension or conditional. `operator.rs` holds
//! the precedence table.
//! Parsing stops at the first error. The parser returns it as a `ParseError` (`error.rs`) with
//! its span, which `scanparse` turns into one diagnostic.

mod error;
mod lexer;
mod operator;
mod parser;
mod token;

use crate::prelude::*;

pub fn scanparse(src: &str, _ctx: &Ctx) -> Result<ParseProgram, Vec<Diagnostic>> {
    parser::Parser::new(src)
        .parse_program()
        .map_err(|(e, span)| vec![Diagnostic::error(span, e.to_string())])
}
