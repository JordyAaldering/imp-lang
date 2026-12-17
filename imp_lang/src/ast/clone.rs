//! Reading and copying definitions. `defs` maps each variable to the expression defining it,
//! for read-only phases. It borrows the body, so it cannot be held across a mutation (third
//! review, finding 6).
//!
//! `clone_block_fresh` copies a block for inlining and unrolling. Every def in it (a `Let` lhs,
//! a comprehension's `iv` or a closure's parameter, also nested) gets a fresh `VarId` in the
//! destination `Vars`, with a copy of its `VarInfo`. Uses of those defs and the `VarId`s inside
//! the copied types are renamed to match. Variables defined outside the block are renamed by
//! the starting map `outer`: when inlining, the caller maps the callee's parameters (including
//! parameters that are pattern variables, `fn f(usize n)`) to its own values for them (Q25);
//! when unrolling, `outer` is empty. A pattern variable defined by a prelude `Let` is a def of
//! the block and is copied fresh, so it never goes in `outer`; in debug builds a key of `outer`
//! that is also a def of the block panics. An outer variable not in `outer` is left alone. Body
//! annotations are off-tree and not copied (Q32).
//!
//! Each node copies itself (`Node::clone_fresh`) through `CloneFresh`, which holds the renaming
//! state, and `defs` finds nested blocks through `Node::blocks`, so neither names an `Expr`
//! variant (Q18).

use super::{
    inv::Inv,
    node::{Block, Expr, Let, Node, Stmt},
    vars::{VarInfo, Vars},
};
use crate::common::index_vec::{VarId, VarMap};

/// Each `Let` lhs in `b`, including nested blocks, mapped to its rhs. Parameters, index
/// variables and closure parameters map to `None`.
pub fn defs<I: Inv>(b: &Block<I>) -> VarMap<Option<&Expr<I>>> {
    let mut map = VarMap::default();
    defs_in_block(b, &mut map);
    map
}

fn defs_in_block<'a, I: Inv>(b: &'a Block<I>, map: &mut VarMap<Option<&'a Expr<I>>>) {
    for s in &b.stmts {
        match s {
            Stmt::Let(Let { lhs, rhs, .. }) => {
                for nested in rhs.blocks() {
                    defs_in_block(nested, map);
                }
                map[*lhs] = Some(rhs);
            }
            Stmt::DebugPrint(_) => {}
        }
    }
}

/// A copy of `src` (from the fundef owning `src_vars`) with fresh variables in `dst`, and the
/// map from each def of `src` to its copy, merged into `outer`. `outer` maps variables defined
/// outside `src` to their values in `dst`; those not in it are left alone, in uses and in types.
/// Only parameters (including parameter pattern variables) belong in `outer`: prelude-defined
/// pattern variables are defs of `src` and are copied fresh. A def of `src` that is a key of
/// `outer` panics in debug builds.
pub fn clone_block_fresh<I: Inv>(
    src: &Block<I>,
    src_vars: &Vars<I>,
    dst: &mut Vars<I>,
    outer: VarMap<Option<VarId>>,
) -> (Block<I>, VarMap<Option<VarId>>) {
    let mut c = CloneFresh {
        src_vars,
        dst,
        map: outer,
        fresh: Vec::new(),
    };

    let block = src.clone_fresh(&mut c);
    // Types are renamed once every def has its copy, so their order does not matter.
    let CloneFresh {
        dst, map, fresh, ..
    } = c;

    for v in fresh {
        dst[v].ty = I::map_var_type(&dst[v].ty, |u| map[u].unwrap_or(u));
    }

    (block, map)
}

