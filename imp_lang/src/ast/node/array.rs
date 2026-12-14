//! `[a, b, c]`: an array literal.

use super::{Block, Node, ParseExpr, ParseNode, RebuildExprNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::index_vec::VarId,
};

/// `[a, b, c]`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseArray {
    pub elems: Vec<ParseExpr>,
}

/// `[a, b, c]`.
#[derive(Clone, Debug)]
pub struct Array {
    pub elems: Vec<VarId>,
}

impl ParseNode for ParseArray {
    /// `[a, b, c]`.
    fn show(&self, p: &mut ParsePrinter) {
        p.write("[");
        p.exprs(&self.elems);
        p.write("]");
    }

    /// None of its own: each element.
    fn validate(&self) {
        self.elems.iter().for_each(ParseNode::validate);
    }
}

impl<I: Inv> Node<I> for Array {
    /// Uses each element, in order.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Array { elems } = self;
        for a in elems {
            v.visit_use(*a);
        }
    }

    /// Uses each element, in order.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Array { elems } = self;
        for a in elems {
            v.visit_use_mut(a);
        }
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Array { elems } = self;
        Array {
            elems: c.uses(elems),
        }
    }

    /// `[a, b]`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Array { elems } = self;
        p.write(&format!("[{}]", p.vars(elems)));
    }

    /// None: no checks of its own (Q13).
    fn validate(&self, _: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
    }

    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}

/// Unchanged: no invariant slot.
impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Array {
    type Out = Array;

    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, _: &mut R, _: VarId) -> Array {
        self
    }
}
