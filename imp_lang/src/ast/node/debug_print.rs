//! `debug_print(a);`: prints a variable at run time.

use super::{Block, Node};
use crate::{
    ast::{
        Inv, Visit, VisitMut,
        clone::CloneFresh,
        show::{Printer, ShowInv},
    },
    common::{index_vec::VarId, span::Span, symbol::Symbol},
};

/// `debug_print(var)`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseDebugPrint {
    pub var: Symbol,
    pub span: Span,
}

/// `debug_print(var)`.
#[derive(Clone, Debug)]
pub struct DebugPrint {
    pub var: VarId,
    pub span: Span,
}

impl<I: Inv> Node<I> for DebugPrint {
    /// Uses `var`.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let DebugPrint { var, span: _ } = self;
        v.visit_use(*var);
    }

    /// Uses `var`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let DebugPrint { var, span: _ } = self;
        v.visit_use_mut(var);
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let DebugPrint { var, span } = self;
        DebugPrint {
            var: c.use_(*var),
            span: *span,
        }
    }

    /// `debug_print(var);` on its own line.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let DebugPrint { var, span: _ } = self;
        p.indent();
        p.write(&format!("debug_print({});\n", p.var(*var)));
    }

    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}
