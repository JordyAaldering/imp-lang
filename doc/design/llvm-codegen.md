# llvm-codegen

**Stage:** refine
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
- Q5 [answered] What does `debug_print(x)` print for a scalar and for an array (format, rank/shape shown, destination stdout or stderr)? (asked in: planning) → stderr, one entry per print: source location, source name, full type, value nested like a literal; large arrays truncated numpy-style (user, 2026-12-15).
- Q6 [answered] Non-scalar elements: semantics of an array literal / comprehension whose elements are arrays (shapes must agree? checked at run time with abort?). (asked in: planning) → An empty index *vector* (`ub = []`) is not special: one index `[]`, the body runs once, the result is the cell. For an empty index *space* (some extent of the result shape is 0), the cell shape is the body's static shape when `TI` knows it (AKS); otherwise the first partition's body is dry-run once at `iv = 0*ub` with bounds checks off and its result discarded except for its shape. The user proposed the dry run; Claude pointed out that `0*ub` is out of bounds exactly when the array being read is empty, so the dry run is unchecked: out-of-range selections give unspecified values, and a cell shape that depends on such values is unspecified. An abort inside the dry run still aborts (user, 2026-12-15). Revised after the design reviews, see Q14 and Q18.
- Q7 [answered] Tuples across the host interface: confirm a family's tuple result is a Rust tuple as `codegen_ffi` already documents, and how `Proj` on a non-constant index behaves, if allowed. (asked in: planning) → Confirmed: a Rust tuple of `ImpArray`s (ast-refactor Q47, Q76). `t.N` only takes a literal index, so a non-constant projection cannot occur (user, 2026-12-15).
- Q8 [answered] Out-pointer FFI ABI (arrays passed by pointer, results through an out-pointer) instead of the C struct-by-value ABI: acceptable? (asked in: planning) → Yes. It is internal between the generated Rust and the generated object; the safe `pub fn` per family keeps its signature, so host code changes only in `build.rs` (user, 2026-12-15).
- Q9 [answered] Runtime errors (dispatch failure inside IMP, `lb`/`ub` length check, fold split check, cell shape mismatch): abort, or return `Err` to the host? (asked in: design) → Keep abort with a message on stderr, as in C (the cell shape check is debug-only, Q12). Propagating errors to the host is a later feature (user, 2026-12-15).
- Q10 [answered] Integer overflow and division by zero (C: signed overflow and `x/0` are UB)? (asked in: design) → All integer arithmetic wraps (two's complement). Integer division or remainder by zero is unspecified and not checked (user, 2026-12-15). Revised by Q15: undefined.
- Q11 [answered] Out-of-bounds selection (`arr[iv]` outside the shape, or `iv` of the wrong length)? (asked in: design) → Checked in debug builds (abort with a message), unchecked in release builds, where the result is unspecified. Tied to the build profile, like `debug_print` (user, 2026-12-15).

- Q12 [answered] Cell shape agreement (every evaluated body of a comprehension, and every element of an array literal, has the same shape): checked when? (asked in: design) → Debug builds only, like Q11; skipped when `TI` proves the cells AKS. Release: unspecified (user, 2026-12-15).
- Q14 [answered] (design review, finding 1) An out-of-range load is LLVM UB and segfaults on an empty array, which is exactly the dry-run case. Rule for selections during a dry run? (asked in: design) → Every selection during a dry run, also inside called functions, that falls outside the array's shape yields zero(s) of the right shape without touching memory. How the dry-run mode reaches callees is decided in refine (user, 2026-12-15).
- Q15 [answered] (design review, finding 3) Integer division or remainder by zero, and signed `MIN / -1`: undefined, or guarded? (asked in: design) → Undefined behaviour of the whole program, matching `@modSxS` (user, 2026-12-15). Revises Q10's "unspecified".
- Q16 [answered] (design review, finding 4) Float-to-int conversion of NaN or an out-of-range value? (asked in: design) → Saturate like Rust's `as`: NaN becomes 0, out-of-range values clamp to the target's MIN/MAX (user, 2026-12-15).
- Q17 [answered] (design review, finding 6) The partial `sel` instances (`a[iv]` with `len(iv) < rank`) are commented out in the stdlib: in scope? (asked in: design) → In scope: enable them for the base types the stdlib has, with the `cat` they need (user, 2026-12-15).
- Q18 [answered] (second design review, finding 2) An abort or non-termination inside a dry run, given that the compiler may skip the dry run? (asked in: design) → If a dry run is performed, an abort in it aborts and non-termination does not terminate; whether it is performed (rather than the cell shape being computed another way) is unspecified. Never whole-program UB (user, 2026-12-15). Revises the Design's earlier "undefined", which Claude had written without asking.
- Q19 [answered] (second design review, finding 5) Integer division rounding: `@modSxS` is documented as floored, LLVM `sdiv` truncates. (asked in: design) → Truncate both: `/` and `%` round toward zero like C, Rust and LLVM, so `a == (a/b)*b + a%b` holds and `%` has the sign of the dividend. `@modSxS`'s doc (floored) changes accordingly (user, 2026-12-15).
- Q20 [answered] (second design review, finding 4) `debug_print` layout for rank >= 2? (asked in: design) → numpy's rule always, truncated or not (user, 2026-12-15).
- Q13 [answered] Array literal with array elements `[a, b, c]`: shape `[3] ++ shape(a)`, all elements the same shape (`TI` error when provably different, otherwise Q12)? Empty literal `[]` unchanged? (asked in: design) → Agreed (user, 2026-12-15).

## Design

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

This feature is mostly a backend change: IMP programs mean what they meant under the C backend.
The Design records (1) what the host sees, (2) semantics that C left as "whatever C does" and that
LLVM forces us to choose, and (3) the three limitations the port lifts: `debug_print` values,
non-scalar elements, and tuples.

### Host interface (Q7, Q8)

Unchanged for the host. Each family is still one safe `pub fn` returning `Result<_, ImpError>`;
a tuple result is a Rust tuple of `ImpArray`s; `Err(ImpError::NoMatchingUdf)` still reports a
failed dispatch at the boundary. The calling convention between the generated Rust and the
generated object (arrays by pointer, results through an out-pointer) is internal and may change
without notice. The only host-side change is `build.rs`: it calls one `imp_lang` build function
instead of invoking a C compiler, and building needs LLVM 23 (llvm-devel) instead of `cc`.

### Build profiles

Three behaviours depend on the host's build profile (debug or release), as `debug_print`
already did:

| | debug | release |
|---|---|---|
| `debug_print` | prints (stderr) | removed |
| out-of-bounds selection (Q11) | abort with message | undefined |
| cell shape disagreement (Q12) | abort with message | undefined |
| `@reshapeVxA` element-count mismatch | abort with message | undefined |

A correct program behaves identically in both profiles, apart from `debug_print` output.
"Undefined" means undefined behaviour of the whole program (it may crash, read unrelated
memory, or be optimised in surprising ways), not merely an unknown value.

Both profiles compile the IMP module with LLVM's `O2`; the checks above do not depend on the
optimisation level. The object targets the triple Cargo builds for (`TARGET`), not
necessarily the compiling machine's.

### Runtime errors (Q9)

All runtime errors abort the process after one line on stderr naming the error and, where
known, the IMP source location: dispatch failure inside IMP, a `lb`/`ub` length mismatch, a
fold whose cells cannot have the neutral's shape, a failed allocation, a shape whose element
count or byte size overflows `usize` (such as a wrapped bound `n - 1` with `n = 0`), and (debug only) the
checks above. None of
them reaches the host as `Err`; that is a later feature.

### Arithmetic (Q10)

- Integer `+`, `-`, `*`, negation (`@negS(MIN) = MIN`) and integer-to-integer conversions wrap
  (two's complement) for every width and signedness. This is defined behaviour, not UB: a comprehension bound `n - 1` with `n = 0usize`
  is `usize::MAX`, as TODO.md already describes.
- Integer `/` and `%` truncate toward zero (Q19): `%` has the sign of the dividend, and
  `a == (a/b)*b + a%b` holds, so `-7 / 2 = -3` and `-7 % 2 = -1`. This changes `@modSxS`,
  which was documented as floored; unsigned operands are unaffected.
  Today every `%` in the stdlib and examples is on `usize`, so none changes meaning.
- Integer `/` and `%` by zero, and signed `MIN / -1`, are undefined (Q15): no check, and the
  whole program's behaviour is undefined, as `@modSxS` already documents.
- Float-to-int conversion saturates like Rust's `as` (Q16): NaN becomes 0, values out of
  range clamp to the target's MIN/MAX. `@tobool` of a number is `x != 0` (NaN gives `true`).
- Floating point is IEEE without fast-math. A `fold` over floats may still regroup (its
  function must be associative, fold.md), so its rounding is unspecified.

### `debug_print` (Q5)

`debug_print(x)` writes one entry to stderr:

```text
<file>:<line> <source name>: <type> = <value>
```

- `<type>` is the dynamic type: base type and full shape, `i32` for a scalar, `i32[2,3]`.
- `<value>` is nested like an array literal, laid out with numpy's rule (Q20) whether
  truncated or not: a scalar and a vector on one line; for rank >= 2, each innermost row on its
  own line, indented to sit under the opening brackets, and one blank line between blocks per
  axis beyond the last two.
  ```text
  main.imp:3 v: i32[3] = [1, 2, 3]
  main.imp:4 m: i32[2,2] = [[1, 2],
   [3, 4]]
  main.imp:5 t: i32[2,2,2] = [[[1, 2],
    [3, 4]],

   [[5, 6],
    [7, 8]]]
  ```
  The indent is the bracket depth, counted from the column where the value starts. An empty
  array prints `[]` at the first zero axis (`i32[2,0]` prints `[[], []]`).
- An array with more than 1000 elements is truncated numpy-style: each axis longer than 6
  shows its first and last 3 entries around `...`; shorter axes show every entry.
  ```text
  main.imp:4 big: i32[1000,1000] = [[0, 1, 2, ..., 997, 998, 999],
   [1000, 1001, 1002, ..., 1997, 1998, 1999],
   [2000, 2001, 2002, ..., 2997, 2998, 2999],
   ...,
   [997000, 997001, 997002, ..., 997997, 997998, 997999],
   [998000, 998001, 998002, ..., 998997, 998998, 998999],
   [999000, 999001, 999002, ..., 999997, 999998, 999999]]
  ```
- Floats print like Rust's `{:?}`: `1.0`, `0.1`, `NaN`, `inf`, `-inf`. `bool` prints
  `true`/`false`.
- `<file>` is the source path as given to the compiler. `<source name>` is the name the user
  wrote; for an argument that is not a plain name it is `_`.
- A tuple prints as `(<value>, <value>)` with type `(T1, T2)`. `debug_print` is a statement,
  not a call, so "tuples are never arguments" does not apply; `TI` must accept it.
- Each entry is written with a single write, so entries from several threads do not
  interleave.
- A `debug_print` never prints during a dry run.
- When it runs is still unspecified (glossary): order inside a comprehension, and relative to
  other prints, may change.

### Non-scalar elements (Q6, Q12, Q13)

A comprehension body, and an array-literal element, may be an array (a **cell**). The result's
shape is the frame shape followed by the cell shape:

- `{ e | lb <= iv < ub; ... }` has shape `max(ub...) ++ shape(e)`.
- `[a, b, c]` has shape `[3] ++ shape(a)`.

**Typing.** A comprehension's type is its base type, then one frame axis per entry of `ub`
(extents as far as `TI` knows the `ub` values), then the **meet** of the partition body types: per axis,
the most precise extent any of them has (`i32[2,_]` and `i32[_,3]` meet in `i32[2,3]`; two
different constants are a `TI` error). If the length of `ub` or a body's rank is unknown, the result is `T[_:_]`. A
literal's type is `[k]` followed by the meet of its element types: `[a, b]` with `a : i32[2]`
and `b : i32[n]` is `i32[2,2]`. Every extent the meet takes from one cell and does not prove for
another is checked as below. The empty literal `[]` is `usize[0]` (ast-refactor Q54).

Every cell must have the same shape. `TI` reports an error when it can prove two cells differ;
otherwise debug builds check it at runtime (Q12). Uncovered elements are zero cells (zero is
still the stand-in for coverage, tensor.md).

**Cell shape when no body runs** (Q6). When the frame shape contains a 0, or the frame is
non-empty but every partition's range is empty (its elements are then uncovered zero cells), no
body runs, yet the result shape needs the cell shape:

1. If `TI` knows the cell shape statically (AKS), that is used.
2. Otherwise the first partition's body (in source order) is **dry-run** once at
   `iv = 0 * ub` (all zeros, of the bound's length). Only its shape is kept.
   - Every selection during the dry run, also inside called functions, that falls outside
     the array's shape yields zeros of the right shape and touches no memory (Q14). The shape
     of a selection `arr[iv]` comes from `arr`'s shape, so it is exact; a cell shape that
     depends on the zeros is still deterministic, though rarely meaningful.
   - `debug_print` does not print in a dry run. An abort in it (a failed dispatch or
     allocation, a `lb`/`ub` mismatch, a debug check) aborts, and a dry run that does not
     terminate does not terminate (Q18). For example, a body `{ .. | j < [x[iv] - 1] }` reads
     `x[iv] = 0` and asks for a `usize::MAX` bound, so a dry run aborts on allocation.
   - Whether a dry run is performed is unspecified: the compiler may skip it whenever it can
     compute the cell shape another way, for example from pattern variables (`i32[n]` in `rows` below), which
     gives the same shape because pattern variables come from shapes, not values. The same
     symbolic equality may skip the debug cell check.

Partial selection (`a[iv]` with `len(iv) < rank(a)`, giving a cell) is needed by every
non-scalar body that reads an array. The stdlib's commented-out partial `sel` instances, with
the `cat` they use, are enabled in this feature (Q17).

An empty index *vector* (`ub = []`) is not an empty space: it has one index `[]`, the body
runs once, and the result is that cell.

### Tuples (Q47, Q76 of ast-refactor)

Generated as designed there: a function or conditional result `(x, y)`, taken apart with `t.N`
(literal `N`) or `let a, b = e;`. Tuples are flat, never elements, never arguments. They now
link and run.

### Performance model

- Same as C, plus LLVM's `O2` pipeline (vectorisation, unrolling) on every module.
- Wrapping arithmetic costs nothing on modern targets, but forgoes the `nsw` assumption that
  helps some loop transformations. If this shows up, a later feature can add non-wrapping
  index arithmetic for compiler-generated loop counters only (those cannot overflow).
- Non-scalar cells are copied into the result. A dry run costs one extra body evaluation, only
  when the space is empty and the cell is not AKS.
- Debug builds pay a compare per selection and per cell; release builds pay nothing.
- No memory is freed yet (TODO.md), as in C.

### Examples (run by check)

```imp
fn rows(i32[m,n] a) -> i32[m,n] {
    { a[iv] | iv < [m] }            // cells i32[n]
}
// rows([[1, 2], [3, 4]]) = [[1, 2], [3, 4]]
// rows(i32[0,3]) has shape [0, 3]

fn pairs(i32 x) -> i32[2,2] {
    let r = [x, x];
    [r, r]                          // literal of cells
}
// pairs(5) = [[5, 5], [5, 5]]

fn whole(i32[d:shp] a) -> i32[d:shp] {
    { a | iv < [] }                 // empty index vector: one cell
}
// whole([1, 2, 3]) = [1, 2, 3]

fn colsum(i32[m,n] a) -> i32[n] {
    fold({ 0i32 | _ < [n] }, +, { a[iv] | iv < [m] })   // non-scalar body, TODO.md entry lifted
}
// colsum([[1, 2, 3], [4, 5, 6]]) = [5, 7, 9]
// colsum(i32[0,3]) = [0, 0, 0]

fn divmod(u32 a, u32 b) -> (u32, u32) {
    let q = @divSxS(a, b);
    (q, @subSxS(a, @mulSxS(q, b)))
}
// host: divmod(7, 2) == Ok((ImpArray::scalar(3), ImpArray::scalar(1)))

fn wrap(u32 a) -> u32 { @subSxS(a, 1u32) }
// wrap(0) = 4294967295

fn show(i32[d:shp] a) -> i32[d:shp] { debug_print(a); a }
// debug build, show([[1, 2], [3, 4]]) writes to stderr:
//   <file>:<line> a: i32[2,2] = [[1, 2],
//    [3, 4]]
// release build: nothing
```

Errors (debug build, process aborts with one stderr line):

- `{ a[iv] | iv < [m + 1] }` reads past `a`: out-of-bounds selection.
- `{ g(i) | [i] < [2] }` where `g(0)` returns `i32[2]` and `g(1)` returns `i32[3]`: cell shape
  disagreement.

### Alternatives considered

- **Return runtime errors to the host as `Err`** (Q9): rejected for now; it needs an error
  path through every internal call. LLVM unwinding or an error flag can add it later.
- **Signed overflow UB (`nsw`)** (Q10): rejected; a wrapping comprehension bound would become
  UB instead of a large allocation, and wrapping is deterministic.
- **Check or guard `x / 0`** (Q10, Q15): rejected for speed; undefined, as in C.
- **Floored `/` and `%`** (Q19): keeps `@modSxS`'s old meaning with the identity intact, but
  costs fix-up instructions per signed division; rejected for truncation like C and Rust.
- **Abort in a dry run is UB** (Q18): rejected; a plausible body (wrapped bound) would make
  the whole program undefined.
- **Always-on bounds and cell checks** (Q11, Q12): rejected; a compare per selection in
  release builds. Never checking was rejected because it makes debugging hard.
- **Empty space, cell shape** (Q6): a default element as in SaC's genarray (more syntax),
  a compile error unless AKS (excludes rank-polymorphic code such as `colsum`), unknown
  extents as 0 (a made-up shape). The user's dry run was chosen; Claude raised that `0*ub` is
  out of bounds exactly when the array read is empty, and the review that an unchecked load is
  UB, hence out-of-range dry-run selections yield zeros (Q14).
- **`debug_print` to stdout, value only** (Q5): rejected; stdout belongs to the host.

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

### Design review 2026-12-15

Verdict: revise
Findings (most important first):
1. [risk] Non-scalar elements, dry run: "bounds checks off ... out-of-range selection gives unspecified values" is not implementable as written. An out-of-range load is undefined behaviour in LLVM, and from an empty (possibly null) buffer it segfaults. Your own `colsum(i32[0,3])` and `rows(i32[0,3])` examples load `a[0,j]` from an empty array. The selection also happens inside the callee `sel`, not in the body, so "checks off" has to reach every call the dry run makes. That needs either a runtime mode flag (thread-local, which matters for the planned multithreading) or cloned dry-run versions of functions. Suggested fix: a dry-run selection that is out of range yields 0 and does not touch memory. Then state how the mode reaches callees, and what it costs.
2. [gap] Cell shape for an empty space: before falling back to a dry run, compute the cell shape when `TI` expresses it in variables that are in scope at runtime (for example `i32[n]`, where `n` is a pattern variable bound from the argument shape). That covers `rows`, `colsum` and most rank-polymorphic code with no dry run. Apply the same rule to skipping the debug cell check (skip it when the cell shapes are symbolically equal, not only when they are AKS).
3. [inconsistency] Arithmetic: calling integer `/` and `%` by zero, and signed `MIN / -1`, "unspecified (may trap)" is wrong under LLVM. `sdiv`/`udiv`/`srem` by zero is immediate UB, and the optimiser may exploit it beyond the faulting instruction. Either call it undefined (and say what that means for the rest of the program), or guard the divisor (for example with a select), which is cheap. The `@modSxS` doc already says "undefined"; align the two terms.
4. [gap] Arithmetic: float-to-int conversion (`@toi32` and the rest on f32/f64) with NaN or an out-of-range value gives poison under `fptosi`. Pick a rule: saturate like Rust (`llvm.fptosi.sat`) or declare it undefined. Also state what `@negS(MIN)` does (it should wrap; the list names only `+ - *`) and what `@tobool` means for non-bool inputs.
5. [inconsistency] Build profiles: release out-of-bounds selection is "unspecified", but it is really undefined (it may crash or read unrelated memory). Say "undefined" so nobody expects a value.
6. [gap] Examples: `rows` and `colsum` need a partial `sel` (`a[iv]` with `len(iv) < rank`). In `stdlib.imp` that instance is commented out, and `@selVxA` is scalar-only. State that enabling this stdlib instance (and the `cat` it uses) is in scope.
7. [gap] Typing rule for comprehensions with non-scalar cells is missing. State the result type: frame from the `ub` length, followed by the least upper bound of the partition body types. Give the AUD case (an unknown `ub` length, or an AUD body). Give the type of a literal whose elements have different precision, for example `[a, b]` with `i32[2]` and `i32[n]`. Restate what the empty literal `[]` is ("unchanged" points only at Q13).
8. [ambiguity] `debug_print`:
   - "Rust's shortest round-trip form" could be read as Display (`1`) or Debug (`1.0`). Pick one, and say how NaN and inf print.
   - Truncation: does an axis of length 7 or less show every entry (numpy elides only axes longer than 2*3)? Give an example of a truncated output.
   - Is `<file>` relative to the crate or absolute?
   - What is `<source name>` for a compiler temporary?
   - Does a `debug_print` inside a dry run print?
   - Is one entry atomic when several threads print?
9. [gap] Runtime errors: allocation failure, an overflowing shape product (wrapped `n - 1` gives `usize::MAX`), and an element-count mismatch in `@reshapeVxA` (today "assumed") are not listed. Say whether each one aborts with a message or is undefined.
10. [ambiguity] Tuples: `debug_print` of a tuple seems to clash with "tuples are never arguments" (glossary, rejected by `TI`). Confirm that `TI` accepts it.
11. [nit] Performance model: "O2 on every module" — also in debug-profile builds? Compile time and debug quality depend on it.
Questions for the user:
- Dry run: out-of-range reads give 0 with no memory access (deterministic), or stay undefined? And how does dry-run mode reach callees?
- Division by zero: undefined (LLVM UB), or a cheap guard that makes it really unspecified?
- Float-to-int out of range or NaN: saturate like Rust, or undefined?
- Cross-compilation: should the object target Cargo's `TARGET` triple rather than the host's?

Doc reviewed: /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md. Also referenced: /home/jordy/Documents/imp-lang/stdlib/src/stdlib.imp and /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/prf.rs.

**Resolution** (2026-12-15):
1. Accepted: out-of-range dry-run selections yield zeros without a load (Q14); the mechanism is for refine.
2. Accepted as an optimisation. To keep it invisible, a dry run has no observable effects (no printing, an abort in it is undefined).
3. Accepted: undefined (Q15).
4. Accepted: saturate (Q16). `@negS(MIN)` wraps; `@tobool(x)` is `x != 0`.
5. Accepted: release out-of-bounds and cell disagreement are undefined.
6. Accepted: partial `sel` in scope (Q17).
7. Accepted: typing rule added under Non-scalar elements.
8. Accepted: Debug float format, axes of length 6 or less in full, path as given, `_` for non-names, single write per entry, silent in a dry run.
9. Accepted: allocation failure and shape-product overflow abort; reshape mismatch is a debug check.
10. Accepted: `debug_print` of a tuple is allowed (statement, not call); refine verifies `TI`.
11. Accepted: `O2` in both profiles. Cross-compilation: target Cargo's `TARGET`.

### Design review 2026-12-15 (second)

Verdict: revise
Findings (most important first):
1. [gap] Non-scalar elements, "Cell shape of an empty index space": the dry run only starts "when the frame shape contains a 0". But no body runs either when the frame is non-empty and every partition is empty, for example every partition has `lb` and `lb >= ub` in some axis. The cell shape is then undefined by the rules. Suggested change: start the dry run (or the AKS or symbolic path) whenever no body runs, not only when the frame is empty.
2. [inconsistency] Dry run, "an abort inside it ... is undefined": Q6 still records "An abort inside the dry run still aborts", and no Q entry records the change. The parenthetical "only possible through such zeros, for example a failed dispatch" is also false. Other aborts can happen inside a dry run: an `lb`/`ub` length mismatch, allocation failure, a fold split error, and the debug checks of nested comprehensions. A realistic body such as `{ .. | j < [x[iv] - 1] }` turns the zeros into a wrapped `usize::MAX` bound, so the dry run aborts on allocation. Under this rule a plausible program then has undefined behaviour as a whole. Suggested change: add a Q entry for the user's decision. Then either narrow the rule (for example, "an abort in a dry run aborts, but the compiler may skip the dry run") or accept whole-program UB explicitly, with that example. Also say what happens when a dry run does not terminate (recursion on zero values).
3. [inconsistency] Typing: a comprehension takes "the least upper bound of the partition body types", but a literal takes "the most precise of its element types". The two contradict each other: all cells must agree in both constructs, so both should take the meet. "Most precise" is also undefined when neither type is more precise, for example `i32[2,_]` and `i32[_,3]`. Suggested change: define one rule for both, the per-axis meet (`i32[2,3]` here), with a debug check for each extent that is not proven.
4. [ambiguity] `debug_print` layout: `show` prints `[[1, 2], [3, 4]]` on one line, while the truncated example breaks rows onto lines with a one-space indent. No rule says when newlines are inserted, how deep the indent goes, or whether rank-3 output has blank lines between blocks (numpy uses them). The Runtime errors section also says "one line on stderr", which is fine, but the `debug_print` entry is not one line. Suggested change: state the rule, for example "newlines only when truncated" or "numpy's rule always", and give a rank-3 example.
5. [gap] Arithmetic: the rounding of integer `/` is not stated. `@modSxS` is floored (prf.rs), but LLVM's `sdiv` truncates. That breaks `a == (a/b)*b + a%b` for negative operands, which `divmod`-style code relies on. Suggested change: state whether `/` truncates or floors, and whether the identity holds.
6. [gap] Runtime errors: "a shape whose element count overflows `usize`" misses the case where the byte size overflows but the count does not. One axis of `usize::MAX` `i32`s is an example. Suggested change: say "element count or byte size".
7. [nit] Examples: the `rows(i32[0,3])` comment says "the dry run gives [3]". The design lets the compiler take `n` from the pattern instead, so phrase the comment as the result shape only. Also check that `_` is a legal index name in `{ 0i32 | _ < [n] }` (tensor.md does not show it).
Questions for the user:
- An abort, or a non-terminating call, inside a dry run: whole-program UB, an abort, or unspecified? (Q6 and the Design currently disagree.)
- Does integer `/` truncate toward zero (as in C and LLVM `sdiv`) while `%` floors?
- Should `debug_print` break lines for rank >= 2 even when the output is not truncated?

Doc reviewed: /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md (also /home/jordy/Documents/imp-lang/doc/glossary.md, /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/prf.rs, /home/jordy/Documents/imp-lang/stdlib/src/stdlib.imp).

**Resolution** (2026-12-15):
1. Accepted: the cell shape is needed whenever no body runs, also with a non-empty frame of empty partitions.
2. Accepted: an abort in a dry run aborts, non-termination does not terminate, and whether the dry run happens is unspecified (Q18). The false "only through zeros" claim is removed.
3. Accepted: one rule, the per-axis meet, for comprehensions and literals.
4. Accepted: numpy's layout always (Q20), with a rank-3 example.
5. Resolved by Q19: `/` and `%` both truncate; `@modSxS`'s doc changes.
6. Accepted: element count or byte size.
7. Accepted: the `rows` comment gives only the shape. `_` as an index name is legal (`basics.imp` uses `{ 0 | _ < [n] }`).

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
