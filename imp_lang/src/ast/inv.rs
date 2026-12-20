//! The invariants of the flat form: what changes between `Program<Untyped>` (from `LOWER` to `TI`)
//! and `Program<Typed>` (from `DR` on). `TI` fills the `Untyped` slots, and `DR` unwraps them.

use std::fmt::Debug;

use crate::common::{
    index_vec::{FamilyId, FundefId, VarId},
    span::Span,
    symbol::Symbol,
    ty::{Never, Type, ValueType},
};

/// An invariant of the flat form: the types that differ between `Untyped` and `Typed`.
pub trait Inv {
    /// `VarInfo::ty`. Untyped: `TypeState`; Typed: `ValueType`.
    type VarType: Clone + Debug;

    /// The callee of a `Call`. Untyped: `CallTarget`; Typed: `Callee`.
    type Callee: Clone + Debug;

    /// `Fundef::annotations`. Untyped: `Vec<Annotation>`; Typed: `()`, because `TI` has proven
    /// them all (Q32).
    type Annotations: Clone + Debug;

    /// Renames the `VarId`s inside a variable's type with `f`, for `clone_block_fresh`.
    fn map_var_type(ty: &Self::VarType, f: impl FnMut(VarId) -> VarId) -> Self::VarType;
}

/// From `LOWER` up to `TI`: types and callees are still being inferred.
#[derive(Clone, Copy, Debug)]
pub struct Untyped;

/// From `DR` on: every variable has a type and every call a callee.
#[derive(Clone, Copy, Debug)]
pub struct Typed;

impl Inv for Untyped {
    type VarType = TypeState;

    type Callee = CallTarget;

    type Annotations = Vec<Annotation>;

    fn map_var_type(ty: &TypeState, mut f: impl FnMut(VarId) -> VarId) -> TypeState {
        match ty {
            TypeState::Unknown => TypeState::Unknown,
            TypeState::Known(ty) => TypeState::Known(ty.map_vars(|v| f(*v))),
            TypeState::Error => TypeState::Error,
        }
    }
}

impl Inv for Typed {
    type VarType = ValueType;

    type Callee = Callee;

    type Annotations = ();

    fn map_var_type(ty: &ValueType, mut f: impl FnMut(VarId) -> VarId) -> ValueType {
        ty.map_vars(|v| f(*v))
    }
}

/// `Untyped::VarType`. `Error` means typing failed and was reported: a use of it reports
/// nothing more, so one user error gives one diagnostic.
#[derive(Clone, Debug)]
pub enum TypeState {
    Unknown,
    Known(ValueType),
    Error,
}

/// `Udf`: call this UDF's UDF wrapper (today, the UDF itself). `Wrapper`: the family's dispatch
/// wrapper (Q15, Q46).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callee {
    Udf { family: FamilyId, udf: FundefId },
    Wrapper(FamilyId),
}

/// `Untyped::Callee`: the called name, and the callee once `TI` has resolved it.
#[derive(Clone, Debug)]
pub struct CallTarget {
    pub name: Symbol,
    pub resolved: Option<Callee>,
}

/// A body annotation, still to be proven by `TI` (Q32).
#[derive(Clone, Debug)]
pub struct Annotation {
    pub var: VarId,
    pub kind: AnnotationKind,
    pub span: Span,
}

/// What an `Annotation` claims about its variable.
#[derive(Clone, Debug)]
pub enum AnnotationKind {
    /// The variable's type is at least as precise as this one. It cannot name a pattern
    /// variable, because `Never` is uninhabited (Q43).
    Type(Type<Never>),
    /// The variable is a tuple of exactly this many components: the arity of a tuple pattern
    /// (`let (a, b) = e;`), which the `Proj`s that `LOWER` emits cannot check (Q19).
    TupleArity(usize),
}
