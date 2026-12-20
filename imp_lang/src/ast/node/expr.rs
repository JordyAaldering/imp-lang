//! An expression: the enums over every expression node.

use super::{
    Array, Block, Call, Cond, Const, Fold, Intrinsic, Node, ParseArray, ParseCall, ParseCond,
    ParseFold, ParseNode, ParseProj, ParseTensor, ParseTuple, ParseWhile, Prf, Proj,
    RebuildExprNode, Tensor, Tuple, While,
};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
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
    Intrinsic(Intrinsic<ParseExpr>),
    Tensor(ParseTensor),
    Fold(ParseFold),
    While(ParseWhile),
    Array(ParseArray),
    Tuple(ParseTuple),
    Proj(ParseProj),
    Var(Symbol),
    Const(Const),
}

impl ParseExpr {
    /// Whether `self.0` parses back without parentheses around `self`: a name, a call (also of a
    /// primitive or `fold`) or a tuple. Otherwise `t.0.1` would lex `0.1` as a real, and `[x].0`
    /// would not parse.
    pub(crate) fn is_bare_operand(&self) -> bool {
        matches!(
            self.kind,
            ParseExprKind::Var(_)
                | ParseExprKind::Call(_)
                | ParseExprKind::Prf(_)
                | ParseExprKind::Fold(_)
                | ParseExprKind::While(_)
                | ParseExprKind::Tuple(_)
        )
    }
}

impl ParseNode for ParseExpr {
    /// The expression's node; a `Var` prints its name.
    fn show(&self, p: &mut ParsePrinter) {
        match &self.kind {
            ParseExprKind::Cond(n) => n.show(p),
            ParseExprKind::Call(n) => n.show(p),
            ParseExprKind::Prf(n) => n.show(p),
            ParseExprKind::Intrinsic(n) => n.show(p),
            ParseExprKind::Tensor(n) => n.show(p),
            ParseExprKind::Fold(n) => n.show(p),
            ParseExprKind::While(n) => n.show(p),
            ParseExprKind::Array(n) => n.show(p),
            ParseExprKind::Tuple(n) => n.show(p),
            ParseExprKind::Proj(n) => n.show(p),
            ParseExprKind::Var(name) => p.write(name.as_str()),
            ParseExprKind::Const(n) => ParseNode::show(n, p),
        }
    }

    /// The expression's node; a `Var` has no checks.
    fn validate(&self) {
        match &self.kind {
            ParseExprKind::Cond(n) => n.validate(),
            ParseExprKind::Call(n) => n.validate(),
            ParseExprKind::Prf(n) => n.validate(),
            ParseExprKind::Intrinsic(n) => n.validate(),
            ParseExprKind::Tensor(n) => n.validate(),
            ParseExprKind::Fold(n) => n.validate(),
            ParseExprKind::While(n) => n.validate(),
            ParseExprKind::Array(n) => n.validate(),
            ParseExprKind::Tuple(n) => n.validate(),
            ParseExprKind::Proj(n) => n.validate(),
            ParseExprKind::Var(_) => {}
            ParseExprKind::Const(n) => ParseNode::validate(n),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Expr<I: Inv> {
    Cond(Cond<I>),
    Call(Call<I>),
    Prf(Prf<VarId>),
    Intrinsic(Intrinsic<VarId>),
    Tensor(Tensor<I>),
    Fold(Fold<I>),
    While(While<I>),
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
            Expr::Intrinsic(n) => v.visit_intrinsic(n),
            Expr::Tensor(n) => v.visit_tensor(n),
            Expr::Fold(n) => v.visit_fold(n),
            Expr::While(n) => v.visit_while(n),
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
            Expr::Intrinsic(n) => v.visit_intrinsic_mut(n),
            Expr::Tensor(n) => v.visit_tensor_mut(n),
            Expr::Fold(n) => v.visit_fold_mut(n),
            Expr::While(n) => v.visit_while_mut(n),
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
            Expr::Intrinsic(n) => Expr::Intrinsic(n.clone_fresh(c)),
            Expr::Tensor(n) => Expr::Tensor(n.clone_fresh(c)),
            Expr::Fold(n) => Expr::Fold(n.clone_fresh(c)),
            Expr::While(n) => Expr::While(n.clone_fresh(c)),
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
            Expr::Intrinsic(n) => n.show(p),
            Expr::Tensor(n) => n.show(p),
            Expr::Fold(n) => n.show(p),
            Expr::While(n) => n.show(p),
            Expr::Array(n) => n.show(p),
            Expr::Const(n) => Node::<I>::show(n, p),
            Expr::Tuple(n) => n.show(p),
            Expr::Proj(n) => n.show(p),
        }
    }

    /// The expression's node.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        match self {
            Expr::Cond(n) => n.validate(v),
            Expr::Call(n) => n.validate(v),
            Expr::Prf(n) => n.validate(v),
            Expr::Intrinsic(n) => n.validate(v),
            Expr::Tensor(n) => n.validate(v),
            Expr::Fold(n) => n.validate(v),
            Expr::While(n) => n.validate(v),
            Expr::Array(n) => n.validate(v),
            Expr::Const(n) => Node::<I>::validate(n, v),
            Expr::Tuple(n) => n.validate(v),
            Expr::Proj(n) => n.validate(v),
        }
    }

    /// The blocks of the expression's node.
    fn blocks(&self) -> Vec<&Block<I>> {
        match self {
            Expr::Cond(n) => n.blocks(),
            Expr::Call(n) => n.blocks(),
            Expr::Prf(n) => n.blocks(),
            Expr::Intrinsic(n) => n.blocks(),
            Expr::Tensor(n) => n.blocks(),
            Expr::Fold(n) => n.blocks(),
            Expr::While(n) => n.blocks(),
            Expr::Array(n) => n.blocks(),
            Expr::Const(n) => n.blocks(),
            Expr::Tuple(n) => n.blocks(),
            Expr::Proj(n) => n.blocks(),
        }
    }
}

impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Expr<F> {
    type Out = Expr<T>;

    /// The expression's node through its hook, with the same `site`.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R, site: VarId) -> Expr<T> {
        match self {
            Expr::Cond(n) => Expr::Cond(r.rebuild_cond(site, n)),
            Expr::Call(n) => Expr::Call(r.rebuild_call(site, n)),
            Expr::Prf(n) => Expr::Prf(r.rebuild_prf(site, n)),
            Expr::Intrinsic(n) => Expr::Intrinsic(r.rebuild_intrinsic(site, n)),
            Expr::Tensor(n) => Expr::Tensor(r.rebuild_tensor(site, n)),
            Expr::Fold(n) => Expr::Fold(r.rebuild_fold(site, n)),
            Expr::While(n) => Expr::While(r.rebuild_while(site, n)),
            Expr::Array(n) => Expr::Array(r.rebuild_array(site, n)),
            Expr::Const(n) => Expr::Const(r.rebuild_const(site, n)),
            Expr::Tuple(n) => Expr::Tuple(r.rebuild_tuple(site, n)),
            Expr::Proj(n) => Expr::Proj(r.rebuild_proj(site, n)),
        }
    }
}
