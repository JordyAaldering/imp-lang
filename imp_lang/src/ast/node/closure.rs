//! `|x, y| { body }`: a closure, the function argument of a built-in construct such as `fold`
//! (doc/design/closures.md). It is a child node, not an expression: it only exists inside its
//! construct, and `CGL` inlines its body. A use of an outer variable inside the body is a plain
//! use (no capture list).

use super::{Block, Node, ParseBlock, ParseNode, ParseType, RebuildNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::{index_vec::VarId, span::Span, symbol::Symbol},
};

/// `|a, i32 b| body`: the parse form. An expression body is a block without statements.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseClosure {
    pub params: Vec<ParseClosureParam>,
    pub body: ParseBlock,
    pub span: Span,
}

/// A closure parameter with its optional type annotation (`i32 a`, Q3).
#[derive(Clone, Debug, PartialEq)]
pub struct ParseClosureParam {
    pub name: Symbol,
    pub ty: Option<ParseType>,
    pub span: Span,
}

/// `|params| body`: each parameter is a `VarKind::ClosureParam` variable.
#[derive(Clone, Debug)]
pub struct Closure<I: Inv> {
    pub params: Vec<VarId>,
    pub body: Block<I>,
}

impl ParseNode for ParseClosure {
    /// `|a, b| e` when the body has no statements, else `|a, b| {`, the body one level deeper,
    /// and `}`. A typed parameter prints as `i32 a`.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseClosure {
            params,
            body,
            span: _,
        } = self;
        let params: Vec<String> = params
            .iter()
            .map(|param| match &param.ty {
                Some(ty) => format!("{ty} {}", param.name),
                None => param.name.to_string(),
            })
            .collect();
        p.write(&format!("|{}|", params.join(", ")));
        if body.stmts.is_empty() {
            body.show(p);
        } else {
            p.write(" {");
            body.show(p);
            p.close_block(body);
        }
    }

    /// None of its own: the body.
    fn validate(&self) {
        self.body.validate();
    }
}

impl<I: Inv> Node<I> for Closure<I> {
    /// Defines each parameter in order, then `body` through `visit_block` (D2).
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Closure { params, body } = self;
        for p in params {
            v.visit_def(*p);
        }
        v.visit_block(body);
    }

    /// As `walk`, through `visit_block_mut`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Closure { params, body } = self;
        for p in params {
            v.visit_def_mut(*p);
        }
        v.visit_block_mut(body);
    }

    /// Copies the fields in walk order: the parameters get fresh variables, then `body`.
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Closure { params, body } = self;
        Closure {
            params: params.iter().map(|p| c.def(*p)).collect(),
            body: body.clone_fresh(c),
        }
    }

    /// `|x: i32, y: i32| {`, the body one level deeper, and `}`: always the block layout.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Closure { params, body } = self;
        let params: Vec<String> = params.iter().map(|v| p.typed_var(*v)).collect();
        p.write(&format!("|{}| {{", params.join(", ")));
        body.show(p);
        p.close_block(body);
    }

    /// None: no checks of its own (Q13). The `Validator` scopes the parameters in
    /// `visit_closure`.
    fn validate(&self, _: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
    }

    /// `body`.
    fn blocks(&self) -> Vec<&Block<I>> {
        let Closure { params: _, body } = self;
        vec![body]
    }
}

impl<F: Inv, T: Inv> RebuildNode<F, T> for Closure<F> {
    type Out = Closure<T>;

