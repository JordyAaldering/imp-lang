//! `f(a, b)`: a call of a user-defined function.

use super::{Block, Node, ParseExpr, ParseNode, RebuildExprNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::{index_vec::VarId, symbol::Symbol},
};

/// A call of the function `name` with `args`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseCall {
    pub name: Symbol,
    pub args: Vec<ParseExpr>,
}

/// A call of `callee` with `args`.
#[derive(Clone, Debug)]
pub struct Call<I: Inv> {
    pub callee: I::Callee,
    pub args: Vec<VarId>,
}

impl ParseNode for ParseCall {
    /// `f(a, b)`, by name.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseCall { name, args } = self;
        p.write(&format!("{name}("));
        p.exprs(args);
        p.write(")");
    }

    /// None of its own: each argument.
    fn validate(&self) {
        self.args.iter().for_each(ParseNode::validate);
    }
}

impl<I: Inv> Node<I> for Call<I> {
    /// Uses each argument, in order.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Call { callee: _, args } = self;
        for a in args {
            v.visit_use(*a);
        }
    }

    /// Uses each argument, in order.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Call { callee: _, args } = self;
        for a in args {
            v.visit_use_mut(a);
        }
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Call { callee, args } = self;
        Call {
            callee: callee.clone(),
            args: c.uses(args),
        }
    }

    /// `add@3(a, b)`, with the callee as `Printer::callee` prints it.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Call { callee, args } = self;
        let callee = p.callee(callee);
        p.write(&format!("{callee}({})", p.vars(args)));
    }

    /// The `callee exists` and `argument count` rules, through `Validator::check_call`.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        let Call { callee, args } = self;
        v.check_call(callee, args.len());
    }

    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}

impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Call<F> {
    type Out = Call<T>;

    /// `callee` through `rebuild_callee`, with `site`.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R, site: VarId) -> Call<T> {
        let Call { callee, args } = self;
        Call {
            callee: r.rebuild_callee(site, callee),
            args,
        }
    }
}
