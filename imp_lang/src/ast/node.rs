//! The node traits. `Node<I>`: the operations on a flat-form node (so far walks, fresh clone,
//! printing and nested blocks; the other node traits follow in later steps of ast-per-node). Also declares the
//! node files (`node/*.rs`) and re-exports their types.

mod array;
mod block;
mod call;
mod cond;
mod constant;
mod debug_print;
mod expr;
mod fold;
mod fundef;
mod let_;
mod prf;
mod program;
mod proj;
mod stmt;
mod tensor;
mod tuple;

pub use array::{Array, ParseArray};
pub use block::{Block, ParseBlock};
pub use call::{Call, ParseCall};
pub use cond::{Cond, ParseCond};
pub use constant::Const;
pub(crate) use constant::constant;
pub use debug_print::{DebugPrint, ParseDebugPrint};
pub use expr::{Expr, ParseExpr, ParseExprKind};
pub use fold::{Fold, FoldFun, ParseFold, ParseFoldFun};
#[cfg(test)] // only the show tests name it; phases get one from `each_fundef_mut`
pub use fundef::FundefMut;
pub use fundef::{Fundef, Param, ParseFundef, ParseParam, ParseType, each_fundef_mut};
pub use let_::{Let, ParseLet};
pub use prf::Prf;
pub use program::{BaseSignature, ParseProgram, Program};
pub use proj::{ParseProj, Proj};
pub use stmt::{ParseStmt, Stmt};
pub use tensor::{ParseTensor, Tensor};
pub use tuple::{ParseTuple, Tuple};

use super::{
    clone::CloneFresh,
    inv::Inv,
    show::{Printer, ShowInv},
    visit::Visit,
    visit_mut::VisitMut,
};

/// A flat-form node: everything reachable from a `Block` (Q17).
pub trait Node<I: Inv>: Sized {
    /// Visits every `VarId` field once, as a use or a def, and every child node through its
    /// `Visit` hook, in the Q85 order (`visit.rs`). Each impl documents its own order.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V);

    /// As `walk`, in the same order, through the `VisitMut` hooks. Uses are passed by `&mut`,
    /// defs by value.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V);

    /// A copy for `clone_block_fresh`: each def gets a fresh variable through `c.def`, and each
    /// use is renamed through `c.use_`. Fields are copied in walk order, so defs get their
    /// copies in that order.
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self;

    /// Prints this node for `-b` (`show.rs`). A statement prints its whole line, indent and
    /// newline included; an expression prints inline; a block prints the inside of its braces.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv;

    /// The blocks directly nested in this node's expression: `Cond`'s `then` and `els`,
    /// `Tensor`'s `body`. `Stmt` and `Let` forward to their rhs; every other node has none.
    /// Used by `defs` (Q18).
    fn blocks(&self) -> Vec<&Block<I>>;
}
