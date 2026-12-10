// Declarations
mod fundef;
mod program;
mod scope;
mod shapefact;
// Statements
mod assign;
mod body;
mod printf;
mod stmt;
// Expressions
mod array;
mod call;
mod cond;
mod expr;
mod fold;
mod prf;
mod tensor;
// Terminals
mod constval;
mod id;
mod shape_knowledge;
mod typ;
mod type_pattern;

// Declarations
pub use fundef::*;
pub use program::*;
pub use scope::*;
pub use shapefact::*;
// Statements
pub use assign::*;
pub use body::*;
pub use printf::*;
pub use stmt::*;
// Expressions
pub use array::*;
pub use call::*;
pub use cond::*;
pub use expr::*;
pub use fold::*;
pub use prf::*;
pub use tensor::*;
// Terminals
pub use constval::*;
pub use id::*;
pub use shape_knowledge::*;
pub use typ::*;
pub use type_pattern::*;

use std::{cell::RefCell, fmt};

pub use crate::legacy::trav::Traverse;

/// Reference to a fundef in the AST.
/// This is a copyable handle that can be used to access the fundef in the program's arena.
pub type FundefId<'ast, Ast> = id_arena::Id<Fundef<'ast, Ast>>;

/// Shared, in-place-rewritable storage for an expression node.
/// Multiple parts of the AST can hold a reference to the same ExprCell.
pub type ExprCell<'ast, Ast> = RefCell<Expr<'ast, Ast>>;

/// A trait that defines the configuration of an AST.
///
/// This trait ensures that certain invariants are maintained across the AST, such types, links, and dispatches.
pub trait Invariant: Clone + fmt::Debug {
    type VarType: Clone + fmt::Debug;

    type VarLink<'ast>: Clone + fmt::Debug;

    type SsaLink<'ast>: Clone + fmt::Debug;

    type Dispatch<'ast>: Clone + fmt::Debug;

    type Operand<'ast>: Clone + fmt::Debug;

    fn var_name<'ast>(link: &Self::VarLink<'ast>) -> String;

    fn dispatch_name<'ast>(dispatch: &Self::Dispatch<'ast>, fundef_names: &[String]) -> String;

    fn trav_type<'ast, V>(trav: &mut V, ty: &Self::VarType)
    where
        V: Traverse<'ast, Ast = Self> + ?Sized;

    fn trav_operand<'ast, V>(trav: &mut V, operand: &mut Self::Operand<'ast>) -> V::ExprOut
    where
        V: Traverse<'ast, Ast = Self> + ?Sized;
}

#[derive(Clone, Copy, Debug)]
pub struct ParsedAst;

impl Invariant for ParsedAst {
    type VarType = Option<Type>;

    type VarLink<'ast> = String;

    type SsaLink<'ast> = ();

    type Dispatch<'ast> = String;

    type Operand<'ast> = &'ast ExprCell<'ast, ParsedAst>;

    fn var_name<'ast>(link: &Self::VarLink<'ast>) -> String {
        link.clone()
    }

    fn dispatch_name<'ast>(dispatch: &Self::Dispatch<'ast>, _fundef_names: &[String]) -> String {
        dispatch.clone()
    }

    fn trav_type<'ast, V>(trav: &mut V, ty: &Self::VarType)
    where
        V: Traverse<'ast, Ast = Self> + ?Sized,
    {
        if let Some(ty) = ty {
            trav.trav_type(ty);
        }
    }

    fn trav_operand<'ast, V>(trav: &mut V, operand: &mut Self::Operand<'ast>) -> V::ExprOut
    where
        V: Traverse<'ast, Ast = Self> + ?Sized,
    {
        trav.trav_expr(operand)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UntypedAst;

impl Invariant for UntypedAst {
    type VarType = RefCell<Option<Type>>;

    type VarLink<'ast> = &'ast VarInfo<'ast, UntypedAst>;

    type SsaLink<'ast> = Option<&'ast ExprCell<'ast, UntypedAst>>;

    type Dispatch<'ast> = String;

    type Operand<'ast> = Id<'ast, UntypedAst>;

    fn var_name<'ast>(link: &Self::VarLink<'ast>) -> String {
        link.name.clone()
    }

    fn dispatch_name<'ast>(dispatch: &Self::Dispatch<'ast>, _fundef_names: &[String]) -> String {
        dispatch.clone()
    }

    fn trav_type<'ast, V>(trav: &mut V, ty: &Self::VarType)
    where
        V: Traverse<'ast, Ast = Self> + ?Sized,
    {
        if let Some(ty) = &*ty.borrow() {
            trav.trav_type(ty);
        }
    }

    fn trav_operand<'ast, V>(trav: &mut V, operand: &mut Self::Operand<'ast>) -> V::ExprOut
    where
        V: Traverse<'ast, Ast = Self> + ?Sized,
    {
        trav.trav_id(operand)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TypedAst;

impl Invariant for TypedAst {
    type VarType = Type;

    type VarLink<'ast> = &'ast VarInfo<'ast, TypedAst>;

    type SsaLink<'ast> = Option<&'ast ExprCell<'ast, TypedAst>>;

    type Dispatch<'ast> = FundefId<'ast, TypedAst>;

    type Operand<'ast> = Id<'ast, TypedAst>;

    fn var_name<'ast>(link: &Self::VarLink<'ast>) -> String {
        link.name.clone()
    }

    fn dispatch_name<'ast>(dispatch: &Self::Dispatch<'ast>, fundef_names: &[String]) -> String {
        fundef_names[dispatch.index()].clone()
    }

    fn trav_type<'ast, V>(trav: &mut V, ty: &Self::VarType)
    where
        V: Traverse<'ast, Ast = Self> + ?Sized,
    {
        trav.trav_type(ty);
    }

    fn trav_operand<'ast, V>(trav: &mut V, operand: &mut Self::Operand<'ast>) -> V::ExprOut
    where
        V: Traverse<'ast, Ast = Self> + ?Sized,
    {
        trav.trav_id(operand)
    }
}
