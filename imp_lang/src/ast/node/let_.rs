//! `let a = e;`: binds one variable to the value of an expression.

use super::{Block, Expr, Node, ParseExpr, ParseType};
use crate::{
    ast::{
        Inv, Visit, VisitMut,
        clone::CloneFresh,
        show::{Printer, ShowInv},
    },
    common::{index_vec::VarId, span::Span, symbol::Symbol},
};

/// `let a: i32[_] = e;`: one name with an optional annotation. The parser expands
/// `let a, b = e;` into single-name assignments (Q76).
#[derive(Clone, Debug, PartialEq)]
pub struct ParseLet {
    pub lhs: Symbol,
    pub ty: Option<ParseType>,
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

    /// The blocks of `rhs`.
    fn blocks(&self) -> Vec<&Block<I>> {
        let Let { lhs: _, rhs, span: _ } = self;
        rhs.blocks()
    }
}
