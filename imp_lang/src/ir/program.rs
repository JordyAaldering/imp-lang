//! The IR nodes. Operands are `VarId`s, so flatness is structural; single assignment and
//! scoping are checked by the validator.
//!
//! TODO: I'm not sure I'm happy with all nodes existing in this file.
//! Would it be possible to instead have a `nodes` module (`imp_lang/src/nodes/*.rs`) with a file
//! for each node type. I think grouping per node type, rather than grouping nodes, traversal logic, etc
//! seperately is nicer. Ideally we would be able to put the visitor logic and other node-specific logic
//! with each node. Adding a node is more common than adding logic (once the compiler becomes more mature...)
//! so only having to worry about one file is nice.

use indexmap::IndexMap;

use super::{inv::Inv, vars::Vars};
use crate::common::{
    constval::Const,
    index_vec::{FundefId, IndexVec, VarId},
    prf::Prf,
    span::Span,
    symbol::Symbol,
    ty::{BaseType, Type, ValueType},
};

/// The base types of a family's arguments, in order.
pub type BaseSignature = Vec<BaseType>;

#[derive(Clone, Debug)]
pub struct Program<I: Inv> {
    pub fundefs: IndexVec<FundefId, Fundef<I>>,
    /// The overload families and their UDFs, in source order until `SO` sorts them (Q41).
    /// A `FamilyId` is an index into this map.
    pub families: IndexMap<(Symbol, BaseSignature), Vec<FundefId>>,
}

#[derive(Clone, Debug)]
pub struct Fundef<I: Inv> {
    pub name: Symbol,
    pub params: Vec<Param>,
    pub ret: ValueType,
    /// The declared return type, where a mismatch with the body is reported.
    pub ret_span: Span,
    pub vars: Vars<I>,
    /// The signature's pattern variables (`n`, `d`, `shp`) and the variable defining each.
    pub pattern_vars: IndexMap<Symbol, VarId>,
    /// Body annotations, until `TI` proves them (Q32).
    pub annotations: I::Annotations,
    /// Starts with the former shape prelude.
    pub body: Block<I>,
    pub span: Span,
}

/// A parameter with its declared type pattern, which never changes (Q40). The inferred type is
/// `VarInfo::ty`.
#[derive(Clone, Debug)]
pub struct Param {
    pub var: VarId,
    pub ty: Type<VarId>,
    #[allow(dead_code)] // for diagnostics about a parameter; none needs it yet
    pub span: Span,
}

/// Statements followed by the variable holding the block's result.
#[derive(Clone, Debug)]
pub struct Block<I: Inv> {
    pub stmts: Vec<Stmt<I>>,
    pub ret: VarId,
}

#[derive(Clone, Debug)]
pub enum Stmt<I: Inv> {
    Let { lhs: VarId, rhs: Expr<I>, span: Span },
    DebugPrint { var: VarId, span: Span },
}

#[derive(Clone, Debug)]
pub enum Expr<I: Inv> {
    Cond {
        cond: VarId,
        then: Block<I>,
        els: Block<I>,
    },
    Call {
        callee: I::Callee,
        args: Vec<VarId>,
    },
    Prf(Prf<VarId>),
    Tensor(Tensor<I>),
    Fold(Fold<I>),
    Array(Vec<VarId>),
    Const(Const),
    /// Builds an N-tuple (Q24).
    Tuple(Vec<VarId>),
    /// Element `index` of a tuple.
    Proj {
        tuple: VarId,
        index: usize,
    },
}

/// `{ body | lb <= iv < ub }`. Without `lb`, the lower bound is zero times the upper bound.
#[derive(Clone, Debug)]
pub struct Tensor<I: Inv> {
    pub iv: VarId,
    pub lb: Option<VarId>,
    pub ub: VarId,
    pub body: Block<I>,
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
