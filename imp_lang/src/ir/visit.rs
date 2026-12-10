//! `Visit`: a read-only traversal of an IR body, starting at a `Block` (Q20).
//!
//! Default methods walk the children through the free `walk_*` functions, so an override can
//! work before or after the walk, or replace it. Walks destructure every node without `..`
//! (Q10). Every `VarId` field is visited exactly once, as a use (`visit_use`) or a def
//! (`visit_def`). Uses: operands of `Prf`, `Call`, `Array`, `Tuple`, `Proj::tuple`,
//! `Cond::cond`, `Tensor::lb`/`ub`, `Fold::neutral`, bound `FoldFun` args, `DebugPrint::var`,
//! `Block::ret`. Defs: `Let::lhs` and `Tensor::iv`. Parameters are not in the `Block`.
//!
//! Order (a contract later phases rely on, Q85): a `Let`'s rhs before its `lhs`; a
//! comprehension's `lb`, `ub`, then `iv`, then its body; a fold's `neutral`, then its bound
//! `FoldFun` args, then its selection; a block's statements in order, then its `ret`.

use super::{
    inv::Inv,
    program::{Block, Expr, Fold, FoldFun, Stmt, Tensor},
};
use crate::common::index_vec::VarId;

pub trait Visit<I: Inv> {
    fn visit_block(&mut self, b: &Block<I>) {
        walk_block(self, b)
    }

    fn visit_stmt(&mut self, s: &Stmt<I>) {
        walk_stmt(self, s)
    }

    fn visit_expr(&mut self, e: &Expr<I>) {
        walk_expr(self, e)
    }

    fn visit_tensor(&mut self, t: &Tensor<I>) {
        walk_tensor(self, t)
    }

    fn visit_fold(&mut self, f: &Fold<I>) {
        walk_fold(self, f)
    }

    /// An operand.
    fn visit_use(&mut self, _v: VarId) {}

    /// A `Let` lhs or a comprehension's `iv`.
    fn visit_def(&mut self, _v: VarId) {}
}

pub fn walk_block<I: Inv, V: Visit<I> + ?Sized>(v: &mut V, b: &Block<I>) {
    let Block { stmts, ret } = b;
    for s in stmts {
        v.visit_stmt(s);
    }
    v.visit_use(*ret);
}

pub fn walk_stmt<I: Inv, V: Visit<I> + ?Sized>(v: &mut V, s: &Stmt<I>) {
    match s {
        Stmt::Let { lhs, rhs, span: _ } => {
            v.visit_expr(rhs);
            v.visit_def(*lhs);
        }
        Stmt::DebugPrint { var, span: _ } => v.visit_use(*var),
    }
}

pub fn walk_expr<I: Inv, V: Visit<I> + ?Sized>(v: &mut V, e: &Expr<I>) {
    match e {
        Expr::Cond { cond, then, els } => {
            v.visit_use(*cond);
            v.visit_block(then);
            v.visit_block(els);
        }
        Expr::Call { callee: _, args } => {
            for a in args {
                v.visit_use(*a);
            }
        }
        Expr::Prf(prf) => {
            for a in prf.operands() {
                v.visit_use(*a);
            }
        }
        Expr::Tensor(t) => v.visit_tensor(t),
        Expr::Fold(f) => v.visit_fold(f),
        Expr::Array(elems) | Expr::Tuple(elems) => {
            for a in elems {
                v.visit_use(*a);
            }
        }
        Expr::Const(_) => {}
        Expr::Proj { tuple, index: _ } => v.visit_use(*tuple),
    }
}

pub fn walk_tensor<I: Inv, V: Visit<I> + ?Sized>(v: &mut V, t: &Tensor<I>) {
    let Tensor { iv, lb, ub, body } = t;
    if let Some(lb) = lb {
        v.visit_use(*lb);
    }
    v.visit_use(*ub);
    v.visit_def(*iv);
    v.visit_block(body);
}

pub fn walk_fold<I: Inv, V: Visit<I> + ?Sized>(v: &mut V, f: &Fold<I>) {
    let Fold {
        neutral,
        fun: FoldFun { callee: _, args },
        selection,
    } = f;
    v.visit_use(*neutral);
    for a in args.iter().flatten() {
        v.visit_use(*a);
    }
    v.visit_tensor(selection);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        common::index_vec::{FundefId, Idx},
        ir::show::tests::sample,
    };

    /// Records every visited `VarId` as `u<index>` (use) or `d<index>` (def), in order.
    #[derive(Default)]
    pub(crate) struct Recorder(pub(crate) Vec<String>);

    impl<I: Inv> Visit<I> for Recorder {
        fn visit_use(&mut self, v: VarId) {
            self.0.push(format!("u{}", v.index()));
        }

        fn visit_def(&mut self, v: VarId) {
            self.0.push(format!("d{}", v.index()));
        }
    }

    pub(crate) fn record<I: Inv>(b: &Block<I>) -> String {
        let mut r = Recorder::default();
        r.visit_block(b);
        r.0.join(" ")
    }

    #[test]
    fn every_var_field_is_visited_once() {
        let p = sample();
        // f@0: v=0, prelude 1..=5 (n=4, ub=5), iv=6, x=7, x#2=8, w=9, s=10, t=11, a=12.
        assert_eq!(
            record(&p.fundefs[FundefId::new(0)].body),
            "d1 u1 d2 u0 d3 u2 u3 d4 u4 d5 \
             u5 d6 u6 u0 d7 u7 d8 u8 d9 \
             u9 d10 u10 u9 u10 d11 u11 d12 u11"
        );
        // sum@1: x=0, _1=1, _2=2, lb=3, shape=4, iv=5, e=6, r=7, c=8, y=9.
        assert_eq!(
            record(&p.fundefs[FundefId::new(1)].body),
            "d1 d2 u2 d3 u0 d4 u1 u3 u4 d5 u5 u0 d6 u6 d7 u1 u1 d8 u8 u7 u1 d9 u9"
        );
    }

    #[test]
    fn bound_fold_args_are_uses() {
        let mut p = sample();
        let body = &mut p.fundefs[FundefId::new(1)].body;
        let Stmt::Let {
            rhs: Expr::Fold(fold), ..
        } = &mut body.stmts[4]
        else {
            panic!("sum@1's fifth statement is the fold");
        };
        fold.fun.args = vec![None, Some(VarId::new(2, FundefId::new(1)))];
        let Stmt::Let { rhs, .. } = &body.stmts[4] else {
            unreachable!()
        };
        let mut r = Recorder::default();
        r.visit_expr(rhs);
        assert_eq!(r.0.join(" "), "u1 u2 u3 u4 d5 u5 u0 d6 u6");
    }
}
