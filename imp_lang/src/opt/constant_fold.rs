//! # Constant folding (`CF`)
//!
//! Replaces arithmetic primitive functions whose operands are both known constants with their
//! result, and a projection of a tuple built in the same fundef with the projected element.
//!
//! **Runs:** after `DR`, before `DCR`. **Input:** `Program<Typed>`.
//! **Establishes:** nothing new; the program stays valid `Program<Typed>`. Types are unchanged.
//!
//! ## Examples
//!
//! ```imp
//! a = 1u32;  b = 2u32;  c = @addSxS(a, b);   // before
//! a = 1u32;  b = 2u32;  c = 3u32;            // after (DCR removes a and b if unused)
//! t = (x, y);  a = t.0;  r = f(a);           // before
//! t = (x, y);  r = f(x);                     // after: a's Let is deleted
//! ```
//!
//! ## Edge cases
//!
//! - Division and modulo by a constant zero are not folded.
//! - `add`, `sub` and `mul` wrap on overflow, like C's `uint32_t`: `@subSxS(2u32, 3u32)` folds
//!   to `4294967295u32`.
//! - An `Intrinsic` is opaque and never folded.
//! - A projection's `Let` is deleted, but its `VarInfo` stays in `vars` (never compacted).
//!
//! ## Implementation
//!
//! One forward `VisitMut` per fundef. In SSA every definition comes before its uses, so
//! `known` (constants) and `tuples` (tuple elements) are filled as each `Let` is passed, and
//! `subst` maps a deleted projection to its element. `visit_use_mut` applies `subst` to every
//! later use, including a block's result.
//!
//! ## Limitations
//!
//! - Only `u32`, and only `add`, `sub`, `mul`, `div`, `mod`. No other base types, comparisons,
//!   arrays, or calls.

use crate::{
    ast::{
        Const, Expr, Let, Node, Prf, Program, Proj, Stmt, Tuple, Typed, VisitMut, each_fundef_mut,
    },
    common::index_vec::{VarId, VarMap},
    diag::Diagnostic,
    driver::Ctx,
};

pub fn constant_fold(p: &mut Program<Typed>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    each_fundef_mut(p, |f| ConstantFold::default().visit_block_mut(f.body));
    Ok(())
}

#[derive(Default)]
struct ConstantFold {
    /// Variables defined by a constant.
    known: VarMap<Option<Const>>,
    /// Variables defined by a `Tuple`, with its elements.
    tuples: VarMap<Option<Vec<VarId>>>,
    /// Deleted projections, with the element that replaces them.
    subst: VarMap<Option<VarId>>,
}

impl VisitMut<Typed> for ConstantFold {
    /// Visits the statement, then records a constant or tuple `Let`. A `Let` of a projection
    /// of a recorded tuple is deleted, and its variable substituted by the element.
    fn rewrite_stmt(&mut self, mut s: Stmt<Typed>, out: &mut Vec<Stmt<Typed>>) {
        self.visit_stmt_mut(&mut s);
        if let Stmt::Let(Let { lhs, rhs, .. }) = &s {
            match rhs {
                Expr::Const(c) => self.known[*lhs] = Some(*c),
                Expr::Tuple(Tuple { elems: xs }) => self.tuples[*lhs] = Some(xs.clone()),
                Expr::Proj(Proj { tuple, index }) => {
                    if let Some(xs) = &self.tuples[*tuple] {
                        self.subst[*lhs] = Some(xs[*index]);
                        return;
                    }
                }
                _ => {}
            }
        }
        out.push(s);
    }

    /// Replaces a `Prf` whose operands are known constants with its result. Operands are
    /// substituted first, so a projection of a constant folds too.
    fn visit_expr_mut(&mut self, e: &mut Expr<Typed>) {
        e.walk_mut(self);
        if let Expr::Prf(p) = e
            && let Some(c) = fold_prf(p, &self.known)
        {
            *e = Expr::Const(c);
        }
    }

    /// Substitutes a deleted projection by its element.
    fn visit_use_mut(&mut self, v: &mut VarId) {
        if let Some(x) = self.subst[*v] {
            *v = x;
        }
    }
}

