//! A whole module: its fundefs and, in the flat form, its overload families.

use indexmap::IndexMap;

use super::{Fundef, ParseFundef};
use crate::{
    ast::Inv,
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

/// The base types of a family's arguments, in order.
pub type BaseSignature = Vec<BaseType>;

#[derive(Clone, Debug)]
pub struct Program<I: Inv> {
    pub fundefs: IndexVec<FundefId, Fundef<I>>,
    /// The overload families and their UDFs, in source order until `SO` sorts them (Q41).
    /// A `FamilyId` is an index into this map.
    pub families: IndexMap<(Symbol, BaseSignature), Vec<FundefId>>,
}
