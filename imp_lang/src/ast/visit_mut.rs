//! `VisitMut`: an in-place traversal of a flat-form body, starting at a `Block` (Q20). It may
//! replace any node through `&mut`, substitute uses (`visit_use_mut`), and insert or delete
//! statements (`rewrite_stmt`, Q21).
//!
//! Same hooks, order and use/def list as `Visit` (`visit.rs`): every node has a hook
//! (`visit_proj_mut`, ...) whose default calls the node's `Node::walk_mut` (`node/*.rs`).
//! `Block::walk_mut` passes each statement to `rewrite_stmt`. Defs are passed by value, because
//! changing a def could break single assignment.

use super::{
    inv::Inv,
    node::{
        Array, Block, Call, Closure, Cond, Const, DebugPrint, Expr, Fold, Intrinsic, Let, Node,
        Partition, Prf, Proj, Stmt, Tensor, Tuple, While,
    },
};
use crate::common::index_vec::VarId;

/// One hook per node (Q9). Each default calls the node's `Node::walk_mut`, fully qualified
/// (Decision 10), as in `Visit`.
pub trait VisitMut<I: Inv> {
    fn visit_block_mut(&mut self, n: &mut Block<I>) {
        Node::<I>::walk_mut(n, self)
    }

    /// Called by `Block::walk_mut` for each statement in order, with the block's new statement
    /// list. Default: visit `s` and push it. Push more to insert, push nothing to delete (Q21).
    fn rewrite_stmt(&mut self, mut s: Stmt<I>, out: &mut Vec<Stmt<I>>) {
        self.visit_stmt_mut(&mut s);
        out.push(s);
    }

