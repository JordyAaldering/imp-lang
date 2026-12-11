//! `(a, b)`: a tuple (Q24, Q76).

use super::{Block, Node, ParseExpr};
use crate::{
    ast::{
        Inv, Visit, VisitMut,
        clone::CloneFresh,
        show::{Printer, ShowInv},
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
        Tuple { elems: c.uses(elems) }
    }

    /// `(a, b)`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Tuple { elems } = self;
        p.write(&format!("({})", p.vars(elems)));
    }

    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}
