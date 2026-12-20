//! `while(init, cond, update)`: iterates `update` on a state while `cond` holds
//! (doc/design/while.md). In the flat form `cond` and `update` are `Closure`s, as the function
//! of a `Fold` is.

use super::{
    Block, Closure, Node, ParseClosure, ParseExpr, ParseNode, RebuildExprNode, RebuildNode,
};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::index_vec::VarId,
};

/// `while(init, cond, update)`: the parse form.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseWhile {
    pub init: Box<ParseExpr>,
    pub cond: ParseClosure,
    pub update: ParseClosure,
}

/// `while(init, cond, update)`: starts from the state `init`, and while `cond` of the state is
/// true replaces it by `update` of the state. Each closure has one parameter, the state. The
/// state's type is `init`'s type, so no `Inv` slot is needed.
#[derive(Clone, Debug)]
pub struct While<I: Inv> {
    pub init: VarId,
    pub cond: Closure<I>,
    pub update: Closure<I>,
}

impl ParseNode for ParseWhile {
    /// `while(init, cond, update)`, the closures as `ParseClosure::show` prints them.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseWhile { init, cond, update } = self;
        p.write("while(");
        init.show(p);
        p.write(", ");
        cond.show(p);
        p.write(", ");
        update.show(p);
        p.write(")");
    }

    /// None of its own: `init` and the closures.
    fn validate(&self) {
        let ParseWhile { init, cond, update } = self;
        init.validate();
        cond.validate();
        update.validate();
    }
}

impl<I: Inv> Node<I> for While<I> {
    /// Uses `init`, then `cond`, then `update`, each through `visit_closure` (D1).
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let While { init, cond, update } = self;
        v.visit_use(*init);
        v.visit_closure(cond);
        v.visit_closure(update);
    }

    /// As `walk`, through `visit_closure_mut`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let While { init, cond, update } = self;
        v.visit_use_mut(init);
        v.visit_closure_mut(cond);
        v.visit_closure_mut(update);
    }

    /// Copies the fields in walk order: `init`, `cond`, then `update`.
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let While { init, cond, update } = self;
        let init = c.use_(*init);
        While {
            init,
            cond: cond.clone_fresh(c),
            update: update.clone_fresh(c),
        }
    }

    /// `while(init, |s| { .. }, |s| { .. })`: the closures in their block layout.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let While { init, cond, update } = self;
        p.write(&format!("while({}, ", p.var(*init)));
        cond.show(p);
        p.write(", ");
        update.show(p);
        p.write(")");
    }

    /// Each closure has exactly one parameter: the state.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        for (name, c) in [("cond", &self.cond), ("update", &self.update)] {
            let k = c.params.len();
            if k != 1 {
                v.fail(
                    "while closure arity",
                    format!("a while {name} closure has {k} parameters, expected 1"),
                );
            }
        }
    }

    /// The bodies of `cond` and `update`.
    fn blocks(&self) -> Vec<&Block<I>> {
        let mut blocks = self.cond.blocks();
        blocks.extend(self.update.blocks());
        blocks
    }
}

impl<F: Inv, T: Inv> RebuildExprNode<F, T> for While<F> {
    type Out = While<T>;

