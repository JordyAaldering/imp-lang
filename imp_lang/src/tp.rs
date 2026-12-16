//! # Type patterns (`tp`)
//!
//! Validate the parsed type patterns (`CTP`) and define their pattern variables in each
//! fundef's shape prelude (`ATP`), on the parse form.

mod analyse_tp;
mod validate_tp;

pub use analyse_tp::analyse_tp;
pub use validate_tp::validate_tp;

#[cfg(test)]
mod tests {
    use crate::{
        Phase,
        common::span::Span,
        test_util::{errors, run_to},
    };
    use parameterized::parameterized;

    /// The source text that the single diagnostic of `src` at `phase` points at.
    fn error_at(src: &str, phase: Phase) -> (String, &str) {
        let diags = run_to(src, phase).expect_err("expected a diagnostic");
        assert_eq!(diags.len(), 1, "{diags:?}");
        let Span { lo, hi } = diags[0].span;
        (diags[0].message.clone(), &src[lo as usize..hi as usize])
    }

    /// D10, Q32: one error per underived parameter, naming the rank variables of its underived
    /// segments. Q31: a position counts from the front until a segment is subtracted.
    #[parameterized(src_msg = {
        ("fn k(i32[d1:s1, d2:s2] a) -> i32 { 1i32 }", "ambiguous split of `a`: the rank of `d1`, `d2` cannot be derived"),
        ("fn m(i32[d:s, d:t] a) -> i32 { 1i32 }", "ambiguous split of `a`: the rank of `d` cannot be derived"),
        ("fn m(i32[d>0:s, d:t] a) -> i32 { 1i32 }", "ambiguous split of `a`: the rank of `d` cannot be derived"),
        ("fn f(i32[d:s, n:t, n] a) -> i32 { 1i32 }", "ambiguous split of `a`: the rank of `d`, `n` cannot be derived"),
        ("fn f(i32[d:s, n, n:t] a) -> i32 { 1i32 }", "ambiguous split of `a`: the rank of `d`, `n` cannot be derived"),
        ("fn f(i32 x, i32[_:_, _:_] a) -> i32 { 1i32 }", "ambiguous split of `a`: the rank of a segment cannot be derived"),
    })]
    fn ctp_rejects_ambiguous_split_at_param(src_msg: (&str, &str)) {
        let (src, expected_msg) = src_msg;
        let (msg, at) = error_at(src, Phase::CTP);
        assert_eq!(msg, expected_msg);
        assert_eq!(
            at,
            &src[src.find("i32[").unwrap()..src.find(") ->").unwrap()]
        );
    }

    /// D10: each underived parameter gets its own error.
    #[test]
    fn ctp_reports_each_underived_param() {
        let src = "fn f(i32[d:s, e:t] a, i32[_:_, _:_] b) -> i32 { 1i32 }";
        let msgs = errors(src, Phase::CTP);
        assert_eq!(
            msgs,
            [
                "ambiguous split of `a`: the rank of `d`, `e` cannot be derived",
                "ambiguous split of `b`: the rank of a segment cannot be derived",
            ]
        );
    }

    /// D10: a name used as a number and as a shape, in either order, is reported at the
    /// parameter where both uses have occurred.
    #[parameterized(src_at = {
        ("fn c(i32[n] a, i32[_:n] b) -> i32 { 1i32 }", "i32[_:n] b"),
        ("fn c(i32[_:n] a, i32[n] b) -> i32 { 1i32 }", "i32[n] b"),
        ("fn c(i32[n:n] a) -> i32 { 1i32 }", "i32[n:n] a"),
    })]
    fn ctp_rejects_number_shape_clash(src_at: (&str, &str)) {
        let (src, expected_at) = src_at;
        let (msg, at) = error_at(src, Phase::CTP);
        assert_eq!(
            msg,
            "pattern variable `n` is used both as a number (an extent or a rank) and as a shape"
        );
        assert_eq!(at, expected_at);
    }

    /// Q33: a clash that the return type completes is reported once at the return type.
    #[parameterized(src_var = {
        ("fn f(i32[d:s] a) -> i32[d:d] { a }", "d"),
        ("fn h(i32[n] a) -> i32[d:d] { a }", "d"),
        ("fn f(i32[_:s] a) -> (i32[s], i32[s, s]) { (a, a) }", "s"),
    })]
    fn ctp_rejects_number_shape_clash_in_return_type(src_var: (&str, &str)) {
        let (src, var) = src_var;
        let (msg, at) = error_at(src, Phase::CTP);
        assert_eq!(
            msg,
            format!(
                "pattern variable `{var}` is used both as a number (an extent or a rank) and as a shape"
            )
        );
        assert_eq!(
            at,
            &src[src.find("->").unwrap() + 3..src.find(" {").unwrap()]
        );
    }

    /// Q33: a clash within the parameters is reported only at the parameter, even when the
    /// return type repeats it.
    #[test]
    fn ctp_param_clash_not_reported_again_at_return_type() {
        let src = "fn c(i32[n:n] a) -> i32[n:n] { a }";
        let diags = run_to(src, Phase::CTP).expect_err("expected a diagnostic");
        let got: Vec<(&str, &str)> = diags
            .iter()
            .map(|d| {
                (
                    d.message.as_str(),
                    &src[d.span.lo as usize..d.span.hi as usize],
                )
            })
            .collect();
        assert_eq!(
            got,
            [(
                "pattern variable `n` is used both as a number (an extent or a rank) and as a shape",
                "i32[n:n] a"
            )]
        );
    }

    /// D10: a `usize` parameter may be an extent or a rank and a `usize` vector a shape in
    /// another parameter's pattern (value occurrences). The value of `d` derives the split
    /// (rule 1).
    #[parameterized(src = {
        "fn f(usize d, i32[d:s, e:t] a) -> i32 { 1i32 }",
        "fn f(usize d, i32[d:s] a) -> i32 { 1i32 }",
        "fn r(usize n, i32[n] a) -> i32 { 1i32 }",
        "fn t(usize[k] shp, i32[k:shp, _:_] a) -> i32 { 1i32 }",
        "fn f(usize[1:q] v, i32[_:v] a) -> i32 { 1i32 }",
    })]
    fn ctp_accepts_value_occurrences(src: &str) {
        run_to(src, Phase::CTP).unwrap();
    }

    /// D10: derivation is per parameter and order-independent, and the return type may use
    /// return-only variables and `_:_` (Q6). `i32[]` is `i32` (Q18).
    #[parameterized(src = {
        "fn h(i32[d1:s1, d2:s2] a, usize[d1] b) -> i32 { 1i32 }",
        "fn foo(i32[d:s] a, i32[e:t] b) -> i32 { 1i32 }",
        "fn foo(i32[d:s] a, i32[_:_] b) -> i32 { 1i32 }",
        "fn cat(i32[n] a, i32[m] b) -> usize[o] { [1] }",
        "fn f(i32[n] a) -> i32[_:_] { a }",
        "fn bar(i32[n] a) -> i32[d:shp] { a }",
        "fn f(i32 x) -> (i32, i32[_:_]) { (x, x) }",
        "fn f(i32[] x) -> i32[] { x }",
    })]
    fn ctp_accepts_derivable_signatures(src: &str) {
        run_to(src, Phase::CTP).unwrap();
    }

    /// D10: a parameter in its own pattern is rejected at that parameter, once, and not also
    /// as a misuse.
    #[parameterized(src_var_at = {
        ("fn f(i32[a, n] a) -> i32 { 1i32 }", "a", "i32[a, n] a"),
        ("fn f(i32[d:s] d) -> i32 { 1i32 }", "d", "i32[d:s] d"),
        ("fn f(i32[2:s] s) -> i32 { 1i32 }", "s", "i32[2:s] s"),
        ("fn foo(usize[n] n) -> i32 { 1i32 }", "n", "usize[n] n"),
    })]
    fn ctp_rejects_parameter_in_its_own_pattern(src_var_at: (&str, &str, &str)) {
        let (src, var, expected_at) = src_var_at;
        let (msg, at) = error_at(src, Phase::CTP);
        assert_eq!(msg, format!("parameter `{var}` occurs in its own pattern"));
        assert_eq!(at, expected_at);
    }

    /// D10, Q81, Q82: a parameter in another parameter's pattern where its value does not fit
    /// is rejected at the parameter whose type names it, once per name.
    #[parameterized(src_msg_at = {
        ("fn f(i32 n, i32[n, n] a) -> i32 { 1i32 }", "parameter `n` is used as an extent but is not `usize`", "i32[n, n] a"),
        ("fn f(f32 n, i32[n] a) -> i32 { 1i32 }", "parameter `n` is used as an extent but is not `usize`", "i32[n] a"),
        ("fn f(usize[3] v, i32[v] a) -> i32 { 1i32 }", "parameter `v` is used as an extent but is not a scalar", "i32[v] a"),
        ("fn f(usize[_:_] v, i32[_:v] a) -> i32 { 1i32 }", "parameter `v` is used as a shape but is not a vector", "i32[_:v] a"),
        ("fn f(i32[k] v, i32[k:v] a) -> i32 { 1i32 }", "parameter `v` is used as a shape but is not `usize`", "i32[k:v] a"),
    })]
    fn ctp_rejects_misused_param_in_param_pattern(src_msg_at: (&str, &str, &str)) {
        let (src, expected_msg, expected_at) = src_msg_at;
        let (msg, at) = error_at(src, Phase::CTP);
        assert_eq!(msg, expected_msg);
        assert_eq!(at, expected_at);
    }

    /// Q39: a parameter used as a number and as a shape gets only its misuse error, not also
    /// the clash.
    #[test]
    fn ctp_misused_param_has_no_clash_error() {
        let (msg, at) = error_at(
            "fn f(usize n, i32[n] a, i32[_:n] b) -> i32 { 1i32 }",
            Phase::CTP,
        );
        assert_eq!(msg, "parameter `n` is used as a shape but is not a vector");
        assert_eq!(at, "i32[_:n] b");
    }

    /// Q82: a parameter as a return rank must be a `usize` scalar.
    #[test]
    fn ctp_param_as_return_rank_must_be_usize() {
        let msgs = errors("fn f(i32 d) -> i32[d:s] { 1i32 }", Phase::CTP);
        assert_eq!(msgs, ["parameter `d` is used as a rank but is not `usize`"]);
    }

    /// Q81, Q82: a parameter name in the return type where its value does not fit is rejected at
    /// the return type, once per name, with a message for the kind of misuse. A wrong rank wins
    /// over a wrong base type.
    #[parameterized(src_msg = {
        ("fn f(i32[n] x) -> i32[x] { x }", "parameter `x` is used as an extent but is not a scalar"),
        ("fn f(i32[d:s] x) -> i32[d:x] { x }", "parameter `x` is used as a shape but is not a vector"),
        ("fn f(i32[n] x) -> (i32[x], i32[x, x]) { (x, x) }", "parameter `x` is used as an extent but is not a scalar"),
        ("fn f(usize n, i32[d:s] a) -> i32[d:n] { a }", "parameter `n` is used as a shape but is not a vector"),
        ("fn f(i32[n] x) -> i32[x:_] { x }", "parameter `x` is used as a rank but is not a scalar"),
        ("fn f(usize n, i32[2] x) -> (usize[n], i32[x]) { (n, x) }", "parameter `x` is used as an extent but is not a scalar"),
        ("fn f(f32 n) -> i32[n] { [1i32] }", "parameter `n` is used as an extent but is not `usize`"),
        ("fn f(i32[o] sv, i32[o:s] a) -> i32[o:sv] { a }", "parameter `sv` is used as a shape but is not `usize`"),
        ("fn f(i32[o, p] sv, i32[o:s] a) -> i32[o:sv] { a }", "parameter `sv` is used as a shape but is not a vector"),
    })]
    fn ctp_rejects_misused_param_in_return_type(src_msg: (&str, &str)) {
        let (src, expected_msg) = src_msg;
        let (msg, at) = error_at(src, Phase::CTP);
        assert_eq!(msg, expected_msg);
        assert_eq!(
            at,
            &src[src.find("->").unwrap() + 3..src.find(" {").unwrap()]
        );
    }

    /// Q81, Q82, D10: the return type may use a scalar `usize` parameter as an extent or a rank
    /// and a vector `usize` parameter as a segment's shape.
    #[parameterized(src = {
        "fn f(i32[n] x) -> i32[n] { x }",
        "fn f(usize n) -> usize[n] { [n] }",
        "fn f(usize n, i32[d:s] a) -> i32[n:s] { a }",
        "fn f(usize[o] sv, i32[o:s] a) -> i32[o:sv] { a }",
        "fn f(usize[1:s] sv, i32[1:q] a) -> i32[1:sv] { a }",
        "fn f(usize[2] sv, i32[3:q] a) -> i32[3:sv] { a }",
    })]
    fn ctp_accepts_param_value_in_return_type(src: &str) {
        run_to(src, Phase::CTP).unwrap();
    }

    #[test]
    fn ctp_accepts_shared_pattern_variables() {
        run_to("fn f(i32[n] a, i32[n] b) -> i32[n] { a }", Phase::CTP).unwrap();
    }

    #[test]
    fn ctp_accepts_bound_ranks() {
        let src =
            "fn f(i32[d:shp] a, i32[d:t] b, i32[5:u] c) -> (i32[d:shp], i32[d>0:_]) { (a, b) }";
        run_to(src, Phase::CTP).unwrap();
    }

    /// Items after the subtracted segment are placed from the back, also when they define
    /// variables.
    #[parameterized(src = {
        "fn f(i32[d:s, n] a) -> i32 { 1i32 }",
        "fn f(i32[n, d:s, n:t] a) -> i32 { 1i32 }",
        "fn f(i32[d:s, 2:t, _] a) -> i32 { 1i32 }",
        "fn f(usize[n] b, i32[d:s, n:t] a) -> i32 { 1i32 }",
    })]
    fn ctp_accepts_items_placed_from_the_back(src: &str) {
        run_to(src, Phase::CTP).unwrap();
    }

    #[test]
    fn atp_defines_extent_variable() {
        let text = run_to("fn f(i32[n] v, i32 x) -> i32[n] { v }", Phase::ATP).unwrap();
        assert!(
            text.contains("    // prelude\n    let n = @selVxA([0], @shapeA(v));\n    // body\n"),
            "{text}"
        );
    }

    #[test]
    fn atp_defines_each_variable_once_in_derivation_order() {
        let src = "fn f(i32[d:shp] a, i32[_,n,5,n] b, i32[2:s,_] c, i32[_] e) -> i32 { 1i32 }";
        let expected = "\
    // prelude
    let d = @dimA(a);
    let shp = @shapeA(a);
    let n = @selVxA([1], @shapeA(b));
    let s = @takeSxV(2, @dropSxV(0, @shapeA(c)));
    // body
";
        let text = run_to(src, Phase::ATP).unwrap();
        assert!(text.contains(expected), "{text}");
    }

    /// D6: segments are slices of the shape, extents after a subtracted segment are read from
    /// the back, and a count equal to an earlier variable's definition reads that variable.
    #[parameterized(src_prelude = {
        ("fn sel(usize[o] idx, i32[o:oshp, i:ishp] arr) -> i32 { 1i32 }", &[
            "let o = @selVxA([0], @shapeA(idx));",
            "let oshp = @takeSxV(o, @dropSxV(0, @shapeA(arr)));",
            "let i = @subSxS(@dimA(arr), o);",
            "let ishp = @takeSxV(i, @dropSxV(o, @shapeA(arr)));",
        ]),
        ("fn f(i32[5, n, n:shp] v) -> i32 { 1i32 }", &[
            "let n = @selVxA([1], @shapeA(v));",
            "let shp = @takeSxV(n, @dropSxV(2, @shapeA(v)));",
        ]),
        ("fn g(i32[n:shp, n] a) -> i32 { 1i32 }", &[
            "let n = @subSxS(@dimA(a), 1);",
            "let shp = @takeSxV(n, @dropSxV(0, @shapeA(a)));",
        ]),
        ("fn sumlast(i32[d:shp, n] arr) -> i32 { 1i32 }", &[
            "let d = @subSxS(@dimA(arr), 1);",
            "let shp = @takeSxV(d, @dropSxV(0, @shapeA(arr)));",
            "let n = @selVxA([@subSxS(@dimA(arr), 1)], @shapeA(arr));",
        ]),
    })]
    fn atp_prelude_from_derivation(src_prelude: (&str, &[&str])) {
        let (src, prelude) = src_prelude;
        let text = run_to(src, Phase::ATP).unwrap();
        let lets: String = prelude.iter().map(|l| format!("    {l}\n")).collect();
        let expected = format!("    // prelude\n{lets}    // body\n");
        assert!(text.contains(&expected), "{text}");
    }

    /// D7: a parameter used in a pattern defines nothing, and a count read from it is the
    /// parameter, or the length of a vector parameter.
    #[parameterized(src_prelude = {
        ("fn t(usize[k] shp, i32[k:shp, _:_] a) -> i32 { 1i32 }", &[
            "let k = @selVxA([0], @shapeA(shp));",
        ]),
        ("fn r(usize n, i32[n:s] a) -> i32 { 1i32 }", &[
            "let s = @takeSxV(n, @dropSxV(0, @shapeA(a)));",
        ]),
        ("fn u(usize[k] v, i32[_:v, m] a) -> i32 { 1i32 }", &[
            "let k = @selVxA([0], @shapeA(v));",
            "let m = @selVxA([k], @shapeA(a));",
        ]),
    })]
    fn atp_parameter_defines_nothing(src_prelude: (&str, &[&str])) {
        let (src, prelude) = src_prelude;
        let text = run_to(src, Phase::ATP).unwrap();
        let lets: String = prelude.iter().map(|l| format!("    {l}\n")).collect();
        let expected = format!("    // prelude\n{lets}    // body\n");
        assert!(text.contains(&expected), "{text}");
    }

    #[test]
    fn atp_without_pattern_variables_has_no_prelude() {
        let text = run_to("fn f(i32[5] v, i32[_:_] w) -> i32 { 1i32 }", Phase::ATP).unwrap();
        assert!(!text.contains("// prelude"), "{text}");
    }
}
