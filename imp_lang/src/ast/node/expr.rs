//! An expression: the enums over every expression node.

use super::{
    Array, Block, Call, Cond, Const, Fold, Node, ParseArray, ParseCall, ParseCond, ParseFold, ParseProj, ParseTensor,
    ParseTuple, Prf, Proj, Tensor, Tuple,
};
use crate::{
    ast::{
        Inv, Visit, VisitMut,
        clone::CloneFresh,
        show::{Printer, ShowInv},
    },
    common::{index_vec::VarId, span::Span, symbol::Symbol},
};

#[derive(Clone, Debug, PartialEq)]
pub struct ParseExpr {
    pub kind: ParseExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParseExprKind {
    Cond(ParseCond),
    Call(ParseCall),
    Prf(Prf<Box<ParseExpr>>),
    Tensor(ParseTensor),
    Fold(ParseFold),
    Array(ParseArray),
    Tuple(ParseTuple),
    Proj(ParseProj),
    Var(Symbol),
    Const(Const),
}

#[derive(Clone, Debug)]
pub enum Expr<I: Inv> {
    Cond(Cond<I>),
    Call(Call<I>),
    Prf(Prf<VarId>),
    Tensor(Tensor<I>),
    Fold(Fold<I>),
    Array(Array),
    Const(Const),
    Tuple(Tuple),
    Proj(Proj),
}

impl<I: Inv> Node<I> for Expr<I> {
    /// The expression's node through its hook.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        match self {
            Expr::Cond(n) => v.visit_cond(n),
            Expr::Call(n) => v.visit_call(n),
            Expr::Prf(n) => v.visit_prf(n),
            Expr::Tensor(n) => v.visit_tensor(n),
            Expr::Fold(n) => v.visit_fold(n),
            Expr::Array(n) => v.visit_array(n),
            Expr::Const(n) => v.visit_const(n),
            Expr::Tuple(n) => v.visit_tuple(n),
            Expr::Proj(n) => v.visit_proj(n),
        }
    }

    /// The expression's node through its hook.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        match self {
            Expr::Cond(n) => v.visit_cond_mut(n),
            Expr::Call(n) => v.visit_call_mut(n),
            Expr::Prf(n) => v.visit_prf_mut(n),
            Expr::Tensor(n) => v.visit_tensor_mut(n),
            Expr::Fold(n) => v.visit_fold_mut(n),
            Expr::Array(n) => v.visit_array_mut(n),
            Expr::Const(n) => v.visit_const_mut(n),
            Expr::Tuple(n) => v.visit_tuple_mut(n),
            Expr::Proj(n) => v.visit_proj_mut(n),
        }
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        match self {
            Expr::Cond(n) => Expr::Cond(n.clone_fresh(c)),
            Expr::Call(n) => Expr::Call(n.clone_fresh(c)),
            Expr::Prf(n) => Expr::Prf(n.clone_fresh(c)),
            Expr::Tensor(n) => Expr::Tensor(n.clone_fresh(c)),
            Expr::Fold(n) => Expr::Fold(n.clone_fresh(c)),
            Expr::Array(n) => Expr::Array(n.clone_fresh(c)),
            Expr::Const(n) => Expr::Const(n.clone_fresh(c)),
            Expr::Tuple(n) => Expr::Tuple(n.clone_fresh(c)),
            Expr::Proj(n) => Expr::Proj(n.clone_fresh(c)),
        }
    }

    /// The expression's node.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        match self {
            Expr::Cond(n) => n.show(p),
            Expr::Call(n) => n.show(p),
            Expr::Prf(n) => n.show(p),
            Expr::Tensor(n) => n.show(p),
            Expr::Fold(n) => n.show(p),
            Expr::Array(n) => n.show(p),
            Expr::Const(n) => n.show(p),
            Expr::Tuple(n) => n.show(p),
            Expr::Proj(n) => n.show(p),
        }
    }

    /// The blocks of the expression's node.
    fn blocks(&self) -> Vec<&Block<I>> {
        match self {
            Expr::Cond(n) => n.blocks(),
            Expr::Call(n) => n.blocks(),
            Expr::Prf(n) => n.blocks(),
            Expr::Tensor(n) => n.blocks(),
            Expr::Fold(n) => n.blocks(),
            Expr::Array(n) => n.blocks(),
            Expr::Const(n) => n.blocks(),
            Expr::Tuple(n) => n.blocks(),
            Expr::Proj(n) => n.blocks(),
        }
    }
}
