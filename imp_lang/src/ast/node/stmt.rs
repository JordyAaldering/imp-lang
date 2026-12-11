//! A statement in a block: `let a = e;` or `debug_print(a);`.

use super::{Block, DebugPrint, Let, Node, ParseDebugPrint, ParseLet};
use crate::ast::{
    Inv, Visit, VisitMut,
    clone::CloneFresh,
    show::{Printer, ShowInv},
};

#[derive(Clone, Debug, PartialEq)]
pub enum ParseStmt {
    Let(ParseLet),
    DebugPrint(ParseDebugPrint),
}

#[derive(Clone, Debug)]
pub enum Stmt<I: Inv> {
    Let(Let<I>),
    DebugPrint(DebugPrint),
}

impl<I: Inv> Node<I> for Stmt<I> {
    /// The statement's node through its hook.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        match self {
            Stmt::Let(n) => v.visit_let(n),
            Stmt::DebugPrint(n) => v.visit_debug_print(n),
        }
    }

    /// The statement's node through its hook.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        match self {
            Stmt::Let(n) => v.visit_let_mut(n),
            Stmt::DebugPrint(n) => v.visit_debug_print_mut(n),
        }
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        match self {
            Stmt::Let(n) => Stmt::Let(n.clone_fresh(c)),
            Stmt::DebugPrint(n) => Stmt::DebugPrint(n.clone_fresh(c)),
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
        }
    }

    /// The blocks of the statement's node.
    fn blocks(&self) -> Vec<&Block<I>> {
        match self {
            Stmt::Let(n) => n.blocks(),
            Stmt::DebugPrint(n) => n.blocks(),
        }
    }
}
