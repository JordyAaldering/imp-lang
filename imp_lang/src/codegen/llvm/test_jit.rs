//! The JIT harness for `codegen::llvm` tests: `jit(src)` runs `src` through the pipeline to
//! `codegen::llvm`, optimises the IR with `codegen::object`'s `optimise`, and loads it into an
//! MCJIT `ExecutionEngine` with the `imp_rt_*` symbols mapped to `imp::rt`. Tests call the thunks
//! through the host ABI with `call!`, which is the one place that writes it down for thunks that
//! take or return arrays or tuples; scalar-only thunks may also be called through `Jit::get`.
//!
//! Under `--cfg imp_asan` the code is also instrumented for AddressSanitizer, which needs a test
//! binary that is built with ASan and exports its runtime (`-rdynamic`). MCJIT cannot resolve the
//! linker symbols that describe instrumented globals, so the harness deletes the module's
//! constructor and destructor, their only users: heap accesses are checked, globals are not.
//!
//! `assert_aborts` runs a test that should abort in a child process, `child_stderr` one whose
//! stderr a test checks. `jit_program` runs a `Program<Counted>` that a test has changed.
//!
//! Under `debug_assertions`, dropping a `Jit` asserts that no array and no buffer is left: that
//! `imp::stats`'s `live()` and `live_buffers()` are what they were when it was made. So every test
//! is also a leak test, and must drop its arrays before the `Jit`, and make those that it hands
//! over after it. `peak_live` measures how many arrays IMP's code holds at once.

use std::ptr::NonNull;

use imp::{ImpArray, desc::Desc};
use inkwell::{
    OptimizationLevel,
    context::Context,
    execution_engine::{ExecutionEngine, JitFunction, UnsafeFunctionPointer},
    memory_buffer::MemoryBuffer,
    module::Module,
};

use crate::prelude::*;
use crate::{
    codegen::{llvm::target_machine, object::optimise},
    test_util::run_to_with,
};

/// A module compiled into memory.
pub struct Jit {
    engine: ExecutionEngine<'static>,
    /// `live()` and `live_buffers()` when the `Jit` was made.
    #[cfg(debug_assertions)]
    live: (usize, usize),
}

#[cfg(debug_assertions)]
impl Drop for Jit {
    fn drop(&mut self) {
        // A panic while unwinding would abort the whole test process.
        if !std::thread::panicking() {
            let live = (imp::stats::live(), imp::stats::live_buffers());
            assert_eq!(live, self.live, "leaked (arrays, buffers)");
        }
    }
}

