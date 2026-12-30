//! `Rebuild`: a by-value traversal of a whole program that converts it from invariant `F` to
//! invariant `T`. `typecheck::resolve_dispatch` is a `Rebuild<Untyped, Typed>`, and `refcount` a
//! `Rebuild<Typed, Counted>`.
//!
//! The required methods are exactly the slots whose type changes between invariants
//! (`rebuild_var_type`, `rebuild_callee`, `rebuild_annotations`, `rebuild_ownership`,
//! `rebuild_ref_count`), so the compiler forces every invariant change to be handled. They cannot
//! fail: anything that can fail for a user reason happens in an earlier phase, so a failure inside
//! a rebuild is a compiler bug.
//!
//! Every node has a hook (`rebuild_proj`, ...) whose default calls the node's
//! `RebuildNode::rebuild` or `RebuildExprNode::rebuild` (`node/*.rs`), so an override can work
//! before or after it, or replace it. `Program` and `Fundef` have hooks too. Nodes destructure
//! every field without `..`; nodes that do not depend on the invariant (`Array`, `Tuple`,
//! `Proj`, `Const`, `Prf<VarId>`, `Intrinsic<VarId>`, `DebugPrint`) rebuild to themselves.
//! `FundefId`s and `VarId`s are kept: fundefs are rebuilt in order, and `rebuild_fundef`
//! rebuilds `vars` (in `VarId` order) before `body`. Statements are rebuilt in order. The
//! `Expr` hooks take a `site`: the lhs of the `Let` whose rhs holds the expression, which
//! `Call` passes to `rebuild_callee`.

use crate::prelude::*;

/// The slot methods, then one hook per node. Each default calls the node's rebuild,
/// fully qualified, because a non-generic node such as `Proj` implements
/// `RebuildExprNode<F, T>` for every `F` and `T`.
pub trait Rebuild<F: Inv, T: Inv> {
    /// The type of `var`, rebuilt before the body.
    fn rebuild_var_type(&mut self, var: VarId, ty: F::VarType) -> T::VarType;

    /// `site` is the lhs of the `Let` whose rhs holds this `Call`.
    fn rebuild_callee(&mut self, site: VarId, callee: F::Callee) -> T::Callee;

    /// `typecheck::resolve_dispatch` drops the proven annotations. `Typed` to `Typed` rebuilds pass
    /// `()` through.
    fn rebuild_annotations(&mut self, a: F::Annotations) -> T::Annotations;

    /// `Fundef::ownership`, after the annotations and before the body. It does not say which
    /// fundef it belongs to; `rebuild_fundef` knows. `refcount` fills it in.
    fn rebuild_ownership(&mut self, o: F::Ownership) -> T::Ownership;

    /// The payload of a `Stmt::RefCount`, which exists only in `Counted`.
    fn rebuild_ref_count(&mut self, n: F::RefCount) -> T::RefCount;

    fn rebuild_program(&mut self, n: Program<F>) -> Program<T> {
        RebuildNode::<F, T>::rebuild(n, self)
    }

    fn rebuild_fundef(&mut self, n: Fundef<F>) -> Fundef<T> {
        RebuildNode::<F, T>::rebuild(n, self)
    }

    fn rebuild_block(&mut self, n: Block<F>) -> Block<T> {
        RebuildNode::<F, T>::rebuild(n, self)
    }

    fn rebuild_stmt(&mut self, n: Stmt<F>) -> Stmt<T> {
        RebuildNode::<F, T>::rebuild(n, self)
    }

    fn rebuild_let(&mut self, n: Let<F>) -> Let<T> {
        RebuildNode::<F, T>::rebuild(n, self)
    }

    fn rebuild_debug_print(&mut self, n: DebugPrint) -> DebugPrint {
        RebuildNode::<F, T>::rebuild(n, self)
    }