/// Runs `f` on a fresh `CloneFresh` with an empty `outer`, for tests of one node's
/// `clone_fresh`. Returns the result and the map from each def to its copy.
#[cfg(test)]
pub(crate) fn with_clone_fresh<I: Inv, R>(
    src_vars: &Vars<I>,
    dst: &mut Vars<I>,
    f: impl FnOnce(&mut CloneFresh<'_, I>) -> R,
) -> (R, VarMap<Option<VarId>>) {
    let mut c = CloneFresh {
        src_vars,
        dst,
        map: VarMap::default(),
        fresh: Vec::new(),
    };

    let r = f(&mut c);
    (r, c.map)
}

/// The renaming state of `clone_block_fresh`, used by each node's `Node::clone_fresh`.
pub(crate) struct CloneFresh<'a, I: Inv> {
    src_vars: &'a Vars<I>,
    dst: &'a mut Vars<I>,
    map: VarMap<Option<VarId>>,
    /// The copies, in the order they were made.
    fresh: Vec<VarId>,
}

impl<I: Inv> CloneFresh<'_, I> {
    /// A fresh copy of the def `v`.
    pub(crate) fn def(&mut self, v: VarId) -> VarId {
        debug_assert!(
            self.map[v].is_none(),
            "{v:?} is a def of the copied block, so it must not be in `outer`"
        );

        let VarInfo {
            name,
            ty,
            kind,
            span,
        } = &self.src_vars[v];

        let copy = self.dst.push(VarInfo {
            name: *name,
            ty: ty.clone(),
            kind: *kind,
            span: *span,
        });

        self.map[v] = Some(copy);
        self.fresh.push(copy);
        copy
    }

    /// The copy of the use `v`: its def's copy, its value in `outer`, or `v` itself.
    pub(crate) fn use_(&self, v: VarId) -> VarId {
        self.map[v].unwrap_or(v)
    }

    /// `use_` of each of `vs`, in order.
    pub(crate) fn uses(&self, vs: &[VarId]) -> Vec<VarId> {
        vs.iter().map(|v| self.use_(*v)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ast::{
            Call, CallTarget, Closure, Cond, Const, Fold, Partition, Prf, Proj, Tensor, TypeState,
            Untyped, VarKind, Vars, Visit, show::tests::sample,
        },
        common::{
            index_vec::{FundefId, Idx, VarId},
            span::Span,
            symbol::Symbol,
            ty::{AxisPattern, BaseType, Extent, Type, ValueType},
        },
    };

    #[test]
    fn defs_maps_each_let_lhs_to_its_rhs() {
        let p = sample();
        let f = &p.fundefs[FundefId::new(0)];
        let map = defs(&f.body);
        let mut lets = 0;
        for (v, info) in f.vars.iter_enumerated() {
            match info.kind {
                VarKind::Param(_) | VarKind::IndexVar | VarKind::ClosureParam => {
                    assert!(map[v].is_none())
                }
                VarKind::Local => {
                    assert!(map[v].is_some(), "{v:?} has a definition");
                    lets += 1;
                }
            }
        }
        assert_eq!(lets, 11);
        // `n` (prelude), and `x` inside the comprehension body.
        let n = f.pattern_vars[&Symbol::intern("n")];
        assert!(matches!(map[n], Some(Expr::Prf(Prf::SelVxA(..)))));
        let var = |i| VarId::new(i, FundefId::new(0));
        assert!(matches!(map[var(7)], Some(Expr::Prf(Prf::SelVxA(..)))));
        // `w` and `a`.
        assert!(matches!(map[var(9)], Some(Expr::Tensor(_))));
        assert!(matches!(
            map[var(12)],
            Some(Expr::Proj(Proj { index: 0, .. }))
        ));
    }

    /// A body with a `Let` inside a `Cond` branch and inside a comprehension's body, which a
    /// fold then folds.
    struct Nested {
        vars: Vars<Untyped>,
        body: Block<Untyped>,
        x: VarId,
        c: VarId,
        a: VarId,
        y: VarId,
        iv: VarId,
        b: VarId,
        w: VarId,
        r: VarId,
        s: VarId,
    }

    fn nested() -> Nested {
        // x = param; c = true;
        // y = if c { a = 1; a } else { x };
        // w = [b = @selVxA(iv, x); b : iv < x];
        // r = fold(x, |p, q| { s = f(p, q); s }, w);
        let mut vars = Vars::<Untyped>::new(FundefId::new(0));
        let mut var =
            |name: &str, kind| vars.fresh(Some(Symbol::intern(name)), kind, Span::default());
        let x = var("x", VarKind::Param(0));
        let c = var("c", VarKind::Local);
        let a = var("a", VarKind::Local);
        let y = var("y", VarKind::Local);
        let iv = var("iv", VarKind::IndexVar);
        let b = var("b", VarKind::Local);
        let w = var("w", VarKind::Local);
        let r = var("r", VarKind::Local);
        let p = var("p", VarKind::ClosureParam);
        let q = var("q", VarKind::ClosureParam);
        let s = var("s", VarKind::Local);
        let let_ = |lhs, rhs: Expr<Untyped>| {
            Stmt::Let(Let {
                lhs,
                rhs,
                span: Span::default(),
            })
        };
        let cond = Expr::Cond(Cond {
            cond: c,
            then: Block {
                stmts: vec![let_(a, Expr::Const(Const::Usize(1)))],
                ret: a,
            },
            els: Block {
                stmts: vec![],
                ret: x,
            },
        });
        let tensor = Expr::Tensor(Tensor {
            parts: vec![Partition {
                iv,
                lb: None,
                ub: x,
                body: Block {
                    stmts: vec![let_(b, Expr::Prf(Prf::SelVxA(iv, x)))],
                    ret: b,
                },
            }],
        });
        let fold = Expr::Fold(Fold {
            neutral: x,
            fun: Closure {
                params: vec![p, q],
                body: Block {
                    stmts: vec![let_(
                        s,
                        Expr::Call(Call {
                            callee: CallTarget {
                                name: Symbol::intern("f"),
                                resolved: None,
                            },
                            args: vec![p, q],
                        }),
                    )],
                    ret: s,
                },
            },
            arr: w,
        });
        let body = Block {
            stmts: vec![
                let_(c, Expr::Const(Const::Bool(true))),
                let_(y, cond),
                let_(w, tensor),
                let_(r, fold),
            ],
            ret: r,
        };
        Nested {
            vars,
            body,
            x,
            c,
            a,
            y,
            iv,
            b,
            w,
            r,
            s,
        }
    }

    #[test]
    fn defs_finds_lets_in_cond_branches_and_comprehension_bodies() {
        let Nested {
            vars: _,
            body,
            x,
            c: _,
            a,
            y,
            iv,
            b,
            w,
            r,
            s,
        } = nested();
        let map = defs(&body);
        assert!(matches!(map[a], Some(Expr::Const(Const::Usize(1)))));
        assert!(matches!(map[b], Some(Expr::Prf(Prf::SelVxA(..)))));
        assert!(matches!(map[y], Some(Expr::Cond(_))));
        assert!(matches!(map[w], Some(Expr::Tensor(_))));
        assert!(matches!(map[r], Some(Expr::Fold(_))));
        assert!(matches!(map[s], Some(Expr::Call(_))));
        assert!(map[x].is_none());
        assert!(map[iv].is_none());
    }

    /// `Cond` and `Tensor` report their blocks, `Stmt` and `Let` forward to the rhs, and the
    /// `Fold` reports its closure's body, and the rest (`Const`, `Block`) report none.
    #[test]
    fn blocks_are_the_directly_nested_ones() {
        let Nested { body, .. } = nested();
        let counts: Vec<_> = body.stmts.iter().map(|s| s.blocks().len()).collect();
        assert_eq!(counts, [0, 2, 1, 1]);
        let Stmt::Let(Let { rhs: cond, .. }) = &body.stmts[1] else {
            panic!("the second statement is a let");
        };
        let Expr::Cond(Cond { then, els, .. }) = cond else {
            panic!("its rhs is a cond");
        };
        let blocks = cond.blocks();
        assert!(std::ptr::eq(blocks[0], then) && std::ptr::eq(blocks[1], els));
        assert!(body.blocks().is_empty());
    }

    /// Every `VarId` field in walk order, `true` for a def.
    #[derive(Default)]
    struct Fields(Vec<(bool, VarId)>);

    impl<I: Inv> Visit<I> for Fields {
        fn visit_use(&mut self, v: VarId) {
            self.0.push((false, v));
        }

        fn visit_def(&mut self, v: VarId) {
            self.0.push((true, v));
        }
    }

    fn fields<I: Inv>(b: &Block<I>) -> Vec<(bool, VarId)> {
        let mut f = Fields::default();
        f.visit_block(b);
        f.0
    }

    /// Clones each fundef's body into a copy of its own `Vars`, as unrolling would, and checks
    /// the copy field by field against the original.
    #[test]
    fn clone_block_fresh_renames_defs_and_their_uses_only() {
        let p = sample();
        for (id, f) in p.fundefs.iter_enumerated() {
            let mut dst = f.vars.clone();
            let (copy, map) = clone_block_fresh(&f.body, &f.vars, &mut dst, VarMap::default());
            let (old, new) = (fields(&f.body), fields(&copy));
            assert_eq!(old.len(), new.len(), "{id:?}: same shape");
            let mut fresh = Vec::new();
            for (&(is_def, o), &(is_def_copy, n)) in old.iter().zip(&new) {
                assert_eq!(is_def, is_def_copy);
                if is_def {
                    assert_eq!(map[o], Some(n), "{id:?}: the map records each def");
                    assert!(n.index() >= f.vars.len(), "{id:?}: {n:?} is fresh");
                    assert_eq!(dst[n].name, f.vars[o].name);
                    assert_eq!(dst[n].kind, f.vars[o].kind);
                    fresh.push(n);
                } else {
                    assert_eq!(n, map[o].unwrap_or(o), "{id:?}: uses follow the map");
                }
            }
            assert_eq!(
                dst.len(),
                f.vars.len() + fresh.len(),
                "{id:?}: one variable per def"
            );
            fresh.sort_by_key(|v| v.index());
            fresh.dedup();
            assert_eq!(
                f.vars.len() + fresh.len(),
                dst.len(),
                "{id:?}: no def copied twice"
            );
        }
        // The params (`v` of f@0, `x` of sum@1) are outer variables: not mapped, uses kept.
        let f = &p.fundefs[FundefId::new(0)];
        let mut dst = f.vars.clone();
        let (copy, map) = clone_block_fresh(&f.body, &f.vars, &mut dst, VarMap::default());
        let v = f.params[0].var;
        assert_eq!(map[v], None);
        assert!(fields(&copy).contains(&(false, v)));
    }

    #[test]
    fn clone_block_fresh_maps_vars_inside_types() {
        let mut p = sample();
        let id = FundefId::new(0);
        let f = &mut p.fundefs[id];
        let (v, n) = (f.params[0].var, f.pattern_vars[&Symbol::intern("n")]);
        // `t: (i32[n], i32)` names `n`, defined in the block; `w: i32[v]` names the outer `v`.
        let (t, w) = (f.body.ret, VarId::new(9, id));
        let vector = |e| Type::new(BaseType::I32, vec![AxisPattern::Extent(e)]);
        f.vars[t].ty = TypeState::Known(f.ret.clone());
        f.vars[w].ty = TypeState::Known(ValueType::Array(vector(Extent::Var(v))));

        // Into a fresh fundef's `Vars`, as inlining would, but with `v` deliberately not in
        // `outer`, so it is left alone.
        let mut dst = Vars::<Untyped>::new(FundefId::new(5));
        dst.fresh(
            Some(Symbol::intern("caller")),
            VarKind::Param(0),
            Span::default(),
        );
        let (copy, map) = clone_block_fresh(&f.body, &f.vars, &mut dst, VarMap::default());
        let (n2, t2, w2) = (map[n].unwrap(), map[t].unwrap(), map[w].unwrap());
        assert_eq!(copy.ret, t2);
        let TypeState::Known(t_ty) = &dst[t2].ty else {
            panic!("t's type is known");
        };
        let expected = ValueType::Tuple(vec![vector(Extent::Var(n2)), Type::scalar(BaseType::I32)]);
        assert_eq!(*t_ty, expected);
        #[cfg(debug_assertions)]
        assert_eq!(n2.owner(), FundefId::new(5));
        let TypeState::Known(w_ty) = &dst[w2].ty else {
            panic!("w's type is known");
        };
        assert_eq!(*w_ty, ValueType::Array(vector(Extent::Var(v))));
    }

    #[test]
    fn clone_block_fresh_copies_lets_in_cond_branches_and_comprehension_bodies() {
        let Nested {
            vars,
            body,
            x,
            c,
            a,
            y,
            iv,
            b,
            w,
            r,
            s,
        } = nested();
        let mut dst = vars.clone();
        let (copy, map) = clone_block_fresh(&body, &vars, &mut dst, VarMap::default());
        let mut fresh = Vec::new();
        for v in [c, a, y, iv, b, w, r, s] {
            let n = map[v].expect("each def is copied");
            assert!(n.index() >= vars.len(), "{v:?} gets a fresh id");
            fresh.push(n.index());
        }
        fresh.sort();
        fresh.dedup();
        assert_eq!(fresh.len(), 8, "no two defs share a copy");
        assert_eq!(map[x], None);
        // The copy has the same fields in the same order, each renamed through the map.
        let renamed: Vec<_> = fields(&body)
            .into_iter()
            .map(|(is_def, v)| (is_def, map[v].unwrap_or(v)))
            .collect();
        assert_eq!(fields(&copy), renamed);
    }

    /// Inlining `f@0` into a caller: `outer` maps the parameter `v` to the caller's `arg`, so its
    /// uses and the type of `w: i32[v]` both name `arg`.
    #[test]
    fn clone_block_fresh_renames_outer_variables_in_uses_and_types() {
        let mut p = sample();
        let id = FundefId::new(0);
        let f = &mut p.fundefs[id];
        let v = f.params[0].var;
        let w = VarId::new(9, id);
        let vector = |e| Type::new(BaseType::I32, vec![AxisPattern::Extent(e)]);
        f.vars[w].ty = TypeState::Known(ValueType::Array(vector(Extent::Var(v))));

        // `VarId` equality ignores the owner, so `arg` must not have `v`'s index.
        let mut dst = Vars::<Untyped>::new(FundefId::new(5));
        dst.fresh(
            Some(Symbol::intern("caller")),
            VarKind::Param(0),
            Span::default(),
        );
        let arg = dst.fresh(Some(Symbol::intern("arg")), VarKind::Local, Span::default());
        let outer: VarMap<Option<VarId>> = [(v, Some(arg))].into_iter().collect();
        let (copy, map) = clone_block_fresh(&f.body, &f.vars, &mut dst, outer);
        assert_eq!(map[v], Some(arg), "the returned map includes `outer`");
        let uses: Vec<_> = fields(&copy)
            .into_iter()
            .filter(|(is_def, _)| !is_def)
            .collect();
        assert!(uses.contains(&(false, arg)), "uses of `v` are renamed");
        assert!(!uses.contains(&(false, v)), "no use of `v` is left");
        let TypeState::Known(w_ty) = &dst[map[w].unwrap()].ty else {
            panic!("w's type is known");
        };
        assert_eq!(*w_ty, ValueType::Array(vector(Extent::Var(arg))));
    }

    /// A prelude-defined pattern variable (`n` of `f@0`) is a def of the block: putting it in
    /// `outer` is a caller bug.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "must not be in `outer`")]
    fn clone_block_fresh_rejects_a_def_in_outer() {
        let p = sample();
        let f = &p.fundefs[FundefId::new(0)];
        let n = f.pattern_vars[&Symbol::intern("n")];
        let mut dst = f.vars.clone();
        let outer: VarMap<Option<VarId>> = [(n, Some(n))].into_iter().collect();
        clone_block_fresh(&f.body, &f.vars, &mut dst, outer);
    }
}
