//! `{ body | lb <= iv < ub }`: a tensor comprehension.

use super::{Block, Node, ParseBlock, ParseExpr};
use crate::{
    ast::{
        Inv, Visit, VisitMut,
        clone::CloneFresh,
        show::{Printer, ShowInv},
    },
    common::{index_vec::VarId, symbol::Symbol},
};

/// `{ body | lb <= iv < ub }`. Without `lb`, the lower bound is zero times the upper bound.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseTensor {
    pub iv: Symbol,
    pub lb: Option<Box<ParseExpr>>,
    pub ub: Box<ParseExpr>,
    pub body: ParseBlock,
}

/// `{ body | lb <= iv < ub }`. Without `lb`, the lower bound is zero times the upper bound.
#[derive(Clone, Debug)]
pub struct Tensor<I: Inv> {
    pub iv: VarId,
    pub lb: Option<VarId>,
    pub ub: VarId,
    pub body: Block<I>,
}

impl<I: Inv> Node<I> for Tensor<I> {
    /// Uses `lb` (if any) and `ub`, defines `iv`, then `body` through `visit_block` (Q85).
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Tensor { iv, lb, ub, body } = self;
        if let Some(lb) = lb {
            v.visit_use(*lb);
        }
        v.visit_use(*ub);
        v.visit_def(*iv);
        v.visit_block(body);
    }

    /// Uses `lb` (if any) and `ub`, defines `iv`, then `body` through `visit_block_mut`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Tensor { iv, lb, ub, body } = self;
        if let Some(lb) = lb {
            v.visit_use_mut(lb);
        }
        v.visit_use_mut(ub);
        v.visit_def_mut(*iv);
        v.visit_block_mut(body);
    }

    /// Copies the fields in walk order (Q85): `lb`, `ub`, then the def `iv`, then `body`.
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Tensor { iv, lb, ub, body } = self;
        Tensor {
            lb: lb.map(|v| c.use_(v)),
            ub: c.use_(*ub),
            iv: c.def(*iv),
            body: body.clone_fresh(c),
        }
    }

    /// `{ body | lb <= iv: type < ub }`; `| ..` gets its own line if `body` has statements.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Tensor { iv, lb, ub, body } = self;
        p.write("{");
        body.show(p);
        if body.stmts.is_empty() {
            p.write(" | ");
        } else {
            p.write("\n");
            p.indent();
            p.write("| ");
        }
        if let Some(lb) = lb {
            p.write(&format!("{} <= ", p.var(*lb)));
        }
        p.write(&format!("{} < {} }}", p.typed_var(*iv), p.var(*ub)));
    }

    /// `body`.
    fn blocks(&self) -> Vec<&Block<I>> {
        let Tensor {
            iv: _,
            lb: _,
            ub: _,
            body,
        } = self;
        vec![body]
    }
}
