//! A whole module: its fundefs, what it exports and, in the flat form, its overload families.

use indexmap::{IndexMap, IndexSet};

use super::prelude::*;
use super::{Fundef, ParseExport, ParseFundef};
use crate::ast::{Callee, Ownership};

#[derive(Clone, Debug, PartialEq)]
pub struct ParseProgram {
    pub export: ParseExport,
    pub fundefs: Vec<ParseFundef>,
}

impl ParseProgram {
    /// Every fundef's checks (`ParseFundef::validate`); `Repr::validate` calls this. Named `check`
    /// rather than `validate` so that call cannot resolve to `Repr::validate` itself. Panics on a broken rule (a compiler bug).
    pub fn check(&self) {
        self.fundefs.iter().for_each(ParseFundef::validate);
    }
}

/// The base types of a family's arguments, in order.
pub type BaseSignature = Vec<BaseType>;

#[derive(Clone, Debug)]
pub struct Program<I: Inv> {
    pub fundefs: IndexVec<FundefId, Fundef<I>>,
    /// The overload families and their UDFs, in source order until `typecheck::sort_overloads`
    /// sorts them. A `FamilyId` is an index into this map.
    pub families: IndexMap<(Ustr, BaseSignature), Vec<FundefId>>,
    /// The names of the functions that the host can call, in source order of their first
    /// definition. A name exports every family of that name.
    pub exports: IndexSet<Ustr>,
}

impl<I: Inv> Program<I> {
    /// The UDFs that a call of `callee` may run: the UDF itself, or through a dispatch wrapper
    /// every UDF of its family.
    pub fn callee_udfs<'a>(&'a self, callee: &'a Callee) -> &'a [FundefId] {
        match callee {
            Callee::Udf { udf, .. } => std::slice::from_ref(udf),
            Callee::Wrapper(family) => &self.families[family.index()],
        }
    }

    /// Whether a call of `callee` owns an argument, where `of` says whether a UDF owns the
    /// parameter it goes to: a dispatch wrapper owns what any UDF of its family owns.
    pub fn callee_ownership(
        &self,
        callee: &Callee,
        of: impl Fn(FundefId) -> Ownership,
    ) -> Ownership {
        let udfs = self.callee_udfs(callee);
        if udfs.iter().any(|&udf| of(udf) == Ownership::Owned) {
            Ownership::Owned
        } else {
            Ownership::Borrowed
        }
    }

    /// Whether a call of `callee` consumes its argument `i`: some UDF it may run owns the
    /// parameter it goes to, or surely takes a scalar there. A dispatch wrapper with only some
    /// such UDFs consumes too, so that a tail call from one of them holds no array across it.
    pub fn call_consumes(
        &self,
        callee: &Callee,
        i: usize,
        of: impl Fn(FundefId) -> Ownership,
    ) -> bool {
        let scalar = |&udf: &FundefId| self.fundefs[udf].params[i].ty.is_definitely_scalar();
        self.callee_ownership(callee, of) == Ownership::Owned
            || self.callee_udfs(callee).iter().any(scalar)
    }
}

impl<F: Inv, T: Inv> RebuildNode<F, T> for Program<F> {
    type Out = Program<T>;

    /// Each fundef through `rebuild_fundef`, in `FundefId` order. The families and the
    /// exports do not depend on the invariant.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Program<T> {
        let Program {
            fundefs,
            families,
            exports,
        } = self;
        Program {
            fundefs: fundefs.into_iter().map(|f| r.rebuild_fundef(f)).collect(),
            families,
            exports,
        }
    }
}
