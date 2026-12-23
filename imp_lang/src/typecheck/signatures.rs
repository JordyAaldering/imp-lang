//! The signatures of every UDF and the families' UDF lists, copied out of the program before a
//! phase mutates it (collect, then apply). `typecheck::type_infer` reads a callee's signature while
//! it mutably borrows the caller, which may be the callee itself.

use crate::prelude::*;

/// A UDF's parameter and return types, in the callee's `VarId` space.
#[derive(Clone, Debug)]
pub struct Signature {
    /// The declared parameter types (`Param::ty`).
    pub params: Vec<Type<VarId>>,
    /// The parameters' variables.
    pub param_vars: Vec<VarId>,
    pub ret: ValueType<VarId>,
}

#[derive(Clone, Debug)]
pub struct Signatures {
    pub fundefs: IndexVec<FundefId, Signature>,
    /// Each family's UDFs, in the order of `Program::families` (sorted by
    /// `typecheck::sort_overloads`).
    pub families: IndexVec<FamilyId, Vec<FundefId>>,
}

/// Copies every fundef's signature and every family's UDF list.
pub fn signatures<I: Inv>(p: &Program<I>) -> Signatures {
    let mut fundefs = IndexVec::new();
    for f in p.fundefs.iter() {
        fundefs.push(Signature {
            params: f.params.iter().map(|p| p.ty.clone()).collect(),
            param_vars: f.params.iter().map(|p| p.var).collect(),
            ret: f.ret.clone(),
        });
    }
    let mut families = IndexVec::new();
    for udfs in p.families.values() {
        families.push(udfs.clone());
    }
    Signatures { fundefs, families }
}
