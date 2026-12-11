//! `fold(neutral, f(a, _), arr)`: folds a function over the cells of an array (doc/fold.md).

use super::{Block, Node, ParseExpr, ParseNode, RebuildExprNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::{index_vec::VarId, span::Span, symbol::Symbol},
};

/// `fold(neutral, fun, arr)`: folds `fun` over the cells of the array `arr`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseFold {
    pub neutral: Box<ParseExpr>,
    pub fun: ParseFoldFun,
    pub arr: Box<ParseExpr>,
}

/// `f(a, _, b, _)`: `None` is a placeholder. The bare form `fold(n, f, ...)` is parsed as
/// `f(_, _)`, which doc/fold.md defines as equivalent.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseFoldFun {
    pub name: Symbol,
    pub args: Vec<Option<ParseExpr>>,
    pub span: Span,
}

/// `fold(neutral, fun, arr)`: folds the cells of `arr`, its trailing `rank(neutral)` axes.
#[derive(Clone, Debug)]
pub struct Fold<I: Inv> {
    pub neutral: VarId,
    pub fun: FoldFun<I>,
    pub arr: VarId,
}

/// `f(a, _, b, _)`: `None` is a placeholder.
#[derive(Clone, Debug)]
pub struct FoldFun<I: Inv> {
    pub callee: I::Callee,
    pub args: Vec<Option<VarId>>,
}

impl ParseNode for ParseFold {
    /// `fold(neutral, f(a, _), arr)`, a placeholder as `_`.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseFold { neutral, fun, arr } = self;
        p.write("fold(");
        neutral.show(p);
        p.write(&format!(", {}(", fun.name));
        for (i, arg) in fun.args.iter().enumerate() {
            if i > 0 {
                p.write(", ");
            }
            match arg {
                Some(arg) => arg.show(p),
                None => p.write("_"),
            }
        }
        p.write("), ");
        arr.show(p);
        p.write(")");
    }

    /// None of its own: `neutral`, the function's arguments, `arr`.
    fn validate(&self) {
        let ParseFold { neutral, fun, arr } = self;
        neutral.validate();
        fun.args.iter().flatten().for_each(ParseNode::validate);
        arr.validate();
    }
}

impl<I: Inv> Node<I> for Fold<I> {
    /// Uses `neutral`, then the bound `FoldFun` args in order, then `arr` (Q85).
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Fold {
            neutral,
            fun: FoldFun { callee: _, args },
            arr,
        } = self;
        v.visit_use(*neutral);
        for a in args.iter().flatten() {
            v.visit_use(*a);
        }
        v.visit_use(*arr);
    }

    /// Uses `neutral`, then the bound `FoldFun` args in order, then `arr`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Fold {
            neutral,
            fun: FoldFun { callee: _, args },
            arr,
        } = self;
        v.visit_use_mut(neutral);
        for a in args.iter_mut().flatten() {
            v.visit_use_mut(a);
        }
        v.visit_use_mut(arr);
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Fold {
            neutral,
            fun: FoldFun { callee, args },
            arr,
        } = self;
        Fold {
            neutral: c.use_(*neutral),
            fun: FoldFun {
                callee: callee.clone(),
                args: args.iter().map(|a| a.map(|v| c.use_(v))).collect(),
            },
            arr: c.use_(*arr),
        }
    }

    /// `fold(neutral, add@3(a, _), arr)`: a placeholder prints as `_`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Fold {
            neutral,
            fun: FoldFun { callee, args },
            arr,
        } = self;
        let callee = p.callee(callee);
        let args: Vec<String> = args
            .iter()
            .map(|arg| arg.map_or("_".to_owned(), |arg| p.var(arg)))
            .collect();
        p.write(&format!(
            "fold({}, {callee}({}), {})",
            p.var(*neutral),
            args.join(", "),
            p.var(*arr)
        ));
    }

    /// The `callee exists` and `argument count` rules for `fun`, placeholders counted as
    /// arguments, through `Validator::check_call`.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        let Fold {
            neutral: _,
            fun: FoldFun { callee, args },
            arr: _,
        } = self;
        v.check_call(callee, args.len());
    }

    /// Empty: the folded array is a variable, not a nested block (fold-array).
    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}

impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Fold<F> {
    type Out = Fold<T>;

    /// The `FoldFun` callee through `rebuild_callee`, with `site`.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R, site: VarId) -> Fold<T> {
        let Fold {
            neutral,
            fun: FoldFun { callee, args },
            arr,
        } = self;
        Fold {
            neutral,
            fun: FoldFun {
                callee: r.rebuild_callee(site, callee),
                args,
            },
            arr,
        }
    }
}
