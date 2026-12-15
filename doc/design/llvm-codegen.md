# llvm-codegen

**Stage:** implement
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
- Q21 [answered] How does dry-run mode reach callees (Q14)? (asked in: refine) → Cloned functions. Since only the shape of the result is needed, a clone may return the shape instead of the value, so that optimisations can remove the out-of-bounds reads that do not matter (user, 2026-12-15). Plan D11: `.shape` clones where only the shape is used, `.dry` clones where the value is.
- Q22 [answered] Where does the runtime support live (debug_print formatting, error messages)? (asked in: refine) → Rust, in `imp_core::rt`, called from the IR (user, 2026-12-15). Plan D6.
- Q23 [answered] `--debug-print` also controls the debug checks: rename to `--debug`? (asked in: refine) → No: keep `--debug-print` and add `--checks`; `build.rs` sets both from the profile (user, 2026-12-15). Plan D2.
- Q24 [answered] Host thunk ABI? (asked in: refine) → Scalars by value, arrays by pointer; an any-rank result is an array (a scalar wrapped), which is one reason for specialisation later. The user noted that tuples will become nestable (`(usize, (f32, f32[3,3]), bool[d:shp])`) and asked whether tuples are in the type system yet. Claude: yes, as `ValueType::Tuple`, but flat (`TI` rejects nested tuples); nesting is a language change for a later feature, and the ABI mirrors the tuple as a `#[repr(C)]` struct behind an out-pointer, which can nest later (user, 2026-12-15). Plan D4.
- Q25 [answered] (plan review, finding 7) `let y = x; debug_print(y)` prints `x`, because the copy is propagated away. Which name should the entry show? (asked in: refine) → None: an entry is `<file>:<line> <type> = <value>` (user, 2026-12-15). Revises Q5's "source name".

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
<file>:<line> <type> = <value>
```

- `<type>` is the dynamic type: base type and full shape, `i32` for a scalar, `i32[2,3]`.
- `<value>` is nested like an array literal, laid out with numpy's rule (Q20) whether
  truncated or not: a scalar and a vector on one line; for rank >= 2, each innermost row on its
  own line, indented to sit under the opening brackets, and one blank line between blocks per
  axis beyond the last two.
  ```text
  main.imp:3 i32[3] = [1, 2, 3]
  main.imp:4 i32[2,2] = [[1, 2],
   [3, 4]]
  main.imp:5 i32[2,2,2] = [[[1, 2],
    [3, 4]],

   [[5, 6],
    [7, 8]]]
  ```
  The indent is the bracket depth, counted from the column where the value starts. An empty
  array prints `[]` at the first zero axis (`i32[2,0]` prints `[[], []]`).
- An array with more than 1000 elements is truncated numpy-style: each axis longer than 6
  shows its first and last 3 entries around `...`; shorter axes show every entry.
  ```text
  main.imp:4 i32[1000,1000] = [[0, 1, 2, ..., 997, 998, 999],
   [1000, 1001, 1002, ..., 1997, 1998, 1999],
   [2000, 2001, 2002, ..., 2997, 2998, 2999],
   ...,
   [997000, 997001, 997002, ..., 997997, 997998, 997999],
   [998000, 998001, 998002, ..., 998997, 998998, 998999],
   [999000, 999001, 999002, ..., 999997, 999998, 999999]]
  ```
- Floats print like Rust's `{:?}`: `1.0`, `0.1`, `NaN`, `inf`, `-inf`. `bool` prints
  `true`/`false`.
- `<file>` is the source path as given to the compiler. No variable name is printed (Q25).
- A tuple prints as `(<value>, <value>)` with type `(T1, T2)`. `debug_print` is a statement,
  not a call, so "tuples are never arguments" does not apply; `TI` already accepts it.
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
//   <file>:<line> i32[2,2] = [[1, 2],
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
     Every step compiles and passes tests on its own. -->

### Toolchain (checked 2026-12-15)

LLVM 23.1.6 with headers and `llvm-config` is installed; `.cargo/config.toml` sets
`LLVM_SYS_231_PREFIX`; `imp_lang` already depends on `inkwell 0.11` (`llvm23-1`) and
`cargo check` passes. Every machine that builds a host needs llvm-devel 23, because `imp_lang`
is a build-dependency. That replaces the C compiler.

### Decisions

**D1 Phases.** `CGH` and `CGC` are replaced by two phases:
- `CGL` (`cg/llvm.rs`, emit shape): `Program<Typed>` → LLVM IR text. It builds an inkwell
  `Module` (triple and data layout from `Ctx::target`), runs `Module::verify` (a failure is a
  compiler bug: panic with the verifier's message and the IR), and returns `print_to_string`.
- `OBJ` (`cg/object.rs`, by value): IR text → `Object(Vec<u8>)`. It parses the IR
  (`Context::create_module_from_ir`), runs `run_passes("default<O2>")` and writes an object
  with a `TargetMachine` (`RelocMode::PIC`, because Rust links PIE; `CodeModel::Default`).
  `Object` implements `Repr`: `show` is `object: <n> bytes`, `validate` does nothing.

  *Reason:* the IR text keeps inkwell's `'ctx` lifetime out of the driver, `-b CGL` prints
  readable IR, and hand-edited IR can be fed to `OBJ`. Both phases create their
  `TargetMachine` with one shared helper (`cg::llvm::target_machine(ctx)`).
  `Target::initialize_all` is called once, so cross targets work.