/// The result of `p` when its operands are `u32` constants and it is `add`, `sub`, `mul`, or
/// `div` or `mod` by a non-zero value. Overflow wraps, as in C's `uint32_t`.
///
/// TODO: other types and primtives.
/// TODO: Provide user with a human-readable error for, e.g., zero-division
fn fold_prf(p: &Prf<VarId>, known: &VarMap<Option<Const>>) -> Option<Const> {
    let u32_of = |v: &VarId| match known[*v] {
        Some(Const::U32(x)) => Some(x),
        _ => None,
    };
    let folded = match p {
        Prf::AddSxS(l, r) => u32_of(l)?.wrapping_add(u32_of(r)?),
        Prf::SubSxS(l, r) => u32_of(l)?.wrapping_sub(u32_of(r)?),
        Prf::MulSxS(l, r) => u32_of(l)?.wrapping_mul(u32_of(r)?),
        Prf::DivSxS(l, r) => {
            let (l, r) = (u32_of(l)?, u32_of(r)?);
            if r == 0 {
                return None;
            }
            l / r
        }
        Prf::ModSxS(l, r) => {
            let (l, r) = (u32_of(l)?, u32_of(r)?);
            if r == 0 {
                return None;
            }
            l % r
        }
        _ => return None,
    };
    Some(Const::U32(folded))
}

#[cfg(test)]
mod tests {
    use crate::{Phase, test_util::run_to};

    fn run(src: &str) -> String {
        match run_to(src, Phase::CF) {
            Ok(text) => text,
            Err(diags) => panic!("unexpected errors: {diags:?}"),
        }
    }

    #[test]
    fn shouldbefolded_folds_to_nine() {
        let out = run("fn shouldbefolded() -> u32 {\n    @addSxS(4u32, @addSxS(2u32, 3u32))\n}");
        assert!(out.contains("= 5u32;"), "{out}");
        assert!(out.contains("= 9u32;"), "{out}");
        assert!(!out.contains("@addSxS"), "{out}");
    }

    #[test]
    fn division_by_zero_is_not_folded() {
        let out = run("fn f() -> u32 { @divSxS(4u32, 0u32) }");
        assert!(out.contains("@divSxS"), "{out}");
    }

    #[test]
    fn modulo_folds_unless_by_zero() {
        let out = run("fn f() -> u32 { @modSxS(7u32, 3u32) }");
        assert!(out.contains("= 1u32;"), "{out}");
        assert!(!out.contains("@modSxS"), "{out}");
        let out = run("fn f() -> u32 { @modSxS(7u32, 0u32) }");
        assert!(out.contains("@modSxS"), "{out}");
    }

    #[test]
    fn subtraction_wraps() {
        let out = run("fn f() -> u32 { @subSxS(2u32, 3u32) }");
        assert!(out.contains("= 4294967295u32;"), "{out}");
        assert!(!out.contains("@subSxS"), "{out}");
    }

    #[test]
    fn multiplication_wraps() {
        let out = run("fn f() -> u32 { @mulSxS(4000000000u32, 4u32) }");
        assert!(out.contains("= 3115098112u32;"), "{out}");
        assert!(!out.contains("@mulSxS"), "{out}");
    }

    #[test]
    fn other_base_types_are_not_folded() {
        let out = run("fn f() -> i32 { @addSxS(4i32, 1i32) }");
        assert!(out.contains("@addSxS"), "{out}");
    }

    #[test]
    fn projection_of_a_tuple_is_substituted() {
        let src = "\
fn f(i32 a) -> i32 { a }
fn g(i32 x, i32 y) -> i32 {
    let t = (x, y);
    let a = t.1;
    let r = f(a);
    r
}";
        let out = run(src);
        assert!(!out.contains(".1"), "{out}");
        assert!(out.contains("= f@0(y);"), "{out}");
        assert!(out.contains("= (x, y);"), "{out}");
    }

    #[test]
    fn projection_as_block_result_is_substituted() {
        let out = run("fn g(i32 x, i32 y) -> i32 { let t = (x, y); t.0 }");
        assert!(!out.contains(".0"), "{out}");
        assert!(out.contains("= (x, y);\n    x\n}"), "{out}");
    }
}
