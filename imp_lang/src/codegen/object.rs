//! # Object emission (`codegen::object`)
//!
//! Parses `codegen::llvm`'s IR, optimises it with LLVM's `default<O2>` pipeline, and writes a
//! native object for `ctx.target` (the host when `None`), position independent. With
//! `ctx.address_sanitizer`, the optimised module is instrumented for AddressSanitizer.
//!
//! **Runs:** after `codegen::llvm`, before `codegen::ffi`. **Input:** IR text. **Output:**
//! `Object`.
//!
//! ## Edge cases
//!
//! - An IR parse failure or a failing pass pipeline is a compiler bug: it panics with LLVM's
//!   message. Hand-edited IR fed to `codegen::object` fails the same way.
//! - With `ctx.address_sanitizer`, every defined function gets the attribute `sanitize_address`
//!   before LLVM's `asan` pass, which skips a function without it. The pass runs after O2, so an
//!   invalid access that O2 removes is not reported. The object needs the ASan runtime, which a
//!   host compiled with ASan links.
//!
//! ## Implementation
//!
//! The IR is parsed into a fresh `Context`, so no LLVM lifetime crosses the driver. The
//! `TargetMachine` comes from `codegen::llvm::target_machine`, the same one `codegen::llvm` used.
//! `optimise` is shared with the JIT harness of `codegen::llvm`, so tests run the code that an
//! object holds.
//!
//! ## Limitations
//!
//! - Always O2, in both profiles.

use inkwell::{
    attributes::{Attribute, AttributeLoc},
    context::Context,
    memory_buffer::MemoryBuffer,
    module::Module,
    passes::PassBuilderOptions,
    targets::{FileType, TargetMachine},
};

use crate::prelude::*;
use crate::{codegen::llvm::target_machine, driver::Repr};

/// A native object file.
pub struct Object(pub Vec<u8>);

impl Repr for Object {
    fn validate(&self) {}

    fn show(&self) -> String {
        format!("object: {} bytes\n", self.0.len())
    }
}

pub fn emit(ir: &str, ctx: &Ctx) -> Result<Object, Vec<Diagnostic>> {
    let machine = target_machine(ctx).map_err(|d| vec![d])?;
    let context = Context::create();
    let buffer = MemoryBuffer::create_from_memory_range_copy(ir.as_bytes(), &ctx.module_name);
    let module = context
        .create_module_from_ir(buffer)
        .unwrap_or_else(|e| panic!("codegen::object cannot parse the IR: {}", e.to_string()));
    optimise(&module, &machine, ctx);
    let obj = machine
        .write_to_memory_buffer(&module, FileType::Object)
        .unwrap_or_else(|e| panic!("codegen::object cannot write the object: {}", e.to_string()));
    Ok(Object(obj.as_slice().to_vec()))
}

/// Optimises `module` for `machine` in place, and with `ctx.address_sanitizer` instruments it.
pub fn optimise(module: &Module, machine: &TargetMachine, ctx: &Ctx) {
    module
        .run_passes("default<O2>", machine, PassBuilderOptions::create())
        .unwrap_or_else(|e| panic!("codegen::object: the O2 pipeline failed: {}", e.to_string()));
    if ctx.address_sanitizer {
        instrument_addresses(module, machine);
    }
}

/// Marks every defined function `sanitize_address` and runs LLVM's `asan` pass.
fn instrument_addresses(module: &Module, machine: &TargetMachine) {
    let kind = Attribute::get_named_enum_kind_id("sanitize_address");
    let attribute = module.get_context().create_enum_attribute(kind, 0);
    for function in module
        .get_functions()
        .filter(|f| f.count_basic_blocks() > 0)
    {
        function.add_attribute(AttributeLoc::Function, attribute);
    }
    module
        .run_passes("asan", machine, PassBuilderOptions::create())
        .unwrap_or_else(|e| panic!("codegen::object: the asan pass failed: {}", e.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{codegen::llvm, test_util::counted};

    #[test]
    fn empty_program_gives_an_elf_object() {
        let mut ctx = Ctx::new("IMPtest");
        ctx.target = Some("x86_64-unknown-linux-gnu".to_owned());
        let ir = llvm::codegen(&counted(""), &ctx).unwrap();
        let obj = emit(&ir, &ctx).unwrap();
        assert_eq!(&obj.0[..4], b"\x7fELF");
        assert_eq!(obj.show(), format!("object: {} bytes\n", obj.0.len()));
    }

    #[test]
    fn address_sanitizer_instruments_the_object() {
        let mut ctx = Ctx::new("IMPtest");
        let src = "fn first(i32[n] a) -> i32 { @selVxA([0], a) }";
        let ir = llvm::codegen(&counted(src), &ctx).unwrap();
        let has_asan = |ctx: &Ctx| {
            let obj = emit(&ir, ctx).unwrap();
            obj.0.windows(18).any(|w| w == b"__asan_report_load")
        };
        assert!(!has_asan(&ctx));
        ctx.address_sanitizer = true;
        assert!(has_asan(&ctx));
    }

    #[test]
    #[should_panic(expected = "codegen::object cannot parse the IR")]
    fn bad_ir_panics() {
        let _ = emit("this is not IR", &Ctx::new("IMPtest"));
    }
}
