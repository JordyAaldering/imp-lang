//! `Rebuild`: a by-value traversal of a whole program that converts it from invariant `F` to
//! invariant `T` (Q7). `DR` is a `Rebuild<Untyped, Typed>`.
//!
//! The required methods are exactly the slots whose type changes between invariants
//! (`rebuild_var_type`, `rebuild_callee`, `rebuild_annotations`), so the compiler forces every
//! invariant change to be handled. They cannot fail: anything that can fail for a user reason
//! happens in an earlier phase, so a failure inside a rebuild is a compiler bug.
//!
//! Default methods rebuild the children through the free `rebuild_*` functions, so an override
//! can work before or after them, or replace them. Walks destructure every node without `..`
//! (Q10). `FundefId`s and `VarId`s are kept: fundefs are rebuilt in order, and `rebuild_fundef`
//! rebuilds `vars` (in `VarId` order) before `body`. Statements are rebuilt in order; the
//! `site` of a `Call` or `Fold` is the lhs of the `Let` whose rhs holds it.

use super::{
    inv::Inv,
    node::{
        Array, Block, Call, Cond, DebugPrint, Expr, Fold, FoldFun, Fundef, Let, Program, Proj, Stmt, Tensor, Tuple,
    },
};
use crate::common::index_vec::{IndexVec, VarId};

pub trait Rebuild<F: Inv, T: Inv> {
    /// The type of `var`, rebuilt before the body.
    fn rebuild_var_type(&mut self, var: VarId, ty: F::VarType) -> T::VarType;

    /// `site` is the lhs of the `Let` whose rhs holds this `Call` or `Fold`.
    fn rebuild_callee(&mut self, site: VarId, callee: F::Callee) -> T::Callee;

    /// `DR` drops the proven annotations. `Typed` to `Typed` rebuilds pass `()` through.
    fn rebuild_annotations(&mut self, a: F::Annotations) -> T::Annotations;

    fn rebuild_program(&mut self, p: Program<F>) -> Program<T> {
        rebuild_program(self, p)
    }

    fn rebuild_fundef(&mut self, f: Fundef<F>) -> Fundef<T> {
        rebuild_fundef(self, f)
    }

    fn rebuild_block(&mut self, b: Block<F>) -> Block<T> {
        rebuild_block(self, b)
    }

    fn rebuild_stmt(&mut self, s: Stmt<F>) -> Stmt<T> {
        rebuild_stmt(self, s)
    }

    fn rebuild_expr(&mut self, site: VarId, e: Expr<F>) -> Expr<T> {
        rebuild_expr(self, site, e)
    }

    fn rebuild_tensor(&mut self, t: Tensor<F>) -> Tensor<T> {
        rebuild_tensor(self, t)
    }

    fn rebuild_fold(&mut self, site: VarId, f: Fold<F>) -> Fold<T> {
        rebuild_fold(self, site, f)
    }
}

/// Rebuilds the fundefs in `FundefId` order. The families do not depend on the invariant.
pub fn rebuild_program<F: Inv, T: Inv, R: Rebuild<F, T> + ?Sized>(r: &mut R, p: Program<F>) -> Program<T> {
    let Program { fundefs, families } = p;
    let mut rebuilt = IndexVec::new();
    for f in fundefs {
        rebuilt.push(r.rebuild_fundef(f));
    }
    Program {
        fundefs: rebuilt,
        families,
    }
}

/// Rebuilds `vars`, then `annotations`, then `body`.
pub fn rebuild_fundef<F: Inv, T: Inv, R: Rebuild<F, T> + ?Sized>(r: &mut R, f: Fundef<F>) -> Fundef<T> {
    let Fundef {
        name,
        params,
        ret,
        ret_span,
        vars,
        pattern_vars,
        annotations,
        body,
        span,
    } = f;
    let vars = vars.map_types(|v, ty| r.rebuild_var_type(v, ty));
    let annotations = r.rebuild_annotations(annotations);
    let body = r.rebuild_block(body);
    Fundef {
        name,
        params,
        ret,
        ret_span,
        vars,
        pattern_vars,
        annotations,
        body,
        span,
    }
}

pub fn rebuild_block<F: Inv, T: Inv, R: Rebuild<F, T> + ?Sized>(r: &mut R, b: Block<F>) -> Block<T> {
    let Block { stmts, ret } = b;
    let stmts = stmts.into_iter().map(|s| r.rebuild_stmt(s)).collect();
    Block { stmts, ret }
}

pub fn rebuild_stmt<F: Inv, T: Inv, R: Rebuild<F, T> + ?Sized>(r: &mut R, s: Stmt<F>) -> Stmt<T> {
    match s {
        Stmt::Let(Let { lhs, rhs, span }) => Stmt::Let(Let {
            lhs,
            rhs: r.rebuild_expr(lhs, rhs),
            span,
        }),
        Stmt::DebugPrint(DebugPrint { var, span }) => Stmt::DebugPrint(DebugPrint { var, span }),
    }
}

