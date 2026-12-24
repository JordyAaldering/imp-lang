//! The JIT harness for `codegen::llvm` tests: `jit(src)` runs `src` through the pipeline to
//! `codegen::llvm`, optimises the IR with O2 as `codegen::object` does, and loads it into an MCJIT
//! `ExecutionEngine` with the `imp_rt_*` symbols mapped to `imp::rt`. Tests call the thunks through
//! the host ABI. `assert_aborts` runs a test that should abort in a child process, `child_stderr`
//! one whose stderr a test checks.

use inkwell::{
    OptimizationLevel,
    context::Context,
    execution_engine::{ExecutionEngine, JitFunction, UnsafeFunctionPointer},
    memory_buffer::MemoryBuffer,
    passes::PassBuilderOptions,
};

use crate::prelude::*;
use crate::{codegen::llvm::target_machine, test_util::run_to_with};

/// A module compiled into memory.
pub struct Jit {
    engine: ExecutionEngine<'static>,
}

/// `src` compiled for the host with a default `Ctx`.
pub fn jit(src: &str) -> Jit {
    jit_with(src, Ctx::new("IMPtest"))
}

/// `src` compiled with `ctx`. Panics on a diagnostic.
pub fn jit_with(src: &str, ctx: Ctx) -> Jit {
    let ir = run_to_with(src, Pass::Codegen(Codegen::Llvm), ctx.clone())
        .unwrap_or_else(|d| panic!("{d:?}"));
    // The engine borrows the context for as long as the test runs, so the context is leaked.
    let context: &'static Context = Box::leak(Box::new(Context::create()));
    let buffer = MemoryBuffer::create_from_memory_range_copy(ir.as_bytes(), &ctx.module_name);
    let module = context
        .create_module_from_ir(buffer)
        .unwrap_or_else(|e| panic!("cannot parse the IR: {}\n{ir}", e.to_string()));
    module
        .run_passes(
            "default<O2>",
            &target_machine(&ctx).unwrap_or_else(|d| panic!("{d:?}")),
            PassBuilderOptions::create(),
        )
        .unwrap_or_else(|e| panic!("the O2 pipeline failed: {}", e.to_string()));
    let engine = module
        .create_jit_execution_engine(OptimizationLevel::None)
        .unwrap_or_else(|e| panic!("cannot create the JIT: {}", e.to_string()));
    let runtime = [
        ("imp_rt_fail", imp::rt::imp_rt_fail as *const () as usize),
        (
            "imp_rt_debug_print",
            imp::rt::imp_rt_debug_print as *const () as usize,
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

/// Asserts that `run` aborts with `expected` in its stderr. `test` is the calling test's full
/// path (`concat!(module_path!(), "::<name>")`). The parent re-runs only that test in a child
/// process with `IMP_ABORT_CHILD` set; the child calls `run`, which must abort.
pub fn assert_aborts(test: &str, expected: &str, run: impl FnOnce()) {
    if std::env::var_os("IMP_ABORT_CHILD").is_some() {
        run();
        panic!("`{test}` did not abort");
    }
    // libtest names a test without the crate.
    let name = test.split_once("::").map_or(test, |(_, rest)| rest);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env("IMP_ABORT_CHILD", "1")
        .output()
        .expect("cannot re-run the test binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(
        out.status.signal(),
        Some(6),
        "`{name}` did not abort ({}):\n{stderr}",
        out.status
    );
    assert!(
        stderr.contains(expected),
        "expected `{expected}` in:\n{stderr}"
    );
}

/// The stderr of `run`, which must not abort. `test` is as for `assert_aborts`: the parent
/// re-runs only that test in a child process with `IMP_STDERR_CHILD` set, where `run` runs,
/// and returns the child's stderr; in the child this returns `None`.
pub fn child_stderr(test: &str, run: impl FnOnce()) -> Option<String> {
    if std::env::var_os("IMP_STDERR_CHILD").is_some() {
        run();
        return None;
    }
    let name = test.split_once("::").map_or(test, |(_, rest)| rest);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env("IMP_STDERR_CHILD", "1")
        .output()
        .expect("cannot re-run the test binary");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success(),
        "`{name}` failed ({}):\n{stderr}",
        out.status
    );
    Some(stderr)
}
