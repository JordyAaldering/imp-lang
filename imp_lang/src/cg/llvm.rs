//! # LLVM code generation (`CGL`)
//!
//! Emits the LLVM IR of a module: an exported thunk and an internal body per UDF, an
//! internal dispatch wrapper per family that some call reaches through `Callee::Wrapper`, and
//! the internal `.dry` and `.shape` clones that dry runs need. The module carries the target's
//! triple and data layout and declares the runtime it calls: `imp_rt_fail` and
//! `imp_rt_debug_print` (both in `imp_core::rt`) and libc `malloc`/`calloc`, which it reaches
//! through one internal helper, `imp.alloc`.
//!
//! **Runs:** after `DCR`, before `OBJ`. **Input:** `Program<Typed>`; names from `link_names`.
//! **Output:** the verified module as IR text.
//!
//! ## Examples
//!
//! ```llvm
//! ; fn id(i32 x) -> i32 { x }
//! define i32 @IMP_id__i32_0(i32 %0) { ... call fastcc i32 @IMP_id__i32_0.body(i32 %0) ... }
//! define internal fastcc i32 @IMP_id__i32_0.body(i32 %0) { ... }
//! ; fn s(i32[d:t] a) -> usize[d] { @shapeA(a) }
//! define void @IMP_s__i32_d0_t(ptr %out, ptr %a) { ... }
//! define internal fastcc %ImpArrayRaw @IMP_s__i32_d0_t.body(%ImpArrayRaw %a) { ... }
//! ```
//!
//! ## Edge cases
//!
//! - Intrinsic bodies: an intrinsic declaration's `.body` is one `Expr::Intrinsic`: a `call` of
//!   the resolved LLVM intrinsic (`call double @llvm.sqrt.f64`) or one instruction
//!   (`cg::llvm_op::build_instr`), on its scalar parameters. `VI` has validated it, so
//!   `resolve` cannot fail here.
//! - Host ABI: scalars by value, `bool` as `i1 zeroext` in the thunk and a plain `i1` in the
//!   body; arrays by pointer; an array result (also one that may be a scalar, `T[d:s]`)
//!   through an out-pointer, the first parameter (Q24). A tuple result goes through an
//!   out-pointer to the family's `#[repr(C)]` tuple struct (`link_names`): a field is an
//!   `%ImpArrayRaw` unless every UDF of the family returns a scalar there, and a `bool`
//!   field is one byte.
//! - A value that is surely a scalar is an LLVM scalar, any other an `%ImpArrayRaw` by value,
//!   and a tuple an LLVM struct of its elements. Where the two meet (call arguments and
//!   results, `Cond` branches, the fundef's result, array primitive operands, tuple elements
//!   and projections, the fields of a tuple struct), the scalar is boxed into a fresh rank-0
//!   array (`shp` null) or the array unboxed; typing proves its rank is 0.
//! - `bool` array elements are one byte, like Rust's `bool`.
//! - An array literal of `k` elements that are not all surely scalars has the shape `[k] ++`
//!   the first element's shape, and each element's data is copied (a scalar is boxed first);
//!   an element count that overflows fails with `ShapeOverflow` (D10).
//! - With `ctx.checks`: a selection whose index length is not the rank or that lies outside
//!   the shape fails with `OutOfBounds`, and so does a `@takeSxV`/`@dropSxV` count above the
//!   vector's length; `@reshapeVxA` to another element count fails with `ReshapeCount`; an
//!   array literal element whose shape is not the first element's fails with `CellShape`
//!   (skipped when both are AKS). All at the `Let`'s `<file>:<line>`. Without, all four are
//!   undefined.
//! - Allocation (`imp.alloc`) is always checked: a byte count that overflows fails with
//!   `AllocOverflow`, a null from `malloc`/`calloc` with `AllocFailed`. It never asks for 0
//!   bytes, so `[]` gets a valid buffer.
//! - `@reshapeVxA` copies its operand's data, so the result never shares a buffer with it;
//!   `@shapeA` copies the shape, and `@takeSxV`/`@dropSxV` copy their elements.
//! - Integer arithmetic wraps; `/` and `%` truncate; division by zero is not guarded (UB);
//!   float comparisons with NaN are `false` except `!=`, so `x != 0.0` is `true` for NaN (Q10,
//!   Q15, Q19). Conversions are intrinsics (`sitofp`, `llvm.fptosi.sat`, ...), not primitives.
//! - `TI` does not yet reject some ill-typed scalar primitives; each panics as an invariant
//!   violation (`fundef.rs`, `check_operands`): an operand that is not surely a scalar, a
//!   binary primitive whose operands differ in base type, `@andSxS`/`@orSxS`/`@notS` on a
//!   non-`bool`, and arithmetic (`@addSxS` ... `@modSxS`, `@negS`) on a `bool`.
//! - `ctx.target` is passed to LLVM unchanged (`None` is the host). A triple that LLVM does
//!   not know, such as Rust's `riscv64gc-*`, panics with "LLVM does not know target `<t>`".
//! - A module that fails `Module::verify` is a compiler bug: it panics with the verifier's
//!   message and the IR.
//! - `debug_print` (only with `ctx.debug_print`, which `LOWER` applies) calls
//!   `imp_rt_debug_print` with `<file>:<line>` and one value per tuple element; a scalar is
//!   passed as a rank-0 array whose data is a stack slot. The runtime formats the entry (D13).
//! - Comprehensions (`tensor.rs`): partitions in reverse source order, zero-fill unless one
//!   partition without `lb`, extents clamped to 0, `iv < []` running once. The bound checks
//!   (`BoundRank`, `BoundLength`, `PartitionLength`) are always on, unless the types show
//!   them; a result whose element count overflows fails with `ShapeOverflow`. A non-scalar
//!   cell is copied into the result, which is allocated up front when the cell type is
//!   closed (its shape follows from pattern variables) and else by the first body that runs;
//!   with `ctx.checks`, a cell whose type is not AKS is compared with the result's cell shape
//!   (`CellShape`). An empty space whose cell is not closed gets the cell shape from a dry
//!   run of the first partition's body (D11), zero-filled.
//! - Dry mode (`clone.rs`): a selection outside the array yields zero without a load and is
//!   not checked, `debug_print` emits nothing, and a call goes to the callee's `.shape` clone
//!   when only its result's shape is used, else to its `.dry` clone. All other checks and
//!   aborts stay, so a dry run can abort (Q18).
//! - A dispatch wrapper calls the first UDF of its `dispatch_plan` whose tests pass, else fails
//!   with `NoMatchingUdf` at the call site. A family reached only through `Callee::Udf` gets
//!   no wrapper. A wrapper's parameters and result are scalars where every UDF of the family
//!   has a scalar (`scalar_positions`), so only mixed positions are boxed; a tuple result is a
//!   struct following the same rule per element. A value occurrence reads the argument's data
//!   after its rank test: the scalar, `data[0]` of a boxed scalar, or a vector's elements. A sum
//!   of measures that overflows fails its test (Q9).
//! - Folds (`fold.rs`): one flat loop over the frame, the closure's body inlined per cell
//!   (no call); a non-scalar cell is a copy of its part of the array, not a view, so it may
//!   escape. Unless the neutral is surely a scalar, the split is checked before the loop, also
//!   for an empty frame, and fails with `FoldSplit`. A frame or cell length that overflows
//!   fails with `ShapeOverflow`.
//! - Whiles (`while_.rs`): one loop over the lhs slot, which holds the state; `cond` and
//!   `update` are inlined, not called. The `update` result is converted to the state's
//!   representation. A `while` that never stops hangs (Q7).
//!
//! ## Implementation
//!
//! Every UDF and every wrapper that `Reached` finds is declared first (`fundef::declare_udf`,
//! `dispatch::declare_wrapper`), so a body can call any of them, then emitted
//! (`fundef::emit_udf`, `dispatch::emit_wrapper`). `FunGen` emits one body with an alloca per
//! `VarId`; O2 promotes them. A clone is declared when a call in dry mode first asks for it
//! and queued; `clone::emit_pending` then drains the queue, which emitting a clone may grow.
//! Submodules: `fundef.rs` (thunks, bodies, Let, Block, Cond, Call, Const, array literals,
//! the scalar and array primitives), `tensor.rs` (comprehensions), `fold.rs` (folds),
//! `while_.rs` (whiles), `dispatch.rs` (dispatch wrappers), `clone.rs` (dry runs and clones),
//! `rt.rs` (the runtime declarations, `%ImpArrayRaw` and `imp.alloc`).
//!
//! `target_machine` is shared with `OBJ`, so both agree on the target. It initialises every
//! LLVM target once, so cross targets work. The machine uses the generic CPU without extra
//! features, position-independent code and the default code model.
//!
//! ## Limitations
//!
//! - Memory is never freed.
//! - A fold over a comprehension builds the comprehension first.