#[cfg(debug_assertions)]
thread_local! {
    static PEAK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `imp_rt_count`, which also records the peak of `live()`.
#[cfg(debug_assertions)]
extern "C" fn count_peak(counter: u32) {
    imp::rt::imp_rt_count(counter);
    PEAK.set(PEAK.get().max(imp::stats::live()));
}

/// The most arrays that exist at once while `run` runs, beyond those that exist before. It sees
/// only the moments at which the code of a `Jit` counts.
#[cfg(debug_assertions)]
pub fn peak_live(run: impl FnOnce()) -> usize {
    let before = imp::stats::live();
    PEAK.set(before);
    run();
    PEAK.get() - before
}

/// `src` compiled for the host with a default `Ctx`.
pub fn jit(src: &str) -> Jit {
    jit_with(src, Ctx::new("IMPtest"))
}

/// `src` compiled with `ctx`, counting for `imp::stats` where that exists. Panics on a
/// diagnostic.
pub fn jit_with(src: &str, mut ctx: Ctx) -> Jit {
    ctx.stats = cfg!(debug_assertions);
    let ir = run_to_with(src, Pass::Codegen(Codegen::Llvm), ctx.clone())
        .unwrap_or_else(|d| panic!("{d:?}"));
    load(&ir, &ctx)
}

/// `p` compiled for the host with a default `Ctx`, as `jit` does for a source. Its users
/// check `imp::stats`, which exists only under `debug_assertions`.
#[cfg(debug_assertions)]
pub fn jit_program(p: &Program<Counted>) -> Jit {
    let mut ctx = Ctx::new("IMPtest");
    ctx.stats = true;
    let ir = crate::codegen::llvm::codegen(p, &ctx).unwrap_or_else(|d| panic!("{d:?}"));
    load(&ir, &ctx)
}

/// Optimises `ir` and loads it into an execution engine.
fn load(ir: &str, ctx: &Ctx) -> Jit {
    // The engine borrows the context for as long as the test runs, so the context is leaked.
    let context: &'static Context = Box::leak(Box::new(Context::create()));
    let buffer = MemoryBuffer::create_from_memory_range_copy(ir.as_bytes(), &ctx.module_name);
    let module = context
        .create_module_from_ir(buffer)
        .unwrap_or_else(|e| panic!("cannot parse the IR: {}\n{ir}", e.to_string()));
    let machine = target_machine(ctx).unwrap_or_else(|d| panic!("{d:?}"));
    let mut ctx = ctx.clone();
    ctx.address_sanitizer = cfg!(imp_asan);
    optimise(&module, &machine, &ctx);
    delete_asan_ctor_and_dtor(&module);
    let engine = module
        .create_jit_execution_engine(OptimizationLevel::None)
        .unwrap_or_else(|e| panic!("cannot create the JIT: {}", e.to_string()));
    let runtime = [
        ("imp_rt_fail", imp::rt::imp_rt_fail as *const () as usize),
        (
            "imp_rt_debug_print",
            imp::rt::imp_rt_debug_print as *const () as usize,
        ),
        (
            "imp_rt_free_vec",
            imp::rt::imp_rt_free_vec as *const () as usize,
        ),
        #[cfg(debug_assertions)]
        ("imp_rt_count", count_peak as *const () as usize),
    ];
    // O2 drops the declarations that nothing calls.
    for (name, addr) in runtime {
        if let Some(f) = module.get_function(name) {
            engine.add_global_mapping(&f, addr);
        }
    }
    Jit {
        engine,
        #[cfg(debug_assertions)]
        live: (imp::stats::live(), imp::stats::live_buffers()),
    }
}

/// Deletes the constructor and destructor that the `asan` pass adds to `module`, if present.
fn delete_asan_ctor_and_dtor(module: &Module) {
    // The globals refer to the functions, so they go first.
    for name in ["llvm.used", "llvm.global_ctors", "llvm.global_dtors"] {
        if let Some(global) = module.get_global(name) {
            // SAFETY: nothing refers to these globals, and `global` is not used again.
            unsafe { global.delete() };
        }
    }
    for name in ["asan.module_ctor", "asan.module_dtor"] {
        if let Some(function) = module.get_function(name) {
            // SAFETY: only the globals deleted above referred to these functions.
            unsafe { function.delete() };
        }
    }
}

impl Jit {
    /// The exported function `name` as an `unsafe extern "C" fn` of type `F`. Panics if there
    /// is none. Unsafe because `F` must match the function's ABI.
    pub unsafe fn get<F: UnsafeFunctionPointer>(&self, name: &str) -> JitFunction<'static, F> {
        unsafe { self.engine.get_function(name) }
            .unwrap_or_else(|e| panic!("no function `{name}` in the JIT: {e:?}"))
    }
}