    /// `body` through `rebuild_block`. There is no `rebuild_closure` hook: the parameters pass
    /// through unchanged.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Closure<T> {
        let Closure { params, body } = self;
        Closure {
            params,
            body: r.rebuild_block(body),
        }
    }
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::*;
    use crate::{
        ast::{
            Expr, Fundef, Let, Prf, Program, Stmt, Typed, Untyped, VarKind, Vars,
            clone::with_clone_fresh, show::show_with,
        },
        common::{
            index_vec::{FundefId, Idx, IndexVec},
            span::Span,
            symbol::Symbol,
            ty::{BaseType, Type, ValueType},
        },
    };

    fn sym(s: &str) -> Symbol {
        Symbol::intern(s)
    }

    /// `|x, y| { z = @addSxS(x, y); z }`.
    fn closure<I: Inv>(x: VarId, y: VarId, z: VarId) -> Closure<I> {
        let body = Block {
            stmts: vec![Stmt::Let(Let {
                lhs: z,
                rhs: Expr::Prf(Prf::AddSxS(x, y)),
                span: Span::default(),
            })],
            ret: z,
        };
        Closure {
            params: vec![x, y],
            body,
        }
    }

    /// A program of one fundef over `vars`, whose body returns `ret`.
    fn program<I: Inv>(vars: Vars<I>, ret: VarId, annotations: I::Annotations) -> Program<I> {
        let f = Fundef {
            name: sym("f"),
            params: vec![],
            ret: ValueType::Array(Type::scalar(BaseType::I32)),
            ret_span: Span::default(),
            vars,
            pattern_vars: IndexMap::new(),
            annotations,
            body: Block { stmts: vec![], ret },
            span: Span::default(),
        };
        let mut fundefs = IndexVec::new();
        fundefs.push(f);
        Program {
            fundefs,
            families: IndexMap::new(),
        }
    }

    fn untyped() -> (Program<Untyped>, Closure<Untyped>) {
        let mut vars = Vars::<Untyped>::new(FundefId::new(0));
        let mut fresh = |n, kind| vars.fresh(Some(sym(n)), kind, Span::default());
        let k = fresh("k", VarKind::Param(0));
        let x = fresh("x", VarKind::ClosureParam);
        let y = fresh("y", VarKind::ClosureParam);
        let z = fresh("z", VarKind::Local);
        let c = closure(x, y, z);
        (program(vars, k, vec![]), c)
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

    fn fields(c: &Closure<Untyped>) -> Vec<(bool, VarId)> {
        let mut f = Fields::default();
        f.visit_closure(c);
        f.0
    }

    /// The parameters are defs, then the body follows (a `Let`'s rhs uses before its lhs def).
    #[test]
    fn walk_defines_the_parameters_then_visits_the_body() {
        let (_, c) = untyped();
        let [x, y] = c.params[..] else {
            panic!()
        };
        let z = c.body.ret;
        assert_eq!(
            fields(&c),
            [
                (true, x),
                (true, y),
                (false, x),
                (false, y),
                (true, z),
                (false, z)
            ]
        );
    }

    /// The parameters and the body's `Let` get fresh variables, and the uses are renamed.
    #[test]
    fn clone_fresh_renames_the_parameters_and_their_uses() {
        let (p, c) = untyped();
        let src = &p.fundefs[FundefId::new(0)].vars;
        let mut dst = src.clone();
        let (copy, _) = with_clone_fresh(src, &mut dst, |cf| c.clone_fresh(cf));
        let (old, new) = (fields(&c), fields(&copy));
        assert_eq!(old.len(), new.len());
        for (&(old_def, o), &(new_def, n)) in old.iter().zip(&new) {
            assert_eq!(old_def, new_def);
            assert_ne!(o, n, "every variable of the closure is fresh");
        }
        // The uses of the copy refer to the copy's parameters.
        assert_eq!((new[2].1, new[3].1), (new[0].1, new[1].1));
        assert_eq!(dst[copy.params[0]].kind, VarKind::ClosureParam);
    }

    #[test]
    fn show_an_untyped_closure() {
        let (p, c) = untyped();
        let out = show_with(&p, FundefId::new(0), |pr| c.show(pr));
        assert_eq!(out, "|x, y| {\n    z = @addSxS(x, y);\n    z\n}");
    }

    #[test]
    fn show_a_typed_closure_with_an_empty_body() {
        let i32_ty = ValueType::Array(Type::scalar(BaseType::I32));
        let mut vars = Vars::<Typed>::new(FundefId::new(0));
        let mut fresh =
            |n, kind| vars.fresh_typed(Some(sym(n)), kind, Span::default(), i32_ty.clone());
        let x = fresh("x", VarKind::ClosureParam);
        let y = fresh("y", VarKind::ClosureParam);
        let c = Closure {
            params: vec![x, y],
            body: Block {
                stmts: vec![],
                ret: x,
            },
        };
        let p = program(vars, x, ());
        let out = show_with(&p, FundefId::new(0), |pr| c.show(pr));
        assert_eq!(out, "|x: i32, y: i32| { x }");
    }
}