    fn rebuild_expr(&mut self, site: VarId, n: Expr<F>) -> Expr<T> {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_cond(&mut self, site: VarId, n: Cond<F>) -> Cond<T> {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_call(&mut self, site: VarId, n: Call<F>) -> Call<T> {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_prf(&mut self, site: VarId, n: Prf<VarId>) -> Prf<VarId> {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_intrinsic(&mut self, site: VarId, n: Intrinsic<VarId>) -> Intrinsic<VarId> {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_tensor(&mut self, site: VarId, n: Tensor<F>) -> Tensor<T> {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_fold(&mut self, site: VarId, n: Fold<F>) -> Fold<T> {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_while(&mut self, site: VarId, n: While<F>) -> While<T> {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_array(&mut self, site: VarId, n: Array) -> Array {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_const(&mut self, site: VarId, n: Const) -> Const {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_tuple(&mut self, site: VarId, n: Tuple) -> Tuple {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }

    fn rebuild_proj(&mut self, site: VarId, n: Proj) -> Proj {
        RebuildExprNode::<F, T>::rebuild(n, self, site)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ast::{
            show::{show, tests::sample},
            visit::tests::{intrinsic_stmt, ref_count_stmt},
        },
        common::ty::Never,
    };

    /// A stand-in `typecheck::resolve_dispatch`: unknown types become `i32`, unresolved callees
    /// family 0's wrapper. Records every callee site and every rebuilt variable, in order.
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
                TypeState::Unknown | TypeState::Error => {
                    ValueType::Array(Type::scalar(BaseType::I32))
                }
            }
        }

        fn rebuild_callee(&mut self, site: VarId, callee: CallTarget) -> Callee {
            self.sites.push(site.index());
            callee.resolved.unwrap_or(Callee::Wrapper(FamilyId::new(0)))
        }

        fn rebuild_annotations(&mut self, _: Vec<Annotation>) {}

        fn rebuild_ownership(&mut self, (): ()) {}

        fn rebuild_ref_count(&mut self, n: Never) -> Never {
            match n {}
        }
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

        fn rebuild_ownership(&mut self, (): ()) {}

        fn rebuild_ref_count(&mut self, n: Never) -> Never {
            match n {}
        }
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

        fn rebuild_ownership(&mut self, (): ()) {}

        fn rebuild_ref_count(&mut self, n: Never) -> Never {
            match n {}
        }
    }

    /// Turns every `RefCount` into a `retain`.
    struct Retains;

    impl Rebuild<Counted, Counted> for Retains {
        fn rebuild_var_type(&mut self, _: VarId, ty: ValueType) -> ValueType {
            ty
        }

        fn rebuild_callee(&mut self, _: VarId, callee: Callee) -> Callee {
            callee
        }

        fn rebuild_annotations(&mut self, (): ()) {}

        fn rebuild_ownership(&mut self, o: Vec<Ownership>) -> Vec<Ownership> {
            o
        }

        fn rebuild_ref_count(&mut self, n: RefCount) -> RefCount {
            RefCount {
                op: RefCountOp::Retain,
                ..n
            }
        }
    }

    #[test]
    fn a_ref_count_goes_through_its_slot() {
        let Stmt::RefCount(rebuilt) = Retains.rebuild_stmt(ref_count_stmt()) else {
            panic!("the rebuilt statement still counts");
        };
        assert_eq!(rebuilt.op, RefCountOp::Retain);
    }

    /// `UntypedIdentity` that records every hook it is called through, as `name` or, for an
    /// `Expr` hook, `name@site`, then rebuilds as the default does.
    #[derive(Default)]
    struct Hooks(Vec<String>);

    macro_rules! hooks {
        ($($hook:ident: $node:ty),*; $($expr_hook:ident: $expr_node:ty),* $(,)?) => {
            impl Rebuild<Untyped, Untyped> for Hooks {
                fn rebuild_var_type(&mut self, _: VarId, ty: TypeState) -> TypeState {
                    ty
                }

                fn rebuild_callee(&mut self, _: VarId, callee: CallTarget) -> CallTarget {
                    callee
                }

                fn rebuild_annotations(&mut self, a: Vec<Annotation>) -> Vec<Annotation> {
                    a
                }

                fn rebuild_ownership(&mut self, (): ()) {}

                fn rebuild_ref_count(&mut self, n: Never) -> Never {
                    match n {}
                }

                $(fn $hook(&mut self, n: $node) -> $node {
                    self.0.push(stringify!($hook).to_owned());
                    RebuildNode::<Untyped, Untyped>::rebuild(n, self)
                })*

                $(fn $expr_hook(&mut self, site: VarId, n: $expr_node) -> $expr_node {
                    self.0.push(format!("{}@{}", stringify!($expr_hook), site.index()));
                    RebuildExprNode::<Untyped, Untyped>::rebuild(n, self, site)
                })*
            }

            const ALL_HOOKS: &[&str] = &[$(stringify!($hook),)* $(stringify!($expr_hook)),*];
        };
    }

    hooks! {
        rebuild_program: Program<Untyped>, rebuild_fundef: Fundef<Untyped>,
        rebuild_block: Block<Untyped>, rebuild_stmt: Stmt<Untyped>, rebuild_let: Let<Untyped>,
        rebuild_debug_print: DebugPrint;
        rebuild_expr: Expr<Untyped>, rebuild_cond: Cond<Untyped>, rebuild_call: Call<Untyped>,
        rebuild_prf: Prf<VarId>, rebuild_intrinsic: Intrinsic<VarId>,
        rebuild_tensor: Tensor<Untyped>, rebuild_fold: Fold<Untyped>,
        rebuild_array: Array, rebuild_const: Const, rebuild_tuple: Tuple, rebuild_proj: Proj,
    }

    /// Every node is reached through its own hook, from `rebuild_program` on.
    /// `ALL_HOOKS` comes from the macro's own list, so a hook missing from the macro is not
    /// checked.
    #[test]
    fn every_hook_is_reached() {
        let mut h = Hooks::default();
        h.rebuild_program(sample());
        h.rebuild_stmt(intrinsic_stmt());
        for hook in ALL_HOOKS {
            assert!(
                h.0.iter()
                    .any(|called| called.split('@').next() == Some(*hook)),
                "{hook} is never called"
            );
        }
    }

    /// A `Let` goes through `rebuild_stmt`, then `rebuild_let`, then its rhs through
    /// `rebuild_expr` and the rhs's own hook, both with the `Let`'s lhs as site.
    #[test]
    fn hooks_nest_stmt_let_expr_node() {
        let stmt = sample().fundefs[FundefId::new(0)].body.stmts[0].clone();
        let mut h = Hooks::default();
        h.rebuild_stmt(stmt);
        assert_eq!(
            h.0,
            [
                "rebuild_stmt",
                "rebuild_let",
                "rebuild_expr@1",
                "rebuild_const@1"
            ]
        );
    }

    /// The comprehension's hook gets the lhs of its `Let` as site, as every `Expr` hook does,
    /// although it ignores it; the `Let`s in its body get their own.
    #[test]
    fn tensor_hook_gets_the_site_of_its_let() {
        let mut h = Hooks::default();
        h.rebuild_block(sample().fundefs[FundefId::new(0)].body.clone());
        let expr_hooks: Vec<&str> =
            h.0.iter()
                .filter(|c| c.contains('@'))
                .map(String::as_str)
                .collect();
        // f@0: the first `Let`s 1..=5, `w` (9) the comprehension, `x` (7) and `x#2` (8) in its
        // body.
        assert_eq!(
            expr_hooks.join(" "),
            "rebuild_expr@1 rebuild_const@1 rebuild_expr@2 rebuild_array@2 rebuild_expr@3 \
             rebuild_prf@3 rebuild_expr@4 rebuild_prf@4 rebuild_expr@5 rebuild_array@5 \
             rebuild_expr@9 rebuild_tensor@9 rebuild_expr@7 rebuild_prf@7 rebuild_expr@8 \
             rebuild_call@8 rebuild_expr@10 rebuild_call@10 rebuild_expr@11 rebuild_tuple@11 \
             rebuild_expr@12 rebuild_proj@12"
        );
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
        // f@0: `x#2 = inc(x)` (8), `s = sum(w)` (10); sum@1: the call in the fold's closure
        // (`sum`, 10); add@2: none.
        assert_eq!(r.sites, [8, 10, 10]);
        let counts: Vec<usize> = typed.fundefs.iter().map(|f| f.vars.len()).collect();
        let expected: Vec<usize> = (0..counts[0])
            .chain(0..counts[1])
            .chain(0..counts[2])
            .collect();
        assert_eq!(r.var_types, expected);
        let s = VarId::new(10, FundefId::new(0));
        assert!(matches!(
            typed.fundefs[FundefId::new(0)].vars[s].ty,
            ValueType::Array(_)
        ));
    }

    /// An intrinsic is reached through `rebuild_intrinsic`, with the `Let`'s lhs as site, and
    /// keeps its arguments in order.
    #[test]
    fn intrinsic_hook_is_reached_and_keeps_args() {
        let v = |i| VarId::new(i, FundefId::new(0));
        let stmt = intrinsic_stmt();
        let mut h = Hooks::default();
        let rebuilt = h.rebuild_stmt(stmt);
        assert_eq!(
            h.0,
            [
                "rebuild_stmt",
                "rebuild_let",
                "rebuild_expr@1",
                "rebuild_intrinsic@1"
            ]
        );
        let Stmt::Let(Let {
            rhs: Expr::Intrinsic(i),
            ..
        }) = rebuilt
        else {
            panic!("the rebuilt statement is still an intrinsic `Let`");
        };
        assert_eq!(i.args, [v(2), v(3)]);
    }
}
