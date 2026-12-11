//! `debug_print(a);`: prints a variable at run time.

use super::{Block, Node, ParseNode, RebuildNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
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

impl ParseNode for ParseDebugPrint {
    /// `debug_print(a);` on its own line.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseDebugPrint { var, span: _ } = self;
        p.indent();
        p.write(&format!("debug_print({var});\n"));
    }

    /// None: no checks of its own (Q13).
    fn validate(&self) {}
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
impl<F: Inv, T: Inv> RebuildNode<F, T> for DebugPrint {
    type Out = DebugPrint;

    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, _: &mut R) -> DebugPrint {
        self
    }
}