    fn visit_stmt_mut(&mut self, n: &mut Stmt<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_let_mut(&mut self, n: &mut Let<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_debug_print_mut(&mut self, n: &mut DebugPrint) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_expr_mut(&mut self, n: &mut Expr<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_cond_mut(&mut self, n: &mut Cond<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_call_mut(&mut self, n: &mut Call<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_prf_mut(&mut self, n: &mut Prf<VarId>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_intrinsic_mut(&mut self, n: &mut Intrinsic<VarId>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_tensor_mut(&mut self, n: &mut Tensor<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_partition_mut(&mut self, n: &mut Partition<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_fold_mut(&mut self, n: &mut Fold<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_while_mut(&mut self, n: &mut While<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_closure_mut(&mut self, n: &mut Closure<I>) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_array_mut(&mut self, n: &mut Array) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_const_mut(&mut self, n: &mut Const) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_tuple_mut(&mut self, n: &mut Tuple) {
        Node::<I>::walk_mut(n, self)
    }

    fn visit_proj_mut(&mut self, n: &mut Proj) {
        Node::<I>::walk_mut(n, self)
    }

    /// An operand. May substitute it (copy propagation, CSE).
    fn visit_use_mut(&mut self, _v: &mut VarId) {}

    /// A `Let` lhs or a comprehension's `iv`.
    fn visit_def_mut(&mut self, _v: VarId) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ast::{
            Untyped, each_fundef_mut,
            show::tests::sample,
            visit::tests::{intrinsic_stmt, record},
        },
        common::index_vec::{FundefId, Idx},
    };

    /// Deletes every `DebugPrint` and inserts `debug_print(lhs)` after every `Let` of a `Prf`.
    struct PrintPrfs;

    impl<I: Inv> VisitMut<I> for PrintPrfs {
        fn rewrite_stmt(&mut self, mut s: Stmt<I>, out: &mut Vec<Stmt<I>>) {
            self.visit_stmt_mut(&mut s);
            match s {
                Stmt::DebugPrint(_) => {}
                Stmt::Let(Let {
                    lhs,
                    rhs: Expr::Prf(_),
                    span,
                }) => {
                    out.push(s);
                    out.push(Stmt::DebugPrint(DebugPrint { var: lhs, span }));
                }
                Stmt::Let(_) => out.push(s),
            }
        }
    }

    /// `l<lhs>` for a `Let`, `p<var>` for a `DebugPrint`.
    fn shape<I: Inv>(stmts: &[Stmt<I>]) -> String {
        let item = |s: &Stmt<I>| match s {
            Stmt::Let(Let { lhs, .. }) => format!("l{}", lhs.index()),
            Stmt::DebugPrint(DebugPrint { var, .. }) => format!("p{}", var.index()),
        };
        stmts.iter().map(item).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn rewrite_stmt_inserts_and_deletes() {
        let mut p = sample();
        let body = &mut p.fundefs[FundefId::new(0)].body;
        PrintPrfs.visit_block_mut(body);
        assert_eq!(shape(&body.stmts), "l1 l2 l3 p3 l4 p4 l5 l9 l10 l11 l12");
        let Stmt::Let(Let {
            rhs: Expr::Tensor(t),
            ..
        }) = &body.stmts[7]
        else {
            panic!("w is a comprehension");
        };
        assert_eq!(shape(&t.parts[0].body.stmts), "l7 p7 l8");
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
            "d1 d2 u2 d3 u0 d4 u3 u4 d5 u5 u0 d6 u6 d7 u2 u7 d8 d9 u8 u9 d10 u10 \
             d11 u2 u2 d12 u12 u11 u2 d13 u13"
        );
    }

    /// Records the name of every hook it is called through, then walks as the default does.
    #[derive(Default)]
    struct Hooks(Vec<&'static str>);

    macro_rules! hooks {
        ($($hook:ident: $node:ty),* $(,)?) => {
            impl<I: Inv> VisitMut<I> for Hooks {
                $(fn $hook(&mut self, n: &mut $node) {
                    self.0.push(stringify!($hook));
                    Node::<I>::walk_mut(n, self)
                })*
            }

            const ALL_HOOKS: &[&str] = &[$(stringify!($hook)),*];
        };
    }

    hooks! {
        visit_block_mut: Block<I>, visit_stmt_mut: Stmt<I>, visit_let_mut: Let<I>,
        visit_debug_print_mut: DebugPrint, visit_expr_mut: Expr<I>, visit_cond_mut: Cond<I>,
        visit_call_mut: Call<I>, visit_prf_mut: Prf<VarId>,
        visit_intrinsic_mut: Intrinsic<VarId>, visit_tensor_mut: Tensor<I>,
        visit_partition_mut: Partition<I>, visit_fold_mut: Fold<I>, visit_array_mut: Array,
        visit_const_mut: Const, visit_tuple_mut: Tuple, visit_proj_mut: Proj,
    }

    /// Every node is reached through its own hook, from `visit_block_mut` on.
    #[test]
    fn every_hook_is_reached() {
        let mut p = sample();
        let mut h = Hooks::default();
        each_fundef_mut(&mut p, |f| h.visit_block_mut(f.body));
        VisitMut::<Untyped>::visit_stmt_mut(&mut h, &mut intrinsic_stmt());
        for hook in ALL_HOOKS {
            assert!(h.0.contains(hook), "{hook} is never called");
        }
    }

    /// A `Let` goes through `visit_stmt_mut`, then `visit_let_mut`, then its rhs through
    /// `visit_expr_mut` and the rhs's own hook.
    #[test]
    fn hooks_nest_stmt_let_expr_node() {
        let mut p = sample();
        let mut h = Hooks::default();
        h.visit_stmt_mut(&mut p.fundefs[FundefId::new(0)].body.stmts[0]);
        assert_eq!(
            h.0,
            [
                "visit_stmt_mut",
                "visit_let_mut",
                "visit_expr_mut",
                "visit_const_mut"
            ]
        );
    }

    /// Records every visited `VarId` as `u<index>` (use) or `d<index>` (def), in order.
    #[derive(Default)]
    struct UseOrder(Vec<String>);

    impl<I: Inv> VisitMut<I> for UseOrder {
        fn visit_use_mut(&mut self, v: &mut VarId) {
            self.0.push(format!("u{}", v.index()));
        }

        fn visit_def_mut(&mut self, v: VarId) {
            self.0.push(format!("d{}", v.index()));
        }
    }

    /// An intrinsic is reached through `visit_intrinsic_mut`, which uses its arguments in order.
    #[test]
    fn intrinsic_hook_is_reached_and_uses_args_in_order() {
        let mut h = Hooks::default();
        VisitMut::<Untyped>::visit_stmt_mut(&mut h, &mut intrinsic_stmt());
        assert!(h.0.contains(&"visit_intrinsic_mut"));
        let mut stmt = intrinsic_stmt::<Untyped>();
        let mut r = UseOrder::default();
        VisitMut::<Untyped>::visit_stmt_mut(&mut r, &mut stmt);
        assert_eq!(r.0.join(" "), "u2 u3 d1");
    }
}
