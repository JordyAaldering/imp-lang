//! `if c { .. } else { .. }`: a conditional expression.

use super::{Block, Node, ParseBlock, ParseExpr};
use crate::{
    ast::{
        Inv, Visit, VisitMut,
        clone::CloneFresh,
        show::{Printer, ShowInv},
    },
    common::index_vec::VarId,
};

/// A conditional: `then` if `cond` holds, `els` otherwise.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseCond {
    pub cond: Box<ParseExpr>,
    pub then: ParseBlock,
    pub els: ParseBlock,
}

/// A conditional: `then` if `cond` holds, `els` otherwise.
#[derive(Clone, Debug)]
pub struct Cond<I: Inv> {
    pub cond: VarId,
    pub then: Block<I>,
    pub els: Block<I>,
}

impl<I: Inv> Node<I> for Cond<I> {
    /// Uses `cond`, then `then` and `els` through `visit_block`.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Cond { cond, then, els } = self;
        v.visit_use(*cond);
        v.visit_block(then);
        v.visit_block(els);
    }

    /// Uses `cond`, then `then` and `els` through `visit_block_mut`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Cond { cond, then, els } = self;
        v.visit_use_mut(cond);
        v.visit_block_mut(then);
        v.visit_block_mut(els);
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Cond { cond, then, els } = self;
        Cond {
            cond: c.use_(*cond),
            then: then.clone_fresh(c),
            els: els.clone_fresh(c),
        }
    }

    /// `if cond { then } else { els }`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Cond { cond, then, els } = self;
        p.write(&format!("if {} {{", p.var(*cond)));
        then.show(p);
        p.close_block(then);
        p.write(" else {");
        els.show(p);
        p.close_block(els);
    }

    /// `then`, then `els`.
    fn blocks(&self) -> Vec<&Block<I>> {
        let Cond { cond: _, then, els } = self;
        vec![then, els]
    }
}