use std::sync::Once;

use inkwell::{
    OptimizationLevel,
    context::Context,
    targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple},
};

use crate::{
    ast::{Program, Typed},
    cg::{Reached, link_names},
    common::index_vec::{FamilyId, Idx, IndexVec},
    diag::Diagnostic,
    driver::Ctx,
};

mod clone;
mod dispatch;
mod fold;
mod fundef;
mod rt;
mod tensor;
#[cfg(test)]
pub(crate) mod test_jit;
mod while_;

pub fn codegen_llvm(p: &Program<Typed>, ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    let machine = target_machine(ctx);
    let context = Context::create();
    let module = context.create_module(&ctx.module_name);
    module.set_triple(&machine.get_triple());
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    let usize_t = context.ptr_sized_int_type(&machine.get_target_data(), None);
    rt::declare_runtime(&context, &module, usize_t);
    let cx = fundef::Cx {
        context: &context,
        module: &module,
        ctx,
        fundefs: &p.fundefs,
        usize_t,
        raw_t: rt::raw_type(&context, usize_t),
    };
    let names = link_names(p);
    let mut udfs = IndexVec::new();
    for (id, f) in p.fundefs.iter_enumerated() {
        udfs.push(fundef::declare_udf(&cx, f, &names.udfs[id]));
    }
    let reached = Reached::families(p);
    let mut wrappers = IndexVec::new();
    for i in 0..p.families.len() {
        let fam = FamilyId::new(i);
        wrappers
            .push((reached.contains(&fam)).then(|| dispatch::declare_wrapper(&cx, p, &names, fam)));
    }
    let callees = fundef::Callees {
        udfs,
        wrappers,
        clones: Default::default(),
    };
    // The tuple struct of each UDF's family, for the thunk of a tuple result.
    let mut tuples = vec![None; p.fundefs.len()];
    for (members, t) in p.families.values().zip(names.tuples.iter()) {
        for &id in members {
            tuples[id.index()] = t.as_ref();
        }
    }
    for (id, f) in p.fundefs.iter_enumerated() {
        fundef::emit_udf(&cx, &callees, f, callees.udfs[id], tuples[id.index()]);
    }
    for &fam in &reached {
        let function = callees.wrappers[fam].as_ref().unwrap().function;
        dispatch::emit_wrapper(&cx, &callees, p, fam, function, None);
    }
    clone::emit_pending(&cx, &callees, p);
    if let Err(msg) = module.verify() {
        panic!(
            "CGL emitted an invalid module: {}\n{}",
            msg.to_string(),
            module.print_to_string().to_string()
        );
    }
    Ok(module.print_to_string().to_string())
}

