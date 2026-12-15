//! # Code generation (`cg`)
//!
//! What the code generators share, so they cannot disagree: `link_names` names every UDF, every
//! family's dispatch wrapper and every tuple struct, and `dispatch_plan` lists the tests that
//! select a UDF of a family at runtime (Q38). `Reached` finds the families that need a dispatch
//! wrapper, and `scalar_positions` says where a family's values are plain scalars across UDFs.
//! `llvm` (`CGL`) emits the LLVM IR, `object` (`OBJ`) the native object, and `codegen_ffi`
//! (`CGRS`) the Rust wrapper.

mod codegen_ffi;
mod dispatch_plan;
pub mod llvm;
mod names;
pub mod object;

pub use codegen_ffi::codegen_ffi;
pub use dispatch_plan::{AxisRef, DispatchPlan, Len, Measure, Test, dispatch_plan};
pub use names::{LinkNames, TupleField, TupleStruct, link_names};

use crate::{
    ast::{Call, Callee, Expr, Fold, Node, Program, Typed, Visit},
    common::{
        index_vec::{FamilyId, Idx},
        ty::ValueType,
    },
};

/// The families that some call reaches through their dispatch wrapper, by family index.
pub(crate) struct Reached(Vec<bool>);

impl Reached {
    /// The families of `p` that some call or fold reaches through `Callee::Wrapper`, in family
    /// order. Only these get a dispatch wrapper.
    pub(crate) fn families(p: &Program<Typed>) -> Vec<FamilyId> {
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

impl Visit<Typed> for Reached {
    /// Marks the family of a `Call` through a dispatch wrapper.
    fn visit_expr(&mut self, e: &Expr<Typed>) {
        if let Expr::Call(Call {
            callee: Callee::Wrapper(fam),
            ..
        }) = e
        {
            self.0[fam.index()] = true;
        }
        e.walk(self)
    }

    /// Marks the family of a fold function called through a dispatch wrapper.
    fn visit_fold(&mut self, f: &Fold<Typed>) {
        if let Callee::Wrapper(fam) = f.fun.callee {
            self.0[fam.index()] = true;
        }
        f.walk(self)
    }
}

/// Where a family's values are surely scalars in every UDF of the family. Such a position is a
/// plain scalar in a dispatch wrapper (`CGL`) and in the Rust wrapper (`CGRS`); any other is an
/// array, which a UDF that takes or returns a scalar there unboxes or boxes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScalarPositions {
    /// Per parameter position.
    pub params: Vec<bool>,
    /// The result; `false` for a tuple result.
    pub ret: bool,
}

/// The `ScalarPositions` of family `fam`; `ret` is `false` for a tuple result. Panics if `fam`
/// is not a family of `p`.
pub fn scalar_positions(p: &Program<Typed>, fam: FamilyId) -> ScalarPositions {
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

#[cfg(test)]
mod test_util {
    use crate::{
        ast::{Program, Typed},
        common::index_vec::FamilyId,
        driver::Ctx,
        scp, tc, tp,
    };

    /// `src` lowered and typed through `DR`. Panics on a diagnostic.
    pub fn typed(src: &str) -> Program<Typed> {
        let ctx = Ctx::new("IMPtest");
        let run = || -> Result<Program<Typed>, Vec<crate::diag::Diagnostic>> {
            let mut ast = scp::scanparse(src, &ctx)?;
            tp::validate_tp(&mut ast, &ctx)?;
            tp::analyse_tp(&mut ast, &ctx)?;
            let mut ir = crate::lower::lower(ast, &ctx)?;
            tc::validate_overloads(&mut ir, &ctx)?;
            tc::sort_overloads(&mut ir, &ctx)?;
            tc::type_infer(&mut ir, &ctx)?;
            tc::resolve_dispatch(ir, &ctx)
        };
        run().unwrap_or_else(|diags| panic!("{diags:?}"))
    }

    /// The family named `name`; panics unless there is exactly one.
    pub fn family(p: &Program<Typed>, name: &str) -> FamilyId {
        let mut ids = p
            .families
            .keys()
            .enumerate()
            .filter(|(_, (n, _))| n.as_str() == name);
        let (i, _) = ids.next().unwrap_or_else(|| panic!("no family {name}"));
        assert!(ids.next().is_none(), "several families named {name}");
        <FamilyId as crate::common::index_vec::Idx>::new(i)
    }
}
