//! # LLVM code generation (`CGL`)
//!
//! Emits the LLVM IR of a module. The module carries the target's triple and data layout and
//! declares the runtime it calls: `imp_rt_fail` and `imp_rt_debug_print` (both in
//! `imp_core::rt`) and libc `malloc`/`calloc`. Later steps add an exported thunk and an
//! internal body per UDF, the dispatch wrappers and the dry-run clones.
//!
//! **Runs:** after `DCR`, before `OBJ`. **Input:** `Program<Typed>`; names from `link_names`.
//! **Output:** the verified module as IR text.
//!
//! ## Edge cases
//!
//! - `ctx.target` is passed to LLVM unchanged (`None` is the host). A triple that LLVM does
//!   not know, such as Rust's `riscv64gc-*`, panics with "LLVM does not know target `<t>`".
//! - A module that fails `Module::verify` is a compiler bug: it panics with the verifier's
//!   message and the IR.
//!
//! ## Implementation
//!
//! `target_machine` is shared with `OBJ`, so both agree on the target. It initialises every
//! LLVM target once, so cross targets work. The machine uses the generic CPU without extra
//! features, position-independent code and the default code model.
//!
//! ## Limitations
//!
//! - UDFs are not emitted yet: a program with a UDF is `todo!` (S6).

use std::sync::Once;

use inkwell::{
    AddressSpace, OptimizationLevel,
    attributes::{Attribute, AttributeLoc},
    context::Context,
    module::Module,
    targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine, TargetTriple},
};

use crate::{
    ast::{Program, Typed},
    diag::Diagnostic,
    driver::Ctx,
};

pub fn codegen_llvm(p: &Program<Typed>, ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    if !p.fundefs.is_empty() {
        todo!("UDFs in CGL (S6)");
    }
    let machine = target_machine(ctx);
    let context = Context::create();
    let module = context.create_module(&ctx.module_name);
    module.set_triple(&machine.get_triple());
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    declare_runtime(&context, &module, &machine);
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

/// Declares the runtime functions that generated code calls (D6, D7). `usize` is the target's
/// pointer-sized integer; Rust's `bool` parameter is `i1 zeroext`.
fn declare_runtime<'ctx>(context: &'ctx Context, module: &Module<'ctx>, machine: &TargetMachine) {
    let usize_t = context.ptr_sized_int_type(&machine.get_target_data(), None);
    let ptr_t = context.ptr_type(AddressSpace::default());
    let u32_t = context.i32_type();
    let bool_t = context.bool_type();
    let void_t = context.void_type();
    let attr =
        |name: &str| context.create_enum_attribute(Attribute::get_named_enum_kind_id(name), 0);

    // imp_rt_fail(kind, loc, loc_len, name, name_len, a, a_len, b, b_len) -> !
    let fail_t = void_t.fn_type(
        &[
            u32_t.into(),
            ptr_t.into(),
            usize_t.into(),
            ptr_t.into(),
            usize_t.into(),
            ptr_t.into(),
            usize_t.into(),
            ptr_t.into(),
            usize_t.into(),
        ],
        false,
    );
    let fail = module.add_function("imp_rt_fail", fail_t, None);
    fail.add_attribute(AttributeLoc::Function, attr("noreturn"));
    fail.add_attribute(AttributeLoc::Function, attr("cold"));

    // imp_rt_debug_print(header, header_len, tuple, n, vals)
    let print_t = void_t.fn_type(
        &[
            ptr_t.into(),
            usize_t.into(),
            bool_t.into(),
            usize_t.into(),
            ptr_t.into(),
        ],
        false,
    );
    let print = module.add_function("imp_rt_debug_print", print_t, None);
    print.add_attribute(AttributeLoc::Param(2), attr("zeroext"));

    module.add_function("malloc", ptr_t.fn_type(&[usize_t.into()], false), None);
    let calloc_t = ptr_t.fn_type(&[usize_t.into(), usize_t.into()], false);
    module.add_function("calloc", calloc_t, None);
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
