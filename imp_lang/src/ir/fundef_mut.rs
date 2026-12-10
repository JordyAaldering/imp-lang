//! Per-fundef access (Q20): `each_fundef_mut` hands every fundef to a phase with its borrows
//! already split, so the phase can walk `body` while it reads or adds `vars`.

use indexmap::IndexMap;

use super::{
    inv::Inv,
    program::{Block, Param, Program},
    vars::Vars,
};
use crate::common::{
    index_vec::{FundefId, Idx, IndexVec, VarId},
    span::Span,
    symbol::Symbol,
    ty::ValueType,
};

/// One fundef, split into what a phase reads and what it may change.
pub struct FundefMut<'a, I: Inv> {
    pub id: FundefId,
    pub name: Symbol,
    pub params: &'a [Param],
    pub ret: &'a ValueType,
    pub ret_span: Span,
    pub pattern_vars: &'a IndexMap<Symbol, VarId>,
    pub annotations: &'a I::Annotations,
    pub vars: &'a mut Vars<I>,
    pub body: &'a mut Block<I>,
}

/// Calls `f` for every fundef, in `FundefId` order, and collects the results.
pub fn each_fundef_mut<I: Inv, R>(
    p: &mut Program<I>,
    mut f: impl FnMut(FundefMut<'_, I>) -> R,
) -> IndexVec<FundefId, R> {
    let mut results = IndexVec::new();
    for i in 0..p.fundefs.len() {
        let id = FundefId::new(i);
        let fundef = &mut p.fundefs[id];
        results.push(f(FundefMut {
            id,
            name: fundef.name,
            params: &fundef.params,
            ret: &fundef.ret,
            ret_span: fundef.ret_span,
            pattern_vars: &fundef.pattern_vars,
            annotations: &fundef.annotations,
            vars: &mut fundef.vars,
            body: &mut fundef.body,
        }));
    }
    results
}
