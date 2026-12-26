//! A statement in a block: `let a = e;`, `debug_print(a);`, or in `Program<Counted>` a
//! `retain` or `release`.

use super::prelude::*;
use super::{DebugPrint, Let, ParseDebugPrint, ParseLet};

#[derive(Clone, Debug, PartialEq)]
pub enum ParseStmt {
    Let(ParseLet),
    DebugPrint(ParseDebugPrint),
}

#[derive(Clone, Debug)]
pub enum Stmt<I: Inv> {
    Let(Let<I>),
    DebugPrint(DebugPrint),
    RefCount(I::RefCount),
}

impl ParseNode for ParseStmt {
    /// The statement's node.
    fn show(&self, p: &mut ParsePrinter) {
        match self {
            ParseStmt::Let(n) => n.show(p),
            ParseStmt::DebugPrint(n) => n.show(p),
        }
    }

    /// The statement's node.
    fn validate(&self) {
        match self {
            ParseStmt::Let(n) => n.validate(),
            ParseStmt::DebugPrint(n) => n.validate(),
        }
    }
}

impl<I: Inv> Node<I> for Stmt<I> {
    /// The statement's node through its hook.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        match self {
            Stmt::Let(n) => v.visit_let(n),
            Stmt::DebugPrint(n) => v.visit_debug_print(n),
            Stmt::RefCount(n) => v.visit_ref_count(n),
        }
    }

    /// The statement's node through its hook.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        match self {
            Stmt::Let(n) => v.visit_let_mut(n),
            Stmt::DebugPrint(n) => v.visit_debug_print_mut(n),
            Stmt::RefCount(n) => v.visit_ref_count_mut(n),
        }
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        match self {
            Stmt::Let(n) => Stmt::Let(n.clone_fresh(c)),
            Stmt::DebugPrint(n) => Stmt::DebugPrint(n.clone_fresh(c)),
            Stmt::RefCount(n) => Stmt::RefCount(n.clone_fresh(c)),
        }
    }

    /// The statement's node.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        match self {
            Stmt::Let(n) => n.show(p),
            Stmt::DebugPrint(n) => n.show(p),
            Stmt::RefCount(n) => n.show(p),
        }
    }

    /// The statement's node.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        match self {
            Stmt::Let(n) => n.validate(v),
            Stmt::DebugPrint(n) => n.validate(v),
            Stmt::RefCount(n) => n.validate(v),
        }
    }

    /// The blocks of the statement's node.
    fn blocks(&self) -> Vec<&Block<I>> {
        match self {
            Stmt::Let(n) => n.blocks(),
            Stmt::DebugPrint(n) => n.blocks(),
            Stmt::RefCount(n) => n.blocks(),
        }
    }
}

impl<F: Inv, T: Inv> RebuildNode<F, T> for Stmt<F> {
    type Out = Stmt<T>;

    /// The statement's node through its hook.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Stmt<T> {
        match self {
            Stmt::Let(n) => Stmt::Let(r.rebuild_let(n)),
            Stmt::DebugPrint(n) => Stmt::DebugPrint(r.rebuild_debug_print(n)),
            Stmt::RefCount(n) => Stmt::RefCount(r.rebuild_ref_count(n)),
        }
    }
}
