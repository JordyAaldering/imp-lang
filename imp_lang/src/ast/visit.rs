//! `Visit`: a read-only traversal of a flat-form body, starting at a `Block` (Q20).
//!
//! Every node has a hook (`visit_proj`, ...) whose default calls the node's `Node::walk`
//! (`node/*.rs`), so an override can work before or after the walk (`n.walk(self)`), or
//! replace it. Walks destructure every node without `..` (Q10); the one exception is `Prf`,
//! whose walk goes through `Prf::operands`, itself an exhaustive match. Every `VarId` field is
//! visited exactly once, as a use (`visit_use`) or a def (`visit_def`). Uses: operands of
//! `Prf`, `Intrinsic`, `Call`, `Array`, `Tuple`, `Proj::tuple`, `Cond::cond`, `Partition::lb`/`ub`,
//! `Fold::neutral`, `Fold::arr`, `DebugPrint::var`, `Block::ret`. Defs:
//! `Let::lhs`, `Partition::iv` and `Closure::params`. Parameters are not in the `Block`.
//!
//! Order (a contract later phases rely on, Q85): a `Let`'s rhs before its `lhs`; a
//! comprehension's partitions in source order, each its `lb`, `ub`, then `iv`, then its body;
//! a fold's `neutral`, then `arr`, then its closure (the parameters as defs, then the body); a
//! block's statements in order, then its `ret`.

use super::{
    inv::Inv,
    node::{
        Array, Block, Call, Closure, Cond, Const, DebugPrint, Expr, Fold, Intrinsic, Let, Node,
        Partition, Prf, Proj, Stmt, Tensor, Tuple, While,
    },
};
use crate::common::index_vec::VarId;