**D2 Ctx and CLI (user, Q23).** `--debug-print` keeps its meaning. A new `--checks` flag
(`Ctx::checks`) turns on the debug checks: out-of-bounds selection, cell shape disagreement,
and `@reshapeVxA` element count. `build_module` sets both from the host's `PROFILE == "debug"`.
Also new in `Ctx`: `file: String` (the source path as given, default `<input>`), `target:
Option<String>` (`None` is the host; `build_module` passes Cargo's `TARGET` unchanged. A Rust
triple that LLVM does not know, such as `riscv64gc-*`, makes `target_machine` fail with a
clear "LLVM does not know target `<t>`" panic; mapping Rust triples is a TODO.md item), and `backend: Backend { C, Llvm }` (CLI
`--backend`, until S15). Source lines: `compile` stores `line_starts(src)` in
`d.ctx.line_starts` right after `RD`, and `Ctx::line_of(span) -> usize` (1-based) reads it.
`compile` is the only writer; phases still only read `Ctx`.

**D3 Output.** Until S15: `Output { native: Native, rs: String }` with
`enum Native { C { h, c }, Llvm { ir, obj } }`. `write_output` writes `.h`/`.c` or `.ll`/`.o`,
and `.rs`. After S15: `Output { ir, obj, rs }`.

**D4 Host ABI (user, Q24).** Every UDF has an exported thunk named by `link_names` (C
calling convention, external linkage) and an internal body (`<link name>.body`, `internal`,
`fastcc`, natural LLVM types). The thunk converts:
- Scalar parameter (surely a scalar in the UDF): by value; `bool` is `i1 zeroext`.
- Array parameter: `ptr` to an `ImpArrayRaw`. The callee takes ownership of its buffers.
- Scalar result: returned by value (`zeroext i1` for `bool`).
- Array result (also any result that may be a scalar at run time, `T[_:_]`, which is a rank-0
  array then): `void` return, and the first parameter is `ptr` to an `ImpArrayRaw` to fill.
- Tuple result: `void` return, and the first parameter is `ptr` to the family's `#[repr(C)]`
  tuple struct from `link_names` (`TupleStruct`, unchanged: a scalar field where every UDF
  returns a scalar there, an `ImpArrayRaw` otherwise; `bool` fields are one byte). The LLVM
  struct type mirrors that layout, so it matches `repr(C)` under the target's data layout.
  Nested tuples (a later feature, Q22) extend this to nested structs.

  `CGRS` generates the matching Rust: `unsafe extern "C" { fn IMP_f(out: *mut ImpArrayRaw,
  arg0: *const ImpArrayRaw, arg1: i32); }`, `let a0 = arg0.into_raw(); let mut out =
  MaybeUninit::uninit(); unsafe { IMP_f(out.as_mut_ptr(), &a0, arg1) }` and
  `ImpArray::from_raw(out.assume_init())`. Until S15, `CGRS` takes `ctx.backend`.

**D5 Value representation.**
- `usize` is the target's pointer-sized integer (`TargetData::ptr_sized_int_type`); the other
  scalars map directly. `bool` is `i1` in registers and `i8` in memory (array elements, the
  tuple struct, thunk out-pointers): store with `zext`, load with `trunc`. This matches Rust's
  `bool` in `ImpArray<bool>`.
- An array value that is not surely a scalar is `%ImpArrayRaw = type { iN len, iN dim, ptr shp,
  ptr data }` by value (it must match `imp_core`'s `#[repr(C)] ImpArrayRaw`). A rank-0 array
  has `dim = 0` and a 1-element `data`; `shp` may be anything (`from_raw` frees it only if
  non-null, so CGL uses `null`).
- A tuple value is an LLVM struct of its element values (as above, `bool` as `i1`).
- Every `VarId` gets an entry-block `alloca`, and O2's `mem2reg` removes them (no hand-built
  phis).