pub fn rebuild_expr<F: Inv, T: Inv, R: Rebuild<F, T> + ?Sized>(r: &mut R, site: VarId, e: Expr<F>) -> Expr<T> {
    match e {
        Expr::Cond(Cond { cond, then, els }) => Expr::Cond(Cond {
            cond,
            then: r.rebuild_block(then),
            els: r.rebuild_block(els),
        }),
        Expr::Call(Call { callee, args }) => Expr::Call(Call {
            callee: r.rebuild_callee(site, callee),
            args,
        }),
        Expr::Prf(prf) => Expr::Prf(prf),
        Expr::Tensor(t) => Expr::Tensor(r.rebuild_tensor(t)),
        Expr::Fold(f) => Expr::Fold(r.rebuild_fold(site, f)),
        Expr::Array(Array { elems }) => Expr::Array(Array { elems }),
        Expr::Const(c) => Expr::Const(c),
        Expr::Tuple(Tuple { elems }) => Expr::Tuple(Tuple { elems }),
        Expr::Proj(Proj { tuple, index }) => Expr::Proj(Proj { tuple, index }),
    }
}

pub fn rebuild_tensor<F: Inv, T: Inv, R: Rebuild<F, T> + ?Sized>(r: &mut R, t: Tensor<F>) -> Tensor<T> {
    let Tensor { iv, lb, ub, body } = t;
    Tensor {
        iv,
        lb,
        ub,
        body: r.rebuild_block(body),
    }
}

/// Rebuilds the callee.
pub fn rebuild_fold<F: Inv, T: Inv, R: Rebuild<F, T> + ?Sized>(r: &mut R, site: VarId, f: Fold<F>) -> Fold<T> {
    let Fold {
        neutral,
        fun: FoldFun { callee, args },
        arr,
    } = f;
    Fold {
        neutral,
        fun: FoldFun {
            callee: r.rebuild_callee(site, callee),
            args,
        },
        arr,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ast::{
            Annotation, CallTarget, Callee, TypeState, Typed, Untyped,
            show::{show, tests::sample},
        },
        common::{
            index_vec::{FamilyId, FundefId, Idx},
            ty::{BaseType, Type, ValueType},
        },
    };

    /// A stand-in `DR`: unknown types become `i32`, unresolved callees family 0's wrapper.
    /// Records every callee site and every rebuilt variable, in order.
    #[derive(Default)]
    struct ToTyped {
        sites: Vec<usize>,
        var_types: Vec<usize>,
    }

    impl Rebuild<Untyped, Typed> for ToTyped {
        fn rebuild_var_type(&mut self, var: VarId, ty: TypeState) -> ValueType {
            self.var_types.push(var.index());
            match ty {
                TypeState::Known(ty) => ty,
                TypeState::Unknown | TypeState::Error => ValueType::Array(Type::scalar(BaseType::I32)),
            }
        }

        fn rebuild_callee(&mut self, site: VarId, callee: CallTarget) -> Callee {
            self.sites.push(site.index());
            callee.resolved.unwrap_or(Callee::Wrapper(FamilyId::new(0)))
        }

        fn rebuild_annotations(&mut self, _: Vec<Annotation>) {}
    }

    struct Identity;

    impl Rebuild<Typed, Typed> for Identity {
        fn rebuild_var_type(&mut self, _: VarId, ty: ValueType) -> ValueType {
            ty
        }

        fn rebuild_callee(&mut self, _: VarId, callee: Callee) -> Callee {
            callee
        }

        fn rebuild_annotations(&mut self, (): ()) {}
    }

    struct UntypedIdentity;

    impl Rebuild<Untyped, Untyped> for UntypedIdentity {
        fn rebuild_var_type(&mut self, _: VarId, ty: TypeState) -> TypeState {
            ty
        }

        fn rebuild_callee(&mut self, _: VarId, callee: CallTarget) -> CallTarget {
            callee
        }

        fn rebuild_annotations(&mut self, a: Vec<Annotation>) -> Vec<Annotation> {
            a
        }
    }

    /// The expected text comes from `sample()` itself, not from a rebuild, so a default walk
    /// that drops or mangles nodes fails here.
    #[test]
    fn untyped_identity_rebuild_gives_the_sample_text() {
        let expected = show(&sample());
        assert_eq!(show(&UntypedIdentity.rebuild_program(sample())), expected);
    }

    #[test]
    fn identity_rebuild_keeps_the_show_text() {
        let typed = ToTyped::default().rebuild_program(sample());
        let before = show(&typed);
        let after = show(&Identity.rebuild_program(typed));
        assert_eq!(before, after);
    }

    #[test]
    fn callee_sites_are_let_lhs_and_vars_are_rebuilt_in_order() {
        let mut r = ToTyped::default();
        let typed = r.rebuild_program(sample());
        // f@0: `x#2 = inc(x)` (8), `s = sum(w)` (10); sum@1: the fold (`r`, 8); add@2: none.
        assert_eq!(r.sites, [8, 10, 8]);
        let counts: Vec<usize> = typed.fundefs.iter().map(|f| f.vars.len()).collect();
        let expected: Vec<usize> = (0..counts[0]).chain(0..counts[1]).chain(0..counts[2]).collect();
        assert_eq!(r.var_types, expected);
        let s = VarId::new(10, FundefId::new(0));
        assert!(matches!(
            typed.fundefs[FundefId::new(0)].vars[s].ty,
            ValueType::Array(_)
        ));
    }
}