/// The target machine for `ctx.target` (the host when `None`), shared by `CGL` and `OBJ`.
/// Panics if LLVM does not know the target.
pub fn target_machine(ctx: &Ctx) -> TargetMachine {
    static INIT: Once = Once::new();
    INIT.call_once(|| Target::initialize_all(&InitializationConfig::default()));
    let triple = match &ctx.target {
        Some(t) => TargetTriple::create(t),
        None => TargetMachine::get_default_triple(),
    };
    let name = triple.as_str().to_string_lossy().into_owned();
    let target = Target::from_triple(&triple)
        .unwrap_or_else(|e| panic!("LLVM does not know target `{name}`: {}", e.to_string()));
    target
        .create_target_machine(
            &triple,
            "generic",
            "",
            OptimizationLevel::Default,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .unwrap_or_else(|| panic!("LLVM cannot create a target machine for `{name}`"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cg::test_util::typed;

    fn ctx_for(target: Option<&str>) -> Ctx {
        let mut ctx = Ctx::new("IMPtest");
        ctx.target = target.map(str::to_owned);
        ctx
    }

    #[test]
    fn empty_program_has_target_and_runtime_declarations() {
        let ir = codegen_llvm(&typed(""), &ctx_for(Some("x86_64-unknown-linux-gnu"))).unwrap();
        assert!(
            ir.contains("target triple = \"x86_64-unknown-linux-gnu\""),
            "{ir}"
        );
        assert!(ir.contains("target datalayout = "), "{ir}");
        assert!(
            ir.contains("declare void @imp_rt_fail(i32, ptr, i64, ptr, i64, ptr, i64, ptr, i64)"),
            "{ir}"
        );
        assert!(
            ir.contains("declare void @imp_rt_debug_print(ptr, i64, i1 zeroext, i64, ptr)"),
            "{ir}"
        );
        assert!(ir.contains("declare ptr @malloc(i64)"), "{ir}");
        assert!(ir.contains("declare ptr @calloc(i64, i64)"), "{ir}");
    }

    /// `usize` follows the target: 32 bits on a 32-bit target.
    #[test]
    fn usize_is_pointer_sized() {
        let ir = codegen_llvm(&typed(""), &ctx_for(Some("i686-unknown-linux-gnu"))).unwrap();
        assert!(ir.contains("declare ptr @malloc(i32)"), "{ir}");
    }

    #[test]
    #[should_panic(expected = "LLVM does not know target `riscv64gc-unknown-linux-gnu`")]
    fn unknown_triple_panics() {
        target_machine(&ctx_for(Some("riscv64gc-unknown-linux-gnu")));
    }
}