- Boxing and unboxing, as in CGC's first Edge case: where a call's argument or result, a
  fold's neutral, a conditional's branch or a fundef's result differs in "surely a scalar"
  from what is expected, the value is boxed into a rank-0 array (malloc'd: it may escape) or
  unboxed (`data[0]`, rank 0 proven by typing or dispatch tests).

**D6 Runtime (user, Q22) in `imp_core::rt`.** `#[unsafe(no_mangle)] pub extern "C"` functions
that the IR declares and calls:
- `imp_rt_fail(kind: u32, loc: *const u8, loc_len: usize, a: *const usize, a_len: usize,
  b: *const usize, b_len: usize) -> !`: writes one line to stderr, `<loc>: <message>`
  (without `<loc>: ` when `loc_len == 0`), then `std::process::abort()`. `kind` is
  `rt::FailKind as u32`. `a` and `b` are kind-specific numbers or shapes. Kinds and messages
  (a, b): `NoMatchingUdf` ("no UDF of `<name>` accepts these arguments"; the name is passed as
  `loc`), `BoundLength` (lb length, ub length), `BoundRank` (rank), `PartitionLength` (two
  lengths), `FoldSplit` (array shape, neutral shape), `AllocFailed` (bytes), `ShapeOverflow`
  (the shape), `OutOfBounds` (index, shape), `CellShape` (expected shape, cell shape),
  `ReshapeCount` (new shape, old shape).
- `imp_rt_debug_print(header: *const u8, header_len: usize, tuple: bool, n: usize, vals:
  *const ImpRtVal)` with `#[repr(C)] struct ImpRtVal { base: u32, raw: ImpArrayRaw }`. `base`
  is `rt::BaseCode` (`Bool`, `Usize`, ..., `F64`). A scalar is passed as a rank-0 raw whose
  `data` points at a stack slot. It formats the whole entry in a `String` (the Design's format)
  and writes it with one `write_all` on a locked `stderr`.

`imp_lang` depends on `imp_core` (normal dependency) for `FailKind`/`BaseCode` and, in tests,
for the symbols the JIT maps (`ExecutionEngine::add_global_mapping`). Memory stays libc
`malloc`/`calloc`, so `ImpArray::from_raw`'s `free` still matches. Link order: the generated `.rs` always
contains `#[used] static IMP_RT: [*const (); 2] = [imp_core::rt::imp_rt_fail as _,
imp_core::rt::imp_rt_debug_print as _];`. The host's own object then references both, so the
linker keeps them whatever the order of `lib<module>.a` and the `imp_core` rlib. The smoke step
S10 checks this on a real link.

**D7 Allocation.** One IR helper per module, `imp.alloc(count, elem_size, zeroed)`. It
computes `count * elem_size` with `llvm.umul.with.overflow` (overflow: `ShapeOverflow`), calls
`malloc`/`calloc` with at least 1 byte (so 0 is never passed), and on `null` fails with
`AllocFailed`. A shape's element count is a product of extents computed with
`umul.with.overflow` (overflow: `ShapeOverflow`, with the shape).

**D8 Arithmetic (Design, Q10, Q15, Q16, Q19).** `add`/`sub`/`mul` have no `nsw`/`nuw`; `negS` is
`sub 0, x` (`fneg` for floats). `/` and `%`: `sdiv`/`srem` for signed, `udiv`/`urem` for
unsigned, `fdiv`/`frem` for floats, with no guard. Integer to integer: `trunc`, `sext` (signed
source) or `zext`. Integer to float: `sitofp`/`uitofp`. Float to integer:
`llvm.fpto{s,u}i.sat`. Float to float: `fpext`/`fptrunc`. `bool` source: `zext` or `uitofp`.
`@tobool`: `icmp ne 0`, or `fcmp une 0.0` (NaN is `true`). Comparisons: `icmp s*`/`u*`; float
`fcmp olt/ole/ogt/oge/oeq`, and `une` for `!=`. `and`/`or`/`not` on `i1`. `@modSxS`'s `///` doc
in `ast/node/prf.rs` changes to truncation (Q19). `CF` folds only `u32`, so it is unaffected.

**D9 Comprehensions, scalar cells.** CGC's Edge cases list is the specification (partitions
in reverse source order, zero-fill unless one partition without `lb`, per-axis loops for a
static `iv` length, else a flat loop with row-major unravelling, extents clamped to 0, the
`lb`/`ub` length, rank and partition-length checks, `iv < []` running once). The `iv` buffer
(and its shape `[k]`) is an entry-block `alloca` per partition. It is safe because nothing
outlives an iteration except the body's value, which is copied into the result. A static
length 0 gets a 1-element alloca, which removes the C99 `iv__data[0]` problem.

**D10 Non-scalar cells (Design, Q6, Q12, Q13).**
- *Typing* (`TI`): new `rules::meet_type(a, b) -> Option<Type>`. If both have known axes
  (`axes_of`), each axis takes the more precise extent (a constant over a pattern variable over
  `_`; two different constants give `None`; two different pattern variables keep `a`'s; the dropped one is not proven, so its cell is checked
  at run time like any other). If
  only one has known axes, that one wins, otherwise `a`. `array_type` and `tensor_type` use it
  for the cell instead of `join_type`. A `None` is the existing "provably differ" error.
- *Cell shape at run time*: a cell type is **closed** when its normal form has only constant
  extents, pattern-variable extents and segments with a pattern-variable shape. A closed cell's
  shape is computed from those variables, which are always in scope: types name only the
  fundef's `pattern_vars`, whose prelude `Let`s `DCR` keeps (Q28).
- *Literal* `[a, b]`: the shape is `[k] ++ shape(a)`; each element's data is `memcpy`'d. With
  `ctx.checks`, each element whose type is not AKS is compared with element 0's shape
  (`CellShape`).
- *Comprehension*: with a closed cell, the result is allocated up front (frame ++ cell shape).
  Otherwise it is allocated **lazily**: the result's `data` starts `null`, and the first body
  that runs allocates frame ++ its cell's shape (zero-filled by the usual rule). After all
  partitions, if `data` is still `null`, no body ran, and the cell shape comes from the dry run
  (D11). With `ctx.checks`, every cell whose body type is not AKS is compared with the result's
  cell shape (`CellShape`). A closed cell is still checked, because `TI` does not prove
  pattern variables in return types (Q92), so the types may be wrong there; in release builds
  that is UB, as the Design allows. The cell is copied with `llvm.memcpy` at
  `flat(iv) * cell_len`.
- *Fold* with a non-scalar neutral already works through cell views (CGC).

**D11 Dry run (user, Q21): cloned functions.** A dry run emits the first partition's body a
second time, inline, in **dry mode**, with `iv` all zeros of `ub`'s run-time length. It
overwrites the `VarId` slots; their allocas are reused. Only the shape of the body's result is
kept. In dry mode:
- `@selVxA` tests `len(idx) == dim(arr)` and every `idx[d] < shp[d]`. If the test fails, it
  yields a zero of the element type and does not load (a branch, not a `select`).
- `debug_print` emits nothing.
- A call goes to a clone of the callee instead of `.body`:
  - `<link name>.shape` when the call's result is used only for its shape: the call defines the
    dry block's result variable, or the result variable of a `.shape` clone's body, or of a
    `Cond` branch in that position. It returns `{ iN dim, ptr shp }`.
  - `<link name>.dry` otherwise: the same signature as `.body`.
  Both clones are the UDF (or the dispatch wrapper, whose clones call clones) emitted in dry
  mode. They are generated on demand from a worklist and are `internal`, so O2 drops unused
  ones. A `.shape` clone builds its value and returns only the shape. The data stores and the
  selections that feed only them are then dead and O2 removes them, so most out-of-range
  reads disappear. A selection whose value feeds a bound (`j < [x[iv] - 1]`) keeps the
  guarded load.
- Everything else is as normal: nested comprehensions, folds, all aborts and every check
  except the selection's own bounds check (Design, Q18).

- A comprehension inside dry mode that itself needs a dry run does it the same way: dry mode
  is a flag of `FunGen`, a nested dry run stays in dry mode, and clones request further clones
  from the worklist.
- `.shape` of a scalar result returns `{ 0, null }`. A tuple result never needs `.shape`
  (a comprehension body is never a tuple, Q75).

A dry run is skipped when the cell is closed (D10).

**D12 Dispatch wrappers.** As in CGC: `Reached` (moved from `codegen_c.rs` to `cg.rs`) finds
the families called through `Callee::Wrapper`, and each gets an internal function that
evaluates `dispatch_plan` and calls the first matching `.body`. Otherwise it fails with
`NoMatchingUdf`. Unlike C, a wrapper parameter or result is a scalar where every UDF of the
family has a scalar there (the rule `CGRS` uses, moved to `cg.rs` as `scalar_positions`), so
those positions need no boxing.

**D13 debug_print (Design, Q5).** Emitted only when `ctx.debug_print`. The header
`<file>:<line>` is a private global string constant (`ctx.file`, `ctx.line_of(span)`); no
name (Q25). The value is passed as `ImpRtVal`s (one per tuple element). The
runtime prints the type and value.

**D14 Building.** New `pub mod build` in `imp_lang` with `build_module(infile, module_name)`
for `build.rs`. It reads `OUT_DIR`, `PROFILE`, `TARGET` and (until S15) `IMP_BACKEND=c|llvm`
(default `c`), and sets up `Ctx` (D2). It compiles and renders diagnostics with a panic, as
the `build.rs` files do now. The C path runs `cc` (an `imp_lang` dependency until S15). The
LLVM path writes `<module>.ll`, `<module>.rs` and `lib<module>.a` (one member `<module>.o`,
written with the pure-Rust `ar` crate). Both print `cargo:rustc-link-search=native=<OUT_DIR>`,
`cargo:rustc-link-lib=static=<module>`, `cargo:rerun-if-changed=<infile>` and
`cargo:rerun-if-env-changed=IMP_BACKEND`. The seven `build.rs` files become a single call, and
their `cc` build-dependencies go.

**D15 Reuse.** `names.rs` (renamed `link_names`/`LinkNames`, "C names" becomes "link
names"; the mangling is unchanged), `dispatch_plan.rs`, `rules::fold_cells`, CGC's Edge cases
as the specification. CGL never reads CGC's code paths for tuples or non-scalar cells (they
are `todo!`/diagnostics there).

**D16 C side by side (Q2).** Until S15, `Ctx::backend` picks the pipeline tail:
`CGH, CGC, CGRS` or `CGL, OBJ, CGRS`. While an LLVM step is incomplete, a construct it does
not support yet is `todo!("<construct> in CGL (S<n>)")`; only `IMP_BACKEND=llvm`, `--backend
llvm` and the JIT tests reach it.

### `//!` headers (drafts)

```rust
//! # LLVM code generation (`CGL`)
//!
//! Emits the LLVM IR of a module: an exported thunk and an internal body per UDF, a dispatch
//! wrapper per family that some call reaches through `Callee::Wrapper`, and the `.dry` and
//! `.shape` clones that dry runs need. Runtime errors call `imp_rt_fail`, `debug_print` calls
//! `imp_rt_debug_print` (both in `imp_core::rt`); memory comes from libc `malloc`/`calloc`.
//!
//! **Runs:** after `DCR`, before `OBJ`. **Input:** `Program<Typed>`; names from `link_names`.
//! **Output:** the verified module as IR text.
//!
//! ## Examples
//!
//! ```llvm
//! ; fn inc(i32[n] a) -> i32[n]
//! define void @IMP_inc__i32_n(ptr %out, ptr %a) { ... call fastcc @IMP_inc__i32_n.body ... }
//! define internal fastcc %ImpArrayRaw @IMP_inc__i32_n.body(%ImpArrayRaw %a) { ... }
//! ```
//!
//! ## Edge cases
//!
//! - Host ABI: scalars by value (`bool` as `i1 zeroext`), arrays by pointer, an array or
//!   tuple result through an out-pointer as the first parameter (Q24).
//! - Integer arithmetic wraps; `/` and `%` truncate; division by zero is not guarded (UB);
//!   float to integer saturates (Q10, Q15, Q16, Q19).
//! - With `ctx.checks`: selections, cell shapes and `@reshapeVxA` counts are checked; the
//!   bound, fold-split, allocation and overflow checks are always on. Every failure calls
//!   `imp_rt_fail` with the source location where known.
//! - Comprehensions: <the CGC list, plus: non-scalar cells are copied; lazy allocation when
//!   the cell is not closed; the dry run when no body runs>.
//! - Dry mode: out-of-range selections yield zero without a load, `debug_print` is dropped,
//!   calls go to `.shape`/`.dry` clones.
//!
//! ## Implementation
//!
//! `FunGen` emits one function (`.body`, `.dry` or `.shape`) with an alloca per `VarId`;
//! O2 promotes them. A worklist of clone requests drains after the bodies. Wrappers come from
//! `dispatch_plan`. Submodules: `fundef.rs` (Let, Block, Cond, Call, Prf, Const, Tuple, Proj),
//! `tensor.rs`, `fold.rs`, `dispatch.rs`, `rt.rs` (declarations and `imp.alloc`).
//!
//! ## Limitations
//!
//! - Memory is never freed.
//! - A fold over a comprehension builds the comprehension first.
//! - A closed cell shape trusts `TI`'s pattern variables in return types (Q92).
```

```rust
//! # Object emission (`OBJ`)
//!
//! Parses `CGL`'s IR, optimises it with LLVM's `default<O2>` pipeline, and writes a native
//! object for `ctx.target` (the host when `None`), position independent.
//!
//! **Runs:** after `CGL`, before `CGRS`. **Input:** IR text. **Output:** `Object`.
//! (Examples: none. Edge cases: an IR parse failure is a compiler bug and panics with
//! LLVM's message. Limitations: always O2, in both profiles.)
```

Changed headers: `TI` (cells and literal elements are a meet, D10), `CGRS` (ABI D4, until
S15 per backend), `cg.rs` (CGL/OBJ, `Reached`, `scalar_positions`), `names.rs` (link names),
the `RD` line in `lib.rs` (records line starts).

### Test plan

- **JIT harness** (`cg/llvm/test_jit.rs`, `#[cfg(test)]`): `jit(src)` runs the front end
  (`test_util::typed`, extended to take a `Ctx`), `CGL`, the O2 pipeline, and an MCJIT
  `ExecutionEngine` with the `imp_rt_*` symbols mapped. Typed helpers call thunks through the
  D4 ABI with `ImpArray`s. Every CGL step adds JIT tests for what it enables.
- **Abort tests**: `assert_aborts(test_name, expected_stderr_substring)` re-runs the current
  test binary (`std::env::current_exe()`, `--exact <name> --nocapture`, env `IMP_ABORT_CHILD=1`).
  The child runs the call and aborts; the parent asserts on the abort and the stderr line.
- **`imp_core::rt` unit tests**: every `FailKind` message, and every `debug_print` format
  example from the Design (scalar, vector, rank 2 and 3, empty `i32[2,0]`, truncated
  `i32[1000,1000]`, an axis of 7, floats `1.0 0.1 NaN inf -inf`, bool, a tuple).
- **Text checks** (`-b CGL`): the thunk shapes, the dispatch order, and that a clone exists
  only when a dry run needs it.
- **`TI`**: `meet_type` unit tests; the literal `[a, b]` with `i32[2]`/`i32[n]` gives
  `i32[2,2]`; `i32[2,_]`/`i32[_,3]` gives `i32[2,3]`; two constants are an error.
- **Examples**: a new workspace member `examples/cells`, always built with LLVM, is created
  in the smoke step S10 and grows with each step until it holds every Design example (`rows`,
  `pairs`, `whole`, `colsum`, `divmod`, `wrap`, `show`) plus the `sel`/`cat` instances it
  needs. Its `main.rs` asserts the Design's results. Its two error cases (out-of-bounds,
  cell disagreement) are `assert_aborts` JIT tests. `scripts/test.sh` also runs it.
