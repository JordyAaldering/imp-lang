//! # Constant folding (`optimise::constant_fold`)
//!
//! Replaces arithmetic primitive functions whose operands are both known constants with their
//! result, and a projection of a tuple built in the same fundef with the projected element.
//!
//! **Runs:** after `typecheck::resolve_dispatch`, before `optimise::dead_code_removal`. **Input:**
//! `Program<Typed>`.
//! **Establishes:** nothing new; the program stays valid `Program<Typed>`. Types are unchanged.
//!
//! ## Examples
//!
//! ```imp
//! a = 1u32;  b = 2u32;  c = @addSxS(a, b);   // before
//! a = 1u32;  b = 2u32;  c = 3u32;            // after (optimise::dead_code_removal removes a and b
//! if unused) t = (x, y);  a = t.0;  r = f(a);           // before
//! t = (x, y);  r = f(x);                     // after: a's Let is deleted
//! ```
//!
//! ## Edge cases
//!
//! - Division and modulo by a constant zero are not folded.
//! - `add`, `sub` and `mul` wrap on overflow, like C's `uint32_t`: `@subSxS(2u32, 3u32)` folds
//!   to `4294967295u32`.
//! - An `Intrinsic` is opaque and never folded.
//! - A projection that defines a variable of the return type is kept.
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

use crate::prelude::*;

pub fn constant_fold(p: &mut Program<Typed>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    each_fundef_mut(p, |f| {
        let mut fold = ConstantFold {
            signature: f.signature_vars(),
            ..ConstantFold::default()
        };
        fold.visit_block_mut(f.body);
    });
    Ok(())
}

#[derive(Default)]
struct ConstantFold {
    /// Variables that the signature names, whose `Let`s stay.
    signature: VarMap<bool>,
    /// Variables defined by a constant.
    known: VarMap<Option<Const>>,
    /// Variables defined by a `Tuple`, with its elements.
    tuples: VarMap<Option<Vec<VarId>>>,
    /// Deleted projections, with the element that replaces them.
    subst: VarMap<Option<VarId>>,
}

impl VisitMut<Typed> for ConstantFold {
    /// Visits the statement, then records a constant or tuple `Let`. A `Let` of a projection
    /// of a recorded tuple is deleted, and its variable substituted by the element, unless
    /// the signature names the variable.
    fn rewrite_stmt(&mut self, mut s: Stmt<Typed>, out: &mut Vec<Stmt<Typed>>) {
        self.visit_stmt_mut(&mut s);
        if let Stmt::Let(Let { lhs, rhs, .. }) = &s {
            match rhs {
                Expr::Const(c) => self.known[*lhs] = Some(*c),
                Expr::Tuple(Tuple { elems: xs }) => self.tuples[*lhs] = Some(xs.clone()),
                Expr::Proj(Proj { tuple, index }) => {
                    if let Some(xs) = &self.tuples[*tuple]
                        && !self.signature[*lhs]
                    {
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
        Prf::DivSxS(l, r) => u32_of(l)?.checked_div(u32_of(r)?)?,
        Prf::ModSxS(l, r) => u32_of(l)?.checked_rem(u32_of(r)?)?,
        _ => return None,
    };
    Some(Const::U32(folded))
}