    /// Both closures through their `RebuildNode`, `cond` first, so their bodies go through
    /// `rebuild_block`. There is no callee, so `site` is unused.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R, _: VarId) -> While<T> {
        let While { init, cond, update } = self;
        While {
            init,
            cond: RebuildNode::<F, T>::rebuild(cond, r),
            update: RebuildNode::<F, T>::rebuild(update, r),
        }
    }
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::*;
    use crate::{
        ast::{
            Annotation, AnnotationKind, CallTarget, Expr, Fundef, Let, Param, Prf, Program, Stmt,
            TypeState, Untyped, VarKind, Vars, clone::with_clone_fresh, show::show_with,
            validate::validate,
        },
        common::{
            index_vec::{FundefId, Idx, IndexVec},
            span::Span,
            symbol::Symbol,
            ty::{BaseType, Type, ValueType},
        },
        driver::Ctx,
        tc::type_infer,
    };

    fn sym(s: &str) -> Symbol {
        Symbol::intern(s)
    }

    /// `TI` types a `while` whose closure parameter is annotated, and proves the annotation.
    #[test]
    fn ti_types_an_annotated_while() {
        let mut p = sample();
        let a = the_while(&mut p).cond.params[0];
        let f = &mut p.fundefs[FundefId::new(0)];
        f.annotations.push(Annotation {
            var: a,
            kind: AnnotationKind::Type(Type::scalar(BaseType::I32)),
            span: Span::default(),
        });
        type_infer(&mut p, &Ctx::new("IMPtest")).unwrap();
    }

    /// `fn f(s) { r = while(s, |a| { c = @eqSxS(a, a); c }, |b| { b }); r }`.
    fn sample() -> Program<Untyped> {
        let mut vars = Vars::<Untyped>::new(FundefId::new(0));
        let mut fresh = |n, kind| vars.fresh(Some(sym(n)), kind, Span::default());
        let s = fresh("s", VarKind::Param(0));
        let a = fresh("a", VarKind::ClosureParam);
        let c = fresh("c", VarKind::Local);
        let b = fresh("b", VarKind::ClosureParam);
        let r = fresh("r", VarKind::Local);
        let cond = Closure {
            params: vec![a],
            body: Block {
                stmts: vec![Stmt::Let(Let {
                    lhs: c,
                    rhs: Expr::Prf(Prf::EqSxS(a, a)),
                    span: Span::default(),
                })],
                ret: c,
            },
        };
        let update = Closure {
            params: vec![b],
            body: Block {
                stmts: vec![],
                ret: b,
            },
        };
        let body = Block {
            stmts: vec![Stmt::Let(Let {
                lhs: r,
                rhs: Expr::While(While {
                    init: s,
                    cond,
                    update,
                }),
                span: Span::default(),
            })],
            ret: r,
        };
        let f = Fundef {
            name: sym("f"),
            params: vec![Param {
                var: s,
                ty: Type::scalar(BaseType::I32),
                span: Span::default(),
            }],
            ret: ValueType::Array(Type::scalar(BaseType::I32)),
            ret_span: Span::default(),
            vars,
            pattern_vars: IndexMap::new(),
            annotations: vec![],
            body,
            span: Span::default(),
        };
        let mut fundefs = IndexVec::new();
        fundefs.push(f);
        Program {
            fundefs,
            families: IndexMap::new(),
        }
    }

    fn the_while(p: &mut Program<Untyped>) -> &mut While<Untyped> {
        match &mut p.fundefs[FundefId::new(0)].body.stmts[0] {
            Stmt::Let(Let {
                rhs: Expr::While(w),
                ..
            }) => w,
            _ => panic!("the statement is the while"),
        }
    }

    /// The fields in walk order, `true` for a def.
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

    fn fields(w: &While<Untyped>) -> Vec<(bool, VarId)> {
        let mut f = Fields::default();
        Node::<Untyped>::walk(w, &mut f);
        f.0
    }

    /// `init` is used, then `cond` defines its parameter and walks its body, then `update`.
    #[test]
    fn walk_visits_init_then_cond_then_update() {
        let mut p = sample();
        let w = the_while(&mut p);
        let (s, a, c, b) = (
            w.init,
            w.cond.params[0],
            w.cond.body.ret,
            w.update.params[0],
        );
        assert_eq!(
            fields(w),
            [
                (false, s),
                (true, a),
                (false, a),
                (false, a),
                (true, c),
                (false, c),
                (true, b),
                (false, b)
            ]
        );
    }

    /// Every variable of both closures is fresh, `init` is only renamed (here: kept), and the
    /// uses refer to the copies.
    #[test]
    fn clone_fresh_renames_both_closures() {
        let mut p = sample();
        let src = p.fundefs[FundefId::new(0)].vars.clone();
        let mut dst = src.clone();
        let w = the_while(&mut p).clone();
        let (copy, _) = with_clone_fresh(&src, &mut dst, |cf| w.clone_fresh(cf));
        let (old, new) = (fields(&w), fields(&copy));
        assert_eq!(old.len(), new.len());
        for (&(od, o), &(nd, n)) in old.iter().zip(&new).skip(1) {
            assert_eq!(od, nd);
            assert_ne!(o, n);
        }
        assert_eq!(new[0], old[0]);
        assert_eq!(new[2].1, copy.cond.params[0]);
        assert_eq!(new[7].1, copy.update.params[0]);
    }

    #[test]
    fn show_the_flat_form() {
        let mut p = sample();
        let w = the_while(&mut p).clone();
        let out = show_with(&p, FundefId::new(0), |pr| w.show(pr));
        assert_eq!(
            out,
            "while(s, |a| {\n    c = @eqSxS(a, a);\n    c\n}, |b| { b })"
        );
    }

    /// Counts the blocks `rebuild_block` is called on, and otherwise rebuilds as the default.
    struct CountBlocks(usize);

    impl Rebuild<Untyped, Untyped> for CountBlocks {
        fn rebuild_var_type(&mut self, _: VarId, ty: TypeState) -> TypeState {
            ty
        }

        fn rebuild_callee(&mut self, _: VarId, callee: CallTarget) -> CallTarget {
            callee
        }

        fn rebuild_annotations(&mut self, a: Vec<Annotation>) -> Vec<Annotation> {
            a
        }

        fn rebuild_block(&mut self, n: Block<Untyped>) -> Block<Untyped> {
            self.0 += 1;
            RebuildNode::<Untyped, Untyped>::rebuild(n, self)
        }
    }

    /// The bodies of `cond` and `update` go through `rebuild_block`, and `init` is kept.
    #[test]
    fn rebuild_reaches_both_closure_bodies() {
        let mut p = sample();
        let w = the_while(&mut p).clone();
        let init = w.init;
        let mut r = CountBlocks(0);
        let out = r.rebuild_while(VarId::new(0, FundefId::new(0)), w);
        assert_eq!(r.0, 2);
        assert_eq!(out.init, init);
    }

    #[test]
    fn a_well_formed_while_validates() {
        validate(&sample());
    }

    #[test]
    #[should_panic(
        expected = "rule `while closure arity` broken in fn f@0: a while update closure has 2 parameters, expected 1"
    )]
    fn update_with_two_parameters() {
        let mut p = sample();
        let w = the_while(&mut p);
        w.update.params.push(w.cond.params[0]);
        validate(&p);
    }

    #[test]
    #[should_panic(
        expected = "rule `while closure arity` broken in fn f@0: a while cond closure has 0 parameters, expected 1"
    )]
    fn cond_without_parameters() {
        let mut p = sample();
        the_while(&mut p).cond.params.clear();
        validate(&p);
    }
}
