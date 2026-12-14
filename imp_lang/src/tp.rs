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

    #[test]
    fn ctp_rejects_ambiguous_split_at_param() {
        let src = "fn foo(i32[d1:shp1,d2:shp2] a) -> i32 { 1i32 }";
        let (msg, at) = error_at(src, Phase::CTP);
        assert!(
            msg.contains("`foo` has 2 unconstrained rank captures"),
            "{msg}"
        );
        assert_eq!(at, "i32[d1:shp1,d2:shp2] a");
    }

    #[test]
    fn ctp_rejects_second_capture_at_its_param() {
        let src = "fn foo(i32[d:s] a, i32[_:_] b) -> i32 { 1i32 }";
        let (_, at) = error_at(src, Phase::CTP);
        assert_eq!(at, "i32[_:_] b");
    }

    #[test]
    fn ctp_rejects_unbound_return_rank_at_return_type() {
        let src = "fn bar(i32[n] a) -> i32[d:shp] { a }";
        let (msg, at) = error_at(src, Phase::CTP);
        assert!(msg.contains("unconstrained rank capture `d`"), "{msg}");
        assert_eq!(at, "i32[d:shp]");
    }

    #[test]
    fn ctp_checks_tuple_return_types() {
        let (msg, at) = error_at("fn f(i32 x) -> (i32, i32[_:_]) { (x, x) }", Phase::CTP);
        assert!(msg.contains("unconstrained rank capture `_`"), "{msg}");
        assert_eq!(at, "(i32, i32[_:_])");
    }

    /// Q79: a pattern variable named like a parameter is rejected at the parameter that names it.
    /// Reported once per name, also when the parameter comes first.
    #[parameterized(src_var_at = {
        ("fn f(i32[a, n] a) -> i32 { 1i32 }", "a", "i32[a, n] a"),
        ("fn f(i32[d:s] d) -> i32 { 1i32 }", "d", "i32[d:s] d"),
        ("fn f(i32[2:s] s) -> i32 { 1i32 }", "s", "i32[2:s] s"),
        ("fn f(i32 n, i32[n, n] a) -> i32 { 1i32 }", "n", "i32[n, n] a"),
    })]
    fn ctp_rejects_pattern_variable_named_like_param(src_var_at: (&str, &str, &str)) {
        let (src, var, expected_at) = src_var_at;
        let (msg, at) = error_at(src, Phase::CTP);
        assert_eq!(
            msg,
            format!("pattern variable `{var}` has the same name as a parameter")
        );
        assert_eq!(at, expected_at);
    }

    /// A parameter name does not bind a rank variable, so `-> i32[d:s]` with a parameter `d` is an error.
    #[test]
    fn ctp_param_names_are_not_bound_pattern_variables() {
        let msgs = errors("fn f(usize d, i32[d:s] a) -> i32 { 1i32 }", Phase::CTP);
        assert_eq!(
            msgs,
            ["pattern variable `d` has the same name as a parameter"]
        );
        let msgs = errors("fn f(i32 d) -> i32[d:s] { 1i32 }", Phase::CTP);
        assert_eq!(msgs, ["parameter `d` cannot be a segment's rank"]);
    }

    /// Q81, Q82: a parameter name in the return type where its value does not fit is rejected at
    /// the return type, once per name, with a message for the kind of misuse. A wrong rank wins
    /// over a wrong base type.
    #[parameterized(src_msg = {
        ("fn f(i32[n] x) -> i32[x] { x }", "parameter `x` is used as an extent but is not a scalar"),
        ("fn f(i32[d:s] x) -> i32[d:x] { x }", "parameter `x` is used as a shape but is not a vector"),
        ("fn f(i32[n] x) -> (i32[x], i32[x, x]) { (x, x) }", "parameter `x` is used as an extent but is not a scalar"),
        ("fn f(usize n, i32[d:s] a) -> i32[d:n] { a }", "parameter `n` is used as a shape but is not a vector"),
        ("fn f(usize n, i32[d:s] a) -> i32[n:s] { a }", "parameter `n` cannot be a segment's rank"),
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

    /// Q81, Q82: the return type may use a scalar `usize` parameter as an extent and a vector
    /// `usize` parameter as a segment's shape.
    #[parameterized(src = {
        "fn f(i32[n] x) -> i32[n] { x }",
        "fn f(usize n) -> usize[n] { [n] }",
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

    /// Q97: `n:t` needs `n`, which sits between it and the capture `d:s`; `d:t` needs `d`,
    /// which is bound only once `d:s` is placed.
    #[parameterized(src = {
        "fn f(i32 x, i32[d:s, n, n:t] a) -> i32 { 1i32 }",
        "fn f(i32 x, i32[d:s, d:t] a) -> i32 { 1i32 }",
        "fn f(i32 x, i32[d>0:s, d:t] a) -> i32 { 1i32 }",
    })]
    fn ctp_rejects_unplaceable_middle_at_param(src: &str) {
        let (msg, at) = error_at(src, Phase::CTP);
        assert!(
            msg.contains("can be placed neither from the front nor from the back"),
            "{msg}"
        );
        assert_eq!(
            at,
            &src[src.find("i32[").unwrap()..src.find(") ->").unwrap()]
        );
    }

    /// Q97: items after the capture are placed from the back, also when they bind variables.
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
    fn atp_defines_each_variable_once_in_param_order() {
        let src = "fn f(i32[d:shp] a, i32[_,n,5,n] b, i32[2:s,_] c, i32[_] e) -> i32 { 1i32 }";
        let expected = "\
    // prelude
    let d = @dimA(a);
    let shp = @shapeA(a);
    let n = @selVxA([1], @shapeA(b));
    let s = @shapeA(c);
    // body
";
        let text = run_to(src, Phase::ATP).unwrap();
        assert!(text.contains(expected), "{text}");
    }

    #[test]
    fn atp_without_pattern_variables_has_no_prelude() {
        let text = run_to("fn f(i32[5] v, i32[_:_] w) -> i32 { 1i32 }", Phase::ATP).unwrap();
        assert!(!text.contains("// prelude"), "{text}");
    }

    #[test]
    fn imp_files_pass_atp() {
        for src in [
            include_str!("../../examples/basics/src/basics.imp"),
            include_str!("../../stdlib/src/stdlib.imp"),
        ] {
            if let Err(diags) = run_to(src, Phase::ATP) {
                panic!("{diags:?}");
            }
        }
    }
}
