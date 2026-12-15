//! # Code generation (`cg`)
//!
//! What the code generators share, so they cannot disagree: `link_names` names every UDF, every
//! family's dispatch wrapper and every tuple struct, and `dispatch_plan` lists the tests that
//! select a UDF of a family at runtime (Q38). `codegen_h` (`CGH`) and `codegen_c` (`CGC`) emit
//! the C header and implementation, `llvm` (`CGL`) the LLVM IR and `object` (`OBJ`) the native
//! object, and `codegen_ffi` (`CGRS`) the Rust wrapper. `Ctx::backend` picks C or LLVM.

mod codegen_c;
mod codegen_ffi;
mod codegen_h;
mod dispatch_plan;
pub mod llvm;
mod names;
pub mod object;

pub use codegen_c::codegen_c;
pub use codegen_ffi::codegen_ffi;
pub use codegen_h::codegen_h;
pub use dispatch_plan::{AxisRef, DispatchPlan, Len, Measure, Test, dispatch_plan};
pub use names::{LinkNames, TupleField, TupleStruct, link_names};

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
