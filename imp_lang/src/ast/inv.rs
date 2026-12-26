//! The invariants of the flat form: what changes between `Program<Untyped>` (from `lower` to
//! `typecheck::type_infer`), `Program<Typed>` (from `typecheck::resolve_dispatch` to the last
//! optimisation) and `Program<Counted>` (from `refcount` on).
//! `typecheck::type_infer` fills the `Untyped` slots, and `typecheck::resolve_dispatch` unwraps
//! them. `refcount` adds the reference counting, after which no optimisation may run.

use std::fmt::Debug;

use crate::common::ty::Never;
use crate::prelude::*;

/// An invariant of the flat form: the types that differ between `Untyped`, `Typed` and `Counted`.
pub trait Inv: Sized {
    /// `VarInfo::ty`. Untyped: `TypeState`; Typed and Counted: `ValueType`.
    type VarType: Clone + Debug;

    /// The callee of a `Call`. Untyped: `CallTarget`; Typed and Counted: `Callee`.
    type Callee: Clone + Debug;

    /// `Fundef::annotations`. Untyped: `Vec<Annotation>`; Typed and Counted: `()`, because
    /// `typecheck::type_infer` has proven them all.
    type Annotations: Clone + Debug;

    /// `Fundef::ownership`. Counted: one `Ownership` per parameter; the others: `()`.
    type Ownership: Clone + Debug;

    /// The payload of `Stmt::RefCount`. Counted: `RefCount`; the others: `Never`, so the
    /// statement cannot occur.
    type RefCount: Clone + Debug + Node<Self>;

    /// Renames the `VarId`s inside a variable's type with `f`, for `clone_block_fresh`.
    fn map_var_type(ty: &Self::VarType, f: impl FnMut(VarId) -> VarId) -> Self::VarType;
}

/// From `lower` up to `typecheck::type_infer`: types and callees are still being inferred.
#[derive(Clone, Copy, Debug)]
pub struct Untyped;

/// From `typecheck::resolve_dispatch` to the last optimisation: every variable has a type and
/// every call a callee.
#[derive(Clone, Copy, Debug)]
pub struct Typed;

/// From `refcount` on: as `Typed`, every fundef says which parameters it owns, and bodies may
/// count references.
#[derive(Clone, Copy, Debug)]
pub struct Counted;

impl Inv for Untyped {
    type VarType = TypeState;

    type Callee = CallTarget;

    type Annotations = Vec<Annotation>;

    type Ownership = ();

    type RefCount = Never;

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

    type Ownership = ();

    type RefCount = Never;

    fn map_var_type(ty: &ValueType, mut f: impl FnMut(VarId) -> VarId) -> ValueType {
        ty.map_vars(|v| f(*v))
    }
}

impl Inv for Counted {
    type VarType = ValueType;

    type Callee = Callee;

    type Annotations = ();

    type Ownership = Vec<Ownership>;

    type RefCount = RefCount;

    fn map_var_type(ty: &ValueType, f: impl FnMut(VarId) -> VarId) -> ValueType {
        Typed::map_var_type(ty, f)
    }
}

/// Who gives up the reference to an array argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ownership {
    /// The callee gets the caller's reference, and must give it up.
    Owned,
    /// The callee only reads the array, and the caller keeps its reference until the call
    /// returns. A surely-scalar parameter is always borrowed.
    Borrowed,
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
/// wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callee {
    Udf { family: FamilyId, udf: FundefId },
    Wrapper(FamilyId),
}

/// `Untyped::Callee`: the called name, and the callee once `typecheck::type_infer` has resolved it.
#[derive(Clone, Debug)]
pub struct CallTarget {
    pub name: Ustr,
    pub resolved: Option<Callee>,
}

/// A body annotation, still to be proven by `typecheck::type_infer`.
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
    /// variable, because `Never` is uninhabited.
    Type(Type<Never>),
    /// The variable is a tuple of exactly this many components: the arity of a tuple pattern
    /// (`let (a, b) = e;`), which the `Proj`s that `lower` emits cannot check.
    TupleArity(usize),
}