- **Failure paths**: `ShapeOverflow` from the wrapped bound `{ 0 | j < [n - 1] }` with `n = 0`
  (S11), `AllocFailed` from a huge allocation that does not overflow (S9), a dry run that
  aborts (Q18) and a dry run that goes through a dispatch wrapper's clones (S24).
- **Parity (S14)**: `scripts/diff-backends.sh` builds and runs each workspace example under
  `IMP_BACKEND=c` and `=llvm` and diffs stdout and exit status.
- `scripts/snapshot.sh` before and after each step: front-end phases unchanged, except in S17
  (meet).

### Steps

- [ ] S1: Rename `c_names`/`CNames` to `link_names`/`LinkNames` (pure refactor). Files:
  `cg/names.rs`, `cg.rs`, `cg/codegen_{h,c,ffi}.rs`. Done when: tests pass, snapshot unchanged.
- [ ] S2: `Ctx::{checks, file, target, backend, line_starts}`, `Ctx::line_of`, CLI `--checks`,
  `--backend`; `compile` fills `line_starts`. Files: `driver.rs`, `main.rs`, `lib.rs`. Done
  when: tests pass; `line_of` unit test; snapshot unchanged.
- [ ] S3: `imp_core::rt`: `FailKind`, `BaseCode`, `ImpRtVal`, `imp_rt_fail` (a message per
  kind) and a stub `imp_rt_debug_print` that prints the header only. `imp_lang` depends on
  `imp_core`. Files: `imp_core/src/{lib,rt}.rs`, `imp_lang/Cargo.toml`. Done when: message unit
  tests pass.
