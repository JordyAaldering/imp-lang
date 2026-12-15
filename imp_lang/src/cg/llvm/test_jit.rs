//! The JIT harness for `CGL` tests: `jit(src)` runs `src` through the pipeline to `CGL`,
//! optimises the IR with O2 as `OBJ` does, and loads it into an MCJIT `ExecutionEngine` with
//! the `imp_rt_*` symbols mapped to `imp_core::rt`. Tests call the thunks through the host ABI
//! (D4).

use inkwell::{
    OptimizationLevel,
    context::Context,
    execution_engine::{ExecutionEngine, JitFunction, UnsafeFunctionPointer},
    memory_buffer::MemoryBuffer,
    passes::PassBuilderOptions,
};

use crate::{
    Phase,
    cg::llvm::target_machine,
    driver::{Backend, Ctx},
    test_util::run_to_with,
};

/// A module compiled into memory.
pub struct Jit {
    engine: ExecutionEngine<'static>,
}

/// `src` compiled for the host with a default `Ctx`.
pub fn jit(src: &str) -> Jit {
    jit_with(src, Ctx::new("IMPtest"))
}

/// `src` compiled with `ctx` (its backend set to LLVM). Panics on a diagnostic.
pub fn jit_with(src: &str, mut ctx: Ctx) -> Jit {
    ctx.backend = Backend::Llvm;
    let ir = run_to_with(src, Phase::CGL, ctx.clone()).unwrap_or_else(|d| panic!("{d:?}"));
    // The engine borrows the context for as long as the test runs, so the context is leaked.
    let context: &'static Context = Box::leak(Box::new(Context::create()));
    let buffer = MemoryBuffer::create_from_memory_range_copy(ir.as_bytes(), &ctx.module_name);
    let module = context
        .create_module_from_ir(buffer)
        .unwrap_or_else(|e| panic!("cannot parse the IR: {}\n{ir}", e.to_string()));
    module
        .run_passes(
            "default<O2>",
            &target_machine(&ctx),
            PassBuilderOptions::create(),
        )
        .unwrap_or_else(|e| panic!("the O2 pipeline failed: {}", e.to_string()));
    let engine = module
        .create_jit_execution_engine(OptimizationLevel::None)
        .unwrap_or_else(|e| panic!("cannot create the JIT: {}", e.to_string()));
    let runtime = [
        (
            "imp_rt_fail",
            imp_core::rt::imp_rt_fail as *const () as usize,
        ),
        (
            "imp_rt_debug_print",
            imp_core::rt::imp_rt_debug_print as *const () as usize,
        ),
    ];
    // O2 drops the declarations that nothing calls.
    for (name, addr) in runtime {
        if let Some(f) = module.get_function(name) {
            engine.add_global_mapping(&f, addr);
        }
    }
    Jit { engine }
}

impl Jit {
    /// The exported function `name` as an `unsafe extern "C" fn` of type `F`. Panics if there
    /// is none. Unsafe because `F` must match the function's ABI.
    pub unsafe fn get<F: UnsafeFunctionPointer>(&self, name: &str) -> JitFunction<'static, F> {
        unsafe { self.engine.get_function(name) }
            .unwrap_or_else(|e| panic!("no function `{name}` in the JIT: {e:?}"))
    }
}