/// One hook per node (Q9). Each default calls the node's `Node::walk`, fully qualified
/// (Decision 10): a non-generic node such as `Proj` implements `Node<I>` for every `I`.
pub trait Visit<I: Inv> {
    fn visit_block(&mut self, n: &Block<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_stmt(&mut self, n: &Stmt<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_let(&mut self, n: &Let<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_debug_print(&mut self, n: &DebugPrint) {
        Node::<I>::walk(n, self)
    }

    fn visit_expr(&mut self, n: &Expr<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_cond(&mut self, n: &Cond<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_call(&mut self, n: &Call<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_prf(&mut self, n: &Prf<VarId>) {
        Node::<I>::walk(n, self)
    }

    fn visit_intrinsic(&mut self, n: &Intrinsic<VarId>) {
        Node::<I>::walk(n, self)
    }

    fn visit_tensor(&mut self, n: &Tensor<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_partition(&mut self, n: &Partition<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_fold(&mut self, n: &Fold<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_while(&mut self, n: &While<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_closure(&mut self, n: &Closure<I>) {
        Node::<I>::walk(n, self)
    }

    fn visit_array(&mut self, n: &Array) {
        Node::<I>::walk(n, self)
    }

    fn visit_const(&mut self, n: &Const) {
        Node::<I>::walk(n, self)
    }

    fn visit_tuple(&mut self, n: &Tuple) {
        Node::<I>::walk(n, self)
    }

    fn visit_proj(&mut self, n: &Proj) {
        Node::<I>::walk(n, self)
    }

    /// An operand.
    fn visit_use(&mut self, _v: VarId) {}

    /// A `Let` lhs, a comprehension's `iv` or a closure parameter.
    fn visit_def(&mut self, _v: VarId) {}
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        ast::{Untyped, show::tests::sample},
        common::{
            index_vec::{FundefId, Idx},
            llvm_op::LlvmOp,
            span::Span,
            ty::BaseType,
        },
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

    /// `v1 = intrinsic "add"(v2, v3) -> i32;`, in fundef 0.
    pub(crate) fn intrinsic_stmt<I: Inv>() -> Stmt<I> {
        let v = |i| VarId::new(i, FundefId::new(0));
        Stmt::Let(Let {
            lhs: v(1),
            rhs: Expr::Intrinsic(Intrinsic {
                op: LlvmOp::parse("add").unwrap(),
                args: vec![v(2), v(3)],
                ret: BaseType::I32,
            }),
            span: Span::default(),
        })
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
        // sum@1: x=0, _1=1, _2=2, lb=3, shape=4, iv=5, e=6, s=7, acc=8, cell=9, sum=10, r=11,
        // c=12, y=13.
        assert_eq!(
            record(&p.fundefs[FundefId::new(1)].body),
            "d1 d2 u2 d3 u0 d4 u3 u4 d5 u5 u0 d6 u6 d7 u1 u7 d8 d9 u8 u9 d10 u10 \
             d11 u1 u1 d12 u12 u11 u1 d13 u13"
        );
    }

    /// A fold's `neutral` and `arr` are uses, then the closure defines its parameters and walks
    /// its body, which uses a captured variable and the parameters.
    #[test]
    fn fold_visits_its_operands_then_its_closure() {
        let p = sample();
        let body = &p.fundefs[FundefId::new(1)].body;
        let Stmt::Let(Let { rhs, .. }) = &body.stmts[5] else {
            panic!("sum@1's sixth statement is the fold");
        };
        let mut r = Recorder::default();
        r.visit_expr(rhs);
        assert_eq!(r.0.join(" "), "u1 u7 d8 d9 u8 u9 d10 u10");
    }

    /// Records the name of every hook it is called through, then walks as the default does.
    #[derive(Default)]
    struct Hooks(Vec<&'static str>);

    macro_rules! hooks {
        ($($hook:ident: $node:ty),* $(,)?) => {
            impl<I: Inv> Visit<I> for Hooks {
                $(fn $hook(&mut self, n: &$node) {
                    self.0.push(stringify!($hook));
                    Node::<I>::walk(n, self)
                })*
            }

            const ALL_HOOKS: &[&str] = &[$(stringify!($hook)),*];
        };
    }

    hooks! {
        visit_block: Block<I>, visit_stmt: Stmt<I>, visit_let: Let<I>,
        visit_debug_print: DebugPrint, visit_expr: Expr<I>, visit_cond: Cond<I>,
        visit_call: Call<I>, visit_prf: Prf<VarId>, visit_intrinsic: Intrinsic<VarId>,
        visit_tensor: Tensor<I>, visit_partition: Partition<I>, visit_fold: Fold<I>,
        visit_array: Array, visit_const: Const, visit_tuple: Tuple, visit_proj: Proj,
    }

    /// Every node is reached through its own hook, from `visit_block` on.
    #[test]
    fn every_hook_is_reached() {
        let p = sample();
        let mut h = Hooks::default();
        for (_, f) in p.fundefs.iter_enumerated() {
            h.visit_block(&f.body);
        }
        Visit::<Untyped>::visit_stmt(&mut h, &intrinsic_stmt());
        for hook in ALL_HOOKS {
            assert!(h.0.contains(hook), "{hook} is never called");
        }
    }

    /// A `Let` goes through `visit_stmt`, then `visit_let`, then its rhs through `visit_expr`
    /// and the rhs's own hook.
    #[test]
    fn hooks_nest_stmt_let_expr_node() {
        let p = sample();
        let mut h = Hooks::default();
        h.visit_stmt(&p.fundefs[FundefId::new(0)].body.stmts[0]);
        assert_eq!(
            h.0,
            ["visit_stmt", "visit_let", "visit_expr", "visit_const"]
        );
    }

    /// An intrinsic is reached through `visit_intrinsic`, which uses its arguments in order.
    #[test]
    fn intrinsic_hook_is_reached_and_uses_args_in_order() {
        let mut h = Hooks::default();
        Visit::<Untyped>::visit_stmt(&mut h, &intrinsic_stmt());
        assert!(h.0.contains(&"visit_intrinsic"));
        let mut r = Recorder::default();
        Visit::<Untyped>::visit_stmt(&mut r, &intrinsic_stmt());
        assert_eq!(r.0.join(" "), "u2 u3 d1");
    }
}
