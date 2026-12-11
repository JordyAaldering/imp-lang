//! `{ stmts; ret }`: statements followed by the block's result.

use super::{Node, ParseExpr, ParseNode, ParseStmt, RebuildNode, Stmt};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::index_vec::VarId,
};

/// Statements followed by the block's result, which may be a tuple.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseBlock {
    pub stmts: Vec<ParseStmt>,
    pub ret: Box<ParseExpr>,
}

/// Statements followed by the variable holding the block's result.
#[derive(Clone, Debug)]
pub struct Block<I: Inv> {
    pub stmts: Vec<Stmt<I>>,
    pub ret: VarId,
}

impl ParseNode for ParseBlock {
    /// The inside of `{ .. }`, without the closing part: ` ret` on the same line when there are
    /// no statements, otherwise the statements and the `ret` line one level deeper.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseBlock { stmts, ret } = self;
        if stmts.is_empty() {
            p.write(" ");
            ret.show(p);
        } else {
            p.write("\n");
            p.nested(|p| {
                for s in stmts {
                    s.show(p);
                }
                p.indent();
                ret.show(p);
            });
        }
    }

    /// None of its own: each statement, then `ret`.
    fn validate(&self) {
        let ParseBlock { stmts, ret } = self;
        stmts.iter().for_each(ParseNode::validate);
        ret.validate();
    }
}

impl<I: Inv> Node<I> for Block<I> {
    /// Each statement through `visit_stmt`, in order, then uses `ret`.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Block { stmts, ret } = self;
        for s in stmts {
            v.visit_stmt(s);
        }
        v.visit_use(*ret);
    }

    /// Moves the statements out, passes each to `rewrite_stmt` in order, and stores the new
    /// list, then uses `ret`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Block { stmts, ret } = self;
        let old = std::mem::take(stmts);
        let mut out = Vec::with_capacity(old.len());
        for s in old {
            v.rewrite_stmt(s, &mut out);
        }
        *stmts = out;
        v.visit_use_mut(ret);
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Block { stmts, ret } = self;
        let stmts = stmts.iter().map(|s| s.clone_fresh(c)).collect();
        Block {
            stmts,
            ret: c.use_(*ret),
        }
    }

    /// The inside of `{ .. }`, without the closing part: ` ret` on the same line when there are
    /// no statements, otherwise the statements and `ret` on lines one level deeper. The parent
    /// prints the braces (`close_block`, or `Tensor`'s `| iv < ub }`).
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Block { stmts, ret } = self;
        if stmts.is_empty() {
            p.write(" ");
            p.write(&p.var(*ret));
        } else {
            p.write("\n");
            p.nested(|p| {
                for s in stmts {
                    s.show(p);
                }
                p.indent();
                p.write(&p.var(*ret));
            });
        }
    }

    /// None: its statements and `ret` are checked through the `Validator`'s hooks (Q13).
    fn validate(&self, _: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
    }

    /// Empty: a block holds statements, not an expression.
    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}

impl<F: Inv, T: Inv> RebuildNode<F, T> for Block<F> {
    type Out = Block<T>;

    /// Each statement through `rebuild_stmt`, in order.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Block<T> {
        let Block { stmts, ret } = self;
        let stmts = stmts.into_iter().map(|s| r.rebuild_stmt(s)).collect();
        Block { stmts, ret }
    }
}