- [ ] S4: Skeleton: `Phase::{CGL, OBJ}`, `cg/llvm.rs` (empty module with triple, data layout
  and runtime declarations), `cg/object.rs`, `Object`, `Output`/`Native`, the backend switch in
  `compile`, `write_output`. Files: `phase.rs`, `lib.rs`, `driver.rs`, `cg.rs`, `cg/llvm.rs`,
  `cg/object.rs`, `scripts/phases.sh` if needed. Done when: `--backend llvm -b OBJ` on a program
  without UDFs reports an object, a unit test sees the object magic, an unknown triple gives
  the D2 panic, and C is unchanged.
- [ ] S5: `imp_lang::build::build_module` (D14), plus `build_module_llvm` for crates that are
  always LLVM (until S15), and all seven `build.rs` switched to `build_module`; `cc` moved from
  the build-deps into `imp_lang`. Files: `imp_lang/src/build.rs`, `lib.rs`,
  `imp_lang/Cargo.toml`, `examples/*/{build.rs,Cargo.toml}`, `stdlib/{build.rs,Cargo.toml}`.
  Done when: every workspace member builds and runs as before (C).
- [ ] S6: Scalar UDFs, part 1: types (D5), thunks and `.body` (D4) for scalar signatures,
  `Let`, `Const`, `Cond`, a direct `Call`, the JIT harness. Files: `cg/llvm.rs`,
  `cg/llvm/fundef.rs`, `cg/llvm/test_jit.rs`, `test_util.rs`. Done when: JIT tests for
  constants, a conditional and nested calls pass.
