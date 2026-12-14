//! `(a, b)`: a tuple (Q24, Q76).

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

/// `(a, b)`: at least two elements.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseTuple {
    pub elems: Vec<ParseExpr>,
}

/// Builds an N-tuple (Q24).
#[derive(Clone, Debug)]
pub struct Tuple {
    pub elems: Vec<VarId>,
}

impl ParseNode for ParseTuple {
    /// `(a, b)`.
    fn show(&self, p: &mut ParsePrinter) {
        p.write("(");
        p.exprs(&self.elems);
        p.write(")");
    }

    /// At least two elements (Q76), then each element.
    fn validate(&self) {
        assert!(self.elems.len() >= 2, "a tuple has at least two elements");
        self.elems.iter().for_each(ParseNode::validate);
    }
}

impl<I: Inv> Node<I> for Tuple {
    /// Uses each element, in order.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Tuple { elems } = self;
        for a in elems {
            v.visit_use(*a);
        }
    }

    /// Uses each element, in order.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Tuple { elems } = self;
        for a in elems {
            v.visit_use_mut(a);
        }
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Tuple { elems } = self;
        Tuple {
            elems: c.uses(elems),
        }
    }

    /// `(a, b)`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Tuple { elems } = self;
        p.write(&format!("({})", p.vars(elems)));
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
impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Tuple {
    type Out = Tuple;

    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, _: &mut R, _: VarId) -> Tuple {
        self
    }
}
