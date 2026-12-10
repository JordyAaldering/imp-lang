//! `VisitMut`: an in-place traversal of an IR body, starting at a `Block` (Q20). It may replace
//! any node through `&mut`, substitute uses (`visit_use_mut`), and insert or delete statements
//! (`rewrite_stmt`, Q21).
//!
//! Same walks, order and use/def list as `Visit` (`ir/visit.rs`). Defs are passed by value,
//! because changing a def could break single assignment.

use super::{
    inv::Inv,
    program::{Block, Expr, Fold, FoldFun, Stmt, Tensor},
};
use crate::common::index_vec::VarId;

pub trait VisitMut<I: Inv> {
    fn visit_block_mut(&mut self, b: &mut Block<I>) {
        walk_block_mut(self, b)
    }

    /// Called by `walk_block_mut` for each statement in order, with the block's new statement
    /// list. Default: visit `s` and push it. Push more to insert, push nothing to delete (Q21).
    fn rewrite_stmt(&mut self, mut s: Stmt<I>, out: &mut Vec<Stmt<I>>) {
        self.visit_stmt_mut(&mut s);
        out.push(s);
    }

    fn visit_stmt_mut(&mut self, s: &mut Stmt<I>) {
        walk_stmt_mut(self, s)
    }

    fn visit_expr_mut(&mut self, e: &mut Expr<I>) {
        walk_expr_mut(self, e)
    }

    fn visit_tensor_mut(&mut self, t: &mut Tensor<I>) {
        walk_tensor_mut(self, t)
    }

    fn visit_fold_mut(&mut self, f: &mut Fold<I>) {
        walk_fold_mut(self, f)
    }

    /// An operand. May substitute it (copy propagation, CSE).
    fn visit_use_mut(&mut self, _v: &mut VarId) {}

    /// A `Let` lhs or a comprehension's `iv`.
    fn visit_def_mut(&mut self, _v: VarId) {}
}

/// Moves the statements out, passes each to `rewrite_stmt`, and stores the new list.
pub fn walk_block_mut<I: Inv, V: VisitMut<I> + ?Sized>(v: &mut V, b: &mut Block<I>) {
    let Block { stmts, ret } = b;
    let old = std::mem::take(stmts);
    let mut out = Vec::with_capacity(old.len());
    for s in old {
        v.rewrite_stmt(s, &mut out);
    }
    *stmts = out;
    v.visit_use_mut(ret);
}

pub fn walk_stmt_mut<I: Inv, V: VisitMut<I> + ?Sized>(v: &mut V, s: &mut Stmt<I>) {
    match s {
        Stmt::Let { lhs, rhs, span: _ } => {
            v.visit_expr_mut(rhs);
            v.visit_def_mut(*lhs);
        }
        Stmt::DebugPrint { var, span: _ } => v.visit_use_mut(var),
    }
}

pub fn walk_expr_mut<I: Inv, V: VisitMut<I> + ?Sized>(v: &mut V, e: &mut Expr<I>) {
    match e {
        Expr::Cond { cond, then, els } => {
            v.visit_use_mut(cond);
            v.visit_block_mut(then);
            v.visit_block_mut(els);
        }
        Expr::Call { callee: _, args } => {
            for a in args {
                v.visit_use_mut(a);
            }
        }
        Expr::Prf(prf) => {
            for a in prf.operands_mut() {
                v.visit_use_mut(a);
            }
        }
        Expr::Tensor(t) => v.visit_tensor_mut(t),
        Expr::Fold(f) => v.visit_fold_mut(f),
        Expr::Array(elems) | Expr::Tuple(elems) => {
            for a in elems {
                v.visit_use_mut(a);
            }
        }
        Expr::Const(_) => {}
        Expr::Proj { tuple, index: _ } => v.visit_use_mut(tuple),
    }
}

pub fn walk_tensor_mut<I: Inv, V: VisitMut<I> + ?Sized>(v: &mut V, t: &mut Tensor<I>) {
    let Tensor { iv, lb, ub, body } = t;
    if let Some(lb) = lb {
        v.visit_use_mut(lb);
    }
    v.visit_use_mut(ub);
    v.visit_def_mut(*iv);
    v.visit_block_mut(body);
}

pub fn walk_fold_mut<I: Inv, V: VisitMut<I> + ?Sized>(v: &mut V, f: &mut Fold<I>) {
    let Fold {
        neutral,
        fun: FoldFun { callee: _, args },
        selection,
    } = f;
    v.visit_use_mut(neutral);
    for a in args.iter_mut().flatten() {
        v.visit_use_mut(a);
    }
    v.visit_tensor_mut(selection);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        common::index_vec::{FundefId, Idx},
        ir::{show::tests::sample, visit::tests::record},
    };

    /// Deletes every `DebugPrint` and inserts `debug_print(lhs)` after every `Let` of a `Prf`.
    struct PrintPrfs;

    impl<I: Inv> VisitMut<I> for PrintPrfs {
        fn rewrite_stmt(&mut self, mut s: Stmt<I>, out: &mut Vec<Stmt<I>>) {
            self.visit_stmt_mut(&mut s);
            match s {
                Stmt::DebugPrint { .. } => {}
                Stmt::Let {
                    lhs,
                    rhs: Expr::Prf(_),
                    span,
                } => {
                    out.push(s);
                    out.push(Stmt::DebugPrint { var: lhs, span });
                }
                Stmt::Let { .. } => out.push(s),
            }
        }
    }

    /// `l<lhs>` for a `Let`, `p<var>` for a `DebugPrint`.
    fn shape<I: Inv>(stmts: &[Stmt<I>]) -> String {
        let item = |s: &Stmt<I>| match s {
            Stmt::Let { lhs, .. } => format!("l{}", lhs.index()),
            Stmt::DebugPrint { var, .. } => format!("p{}", var.index()),
        };
        stmts.iter().map(item).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn rewrite_stmt_inserts_and_deletes() {
        let mut p = sample();
        let body = &mut p.fundefs[FundefId::new(0)].body;
        PrintPrfs.visit_block_mut(body);
        assert_eq!(shape(&body.stmts), "l1 l2 l3 p3 l4 p4 l5 l9 l10 l11 l12");
        let Stmt::Let {
            rhs: Expr::Tensor(t), ..
        } = &body.stmts[7]
        else {
            panic!("w is a comprehension");
        };
        assert_eq!(shape(&t.body.stmts), "l7 p7 l8");
    }

    /// Replaces every use of `from` by `to`.
    struct Substitute {
        from: VarId,
        to: VarId,
    }

    impl<I: Inv> VisitMut<I> for Substitute {
        fn visit_use_mut(&mut self, v: &mut VarId) {
            if *v == self.from {
                *v = self.to;
            }
        }
    }

    #[test]
    fn visit_use_mut_substitutes_uses_only() {
        let mut p = sample();
        let id = FundefId::new(1);
        let body = &mut p.fundefs[id].body;
        let (from, to) = (VarId::new(1, id), VarId::new(2, id));
        Substitute { from, to }.visit_block_mut(body);
        assert_eq!(
            record(body),
            "d1 d2 u2 d3 u0 d4 u2 u3 u4 d5 u5 u0 d6 u6 d7 u2 u2 d8 u8 u7 u2 d9 u9"
        );
    }
}
