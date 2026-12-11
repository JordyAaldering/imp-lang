//! `[a, b, c]`: an array literal.

use super::{Block, Node, ParseExpr};
use crate::{
    ast::{
        Inv, Visit, VisitMut,
        clone::CloneFresh,
        show::{Printer, ShowInv},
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
        Array { elems: c.uses(elems) }
    }

    /// `[a, b]`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Array { elems } = self;
        p.write(&format!("[{}]", p.vars(elems)));
    }

    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}
