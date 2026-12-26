//! # Object emission (`codegen::object`)
//!
//! Parses `codegen::llvm`'s IR, optimises it with LLVM's `default<O2>` pipeline, and writes a
//! native object for `ctx.target` (the host when `None`), position independent.
//!
//! **Runs:** after `codegen::llvm`, before `codegen::ffi`. **Input:** IR text. **Output:**
//! `Object`.
//!
//! ## Edge cases
//!
//! - An IR parse failure or a failing pass pipeline is a compiler bug: it panics with LLVM's
//!   message. Hand-edited IR fed to `codegen::object` fails the same way.
//!
//! ## Implementation
//!
//! The IR is parsed into a fresh `Context`, so no LLVM lifetime crosses the driver. The
//! `TargetMachine` comes from `codegen::llvm::target_machine`, the same one `codegen::llvm` used.
//!
//! ## Limitations
//!
//! - Always O2, in both profiles.

use inkwell::{
    context::Context, memory_buffer::MemoryBuffer, passes::PassBuilderOptions, targets::FileType,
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
    module
        .run_passes("default<O2>", &machine, PassBuilderOptions::create())
        .unwrap_or_else(|e| panic!("codegen::object: the O2 pipeline failed: {}", e.to_string()));
    let obj = machine
        .write_to_memory_buffer(&module, FileType::Object)
        .unwrap_or_else(|e| panic!("codegen::object cannot write the object: {}", e.to_string()));
    Ok(Object(obj.as_slice().to_vec()))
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
    #[should_panic(expected = "codegen::object cannot parse the IR")]
    fn bad_ir_panics() {
        let _ = emit("this is not IR", &Ctx::new("IMPtest"));
    }
}