- [ ] S7: Scalar UDFs, part 2: every scalar `Prf` (D8), `@modSxS` doc. Files:
  `cg/llvm/fundef.rs`, `ast/node/prf.rs`. Done when: JIT tests pass for `wrap(0) =
  4294967295`, `-7 / 2 = -3`, `-7 % 2 = -1`, `@negS(MIN) = MIN`, the saturating
  float-to-int conversions (NaN, ±inf, out of range), `@tobool(NaN) = true`, and the float
  comparisons with NaN.
- [ ] S8: `CGRS` with the D4 ABI and the `#[used]` runtime reference (D6) under
  `Backend::Llvm`. Files: `cg/codegen_ffi.rs`. Done when: text tests for a scalar, an array, an
  AUD and a tuple result pass, and the C output is unchanged.
- [ ] S9: Arrays: `%ImpArrayRaw`, boxing and unboxing, `imp.alloc` (D7), a literal of scalar
  elements and `[]`, `@dimA`, `@shapeA`, `@selVxA` and `@reshapeVxA` with their `ctx.checks`
  checks, array parameters and results in thunks. Files: `cg/llvm/{fundef,rt}.rs`. Done when:
  JIT tests pass, including the aborts for out-of-bounds selection, reshape count and
  `AllocFailed`.
- [ ] S10: Smoke test of a real host link: `examples/cells` (always LLVM, `build_module_llvm`)
  with `wrap` and a function taking and returning an array, in the workspace and in
  `scripts/test.sh`. Files: `examples/cells/*`, `Cargo.toml`, `scripts/test.sh`. Done when:
  `cargo run -p cells` links (the `imp_rt_*` symbols resolve) and its asserts pass in debug
  and release.
- [ ] S11: Comprehensions with scalar cells (D9). Files: `cg/llvm/tensor.rs`. Done when: JIT
  tests cover per-axis and flat loops, several partitions overwriting, `lb > ub`, `iv < []`, a
  zero extent, the three bound-check aborts and the `ShapeOverflow` abort.
- [ ] S12: Folds (CGC semantics, `FoldSplit`). Files: `cg/llvm/fold.rs`. Done when: JIT tests
  for `sum` over rank 1 to 3, `sumlast`, an empty frame, and the split abort pass.
