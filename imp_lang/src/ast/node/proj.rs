//! `t.0`: element `index` of a tuple (Q76).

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

/// `t.0`: element `index` of a tuple.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseProj {
    pub tuple: Box<ParseExpr>,
    pub index: usize,
}

/// Element `index` of a tuple.
#[derive(Clone, Debug)]
pub struct Proj {
    pub tuple: VarId,
    pub index: usize,
}

impl ParseNode for ParseProj {
    /// `t.0`; the operand is parenthesised where `t.0` would not parse back (`ParsePrinter::operand`).
    fn show(&self, p: &mut ParsePrinter) {
        let ParseProj { tuple, index } = self;
        p.operand(tuple);
        p.write(&format!(".{index}"));
    }

    /// None of its own: `tuple`.
    fn validate(&self) {
        self.tuple.validate();
    }
}

impl<I: Inv> Node<I> for Proj {
    /// Uses `tuple`.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Proj { tuple, index: _ } = self;
        v.visit_use(*tuple);
    }

    /// Uses `tuple`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Proj { tuple, index: _ } = self;
        v.visit_use_mut(tuple);
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Proj { tuple, index } = self;
        Proj {
            tuple: c.use_(*tuple),
            index: *index,
        }
    }

    /// `t.0`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Proj { tuple, index } = self;
        p.write(&format!("{}.{index}", p.var(*tuple)));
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
impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Proj {
    type Out = Proj;

    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, _: &mut R, _: VarId) -> Proj {
        self
    }
}
