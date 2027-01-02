//! The node traits. `Node<I>`: the operations on a flat-form node (walks, fresh clone,
//! printing, node-local checks, nested blocks). `RebuildNode`/`RebuildExprNode`: conversion to
//! another invariant, without and with the `site` of the enclosing `Let`. `ParseNode`: printing
//! and checks of the parse form. Also declares the node files (`node/*.rs`) and re-exports
//! their types.

mod array;
mod block;
mod call;
mod closure;
mod cond;
mod constant;
mod debug_print;
mod export;
mod expr;
mod fold;
mod fundef;
mod intrinsic;
mod let_;
mod pattern;
mod prf;
mod program;
mod proj;
mod ref_count;
mod stmt;
mod tensor;
mod tuple;
mod while_;

pub use array::{Array, ParseArray};
pub use block::{Block, ParseBlock};
pub use call::{Call, ParseCall};
pub use closure::{Closure, ParseClosure};
pub use cond::{Cond, ParseCond};
pub use constant::Const;
pub use debug_print::{DebugPrint, ParseDebugPrint};
pub use export::ParseExport;
pub use expr::{Expr, ParseExpr, ParseExprKind};
pub use fold::{Fold, ParseFold};
pub use fundef::{Fundef, Param, ParseFundef, ParseParam, ParseType, each_fundef_mut};
pub use intrinsic::Intrinsic;
pub use let_::{Let, ParseLet};
pub use pattern::{ParseBinder, ParsePattern};
pub use prf::Prf;
pub use program::{BaseSignature, ParseProgram, Program};
pub use proj::{ParseProj, Proj};
pub use ref_count::{Place, RefCount, RefCountOp};
pub use stmt::{ParseStmt, Stmt};
pub use tensor::{ParsePartition, ParseTensor, Partition, Tensor};
pub use tuple::{ParseTuple, Tuple};
pub use while_::{ParseWhile, While};

use prelude::*;

mod prelude {
    #[allow(unused_imports)]
    pub(super) use super::super::{
        clone::CloneFresh,
        show::{Layout, ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    };
    #[allow(unused_imports)]
    pub(super) use crate::prelude::*;
}

/// A flat-form node: everything reachable from a `Block`.
pub trait Node<I: Inv>: Sized {
    /// Visits every `VarId` field once, as a use or a def, and every child node through its
    /// `Visit` hook, in the walk order of `visit.rs`. Each impl documents its own order.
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

    /// Checks of this node alone, never recursing: the `Validator`'s walk reaches the children,
    /// and checks scoping and single definition itself. Calls `v.fail` on a broken rule (a
    /// compiler bug). Required, so that every node states whether it has checks.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv;

    /// The blocks directly nested in this node's expression: `Cond`'s `then` and `els`,
    /// the `body` of a `Partition` or of each of a `Tensor`'s partitions. `Stmt` and `Let`
    /// forward to their rhs; every other node has none. Used by `defs`.
    fn blocks(&self) -> Vec<&Block<I>>;
}

/// Conversion of a node outside `Expr` (`Block`, `Partition`, `Stmt`, `Let`, `DebugPrint`), and
/// of `Program` and `Fundef`, from invariant `F` to invariant `T`.
pub trait RebuildNode<F: Inv, T: Inv> {
    /// The node in invariant `T`; `Self` for a node that does not depend on the invariant.
    type Out;

    /// Rebuilds the children through their `Rebuild` hooks, in walk order. Each impl documents
    /// what it rebuilds.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Self::Out;
}

/// Conversion of `Expr` and its nodes. `site` is the lhs of the `Let` whose rhs holds this
/// expression; `Call` passes it to `rebuild_callee`, and the others ignore it.
pub trait RebuildExprNode<F: Inv, T: Inv> {
    /// The node in invariant `T`; `Self` for a node that does not depend on the invariant.
    type Out;

    /// As `RebuildNode::rebuild`.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R, site: VarId) -> Self::Out;
}

/// A parse-form node: everything reachable from a `ParseBlock`. The parse form has no
/// traversal, so `validate` recurses by itself.
pub trait ParseNode {
    /// Prints this node for `-b` as IMP-like source (`show.rs`), with the same layout as
    /// `Node::show`: a statement prints its whole line, an expression prints inline, a block
    /// prints the inside of its braces.
    fn show(&self, p: &mut ParsePrinter);

    /// Checks of this node, then of its children through their `validate`. Panics on a broken
    /// rule (a compiler bug). Required, so that every node states whether it has checks.
    fn validate(&self);
}
