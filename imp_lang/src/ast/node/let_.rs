//! `let a = e;`: binds one variable to the value of an expression.

use super::{Block, Expr, Node, ParseBinder, ParseExpr, ParseNode, ParsePattern, RebuildNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::{index_vec::VarId, span::Span},
};

/// `let a: i32[_] = e;` or `let a, b = e;`: a pattern and the expression it binds. `LOWER`
/// expands a tuple pattern into one `Let` per name.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseLet {
    pub pat: ParsePattern,
    pub rhs: ParseExpr,
    pub span: Span,
}

/// `let lhs = rhs;`
#[derive(Clone, Debug)]
pub struct Let<I: Inv> {
    pub lhs: VarId,
    pub rhs: Expr<I>,
    pub span: Span,
}

impl ParseNode for ParseLet {
    /// `let a: i32[_] = e;` or `let a, b: i32 = e;` on its own line.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseLet { pat, rhs, span: _ } = self;
        let binder = |b: &ParseBinder| match &b.ty {
            Some(ty) => format!("{}: {ty}", b.name),
            None => b.name.to_string(),
        };
        let pat = match pat {
            ParsePattern::Binder(b) => binder(b),
            ParsePattern::Tuple { elems, span: _ } => {
                elems.iter().map(binder).collect::<Vec<_>>().join(", ")
            }
        };
        p.indent();
        p.write(&format!("let {pat} = "));
        rhs.show(p);
        p.write(";\n");
    }

    /// None of its own: `rhs`.
    fn validate(&self) {
        self.rhs.validate();
    }
}

impl<I: Inv> Node<I> for Let<I> {
    /// `rhs` through `visit_expr`, then defines `lhs` (Q85: the rhs before the lhs).
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Let { lhs, rhs, span: _ } = self;
        v.visit_expr(rhs);
        v.visit_def(*lhs);
    }

    /// `rhs` through `visit_expr_mut`, then defines `lhs`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Let { lhs, rhs, span: _ } = self;
        v.visit_expr_mut(rhs);
        v.visit_def_mut(*lhs);
    }

    /// Copies `rhs` before the def `lhs`, in walk order (Q85).
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Let { lhs, rhs, span } = self;
        let rhs = rhs.clone_fresh(c);
        Let {
            lhs: c.def(*lhs),
            rhs,
            span: *span,
        }
    }

    /// `lhs: type = rhs;` on its own line, the type once known.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Let { lhs, rhs, span: _ } = self;
        p.indent();
        p.write(&format!("{} = ", p.typed_var(*lhs)));
        rhs.show(p);
        p.write(";\n");
    }

    /// None: no checks of its own (Q13).
    fn validate(&self, _: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
    }

    /// The blocks of `rhs`.
    fn blocks(&self) -> Vec<&Block<I>> {
        let Let {
            lhs: _,
            rhs,
            span: _,
        } = self;
        rhs.blocks()
    }
}

impl<F: Inv, T: Inv> RebuildNode<F, T> for Let<F> {
    type Out = Let<T>;

    /// `rhs` through `rebuild_expr`, with `lhs` as its site.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Let<T> {
        let Let { lhs, rhs, span } = self;
        Let {
            lhs,
            rhs: r.rebuild_expr(lhs, rhs),
            span,
        }
    }
}
