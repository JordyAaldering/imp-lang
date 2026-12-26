//! # Code generation (`codegen`)
//!
//! What the code generators share, so they cannot disagree: `link_names` names every UDF, every
//! family's dispatch wrapper and every tuple struct, and `dispatch_plan` lists the tests that
//! select a UDF of a family at runtime. `Reached` finds the families that need a dispatch
//! wrapper, and `scalar_positions` says where a family's values are plain scalars across UDFs.
//! `llvm_op` resolves an intrinsic declaration against LLVM, and `typecheck::validate_intrinsics`
//! checks every declaration with it. The passes: `llvm` emits the LLVM IR, `object` the native
//! object, and `ffi` the Rust wrapper.

mod dispatch_plan;
pub mod ffi;
pub mod llvm;
pub mod llvm_op;
mod names;
pub mod object;

pub use dispatch_plan::dispatch_plan;
use names::join_or_void;
pub use names::{LinkNames, TupleStruct, link_names};

use crate::prelude::*;

/// The families that some call reaches through their dispatch wrapper, by family index.
pub struct Reached(Vec<bool>);

impl Reached {
    /// The families of `p` that some call reaches through `Callee::Wrapper`, in family
    /// order. Only these get a dispatch wrapper.
    pub fn families(p: &Program<Counted>) -> Vec<FamilyId> {
        let mut reached = Reached(vec![false; p.families.len()]);
        for f in p.fundefs.iter() {
            reached.visit_block(&f.body);
        }
        (reached.0.iter().enumerate())
            .filter(|&(_, &r)| r)
            .map(|(i, _)| FamilyId::new(i))
            .collect()
    }
}

impl Visit<Counted> for Reached {
    /// Marks the family of a `Call` through a dispatch wrapper.
    fn visit_expr(&mut self, e: &Expr<Counted>) {
        if let Expr::Call(Call {
            callee: Callee::Wrapper(fam),
            ..
        }) = e
        {
            self.0[fam.index()] = true;
        }
        e.walk(self)
    }
}

/// Where a family's values are surely scalars in every UDF of the family. Such a position is a
/// plain scalar in a dispatch wrapper (`codegen::llvm`) and in the Rust wrapper (`codegen::ffi`);
/// any other is an array, which a UDF that takes or returns a scalar there unboxes or boxes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScalarPositions {
    /// Per parameter position.
    pub params: Vec<bool>,
    /// The result; `false` for a tuple result.
    pub ret: bool,
}

/// The `ScalarPositions` of family `fam`; `ret` is `false` for a tuple result. Panics if `fam`
/// is not a family of `p`.
pub fn scalar_positions(p: &Program<Counted>, fam: FamilyId) -> ScalarPositions {
    let ((_, sig), udfs) =
        (p.families.get_index(fam.index())).expect("a FamilyId indexes Program::families");
    let params = (0..sig.len())
        .map(|i| (udfs.iter()).all(|&f| p.fundefs[f].params[i].ty.is_definitely_scalar()))
        .collect();
    let ret = udfs.iter().all(|&f| match &p.fundefs[f].ret {
        ValueType::Array(ty) => ty.is_definitely_scalar(),
        ValueType::Tuple(_) => false,
    });
    ScalarPositions { params, ret }
}
