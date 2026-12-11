//! `t.0`: element `index` of a tuple (Q76).

use super::{Block, Node, ParseExpr};
use crate::{
    ast::{
        Inv, Visit, VisitMut,
        clone::CloneFresh,
        show::{Printer, ShowInv},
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

    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}