/// Calls a thunk of a `Jit`: `call!(j, "IMP_f__i32_n"(arr a, 3i32) -> arr i32)`.
///
/// An argument is a scalar or `arr a`, which hands the `ImpArray` `a` over. The thunk's
/// parameter types are taken from the arguments, so a number needs its suffix. The result is a
/// scalar type, `arr T` for an `ImpArray<T>`, or a pair such as `(arr i32, bool)`.
///
/// Nothing checks the argument and result types against the thunk, and a mismatch is
/// undefined behaviour.
macro_rules! call {
    ($j:expr, $name:tt($($args:tt)*) -> $($ret:tt)+) => {
        call!(@args $j, $name, ($($ret)+), [] $($args)*)
    };

    // One argument at a time is bound, outside any `unsafe` block, and becomes `_ (arg);`: its
    // parameter type and what is passed. Hygiene keeps the `arg` of each expansion distinct.
    (@args $j:expr, $name:tt, $ret:tt, [$($done:tt)*] arr $a:expr $(, $($rest:tt)*)?) => {{
        let arg = $a;
        call!(@args $j, $name, $ret, [$($done)* _ (arg);] $($($rest)*)?)
    }};
    (@args $j:expr, $name:tt, $ret:tt, [$($done:tt)*] $a:expr $(, $($rest:tt)*)?) => {{
        let arg = $a;
        call!(@args $j, $name, $ret, [$($done)* _ (arg);] $($($rest)*)?)
    }};

    // A tuple comes back through an out-pointer, the first parameter.
    (@args $j:expr, $name:tt, (arr $t:ident), [$($hole:tt $arg:expr;)*]) => {
        call!(@args $j, $name, (imp::ImpArray<$t>), [$($hole $arg;)*])
    };
    (@args $j:expr, $name:tt, ((arr $a:ident, arr $b:ident)), [$($hole:tt $arg:expr;)*]) => {
        call!(@out $j, $name, [$($hole $arg;)*], imp::ImpArray<$a>, imp::ImpArray<$b>)
    };
    (@args $j:expr, $name:tt, ((arr $a:ident, $b:ident)), [$($hole:tt $arg:expr;)*]) => {
        call!(@out $j, $name, [$($hole $arg;)*], imp::ImpArray<$a>, $b)
    };
    (@args $j:expr, $name:tt, (($a:ident, $b:ident)), [$($hole:tt $arg:expr;)*]) => {
        call!(@out $j, $name, [$($hole $arg;)*], $a, $b)
    };
    (@args $j:expr, $name:tt, ($t:ty), [$($hole:tt $arg:expr;)*]) => {{
        let f = unsafe { $j.get::<unsafe extern "C" fn($($hole),*) -> $t>(&$name) };
        let result = unsafe { f.call($($arg),*) };
        result
    }};
    (@out $j:expr, $name:tt, [$($hole:tt $arg:expr;)*], $a:ty, $b:ty) => {{
        let f = unsafe { $j.get::<unsafe extern "C" fn(_, $($hole),*)>(&$name) };
        let mut out = std::mem::MaybeUninit::uninit();
        unsafe { f.call(out.as_mut_ptr(), $($arg),*) };
        let $crate::codegen::llvm::test_jit::Pair::<$a, $b>(a, b) = unsafe { out.assume_init() };
        (a, b)
    }};
}
pub(crate) use call;

/// The shape and data of `a`.
pub fn parts<T: Copy>(a: ImpArray<T>) -> (Vec<usize>, Vec<T>) {
    (a.shape().to_vec(), a.data().to_vec())
}

/// The tuple struct of a pair.
#[repr(C)]
pub struct Pair<A, B>(pub A, pub B);

/// The descriptor of an empty array of shape `shp`, which no `ImpArray` can make when the
/// product of `shp` overflows. It is never released. A test may change its header further.
pub fn malformed_desc<const N: usize>(shp: [usize; N]) -> NonNull<Desc> {
    let desc = Desc::new(&[0; N], Vec::<i32>::new());
    // The extents follow the header in the descriptor's block.
    unsafe {
        (&raw mut (*desc.as_ptr()).shp)
            .cast::<[usize; N]>()
            .write(shp)
    };
    desc
}

/// Marks this process as non-dumpable, so that the system's crash reporter does not report an
/// expected abort. The process still dies with SIGABRT. Does nothing outside Linux.
fn disable_core_dump() {
    #[cfg(target_os = "linux")]
    {
        unsafe extern "C" {
            fn prctl(option: i32, ...) -> i32;
        }
        const PR_SET_DUMPABLE: i32 = 4;
        // Best effort: on failure the abort is merely reported.
        unsafe { prctl(PR_SET_DUMPABLE, 0usize, 0usize, 0usize, 0usize) };
    }
}

/// Asserts that `run` aborts with `expected` in its stderr. `test` is the calling test's full
/// path (`concat!(module_path!(), "::<name>")`). The parent re-runs only that test in a child
/// process with `IMP_ABORT_CHILD` set; the child calls `run`, which must abort.
pub fn assert_aborts(test: &str, expected: &str, run: impl FnOnce()) {
    if std::env::var_os("IMP_ABORT_CHILD").is_some() {
        disable_core_dump();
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