- [ ] S13: Dispatch wrappers (D12), `Reached` and `scalar_positions` moved to `cg.rs`. Files:
  `cg.rs`, `cg/llvm/dispatch.rs`, `cg/codegen_{c,ffi}.rs`. Done when: JIT tests for a dispatch
  through a wrapper, a fold function through a wrapper, and the `NoMatchingUdf` abort pass.
- [ ] S14: Parity: `scripts/diff-backends.sh`; every workspace example builds and runs with
  `IMP_BACKEND=llvm`. Each difference is triaged with the user and logged in the
  Implementation log: a C bug (logged) or a CGL bug (fixed in this step). Files: the script,
  CGL fixes. Done when: no untriaged difference is left.
- [ ] S15: Delete C: `codegen_{c,h}.rs`, `CGH`, `CGC`, `Backend`/`--backend`, `IMP_BACKEND`,
  `build_module_llvm`, `cc`, `Native`, the C path in `CGRS`, `diff-backends.sh`, and the C-only
  TODO.md items. `run.sh`'s default phase becomes `CGL`; `tests/cli.rs` and the `scripts/` docs
  are updated. Files: as listed. Done when: tests and all examples pass with LLVM only.
- [ ] S16: Docs for the switch: `CLAUDE.md`, `doc/architecture.md`, `cg.rs` and the phase
  headers, `scripts/README.md`, `tutorial/`, and TODO.md rewritten against `CGL` (zero-fill,
  repeated bound checks, fold check; new: Rust-to-LLVM triple mapping). Done when:
  `grep -ri '\bC\b\|codegen_c\|CGC'` finds only intended history.
- [ ] S17: `TI` meet (D10): `rules::meet_type`, used by `array_type` and `tensor_type`; the
  `TI` and `rules` headers. Files: `tc/rules.rs`, `tc/type_infer.rs`. Done when: the meet tests
  in the test plan pass, every example still builds and passes, and every snapshot change is a
  cell or literal type (listed in the Implementation log; existing examples may change).
- [ ] S18: Stdlib partial `sel` with `cat` (Q17); the same instances in `examples/cells`.
  Partial `sel` itself has a scalar body, but `rows`/`whole`/`colsum` have array cells and wait
  for S23. Files: `stdlib/src/stdlib.imp`, `examples/cells/*`. Done when: the stdlib and
  `examples/cells` build, and a JIT test of `sel([1], [[1, 2], [3, 4]]) = [3, 4]` passes.
- [ ] S19: The `debug_print` formatter in `imp_core::rt` (the Design's format, numpy layout,
  truncation, `{:?}` floats, tuples). Files: `imp_core/src/rt.rs` (perhaps `rt/print.rs`).
  Done when: the format tests in the test plan pass.
- [ ] S20: `debug_print` codegen (D13), and a `TI` test that `debug_print` of a tuple is
  accepted. Files: `cg/llvm/fundef.rs`, `tc/type_infer.rs` (test only). Done when: a child test
  captures stderr for a scalar, a matrix and a tuple, and nothing is printed without
  `ctx.debug_print`.
- [ ] S21: Tuples: `Tuple`, `Proj`, tuple results in `.body` and in thunks (D4); `divmod` in
  `examples/cells`. Files: `cg/llvm/fundef.rs`, `examples/cells/*`. Done when: JIT tests for a
  tuple from a `Cond` and `let a, b = f(x)` pass, and `divmod(7, 2)` passes on the host.
- [ ] S22: Non-scalar literal elements (D10); `pairs` in `examples/cells`. Files:
  `cg/llvm/fundef.rs`, `examples/cells/*`. Done when: `pairs(5)` passes, and the cell-shape
  abort for a literal fires under `ctx.checks` and not without it.
- [ ] S23: Non-scalar comprehension cells with a closed cell or lazy allocation (D10). A space
  where no body runs and whose cell is not closed is `todo!` until S24. Files:
  `cg/llvm/tensor.rs`, `examples/cells/*`. Done when: `rows`, `whole` and `colsum` on non-empty
  inputs, the closed empty case `rows(i32[0,3])`, and the cell-shape abort pass.
- [ ] S24: Dry run (D11): dry mode, `.dry`/`.shape` clones, the guarded selection, nested dry
  runs; `show` in `examples/cells`. Files: `cg/llvm/{fundef,tensor}.rs`, `cg/llvm/clone.rs` if
  useful, `examples/cells/*`. Done when: an empty space with an AUD cell gets its shape from a
  dry run (`colsum(i32[0,3]) = [0, 0, 0]` through a rank-polymorphic `sel`), a dry run reading
  an empty array does not crash, a dry run through a dispatch wrapper uses its clones, a dry
  run that aborts (Q18) aborts, a dry-run `debug_print` prints nothing, and `-b CGL` shows clones
  only where needed.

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

### Plan review 2026-12-15

