//! A whole module: its fundefs and, in the flat form, its overload families.

use indexmap::IndexMap;

use super::{Fundef, ParseFundef, RebuildNode};
use crate::{
    ast::{Inv, Rebuild},
    common::{
        index_vec::{FundefId, IndexVec},
        symbol::Symbol,
        ty::BaseType,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct ParseProgram {
    pub fundefs: Vec<ParseFundef>,
}

impl ParseProgram {
    /// Every fundef's checks (`ParseFundef::validate`); `Repr::validate` calls this. Named `check`
    /// rather than `validate` so that call cannot resolve to `Repr::validate` itself. Panics on a broken rule (a compiler bug).
    pub(crate) fn check(&self) {
        self.fundefs.iter().for_each(ParseFundef::validate);
    }
}

/// The base types of a family's arguments, in order.
pub type BaseSignature = Vec<BaseType>;

#[derive(Clone, Debug)]
pub struct Program<I: Inv> {
    pub fundefs: IndexVec<FundefId, Fundef<I>>,
    /// The overload families and their UDFs, in source order until `SO` sorts them (Q41).
    /// A `FamilyId` is an index into this map.
    pub families: IndexMap<(Symbol, BaseSignature), Vec<FundefId>>,
}

impl<F: Inv, T: Inv> RebuildNode<F, T> for Program<F> {
    type Out = Program<T>;

    /// Each fundef through `rebuild_fundef`, in `FundefId` order. The families do not depend on
    /// the invariant.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Program<T> {
        let Program { fundefs, families } = self;
        let mut rebuilt = IndexVec::new();
        for f in fundefs {
            rebuilt.push(r.rebuild_fundef(f));
        }
        Program {
            fundefs: rebuilt,
            families,
        }
    }
}
