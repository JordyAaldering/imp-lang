//! # Scanning and parsing (`SCP`)
//!
//! Turns the source text into the parse form. The lexer produces tokens with byte-offset spans and
//! interns every identifier as a `Symbol`; a recursive-descent parser with operator precedence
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

#[cfg(test)]
mod tests {
    use super::{
        lexer::{Lexer, Token},
        *,
    };
    use crate::{
        Phase,
        ast::{
            Const, ParseArray, ParseCall, ParseExpr, ParseExprKind, ParsePattern, ParseStmt,
            ParseTuple,
        },
        common::{
            span::Span,
            symbol::Symbol,
            ty::{AxisPattern, Rank},
        },
        diag::render,
        test_util::{errors, run_to},
    };
    use parameterized::parameterized;

    fn parse(src: &str) -> ParseProgram {
        scanparse(src, &Ctx::new("IMPtest")).unwrap()
    }

    /// Each snippet is already in `show` format, so it parses and prints back unchanged.
    #[parameterized(src = {
        "fn f(i32[n] v, usize[d>0:shp] a, f64[5,_,2:s,_:_] b, bool c, u32[_>2:_] u) -> i32[n] {\n    v\n}\n",
        "fn f() -> u64 {\n    7u64\n}\n\nfn g(i64 x) -> i64 {\n    x\n}\n",
        "fn f(i32 a) -> i32 {\n    debug_print(a);\n    let x = a;\n    x\n}\n",
        "fn f(i32 a) -> i32 {\n    g(a, @addSxS(a, 1i32), @dimA(a))\n}\n",
        "fn f() -> usize[7] {\n    [1, 2u32, 3i64, 4u64, 2.5f32, 1.5f64, true]\n}\n",
        "fn f(bool c, i32 a) -> i32 {\n    if c { a } else {\n        let y = neg(a);\n        y\n    }\n}\n",
        "fn f(usize n) -> usize[n] {\n    [0 : _ < [n]]\n}\n",
        "fn f(usize n) -> usize[n] {\n    [\n        let x = add(iv, 1);\n        x : [1] <= iv < [n]\n    ]\n}\n",
        "fn f(i32[n] v) -> i32 {\n    fold(0i32, |__scp1, __scp2| add(__scp1, __scp2), [@selVxA(iv, v) : iv < [n]])\n}\n",
        "fn f(i32[n] v) -> i32 {\n    fold(0i32, |a, b| g(1i32, a, b), [@selVxA(iv, v) : iv < [n]])\n}\n",
        "fn f(i32[n] arr) -> i32 {\n    fold(0i32, |a, i32 b| add(a, b), arr)\n}\n",
        "fn f(i32[n] x) -> i32 {\n    fold(0i32, |a, b| {\n        let c = add(a, b);\n        c\n    }, f(x))\n}\n",
        "fn f(i32 x, i32[_] y) -> (i32, i32[_]) {\n    (x, y)\n}\n",
        "fn f(bool c, i32 x, i32 y) -> (i32, i32) {\n    if c { (x, y) } else { (y, x) }\n}\n",
        "fn f(i32[_] x) -> i32[_] {\n    let i32[_] y = x;\n    y\n}\n",
        "fn f(i32 x) -> i32 {\n    let i32 y = x;\n    let i32[_] z = y;\n    z\n}\n",
        "fn f(usize n) -> usize[n] {\n    [\n        let usize[1] j = add(iv, 1);\n        j : iv < [n]\n    ]\n}\n",
        "fn f(usize n) -> usize[n] {\n    [(iv, iv) : iv < [n]]\n}\n",
        "fn f(i32 x) -> i32 {\n    let t = (x, [x]);\n    add(t.0, g((x, x)).1)\n}\n",
        "fn f(i32 x) -> i32 {\n    sel(0, add((x, x), 1)).0\n}\n",
        "fn f(usize n) -> usize[_] {\n    [\n        0 : [1] <= i < [n];\n        let x = add(i, 1);\n        x : i < [n]\n    ]\n}\n",
        "fn f(usize n) -> usize[_] {\n    [\n        let x = add(i, 1);\n        x : i < [n];\n        0 : [1] <= i < [n];\n        2 : i < [3]\n    ]\n}\n",
    })]
    fn round_trip(src: &str) {
        assert_eq!(run_to(src, Phase::SCP).unwrap(), src);
    }

    #[parameterized(body_and_expected = {
        ("a + b * c - d", "sub(add(a, mul(b, c)), d)"),
        ("(a + b) * c", "mul(add(a, b), c)"),
        ("-a[i] + !c", "add(neg(sel(i, a)), not(c))"),
        ("a[i][j]", "sel(j, sel(i, a))"),
        ("a == b + c", "eq(a, add(b, c))"),
        ("fold(0, +, [a : iv < n])", "fold(0, |__scp1, __scp2| add(__scp1, __scp2), [a : iv < n])"),
        ("fold(0i32, +, arr)", "fold(0i32, |__scp1, __scp2| add(__scp1, __scp2), arr)"),
        ("fold(false, ||, a)", "fold(false, |__scp1, __scp2| or(__scp1, __scp2), a)"),
        ("fold(0i32, @addSxS, a)", "fold(0i32, |__scp1, __scp2| @addSxS(__scp1, __scp2), a)"),
        ("fold(0i32, |a, b| a || b, x)", "fold(0i32, |a, b| or(a, b), x)"),
        ("while(x, |s| s < n, |s| s + 1)", "while(x, |s| lt(s, n), |s| add(s, 1))"),
        ("while(x, c, u)", "while(x, |__scp1| c(__scp1), |__scp2| u(__scp2))"),
        ("while((0, v), |(t, v)| t < n, |(usize t, _)| (t + 1, v))", "while((0, v), |(t, v)| lt(t, n), |(usize t, _)| (add(t, 1), v))"),
        ("while(x, |_| true, |i32[2] s| s)", "while(x, |_| true, |i32[2] s| s)"),
        ("fold(0i32, |x, y| fold(x, |u, v| u + v, y), z)", "fold(0i32, |x, y| fold(x, |u, v| add(u, v), y), z)"),
    })]
    fn operators_are_calls(body_and_expected: (&str, &str)) {
        let (body, expected) = body_and_expected;
        let text = run_to(&format!("fn f() -> i32 {{ {body} }}"), Phase::SCP).unwrap();
        assert_eq!(text, format!("fn f() -> i32 {{\n    {expected}\n}}\n"));
    }

    #[test]
    fn rank_bound_is_minimum_axis_count() {
        let program = parse("fn f(i32[d>2:shp] a, i32[_>0:_] b) -> i32 { 1i32 }");
        let params = &program.fundefs[0].params;
        let rank = |i: usize| match &params[i].ty.shape.0[..] {
            [AxisPattern::Segment { rank, .. }] => rank.clone(),
            other => panic!("expected one segment, got {other:?}"),
        };
        assert!(matches!(rank(0), Rank::Var { name: Some(d), min: 3 } if d.as_str() == "d"));
        assert!(matches!(rank(1), Rank::Var { name: None, min: 1 }));
        assert_eq!(params[0].ty.to_string(), "i32[d>2:shp]");
        assert_eq!(params[1].ty.to_string(), "i32[_>0:_]");
    }

    #[test]
    fn expression_spans_cover_the_source() {
        let src = "fn f(i32 a) -> i32 { g(a) + 1i32 }";
        let program = parse(src);
        let fundef = &program.fundefs[0];
        let ret = &fundef.body.ret;
        assert_eq!(&src[ret.span.range()], "g(a) + 1i32");
        let ParseExprKind::Call(ParseCall { args, .. }) = &ret.kind else {
            panic!("expected a call")
        };
        assert_eq!(&src[args[0].span.range()], "g(a)");
        assert_eq!(&src[fundef.params[0].span.range()], "i32 a");
        assert_eq!(&src[fundef.span.range()], src);
    }

    /// A parenthesised operand's span includes its `(`, so the operator's span starts there.
    #[parameterized(body = { "(a + b) * c", "(x)[0]", "(a)" })]
    fn grouped_spans_start_at_the_paren(body: &str) {
        let src = format!("fn f() -> i32 {{ {body} }}");
        let ret = &parse(&src).fundefs[0].body.ret;
        assert_eq!(&src[ret.span.range()], body);
    }

    /// `(x)` is grouping, not a one-element tuple.
    #[test]
    fn one_element_parens_are_grouping() {
        let ret = &parse("fn f(i32 x) -> i32 { (x) }").fundefs[0].body.ret;
        assert!(
            matches!(ret.kind, ParseExprKind::Var(x) if x.as_str() == "x"),
            "{ret:?}"
        );
    }

    /// A tuple is an ordinary expression: as a result, as an operand, and nested in a call.
    #[parameterized(body_and_expected = {
        ("(x, y)", "(x, y)"),
        ("(x, y) + 1", "add((x, y), 1)"),
        ("1 + (x, y)", "add(1, (x, y))"),
        ("(x, y)[0]", "sel(0, (x, y))"),
        ("g((x, y), h((x, (y, z))))", "g((x, y), h((x, (y, z))))"),
    })]
    fn tuples_are_expressions(body_and_expected: (&str, &str)) {
        let (body, expected) = body_and_expected;
        let text = run_to(&format!("fn f() -> i32 {{ {body} }}"), Phase::SCP).unwrap();
        assert_eq!(text, format!("fn f() -> i32 {{\n    {expected}\n}}\n"));
    }

    #[test]
    fn tuple_span_covers_the_parentheses() {
        let src = "fn f() -> i32 { g((x, y)) }";
        let ret = &parse(src).fundefs[0].body.ret;
        let args = call_args(ret, "g");
        assert!(
            matches!(&args[0].kind, ParseExprKind::Tuple(ParseTuple { elems }) if elems.len() == 2)
        );
        assert_eq!(&src[args[0].span.range()], "(x, y)");
    }

    #[test]
    fn ret_span_covers_the_return_type() {
        let src = "fn f(i32 x) -> (i32, i32[_]) { (x, [x]) } fn g() -> i32[5] { [1i32] }";
        let program = parse(src);
        assert_eq!(&src[program.fundefs[0].ret_span.range()], "(i32, i32[_])");
        assert_eq!(&src[program.fundefs[1].ret_span.range()], "i32[5]");
    }

    /// `t.0` and `f(x).1` are projections spanning their operand and index; `-t.0` negates the
    /// projection, and `a[i].0` projects the selection.
    #[parameterized(body_and_expected = {
        ("t.0", "t.0"),
        ("f(x).1", "f(x).1"),
        ("-t.0", "neg(t.0)"),
        ("a[i].0", "sel(i, a).0"),
        ("(t.0).1", "(t.0).1"),
        ("(x, y).1", "(x, y).1"),
        ("t.10", "t.10"),
    })]
    fn projections(body_and_expected: (&str, &str)) {
        let (body, expected) = body_and_expected;
        let src = format!("fn f() -> i32 {{ {body} }}");
        let text = run_to(&src, Phase::SCP).unwrap();
        assert_eq!(text, format!("fn f() -> i32 {{\n    {expected}\n}}\n"));
        assert_eq!(&src[parse(&src).fundefs[0].body.ret.span.range()], body);
    }

    /// `let (a, b) = e;` is one `let` with a tuple pattern, each annotation before its name.
    #[test]
    fn let_with_several_names_is_a_tuple_pattern() {
        let src = "fn f(i32 x) -> i32 {\n    let (a, b) = f(x);\n    let (i32 c, i32[_] d) = f(x);\n    let (_, e) = f(x);\n    let usize _ = c;\n    a\n}\n";
        let expected = "\
fn f(i32 x) -> i32 {
    let (a, b) = f(x);
    let (i32 c, i32[_] d) = f(x);
    let (_, e) = f(x);
    let usize _ = c;
    a
}
";
        let text = run_to(src, Phase::SCP).unwrap();
        assert_eq!(text, expected);
        assert_eq!(run_to(&text, Phase::SCP).unwrap(), expected);
    }

    /// The `let` has the span of the whole statement; each binder that of its type and name.
    #[test]
    fn tuple_pattern_spans() {
        let src = "fn f(i32 x) -> i32 { let (a, i32 bb) = f(x); a }";
        let stmts = &parse(src).fundefs[0].body.stmts;
        assert_eq!(stmts.len(), 1);
        let ParseStmt::Let(l) = &stmts[0] else {
            panic!("expected an assignment, got {:?}", stmts[0])
        };
        assert_eq!(&src[l.span.range()], "let (a, i32 bb) = f(x);");
        assert_eq!(&src[l.rhs.span.range()], "f(x)");
        let ParsePattern::Tuple { elems, span } = &l.pat else {
            panic!("expected a tuple pattern, got {:?}", l.pat)
        };
        assert_eq!(&src[span.range()], "(a, i32 bb)");
        assert_eq!(&src[elems[0].span.range()], "a");
        assert_eq!(&src[elems[1].span.range()], "i32 bb");
    }

    /// Partitions in source order, each with its own index variable name and optional `lb`.
    #[test]
    fn comprehension_with_several_partitions() {
        let ret = parse_body("[0 : [1] <= i < [x]; let y = i; y : i < [x]; 2 : j < [3]]");
        let ParseExprKind::Tensor(t) = ret.kind else {
            panic!("expected a comprehension, got {ret:?}")
        };
        let summary: Vec<_> = t
            .parts
            .iter()
            .map(|p| (p.iv.as_str(), p.lb.is_some(), p.body.stmts.len()))
            .collect();
        assert_eq!(summary, [("i", true, 0), ("i", false, 1), ("j", false, 0)]);
    }

    /// Without a statement after `[` and a `:` after the first expression, `[ .. ]` is an array
    /// literal spanning its brackets, even when an element is a comprehension.
    #[parameterized(body_and_len = {
        ("[]", 0),
        ("[x]", 1),
        ("[x, y]", 2),
        ("[[x : i < [2]], [1, 2]]", 2),
    })]
    fn brackets_without_colon_are_arrays(body_and_len: (&str, usize)) {
        let (body, len) = body_and_len;
        let ret = parse_body(body);
        assert!(
            matches!(&ret.kind, ParseExprKind::Array(ParseArray { elems }) if elems.len() == len),
            "{ret:?}"
        );
        assert_eq!(ret.span.range().len(), body.len());
    }

    /// A statement after `[`, or a `:` after the first expression, makes a comprehension. One
    /// partition without statements prints on one line, anything else in the block layout. The
    /// output parses back unchanged.
    #[parameterized(body_and_expected = {
        ("[x : i < n]", "[x : i < n]"),
        ("[a[iv] : iv < shp]", "[sel(iv, a) : iv < shp]"),
        ("[let y = i; y : i < n]", "[\n        let y = i;\n        y : i < n\n    ]"),
        ("[debug_print(x); x : i < n]", "[\n        debug_print(x);\n        x : i < n\n    ]"),
        ("[[a : j < m] : i < n]", "[[a : j < m] : i < n]"),
        ("[x : [r, r] <= iv < shp - r]", "[x : [r, r] <= iv < sub(shp, r)]"),
        ("[[1, 2] : i < [3]]", "[[1, 2] : i < [3]]"),
        ("[1 : i < [2]; 2 : i < [4]]", "[\n        1 : i < [2];\n        2 : i < [4]\n    ]"),
        ("[1 : i < [2]; let y = i; y : i < [4]]", "[\n        1 : i < [2];\n        let y = i;\n        y : i < [4]\n    ]"),
        ("g([[x : i < n]\n    : j < m])", "g([[x : i < n] : j < m])"),
    })]
    fn brackets_with_colon_are_comprehensions(body_and_expected: (&str, &str)) {
        let (body, expected) = body_and_expected;
        let text = run_to(&format!("fn f() -> i32 {{ {body} }}"), Phase::SCP).unwrap();
        assert_eq!(text, format!("fn f() -> i32 {{\n    {expected}\n}}\n"));
        assert_eq!(run_to(&text, Phase::SCP).unwrap(), text);
    }

    /// The stencil of the design: a nested comprehension in the first partition's result, and
    /// each range on its own line.
    #[test]
    fn stencil_comprehension() {
        let src = "\
fn stencil(f64[2:shp] arr, f64[n,n] w) -> f64[2:shp] {
    let r = n / 2;
    [
        sum([w[ov] * arr[iv + ov - r] : ov < [n,n]])
            : [r,r] <= iv < shp-r;
        arr[iv]
            : iv < shp
    ]
}
";
        let expected = "\
fn stencil(f64[2:shp] arr, f64[n,n] w) -> f64[2:shp] {
    let r = div(n, 2);
    [
        sum([mul(sel(ov, w), sel(sub(add(iv, ov), r), arr)) : ov < [n, n]]) : [r, r] <= iv < sub(shp, r);
        sel(iv, arr) : iv < shp
    ]
}
";
        assert_eq!(run_to(src, Phase::SCP).unwrap(), expected);
    }

    /// An index vector of names becomes a fresh index variable and one selection per name at
    /// the start of the body, with or without a lower bound; `[]` adds no selections. The
    /// output parses back unchanged.
    #[parameterized(partition_and_expected = {
        ("x : [i, j] < [m, n]", "[\n        let i = @selVxA([0], __scp1);\n        let j = @selVxA([1], __scp1);\n        x : __scp1 < [m, n]\n    ]"),
        ("let y = i; y : [1] <= [i] < [m]", "[\n        let i = @selVxA([0], __scp1);\n        let y = i;\n        y : [1] <= __scp1 < [m]\n    ]"),
        ("x : [] < []", "[x : __scp1 < []]"),
    })]
    fn index_vector_expands(partition_and_expected: (&str, &str)) {
        let (partition, expected) = partition_and_expected;
        let header = "fn f(usize m, usize n, usize x) -> usize[_] {\n    ";
        let src = format!("{header}[{partition}]\n}}\n");
        let expected = format!("{header}{expected}\n}}\n");
        let text = run_to(&src, Phase::SCP).unwrap();
        assert_eq!(text, expected);
        assert_eq!(run_to(&text, Phase::SCP).unwrap(), expected);
    }

    /// Every statement of an index-vector expansion, and its parts, has the span of its name.
    #[test]
    fn index_vector_spans() {
        let ret = parse_body("[0 : [ii, j] < [x, x]]");
        let src = "fn f(i32 x) -> i32 { [0 : [ii, j] < [x, x]] }";
        let ParseExprKind::Tensor(t) = ret.kind else {
            panic!("expected a comprehension, got {ret:?}")
        };
        let stmts = &t.parts[0].body.stmts;
        assert_eq!(stmts.len(), 2);
        for (stmt, name) in stmts.iter().zip(["ii", "j"]) {
            let ParseStmt::Let(l) = stmt else {
                panic!("expected an assignment, got {stmt:?}")
            };
            assert_eq!(&src[l.span.range()], name);
            assert_eq!(&src[l.rhs.span.range()], name);
        }
    }

    #[parameterized(src_and_expected = {
        ("iffy", Token::Identifier(Symbol::intern("iffy"))),
        ("fnord", Token::Identifier(Symbol::intern("fnord"))),
        ("fold_sum", Token::Identifier(Symbol::intern("fold_sum"))),
        ("boolean", Token::Identifier(Symbol::intern("boolean"))),
        ("letter", Token::Identifier(Symbol::intern("letter"))),
        ("if", Token::If),
        ("let", Token::Let),
        ("fold", Token::Fold),
        ("while", Token::While),
        ("whilst", Token::Identifier(Symbol::intern("whilst"))),
        ("bool", Token::BoolType),
    })]
    fn keywords_are_whole_words(src_and_expected: (&str, Token)) {
        let (src, expected) = src_and_expected;
        let tokens: Vec<_> = Lexer::new(src).map(|(token, _)| token).collect();
        assert_eq!(tokens, [expected]);
    }

    #[test]
    fn integer_overflow_is_a_diagnostic() {
        let src = "fn f() -> i32 { 99999999999i32 }";
        let diags = run_to(src, Phase::SCP).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(
            diags[0].message,
            "integer literal `99999999999i32` does not fit its type"
        );
        assert_eq!(&src[diags[0].span.range()], "99999999999i32");
    }

    /// The result expression of `fn f(i32 x) -> i32 { body }`.
    fn parse_body(body: &str) -> ParseExpr {
        let mut program = parse(&format!("fn f(i32 x) -> i32 {{ {body} }}"));
        *program.fundefs.remove(0).body.ret
    }

    #[parameterized(body_and_expected = {
        ("-5i32", Const::I32(-5)),
        ("-2147483648i32", Const::I32(i32::MIN)),
        ("-9223372036854775808i64", Const::I64(i64::MIN)),
        ("-2.5", Const::F32(-2.5)),
        ("-2.5f64", Const::F64(-2.5)),
    })]
    fn negative_literals_are_constants(body_and_expected: (&str, Const)) {
        let (body, expected) = body_and_expected;
        let ret = parse_body(body);
        assert!(
            matches!(&ret.kind, ParseExprKind::Const(c) if *c == expected),
            "{ret:?}"
        );
        assert_eq!(ret.span.range().len(), body.len());
    }

    /// A call to `name` and its arguments.
    fn call_args<'a>(e: &'a ParseExpr, name: &str) -> &'a [ParseExpr] {
        match &e.kind {
            ParseExprKind::Call(ParseCall { name: n, args }) if n.as_str() == name => args,
            other => panic!("expected a call to {name}, got {other:?}"),
        }
    }

    #[parameterized(body_and_rhs = { ("x - 1i32", 1), ("x - -1i32", -1) })]
    fn binary_minus_is_subtraction(body_and_rhs: (&str, i32)) {
        let (body, rhs) = body_and_rhs;
        let ret = parse_body(body);
        let args = call_args(&ret, "sub");
        assert!(matches!(args[0].kind, ParseExprKind::Var(x) if x.as_str() == "x"));
        assert!(matches!(args[1].kind, ParseExprKind::Const(Const::I32(v)) if v == rhs));
    }

    #[parameterized(body = { "-x", "-(1i32)" })]
    fn other_prefix_minus_is_negation(body: &str) {
        let ret = parse_body(body);
        assert_eq!(call_args(&ret, "neg").len(), 1);
    }

    #[parameterized(body = { "-1u32", "-1", "- 1usize", "-7u64" })]
    fn negated_unsigned_literal_is_a_diagnostic(body: &str) {
        let src = format!("fn f() -> u32 {{ {body} }}");
        let diags = run_to(&src, Phase::SCP).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(
            diags[0].message,
            format!("an unsigned literal cannot be negative: `{body}`")
        );
        assert_eq!(&src[diags[0].span.range()], body);
    }

    #[parameterized(body_and_rhs = { ("x - 1u32", Const::U32(1)), ("x - 1", Const::Usize(1)) })]
    fn binary_minus_unsigned_is_subtraction(body_and_rhs: (&str, Const)) {
        let (body, rhs) = body_and_rhs;
        let ret = parse_body(body);
        let args = call_args(&ret, "sub");
        assert!(matches!(args[0].kind, ParseExprKind::Var(x) if x.as_str() == "x"));
        assert!(matches!(&args[1].kind, ParseExprKind::Const(c) if *c == rhs));
    }

    #[parameterized(body = { "2147483648i32", "-2147483649i32", "9223372036854775808i64" })]
    fn signed_literal_out_of_range_is_a_diagnostic(body: &str) {
        let src = format!("fn f() -> i32 {{ {body} }}");
        let diags = run_to(&src, Phase::SCP).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(
            diags[0].message,
            format!("integer literal `{body}` does not fit its type")
        );
        assert_eq!(&src[diags[0].span.range()], body);
    }

    #[parameterized(src_and_message = {
        ("fn f(i32[d>=0:shp] a) -> i32 { a }", "a rank bound is written `d>k` (at least k+1 axes); `>=` is not allowed"),
        ("fn f() -> i32 { a < b < c }", "comparison operators do not chain; add parentheses"),
        ("fn f() -> i32 { @foo(a) }", "unknown primitive `@foo` with 1 argument(s)"),
        ("fn f() -> i32 { @addSxS(a) }", "unknown primitive `@addSxS` with 1 argument(s)"),
        ("fn f() -> i32 { [a : [0] < n] }", "expected an index variable"),
        ("fn f() -> i32 { [a : [i, j + 1] < n] }", "expected an index variable"),
        ("fn f() -> i32 { [a : 1 < n] }", "expected an index variable or a vector of index variables"),
        ("fn f() -> i32 { [a : [0] <= f(i) < n] }", "expected an index variable or a vector of index variables"),
        ("fn f() -> i32 { [a : [i, i] < n] }", "index variable `i` appears twice in the index vector"),
        ("fn f() -> i32 { a", "unexpected end of input"),
        ("x = 1;", "expected a function definition, found Identifier(\"x\")"),
        ("fn f() -> (i32) { a }", "a tuple type has at least two elements"),
        ("fn f() -> i32 { t.0.1 }", "expected a tuple index, found RealValue(0.1)"),
        ("fn f() -> i32 { t.0u32 }", "expected a tuple index, found U32Value(0)"),
        ("fn f() -> i32 { t.x }", "expected a tuple index, found Identifier(\"x\")"),
        ("fn f() -> i32 { let i32[>] a = x; a }", "expected an axis pattern, found Gt"),
        ("fn f(myty x) -> i32 { x }", "expected a base type, found Identifier(\"myty\")"),
        // Lexed word-wise: `boolean` is an identifier, not `bool` followed by `ean`.
        ("fn f(boolean b) -> i32 { b }", "expected a base type, found Identifier(\"boolean\")"),
        ("fn f() -> i32 { let a, b = x; a }", "write `let (a, b) = e;`: a tuple pattern needs parentheses"),
        ("fn f() -> i32 { let a: i32 = x; a }", "write `let T y = e;`: the type comes before the name"),
        ("fn f() -> i32 { let (a) = x; a }", "a tuple pattern needs at least two elements"),
        ("fn f() -> i32 { let () = x; 1 }", "expected an identifier, found RParen"),
        ("fn f() -> i32 { let let = x; x }", "expected an identifier, found Let"),
        ("fn f() -> i32 { [1 : i < [2];] }", "expected an expression, found RSquare"),
        // `[`: the choice between array literal and comprehension is made once.
        ("fn f() -> i32 { [a, b : i < n] }", "expected RSquare, found Colon"),
        ("fn f() -> i32 { [x :] }", "expected an expression, found RSquare"),
        ("fn f() -> i32 { [let y = 1; y] }", "expected Colon, found RSquare"),
        ("fn f() -> i32 { [let y = 1; y, 2] }", "expected Colon, found Comma"),
        // The old syntax gets the generic error (Q1).
        ("fn f() -> i32 { { 1 | i < [3] } }", "expected an expression, found LBrace"),
        ("fn f() -> i32 { a | b }", "expected RBrace, found Bar"),
        ("fn f(i32 a) -> i32 { let f = |a, b| a; 1i32 }", "a closure is only allowed as the function argument of `fold` or `while`"),
        ("fn f(i32 a) -> i32 { fold(|a, b| a, |a, b| a, a) }", "a closure is only allowed as the function argument of `fold` or `while`"),
        ("fn f(i32 a) -> i32 { fold(0, |a| a, a) }", "a fold closure takes exactly two parameters, found 1"),
        ("fn f(i32 a) -> i32 { fold(0, |a, b, c| a, a) }", "a fold closure takes exactly two parameters, found 3"),
        ("fn f(i32 a) -> i32 { fold(0, |(t, v)| t, a) }", "a fold closure parameter cannot be a tuple pattern"),
        ("fn f(i32 a) -> i32 { fold(0, |(t)| t, a) }", "a tuple pattern needs at least two elements"),
        ("fn f(i32 a) -> i32 { while(a, |s| s) }", "`while` takes three arguments: `while(init, cond, update)`"),
        ("fn f(i32 a) -> i32 { while(a, g) }", "`while` takes three arguments: `while(init, cond, update)`"),
        ("fn f(i32 a) -> i32 { while(a, g, h, k) }", "`while` takes three arguments: `while(init, cond, update)`"),
        ("fn f(i32 a) -> i32 { while(a, g, h", "`while` takes three arguments: `while(init, cond, update)`"),
        ("fn f(i32 a) -> i32 { while(a, |s, t| s, h) }", "a while closure takes exactly one parameter, found 2"),
        ("fn f(i32 a) -> i32 { while(a, +, h) }", "a `while` function must be a closure or a function name: write `|x| -x`"),
        ("fn f(i32 a) -> i32 { while(a, g, @negS) }", "a `while` function must be a closure or a function name: write `|x| -x`"),
        ("fn f(i32 a) -> i32 { let while = a; a }", "expected an identifier, found While"),
        ("fn f(i32 a) -> i32 { fold(0, g(x, _, _), a) }", "the hole syntax `f(.., _, ..)` was removed: write `|a, b| f(.., a, .., b)`"),
        ("fn f(i32 a) -> i32 { fold(0, @negS, a) }", "unknown primitive `@negS` with 2 argument(s)"),
    })]
    fn syntax_errors(src_and_message: (&str, &str)) {
        let (src, message) = src_and_message;
        assert_eq!(errors(src, Phase::SCP), [message]);
    }

    /// An assignment without `let` is reported at its left-hand side. Before `,` the message
    /// also hints at a tuple result without parentheses.
    #[parameterized(body_and_lhs = {
        ("y = x; y", "y"),
        ("let a = x; b = a; b", "b"),
        ("y: i32 = x; y", "y"),
    })]
    fn missing_let_is_a_diagnostic(body_and_lhs: (&str, &str)) {
        let (body, lhs) = body_and_lhs;
        let src = format!("fn f(i32 x) -> i32 {{ {body} }}");
        let diags = run_to(&src, Phase::SCP).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].message, "an assignment starts with `let`");
        assert_eq!(&src[diags[0].span.range()], lhs);
    }

    /// A result followed by `,` may be a tuple result without parentheses (`{ a, b }`) or an
    /// assignment without `let`; the message names both.
    #[parameterized(body_and_lhs = {
        ("a, b", "a"),
        ("a, b = g(x); a", "a"),
    })]
    fn result_before_comma_hints_at_tuple(body_and_lhs: (&str, &str)) {
        let (body, lhs) = body_and_lhs;
        let src = format!("fn f(i32 x) -> i32 {{ {body} }}");
        let diags = run_to(&src, Phase::SCP).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(
            diags[0].message,
            "an assignment starts with `let`; a tuple result needs parentheses, `(a, b)`"
        );
        assert_eq!(&src[diags[0].span.range()], lhs);
    }

    /// A tuple index with a leading zero is an error at the index, as in Rust.
    #[parameterized(body_and_index = {
        ("t.01", "01"),
        ("t.00", "00"),
    })]
    fn tuple_index_with_leading_zero_is_a_diagnostic(body_and_index: (&str, &str)) {
        let (body, index) = body_and_index;
        let src = format!("fn f() -> i32 {{ {body} }}");
        let diags = run_to(&src, Phase::SCP).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(
            diags[0].message,
            format!("a tuple index has no leading zeros: `{index}`")
        );
        assert_eq!(&src[diags[0].span.range()], index);
    }

    /// An intrinsic declaration desugars to a fundef whose body is one `Intrinsic`. `i32[]` is a
    /// scalar, and the fundef and its body span the whole declaration.
    #[parameterized(decl_and_expected = {
        (
            r#"intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";"#,
            "fn sqrt(f64 arg0) -> f64 {\n    intrinsic \"llvm.sqrt\"(arg0) -> f64\n}\n",
        ),
        (
            r#"intrinsic fn f(i32[], i32[]) -> i32[] = "add";"#,
            "fn f(i32 arg0, i32 arg1) -> i32 {\n    intrinsic \"add\"(arg0, arg1) -> i32\n}\n",
        ),
        (
            r#"intrinsic fn lt(u32, u32) -> bool = "icmp ult";"#,
            "fn lt(u32 arg0, u32 arg1) -> bool {\n    intrinsic \"icmp ult\"(arg0, arg1) -> bool\n}\n",
        ),
        (
            r#"intrinsic fn c() -> usize = "llvm.readcyclecounter";"#,
            "fn c() -> usize {\n    intrinsic \"llvm.readcyclecounter\"() -> usize\n}\n",
        ),
    })]
    fn intrinsic_declarations_desugar(decl_and_expected: (&str, &str)) {
        let (decl, expected) = decl_and_expected;
        assert_eq!(run_to(decl, Phase::SCP).unwrap(), expected);
        let fundef = &parse(decl).fundefs[0];
        assert_eq!(fundef.span, Span::new(0, decl.len() as u32));
        assert_eq!(fundef.body.ret.span, fundef.span);
    }

    /// Each rejected declaration is reported once, at the text in the second field.
    #[parameterized(decl_message_and_at = {
        (r#"intrinsic fn f(f64[.]) -> f64 = "llvm.sqrt";"#, "expected", "."),
        (r#"intrinsic fn f(f64[*]) -> f64 = "llvm.sqrt";"#, "expected", "*"),
        (
            r#"intrinsic fn f(f64[n]) -> f64 = "llvm.sqrt";"#,
            "an intrinsic's parameters and result are scalars of a base type",
            "f64[n]",
        ),
        (
            r#"intrinsic fn f(f64) -> f64[3] = "llvm.sqrt";"#,
            "an intrinsic's parameters and result are scalars of a base type",
            "f64[3]",
        ),
        (
            r#"intrinsic fn f(f64) -> (f64, f64) = "llvm.sqrt";"#,
            "an intrinsic's parameters and result are scalars of a base type",
            "(",
        ),
        (
            r#"intrinsic fn f(i32) -> i32 = "load";"#,
            "neither an LLVM intrinsic",
            r#""load""#,
        ),
        (
            r#"intrinsic fn f(f64[0:shp]) -> f64 = "llvm.sqrt";"#,
            "an intrinsic's parameters and result are scalars of a base type",
            "f64[0:shp]",
        ),
        (
            r#"intrinsic fn f(f64[0:_]) -> f64 = "llvm.sqrt";"#,
            "an intrinsic's parameters and result are scalars of a base type",
            "f64[0:_]",
        ),
        (
            r#"intrinsic fn f(f64) -> f64[0:shp] = "llvm.sqrt";"#,
            "an intrinsic's parameters and result are scalars of a base type",
            "f64[0:shp]",
        ),
        (r#"intrinsic fn f(i32) -> i32 = "add nsw";"#, "whitespace", r#""add nsw""#),
        (r#"intrinsic fn f(i32) -> i32 = "add;"#, "expected a string", r#""add;"#),
        (r#"intrinsic fn f(i32) -> i32 = add;"#, "expected a string", "add"),
        (r#"intrinsic fn f(i32 x) -> i32 = "add";"#, "expected", "x"),
        (r#"intrinsic fn f(i32) -> i32 = "add""#, "unexpected end of input", ""),
    })]
    fn bad_intrinsic_declarations(decl_message_and_at: (&str, &str, &str)) {
        let (decl, message, at) = decl_message_and_at;
        let diags = run_to(decl, Phase::SCP).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert!(diags[0].message.contains(message), "{}", diags[0].message);
        assert_eq!(&decl[diags[0].span.range()], at);
    }

    /// `intrinsic` is a keyword, so it is not an identifier.
    #[test]
    fn intrinsic_is_not_an_identifier() {
        let src = "fn f(i32 intrinsic) -> i32 { 1i32 }";
        let diags = run_to(src, Phase::SCP).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert!(
            diags[0].message.contains("expected an identifier"),
            "{}",
            diags[0].message
        );
        assert_eq!(&src[diags[0].span.range()], "intrinsic");
    }

    /// A result starting with `(` is parsed once, so deep nesting of grouped conditionals
    /// (exponential when the S7 parser re-parsed each group) stays fast.
    #[test]
    fn nested_parentheses_parse_in_one_pass() {
        let depth = 30;
        let mut body = "c".to_string();
        for _ in 0..depth {
            body = format!("(if c {{ ({body}) }} else {{ c }})");
        }
        let src = format!("fn f(bool c) -> bool {{ {body} }}");
        let start = std::time::Instant::now();
        parse(&src);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(1),
            "took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn syntax_error_renders_with_span() {
        let src = "fn f() -> i32 {\n    let x = ;\n    x\n}\n";
        let diags = run_to(src, Phase::SCP).unwrap_err();
        let out = render(&diags, "t.imp", src);
        assert!(
            out.contains("error: expected an expression, found Semicolon"),
            "{out}"
        );
        assert!(out.contains("t.imp:2:13"), "{out}");
    }

    /// Q18: `i32[]` is `i32`.
    #[test]
    fn empty_brackets_are_a_scalar_type() {
        let text = run_to("fn f(i32[] x) -> i32[] { x }", Phase::SCP).unwrap();
        assert!(text.contains("fn f(i32 x) -> i32"), "{text}");
    }
}