Verdict: revise
Findings (most important first):
1. [gap] S21 and S22 (and S19 "host tests"): their "Done when" tests use `rows` and `colsum`. Both need the partial `sel` instances that S23 enables. The host example `examples/cells` also only arrives in S23. As ordered, S21 and S22 cannot pass. Suggested change: move the stdlib partial `sel`/`cat` part of S23 before S20, or say that the JIT tests define their own `sel`. Either drop "host tests" from S19 or create `examples/cells` earlier.
2. [risk] D6 link order: no LLVM host link happens until S13. That covers `imp_rt_*` resolving from the `imp_core` rlib through `lib<module>.a`, and the D4 thunk ABI against the real `CGRS` output. JIT tests map these symbols by hand, so they do not exercise the link. Suggested change: right after S9, add a smoke step that builds one small example with `IMP_BACKEND=llvm` and runs it. Make the `rustc-link-arg` fallback a concrete decision rather than "if not".
3. [gap] Design `debug_print` tuples: the Design says "`TI` must accept it", but the `TI` header (type_infer.rs:25) says "a tuple operand of anything but `Proj` is an error". No step changes `TI` for this. S18 lists only `fundef.rs`. Suggested change: add the `TI` change, plus a `TI` test, to S18 or S19, or confirm in the plan that `DebugPrint` is already exempt.
4. [gap] Test plan, failure paths: S9 covers out-of-bounds and reshape aborts. No test covers `ShapeOverflow`/`AllocFailed`, for example the Design's wrapped bound `{ .. | j < [n - 1] }` with `n = 0`. No test covers a dry run that aborts (Q18) or a dry run reached through a dispatch wrapper (`.shape`/`.dry` wrapper clones). Suggested change: add these to the "Done when" of S9/S10 and S22.
5. [ambiguity] D11: it is unclear whether `.shape`/`.dry` clones of a function that itself needs a dry run nest correctly, i.e. a dry run inside dry mode. It is also unclear what `.shape` returns for a scalar result (dim 0, null `shp`?). Suggested change: state both.
6. [risk] D2/D14: `Ctx::target` is Cargo's `TARGET`, and that is a Rust triple. Some Rust triples are not valid LLVM triples (e.g. `riscv64gc-*`, `*-apple-darwin` variants). Suggested change: say whether the plan normalises Rust triples to LLVM ones or accepts only targets where the names match, and how a mismatch fails.
7. [ambiguity] D13/Design: `<source name>` is "`_` for an argument that is not a plain name". `ParseDebugPrint.var` is a `Symbol` (debug_print.rs), so that case cannot occur. A copy `let y = x` keeps `x`'s name (vars.rs:25), so `debug_print(y)` may print `x`. Suggested change: decide which name prints (the name the user wrote is easy, because the span has it) and record it.
8. [risk] S14 (delete C) comes before S16–S23: the features the port adds, and the `TI` meet, land with no C fallback. That is acceptable, but S16 ("snapshot changes only in cell types") should say that the literal typing change may alter existing examples. Its "Done when" should also include all examples still passing.
9. [nit] S2: running `snapshot.sh` with `--checks` adds nothing, because no front-end phase reads `checks`. Drop it, or explain why it is there.
10. [nit] D10 says "two different pattern variables keep `a`'s" in the meet. Say that the extent dropped this way is the one checked at run time (Q12), so the implementer does not skip that check.
Questions for the user:
- When an example has `debug_print(y)` after `let y = x`, should the entry show `y` (what was written) or `x` (the name the VarInfo keeps)?
- Should the plan keep building with no C fallback after S14 for the work that goes beyond parity (S16–S23), or should C stay until S23?

Files reviewed: /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md (Summary, Questions, Design, Plan), /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs, /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/debug_print.rs, /home/jordy/Documents/imp-lang/imp_lang/src/ast/vars.rs, /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs.

**Resolution** (2026-12-15):
1. Accepted: the stdlib partial `sel` is now S18, before the cell steps. `examples/cells` is
   created in S10 and grows per step. `rows`/`whole`/`colsum` stay in S23, since their cells are
   arrays.
2. Accepted: new smoke step S10 links a real host. The fallback is now a decision: the
   generated `.rs` always holds a `#[used]` reference to the `imp_rt_*` functions (D6).
3. Rejected: verified before planning that `-b DR` keeps and types `debug_print(t)` for a tuple
   `t`. The `TI` rule is about expression operands, and `debug_print` is a statement. S20 adds a
   `TI` test to pin it, and the Design's wording now says "already accepts".
4. Accepted: `AllocFailed` (S9), `ShapeOverflow` (S11), and a dry run that aborts or goes
   through a wrapper's clones (S24).
5. Accepted: nested dry runs and `.shape` of a scalar result are stated in D11.
6. Accepted: Cargo's `TARGET` is passed unchanged, and an unknown triple panics clearly (D2).
   Mapping Rust triples to LLVM ones is a TODO.md item (S16).
7. Resolved by Q25: no name is printed. The entry is `<file>:<line> <type> = <value>`.
8. Accepted: C is still deleted before the new features (user). S17 now requires every
   example to pass and the snapshot changes to be logged.
9. Accepted: `--checks` dropped from `snapshot.sh`.
10. Accepted: D10 says that the dropped extent is checked at run time.
Steps are renumbered: S1–S24.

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
