# llvm-codegen

**Stage:** design
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

Replace C code generation (`CGH`, `CGC`) with LLVM, emitted in process through inkwell
(LLVM 23, feature `llvm23-1`). The compiler writes a native object itself; hosts no longer need
a C compiler, but need llvm-devel. C generation is removed entirely once the LLVM backend reaches
parity. LLVM is the basis for multithreading, GPU kernels and, later, dynamic specialisation
with ORC (https://llvm.org/docs/ORCv2.html). The port also lifts three limitations of the C
backend: tuples (Q47), non-scalar array/comprehension elements, and `debug_print` printing
values. Freeing memory stays out of scope (TODO.md).

## Questions

- Q1 [answered] Textual `.ll` + clang, or in-process LLVM? → inkwell / llvm-sys in process. (asked in: planning)
- Q2 [answered] Replace C directly or side by side? → "Side by side, but the results need not match exactly as there are some bugs in the generated C code." Differences are triaged with the user as found. (asked in: planning)
- Q3 [answered] 1:1 port or also fix limitations? → also fix tuples (Q47), non-scalar elements, debug_print values; not memory freeing. (asked in: planning)
- Q4 [answered] Which LLVM version? → LLVM 23 (system), inkwell `llvm23-1`. (asked in: planning)
- Q5 [open] What does `debug_print(x)` print for a scalar and for an array (format, rank/shape shown, destination stdout or stderr)? (asked in: planning)
- Q6 [open] Non-scalar elements: semantics of an array literal / comprehension whose elements are arrays (shapes must agree? checked at run time with abort?). (asked in: planning)
- Q7 [open] Tuples across the host interface: confirm a family's tuple result is a Rust tuple as `codegen_ffi` already documents, and how `Proj` on a non-constant index behaves, if allowed. (asked in: planning)
- Q8 [open] Out-pointer FFI ABI (arrays passed by pointer, results through an out-pointer) instead of the C struct-by-value ABI: acceptable? (asked in: planning)

## Design

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

## Plan

<!-- Stage: refine. Compiler-level: AST node and invariant changes, new or changed phases (position in
     the pipeline, input and output invariants), which visit_*/rebuild_* methods change, drafts of
     the `//!` headers, test plan, and implementation steps small enough to review one by one.
     Every step compiles and passes tests on its own. Format each step as "- " followed by:

### Steps

  [ ] S1: <title>. Files: <paths>. Done when: <observable result>.
-->


### Draft from the planning session (input for /refine, not yet reviewed)

#### Toolchain facts (checked on this machine)

- Installed: LLVM 23 runtime libs. Missing: headers and `llvm-config`.
- inkwell supports LLVM 23 (feature `llvm23-1`), so we use the system LLVM:
  `dnf install llvm-devel` and `inkwell = { features = ["llvm23-1"] }`. If llvm-sys doesn't
  find `llvm-config` on PATH, set `LLVM_SYS_231_PREFIX` in a workspace `.cargo/config.toml`
  `[env]`. The user has to install it; I can't.
- Every machine that builds a host needs llvm-devel (LLVM 23), because `imp_lang` is a
  build-dependency. This replaces the C compiler requirement. We only hand the linker a native
  object.

#### Key design choices (recommended)

1. **FFI ABI by pointer.** LLVM IR does no C ABI lowering. A function returning the 32-byte
   `ImpArrayRaw` by value would need target-specific `sret`/`byval` handling (and that differs
   between x86-64 and aarch64). We generate both sides, so the exported entry points instead take
   `ImpArrayRaw` arguments as `ptr` and return array or tuple results through an out-pointer.
   Scalars pass directly (`bool` as `i1 zeroext`, `i8` in memory). Internal UDF-to-UDF calls use
   natural LLVM signatures (`internal` linkage, `fastcc`). Each exported symbol is a thin thunk.
   `CGRS` changes to match. While C still exists, `codegen_ffi` takes a backend flag.
2. **Phases.** `CGH`/`CGC` are replaced by:
   - `CGL`: builds the inkwell `Module` and runs `Module::verify`. Returns the IR text through
     the existing `Driver::emit` (String), so `-b CGL` prints readable IR and `-d cgl` traces.
   - `OBJ`: parses that IR (`Module::parse_bitcode`/`parse_ir` from a memory buffer), runs
     `run_passes("default<O2>")` (which gives mem2reg, vectorisation and so on), and writes the
     object with `TargetMachine` (host triple, PIC). The result is `Vec<u8>`.
   - Using the IR text as the phase boundary keeps inkwell's `'ctx` lifetimes out of the
     driver, and lets you feed in hand-edited IR.
   `driver::Output` becomes `{ obj: Vec<u8>, ir: String, rs: String }`.
3. **Linking without `cc`.** A new `imp_lang::build::build_module(infile, module_name)` replaces
   the six near-identical `build.rs` files (`examples/*/build.rs`, `stdlib/build.rs`). It writes
   `lib<module>.a` (with the small pure-Rust `ar` crate), the `.ll` (for inspection) and the
   `.rs`, and prints the `rustc-link-search`/`rustc-link-lib=static` and `rerun-if-changed`
   lines. During the side-by-side period it reads `IMP_BACKEND=c|llvm`.
4. **Codegen structure.** Locals use `alloca` + the O2 mem2reg (no hand-built phis). Runtime
   support uses libc only: `malloc`/`calloc`, `llvm.memcpy`, `dprintf(2, …)`, `abort`,
   `printf`. That avoids link-order problems with Rust symbols in `imp_core`, and memory stays
   compatible with `ImpArray::from_raw`'s `free`. Module layout in `imp_lang/src/cg/llvm/`:
   - `mod.rs`: `codegen_llvm`, type mapping, runtime declarations, ABI thunks
   - `fundef.rs`: `FunGen` (Let, Block, Cond, Call, Prf, Constant)
   - `tensor.rs`: comprehensions (per-axis and flat loops, partitions, checks)
   - `fold.rs`
   - `dispatch.rs`: wrappers from `dispatch_plan`
   - `rt.rs`: abort/print helpers emitted as IR functions
5. **Reuse, don't rewrite:** `cg/names.rs` (`c_names` → rename to `link_names`; the mangling
   stays), `cg/dispatch_plan.rs`, `tc::rules::fold_cells`, and the `Reached` visitor and
   semantics described in `codegen_c.rs`'s `//!` header (its Edge cases list is the spec for
   S3–S7). The ImpArrayRaw layout is `%ImpArrayRaw = type { i64, i64, ptr, ptr }`, which must
   match `imp_core/src/lib.rs` `#[repr(C)] ImpArrayRaw`.
6. **Tests execute code.** New unit tests JIT the module (inkwell `ExecutionEngine`), call
   functions and assert on results, instead of matching emitted text like most of the 33
   `codegen_c` tests do. A few `-b CGL` text checks stay for structure (thunks, dispatch order).

#### Steps (each compiles and passes `scripts/test.sh`)

- **S0** Design doc `doc/design/llvm-codegen.md` holding this plan and `doc/llvm.md`. Run
  `/design` for debug_print format, tuple values across FFI, and non-scalar element semantics.
- **S1** Toolchain and skeleton: inkwell dependency, `.cargo/config.toml`, `Phase::{CGL, OBJ}`,
  an empty module that produces an object, `imp_lang::build` with `IMP_BACKEND` (default `c`),
  and all `build.rs` switched to it. Done when the examples still build via C.
- **S2** Types and ABI thunks, pointer-ABI `CGRS` under the backend flag, and scalar UDFs
  (Constant, Prf arithmetic/compare/conversions, Let, Cond, direct Call). Done when JIT tests
  pass for scalar functions.
- **S3** Arrays: boxing/unboxing, array literals (scalar elements), selection/shape prfs, and
  allocation.
- **S4** Comprehensions: partitions in reverse order, zero-fill, per-axis versus flat loops,
  empty index space, and the `lb`/`ub` length and rank checks with aborts.
- **S5** Folds: frame/cell views and the split check.
- **S6** Dispatch wrappers (`Callee::Wrapper`) and the dispatch-failure abort.
- **S7** Parity: `IMP_BACKEND=llvm` builds and runs basics, conway, mandelbrot, matmul and
  stencil. `scripts/diff-backends.sh` (temporary) compares stdout of both backends. Each
  difference is triaged with the user: either a C bug (logged in the design doc) or an LLVM
  bug (fixed).
- **S8** Delete C: `codegen_c.rs`, `codegen_h.rs`, `CGH`/`CGC`, the `cc` build-deps, the
  `IMP_BACKEND` switch, the C path in `CGRS`, and `diff-backends.sh`. Update `CLAUDE.md`,
  `doc/architecture.md`, `cg.rs` and phase `//!` headers, `scripts/README.md`/`phases.sh`/
  `run.sh` (default phase `CGL`), `tutorial/`, and `imp_lang/tests/cli.rs`. In TODO.md, remove
  the C-only items (unused vars, `iv__data[0]`, …) and rewrite the ones that still apply
  (zero-fill, repeated bound checks, fold check) against `CGL`.
- **S9** debug_print prints values (format from S0).
- **S10** Non-scalar array/comprehension elements (cells copied into the result).
- **S11** Tuples (Q47): `Tuple`, `Proj`, and tuple results via the out-pointer struct from
  `names.rs`.

Ordering rationale: C can't run the programs that S9–S11 enable, so there is nothing to compare
against. Fixing them after deletion keeps the side-by-side period short.

#### Critical files

`imp_lang/src/lib.rs` (pipeline), `driver.rs` (`Output`, `write_output`), `phase.rs`,
`cg.rs`, `cg/codegen_ffi.rs`, `cg/names.rs`, new `cg/llvm/*`, new `imp_lang/src/build.rs`,
`imp_lang/Cargo.toml`, workspace `.cargo/config.toml`, `examples/*/build.rs` + `Cargo.toml`,
`stdlib/build.rs`, `imp_core/src/lib.rs` (read only, unless the ABI demands otherwise).

#### Verification

- `scripts/test.sh`: unit tests including the JIT tests, plus the basics program.
- `scripts/run.sh examples/basics/src/basics.imp CGL` prints valid IR. `-b OBJ` fails cleanly
  or reports the object size.
- S7: `scripts/diff-backends.sh` on every workspace example. After S8:
  `cargo run -p <example>` for each one, with mandelbrot/conway output checked by eye.
- `scripts/snapshot.sh` before and after each step for the front-end phases, to show that
  nothing before `CGL` changed.
- Run `checker` per step, as `/implement` does.

#### Risks / open points for /design and /refine

- llvm-devel (LLVM 23) availability on other machines.
- inkwell JIT inside `cargo test` needs `Target::initialize_native` and works on host only.
- Out-pointer ABI changes the generated Rust's `unsafe` blocks. Check that `CGRS` tests still
  hold.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->
