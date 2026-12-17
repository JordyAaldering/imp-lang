//! `fold(neutral, |a, b| e, arr)`: folds a function over the cells of an array (doc/fold.md). In
//! the flat form the function is a `Closure` (doc/design/closures.md).

use super::{
    Block, Closure, Node, ParseClosure, ParseExpr, ParseNode, RebuildExprNode, RebuildNode,
};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::index_vec::VarId,
};

/// `fold(neutral, fun, arr)`: folds `fun` over the cells of the array `arr`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseFold {
    pub neutral: Box<ParseExpr>,
    pub fun: ParseClosure,
    pub arr: Box<ParseExpr>,
}

/// `fold(neutral, fun, arr)`: folds the cells of `arr`, its trailing `rank(neutral)` axes. The
/// closure's first parameter is the accumulator, its second the cell.
#[derive(Clone, Debug)]
pub struct Fold<I: Inv> {
    pub neutral: VarId,
    pub fun: Closure<I>,
    pub arr: VarId,
}

impl ParseNode for ParseFold {
    /// `fold(neutral, |a, b| e, arr)`, the closure as `ParseClosure::show` prints it.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseFold { neutral, fun, arr } = self;
        p.write("fold(");
        neutral.show(p);
        p.write(", ");
        fun.show(p);
        p.write(", ");
        arr.show(p);
        p.write(")");
    }

    /// None of its own: `neutral`, the closure, `arr`.
    fn validate(&self) {
        let ParseFold { neutral, fun, arr } = self;
        neutral.validate();
        fun.validate();
        arr.validate();
    }
}

impl<I: Inv> Node<I> for Fold<I> {
    /// Uses `neutral`, uses `arr`, then `fun` through `visit_closure` (D2).
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Fold { neutral, fun, arr } = self;
        v.visit_use(*neutral);
        v.visit_use(*arr);
        v.visit_closure(fun);
    }

    /// As `walk`, through `visit_closure_mut`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Fold { neutral, fun, arr } = self;
        v.visit_use_mut(neutral);
        v.visit_use_mut(arr);
        v.visit_closure_mut(fun);
    }

    /// Copies the fields in walk order: `neutral`, `arr`, then the closure.
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Fold { neutral, fun, arr } = self;
        let neutral = c.use_(*neutral);
        let arr = c.use_(*arr);
        Fold {
            neutral,
            fun: fun.clone_fresh(c),
            arr,
        }
    }

    /// `fold(neutral, |acc, cell| { .. }, arr)`: the closure in its block layout (D12).
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Fold { neutral, fun, arr } = self;
        p.write(&format!("fold({}, ", p.var(*neutral)));
        fun.show(p);
        p.write(&format!(", {})", p.var(*arr)));
    }

    /// The closure has exactly two parameters: the accumulator and the cell. A closure has no
    /// callee.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        let k = self.fun.params.len();
        if k != 2 {
            v.fail(
                "fold closure arity",
                format!("a fold closure has {k} parameters, expected 2"),
            );
        }
    }

    /// The closure's body.
    fn blocks(&self) -> Vec<&Block<I>> {
        self.fun.blocks()
    }
}

impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Fold<F> {
    type Out = Fold<T>;

    /// The closure through its `RebuildNode`, so its body goes through `rebuild_block`. There
    /// is no callee, so `site` is unused.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R, _: VarId) -> Fold<T> {
        let Fold { neutral, fun, arr } = self;
        Fold {
            neutral,
            fun: RebuildNode::<F, T>::rebuild(fun, r),
            arr,
        }
    }
}
