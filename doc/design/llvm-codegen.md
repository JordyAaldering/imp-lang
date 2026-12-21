# llvm-codegen

**Stage:** done

> Note: the `let` syntax changed in the while feature (`doc/design/while.md`, Q13, Q14). A tuple
> pattern needs parentheses (`let (a, b) = e;`) and a type comes before the name (`let T y = e;`).
> `let` examples in this historical design may still use the old forms `let a, b = e;` and
> `let y: T = e;`.

> Note: the conversion primitives `@tobool` .. `@tof64` mentioned below were removed by the
> intrinsics feature (`doc/design/intrinsics.md`). Conversions are now intrinsic declarations in
> the stdlib (`tobool` is `x != 0`).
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
- Q26 [answered] (S3 check, finding 1) `NoMatchingUdf` passes the family name as `loc`, so it never reports the call site. Change? (asked in: implement) → Yes: `imp_rt_fail` gets a separate name argument; also make `fail_message` robust to short `a`/`b` slices (user, 2026-12-15). Plan D6, F2.
- Q27 [answered] (S4 check, finding 2) The `TargetMachine` uses the `generic` CPU with no target features. Keep? (asked in: implement) → Yes, like rustc's default; record in D1 (user, 2026-12-15). Plan D1.
- Q28 [answered] (S6, implementer) No plan step covers UDTs (`BaseType::Udt`); CGL hits `todo!`. Add a step before S15, or defer? (asked in: implement) → Remove UDTs from the code entirely for now; reintroduce later with their own design (user, 2026-12-15). Plan F6.
- Q29 [answered] (S7 check, finding 2) Signed `MIN % -1` traps with LLVM `srem`. Undefined, or guarded to 0? (asked in: implement) → Undefined behaviour, like `MIN / -1` (user, 2026-12-15). Extends Q15. Plan F7.
- Q30 [answered] (F7 check, finding 1) Arithmetic primitives on `bool` give silently wrong IR (`add i1` is xor). Reject, or define bool arithmetic? (asked in: implement) → Reject: CGL asserts it as an invariant; `TI` should reject it later (TODO.md) (user, 2026-12-15). Plan F8.
- Q31 [answered] (F9 check) F9 deviations: no `Cond` predicate assert in CGL, and a new `FailKind::AllocOverflow` instead of reusing `ShapeOverflow`. OK? (asked in: implement) → Yes: `TI` already rejects a non-scalar-`bool` predicate, and the new kind gives a truthful message (user, 2026-12-15). Plan D6, F9.
- Q32 [answered] (F10 check, finding 3) Buffer ownership between host and IMP: a returned argument buffer is freed with libc `free` though Rust allocated it, and from S21 `(a, a)` would return one buffer twice. Decide now? (asked in: implement) → Defer: reference counting will come later, so leaks are acceptable for now and need no fix steps. Double frees, freeing with the wrong allocator, and dangling pointers are UB and remain bugs (user, 2026-12-15). TODO.md.
- Q33 [answered] (S12 check, finding 2) A frame whose extent product overflows while the cell length is 0 wraps silently, but the Design says an overflowing shape aborts. Check it? (asked in: implement) → Yes: compute the product with `umul.with.overflow` and fail with `ShapeOverflow` (user, 2026-12-15). Plan F11.
- Q34 [answered] (S14, implementer) Confirm the S14 triage: (1) `basics` does not build with `IMP_BACKEND=llvm` in the debug profile, because it uses `debug_print` (a `todo!` until S20); in release it matches C. Accept "every example builds with LLVM" in release only until S20? (2) `matmul` (debug) is C exit 139 (segfault) vs LLVM exit 134 (out-of-bounds abort at `matmul.imp:41`); in release both segfault. Cause: the known `ATP` segment-binding bug (TODO.md), not a backend bug; CGL's abort is the Q11 check. No CGL fix? (asked in: implement) → (1) Yes: basics is compared in release only until S20, then fully in debug. (2) Agreed: ATP bug, not a backend difference; no CGL fix.
- Q35 [answered] (F15 check, finding 1) The basics debug reference holds C's placeholder `debug_print` lines on stdout, which LLVM sends to stderr (Q5). Keep them and compare with an exception in S20, or drop them? (asked in: implement) → Drop them: the file holds only the expected LLVM stdout, and S20 is an exact match (F16).
- Q36 [answered] (S15, implementer) After S15, `basics` always builds with LLVM, and in the debug profile (which `scripts/test.sh` uses via `cargo run -p basics`) it hits `todo!("debug_print in CGL (S20)")` at `basics.imp:65`, so S15's "Done when" (all examples pass) cannot hold. Options: (a) move S15 after S20; (b) until S20, CGL skips `Stmt::DebugPrint` (as if `--debug-print` were off) instead of `todo!`; (c) until S20, `test.sh` runs `basics` with `--release`; (d) comment out the `debug_print` in `basics.imp` until S20. Implementer's preference: (b), the smallest change, and it keeps `test.sh` and the debug checks of `basics` running. (asked in: implement) → (b), decided by fixer: until S20, CGL treats `Stmt::DebugPrint` as a no-op even with `ctx.debug_print` (replaces both arms in `block`, doc comments reworded). S20 replaces this placeholder; its stderr child test cannot pass while the no-op remains. (c) would drop debug checks on `basics`, (d) hides the gap in a test program, (a) restructures the plan.
- Q37 [answered] (S18, implementer) The stdlib already holds partial `sel` and `cat` for every base type (user's minijinja commits), and it builds. The same `i32` instances in `examples/cells` also build. But S18's JIT test `sel([1], [[1, 2], [3, 4]]) = [3, 4]` cannot pass: the known `ATP` segment-binding bug (TODO.md, also the cause of the `matmul` abort, Q34) binds `oshp = @shapeA(arr)`, `i = @dimA(arr)` and `ishp = @shapeA(arr)` in `sel(usize[o] idx, i32[o:oshp,i:ishp] arr)` (`-b DCR`). So `cat(idx, iv)` is one index too long, and the cells host run aborts with "src/cells.imp:18: index [1, 0, 0] out of bounds for shape [2, 2]". The `usize idx` instance has the same problem. This is a front-end (`ATP`) bug, not a `CGL` bug, and the fix is outside this feature's files. It also blocks S23 (`rows`, `colsum`) and S24 (rank-polymorphic `sel`). Options: (a) fix the `ATP` segment binding first, as its own feature or `/quick`, then finish S18 unchanged; (b) finish S18 with the build only, add the JIT test as `#[ignore]` (like the old `sumlast_on_2x2x3`) pointing at TODO.md, and keep the cells host asserts out until `ATP` is fixed; (c) for now, give `examples/cells` rank-2 instances without segments (`sel(usize[1] idx, i32[m,n] arr) -> i32[n]`), which are enough for `rows` but not for S24's rank-polymorphic `colsum`. Implementer's preference: (a), since S23 and S24 depend on it too.  → (a): pause llvm-codegen at S18 and fix `ATP` segment binding as a separate full-track feature (design, then refine). The fixer found that a correct fix needs rank arithmetic (`i = dim(arr) - o`), a take/drop of the shape, and the defining-occurrence rule (glossary, *proposed*), with `CTP` rejecting ambiguous patterns, so it is language-level and too big for `/quick`. Then finish S18, S23 and S24 unchanged. The cells `cat`/`sel` instances the implementer added stay. S19–S22 need no segments and may run before S18 if the user agrees to reorder. (decided by user, options from fixer) (asked in: implement)
- Q38 [answered] (S19 check, finding 2) S19 deviations: (1) the fields of `ImpArrayRaw` in `imp_core/src/array.rs` (not in the Plan's files) are `pub(crate)` so `rt` can read a raw value; (2) a multi-line array inside a tuple is indented from its own start column, so its rows sit under its own brackets; (3) an array with no elements prints every level on one line, e.g. `i32[2,1,0]` prints `[[[]], [[]]]`. OK? (asked in: implement) → Yes, all three accepted (user, 2026-12-16). Long empty axes are truncated in F20.
- Q39 [answered] (S20, implementer) S20's "Done when" asks for a stderr child test of a tuple, but CGL cannot hold a tuple until S21: `FunGen::new` makes a slot for every variable and `value_type` of a tuple is `todo!(S21)`, so any function with a tuple variable panics before reaching `debug_print`. S20 implements the tuple path as D5 describes it (one `ImpRtVal` per element extracted from the LLVM struct, `tuple = true`), but it is unreachable and untested. Proposal: move the tuple child test (`debug_print` of `(x, y)` with a scalar and an array) to S21's "Done when", and tick S20 with the scalar, bool and matrix tests. Alternatively, S20 leaves tuples as `todo!(S21)` and S21 writes that path. (asked in: implement) → (a), decided by fixer: the tuple path stays in S20's `debug_print` (D13 covers it); its stderr child test moves to S21, the first step where a tuple value can exist in CGL. Option (b) would split one D13 function across two steps for no gain.
- Q40 [answered] (S21, implementer) A family with tuple results called through a dispatch wrapper (`Callee::Wrapper`, e.g. two overloads of a tuple-returning function and a call that dispatch cannot resolve statically) still hits `todo!("tuples in CGL (S21)")` in `cg/llvm/dispatch.rs` (`declare_wrapper`, `emit_wrapper`), which S21's files do not include. Add a fix step that gives a wrapper a tuple result (the struct of its family's fields, `scalar_positions` per element) and replaces the stale `S21` label, or record it as a known limitation for a later step? (asked in: implement) → Fix step F22 (fixer): the Summary names tuples as a limitation this port lifts, so a limitation note falls short. `Wrapper` gets `ret: ValueType` (tuple: the family's `TupleStruct` fields in register form); `emit_wrapper` and `call_wrapper` use `represent_as`; D12 gains one line for tuple results.
- Q41 [answered] (S21, implementer) Q32 foresaw it: `(a, a)` as a result now stores one `%ImpArrayRaw` in two fields of the tuple struct, so the host's two `ImpArray::from_raw` free one buffer twice (UB, which Q32 keeps a bug). Fix it now (copy an array element of a returned tuple that repeats an earlier one, or copy every array element in the thunk), or defer to reference counting with a TODO.md entry? (asked in: implement) → Defer, settled by Q32 (fixer). TODO.md (Memory) already lists it. Add a limitation line to the `//!` header of `cg/llvm/fundef.rs`. A copy-on-alias fix is possible if Q32 is reopened: compare the `data` pointers at run time in `store_tuple`, since aliasing cannot be seen from `VarId`s.
- Q42 [answered] (S23 check, finding 1) S23 deviation (1): whether a body runs is known only at run time, so a space where no body runs and whose cell is not closed cannot be a compile-time `todo!`. Make it a run-time abort until S24? (asked in: implement) → Yes, a run-time abort until the dry run (S24), but through `imp_rt_fail` (one `<file>:<line>` line, Design "Runtime errors") rather than `llvm.trap`. F28 adds the kind `NoCellShape` for it (D6).
- Q43 [answered] (S23 check, finding 1) S23 deviation (3): a closed cell's element count is overflow-checked even when the frame is empty, so an empty frame with a closed cell whose count overflows aborts with `ShapeOverflow` although no cell is built. Keep? (asked in: implement) → Yes: the result's shape is frame ++ cell, and its element count is overflow-checked like any shape (F28).
- Q44 [answered] (S24 check, finding 1) S24 deviation (1): S24 also changed files outside its list: `dispatch.rs` (wrapper clones), `fold.rs` (the new `shape` argument of `call_callee`), `cg/llvm.rs` (draining the clone worklist) and `imp_core/src/rt.rs` (dropping `NoCellShape`, which D6 and Q42 limit to before S24). OK? (asked in: implement) → Yes, all four follow from D11 and Q42 (user, 2026-12-17, approving F30).
- Q45 [answered] (S24 check, finding 1) S24 deviation (2): a variable is in shape position (its call goes to a `.shape` clone) only if the block's last statement defines it and it is not surely a scalar, so no other statement reads the placeholder raw with a null `data` that a `.shape` call leaves. OK? (asked in: implement) → Yes (user, 2026-12-17, approving F30).
- Q46 [answered] (S24 check, finding 1) S24 deviation (3): a dry run's result is allocated zero-filled, since its frame may be non-empty with no partition covering it. OK? (asked in: implement) → Yes (user, 2026-12-17, approving F30).
- Q47 [answered] (S24 check, finding 1) S24 deviation (4): `examples/cells`'s `colsum(i32[m,n])` has the closed cell `i32[n]`, so `colsum(i32[0,3])` needs no dry run there; S24 tested the dry run through the rank-polymorphic `sel` with the JIT test `sums` instead. Accept the substitution? (asked in: implement) → No: F30 makes `colsum` rank-polymorphic (`i32[m,d:shp]`, cell not closed) in `examples/cells` and in the Design's examples, so its host assert `colsum(i32[0,3]) = [0, 0, 0]` runs a dry run through the FFI wrapper (user, 2026-12-17, approving F30).
- Q48 [answered] (F30 check, finding 1) F30 deviation (1): the Plan said to copy the cell when it would alias `iv` in the `iv < []` path; F30 instead allocates `iv`'s `shp`/`data` with `imp.alloc` whenever the body's value is a non-scalar `usize` array. A copy keyed on the result being `iv` misses aliasing through a call (`id(iv)`) or a `Cond`; keying on the type covers both. Cost: two small leaked allocations for `usize` bodies that never alias `iv`, acceptable under Q32. OK? (asked in: implement) → Yes (user, 2026-12-17).
- Q49 [answered] (F30 check, finding 1) F30 deviation (2): the Plan said to add a rank-polymorphic `colsum`; F30 replaced the rank-2 `colsum` in `examples/cells` instead, since with both overloads dispatch may pick the rank-2 one for `i32[0,3]`, which needs no dry run. The rank-2 `colsum` stays in the JIT tests. OK? (asked in: implement) → Yes (user, 2026-12-17).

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
- Integer `/` and `%` by zero, signed `MIN / -1` and signed `MIN % -1` are undefined (Q15,
  Q29): no check, and the whole program's behaviour is undefined, as `@modSxS` already
  documents.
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
  array prints `[]` at the first zero axis (`i32[2,0]` prints `[[], []]`), with every level on
  one line, and each of its axes longer than 6 shows its first and last 3 entries around `...`
  whatever the element count (`i32[7,0]` prints `[[], [], [], ..., [], [], []]`).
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
different constants are a `TI` error). If the length of `ub` is unknown, the result is `T[_:_]`.
The cell's rank is known when any body's rank is (the known rank wins, D10); a cell of unknown
rank stays a segment after the frame axes (`i32[_,d:s]`), not `T[_:_]`. A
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
- `@reshapeVxA` copies its data rather than sharing it, until reference counting exists (Q32).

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

fn colsum(i32[m,d:shp] a) -> i32[d:shp] {
    fold({ 0i32 | _ < shp }, +, { a[iv] | iv < [m] })   // non-scalar body, TODO.md entry lifted
}
// colsum([[1, 2, 3], [4, 5, 6]]) = [5, 7, 9]
// colsum(i32[0,3]) = [0, 0, 0]       (no body runs: the cell shape comes from a dry run)

fn divmod(u32 a, u32 b) -> (u32, u32) {
    let q = @divSxS(a, b);
    (q, @subSxS(a, @mulSxS(q, b)))
}
// host: divmod(7, 2) == Ok((3u32, 1u32))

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
  The `TargetMachine` uses the `generic` CPU with no target features, like rustc's default,
  so objects stay portable (user, Q27, after the S4 check).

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
  has `dim = 0` and a 1-element `data`; `shp` is null or a `malloc`ed buffer (`from_raw` frees
  every non-null buffer, also an empty one), and CGL uses `null`.
- A tuple value is an LLVM struct of its element values (as above, `bool` as `i1`).
- Every `VarId` gets an entry-block `alloca`, and O2's `mem2reg` removes them (no hand-built
  phis).
- Boxing and unboxing, as in CGC's first Edge case: where a call's argument or result, a
  fold's neutral, a conditional's branch or a fundef's result differs in "surely a scalar"
  from what is expected, the value is boxed into a rank-0 array (malloc'd: it may escape) or
  unboxed (`data[0]`, rank 0 proven by typing or dispatch tests).

**D6 Runtime (user, Q22) in `imp_core::rt`.** `#[unsafe(no_mangle)] pub extern "C"` functions
that the IR declares and calls:
- `imp_rt_fail(kind: u32, loc: *const u8, loc_len: usize, name: *const u8, name_len: usize,
  a: *const usize, a_len: usize, b: *const usize, b_len: usize) -> !`: writes one line to
  stderr, `<loc>: <message>` (without `<loc>: ` when `loc_len == 0`), then
  `std::process::abort()`. `kind` is `rt::FailKind as u32`. `name` is used only by
  `NoMatchingUdf` (the family's name, Q26); other kinds pass it empty. `a` and `b` are
  kind-specific numbers or shapes; a missing number (a too-short slice) prints as `?`. Kinds
  and messages (a, b): `NoMatchingUdf` ("no UDF of `<name>` accepts these arguments"; `loc` is
  the call site), `BoundLength` (lb length, ub length), `BoundRank` (rank), `PartitionLength` (two
  lengths), `FoldSplit` (array shape, neutral shape), `AllocFailed` (bytes), `ShapeOverflow`
  (the shape), `OutOfBounds` (index, shape), `CellShape` (expected shape, cell shape),
  `ReshapeCount` (new shape, old shape), `AllocOverflow` (`[count, element size]`),
  and, from F28 until S24 replaced it with the dry run, `NoCellShape` (Q42).
- `imp_rt_debug_print(header: *const u8, header_len: usize, tuple: bool, n: usize, vals:
  *const ImpRtVal)` with `#[repr(C)] struct ImpRtVal { base: u32, raw: ImpArrayRaw }`. `base`
  is `rt::BaseCode` (`Bool`, `Usize`, ..., `F64`). A scalar is passed as a rank-0 raw whose
  `data` points at a stack slot. It formats the whole entry in a `String` (the Design's format)
  and writes it with one `write_all` on a locked `stderr`.

`imp_lang` depends on `imp_core` (normal dependency) for `FailKind`/`BaseCode` and, in tests,
for the symbols the JIT maps (`ExecutionEngine::add_global_mapping`). Memory stays libc
`malloc`/`calloc`, so `ImpArray::from_raw`'s `free` still matches. Link order: the generated `.rs` always
contains `#[used] static mut IMP_RT: [*const (); 2] = [imp_core::rt::imp_rt_fail as _,
imp_core::rt::imp_rt_debug_print as _];`, a `static mut` because `*const ()` is not `Sync`
(the static is never read). The host's own object then references both, so the
linker keeps them whatever the order of `lib<module>.a` and the `imp_core` rlib. The smoke step
S10 checks this on a real link.

**D7 Allocation.** One IR helper per module, `imp.alloc(count, elem_size, zeroed)`. It
computes `count * elem_size` with `llvm.umul.with.overflow` (overflow: `AllocOverflow`), calls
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
- *Literal* `[a, b]`: the shape is `[k] ++ shape(a)`; each element's data is `memcpy`'d. The
  element count `k * len(a)` is overflow-checked (`ShapeOverflow`). With `ctx.checks`, each
  later element is compared with element 0's shape (`CellShape`), unless both element 0 and
  that element are AKS.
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
those positions need no boxing. An argument at such a position that is not surely a scalar is
checked at the call site: if its rank is not 0, the call fails with `NoMatchingUdf` (family
name and call site, as in the wrapper) before unboxing it. The wrapper does not know its call
site, so every caller passes its `<file>:<line>` as two trailing parameters (a `ptr` and its
`usize` length). A tuple result is a struct whose elements follow the same per-position scalar
rule, like the fields of the family's tuple struct.

**D13 debug_print (Design, Q5).** `LOWER` drops the statement when `ctx.debug_print` is off,
so `CGL` never sees it then and does not check the flag itself. The header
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
their `cc` build-dependencies go (also in `nbody` and `perlin`, which list `cc` but have no
`build.rs`). The archive has no symbol index, because `ar` does not write one; lld and GNU
`ld` both link it, and S10 tests the real link. The C path calls `cc` with
`cargo_metadata(false)`, so the link lines are printed once; this also drops `cc`'s
`rerun-if-env-changed` lines (`CC`, `CFLAGS`, ...) until S15.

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

- **JIT harness** (`cg/llvm/test_jit.rs`, `#[cfg(test)]`): `jit(src)` runs the real
  pipeline to `CGL` (so `CF` and `DCR` run as in a build) through
  `test_util::run_to_with(src, phase, ctx)`, then the O2 pipeline, and an MCJIT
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

- [x] S1: Rename `c_names`/`CNames` to `link_names`/`LinkNames` (pure refactor). Files:
  `cg/names.rs`, `cg.rs`, `cg/codegen_{h,c,ffi}.rs`. Done when: tests pass, snapshot unchanged.
- [x] S2: `Ctx::{checks, file, target, backend, line_starts}`, `Ctx::line_of`, CLI `--checks`,
  `--backend`; `compile` fills `line_starts`. Files: `driver.rs`, `main.rs`, `lib.rs`. Done
  when: tests pass; `line_of` unit test; snapshot unchanged.
- [x] F1: Doc fixes from the S2 check: `doc/architecture.md` (around line 56) names the new
  `Ctx` fields and D2's rule that `compile` is the only writer (it fills `line_starts`) and
  phases only read; the `Ctx` doc comment in `driver.rs` covers the source data (`file`,
  `line_starts`) and `target`, not only CLI options. Files: `doc/architecture.md`,
  `driver.rs`. Done when: tests pass.
- [x] S3: `imp_core::rt`: `FailKind`, `BaseCode`, `ImpRtVal`, `imp_rt_fail` (a message per
  kind) and a stub `imp_rt_debug_print` that prints the header only. `imp_lang` depends on
  `imp_core`. Files: `imp_core/src/{lib,rt}.rs`, `imp_lang/Cargo.toml`. Done when: message unit
  tests pass.
- [x] F2: Fixes from the S3 check (Q26). `imp_rt_fail` gets separate `name: *const u8,
  name_len: usize` parameters (after `loc`), used only by `NoMatchingUdf`, so that kind also
  gets the `<loc>: ` prefix with the call site; other kinds pass an empty name. Update D6 to
  match. `fail_message` reads `a`/`b` with `.first()` and a fallback (e.g. `?` or the whole
  shape) so a short slice from a codegen bug still prints a line instead of panicking.
  Files: `imp_core/src/rt.rs`, this doc (D6). Done when: message unit tests (incl.
  `NoMatchingUdf` with a loc, and a short slice) pass.
- [x] S4: Skeleton: `Phase::{CGL, OBJ}`, `cg/llvm.rs` (empty module with triple, data layout
  and runtime declarations), `cg/object.rs`, `Object`, `Output`/`Native`, the backend switch in
  `compile`, `write_output`. Files: `phase.rs`, `lib.rs`, `driver.rs`, `cg.rs`, `cg/llvm.rs`,
  `cg/object.rs`, `scripts/phases.sh` if needed. Done when: `--backend llvm -b OBJ` on a program
  without UDFs reports an object, a unit test sees the object magic, an unknown triple gives
  the D2 panic, and C is unchanged.
- [x] F3: Fixes from the S4 check. (1) `main.rs`: a `-b` on `CGL`/`OBJ` selects the LLVM
  backend when `--backend` is not given (and `CGH`/`CGC` the C backend); an explicit
  `--backend` that does not run the `-b` phase is a CLI error, so a breakpoint never silently
  prints nothing. Then `scripts/run.sh <f> cgl` and the snapshot cover CGL/OBJ. (2)
  `doc/architecture.md`: the pipeline diagram (line 13) and line 198, and
  `scripts/README.md:31`, mention the LLVM tail (`CGL, OBJ`) next to the C one. (3)
  `cg/llvm.rs`: `!p.fundefs.is_empty()`. Files: `main.rs`, `doc/architecture.md`,
  `scripts/README.md`, `cg/llvm.rs`. Done when: tests pass; `scripts/run.sh` on an
  example without UDFs prints IR for `cgl`; `--backend c -b cgl` is rejected.
- [x] S5: `imp_lang::build::build_module` (D14), plus `build_module_llvm` for crates that are
  always LLVM (until S15), and all seven `build.rs` switched to `build_module`; `cc` moved from
  the build-deps into `imp_lang`. Files: `imp_lang/src/build.rs`, `lib.rs`,
  `imp_lang/Cargo.toml`, `examples/*/{build.rs,Cargo.toml}`, `stdlib/{build.rs,Cargo.toml}`.
  Done when: every workspace member builds and runs as before (C).
- [x] F4: Doc fixes from the S5 check, no code. (1) Implementation log: move the S5 entry
  below the end of the F3 entry (F3's `IndexVec::is_empty` deviation paragraph currently
  follows S5). (2) D14: one sentence each that the archive has no symbol index (lld and GNU
  ld link it; S10 tests the real link) and that the C path's `cargo_metadata(false)` also
  drops `cc`'s `rerun-if-env-changed` lines until S15 (user-approved, with dropping `cc`
  from `nbody`/`perlin`). (3) `TODO.md:148`: `examples/matmul` now builds but segfaults in
  the generated C (`IMP_sel__usize_0__usize_n_i0_ishp`, via `reverse`/`transpose`), also at
  HEAD. Files: this doc, `TODO.md`. Done when: the log reads in order; tests pass.
- [x] S6: Scalar UDFs, part 1: types (D5), thunks and `.body` (D4) for scalar signatures,
  `Let`, `Const`, `Cond`, a direct `Call`, the JIT harness. Files: `cg/llvm.rs`,
  `cg/llvm/fundef.rs`, `cg/llvm/test_jit.rs`, `test_util.rs`. Done when: JIT tests for
  constants, a conditional and nested calls pass.
- [x] F5: Fixes from the S6 check. (1) Amend the Test plan line: the JIT harness runs the real
  pipeline to `CGL` through `test_util::run_to_with(src, phase, ctx)` (user-approved). (2)
  Delete the now-unused `IndexVec::is_empty`. (3) JIT test for a `Cond` nested in a branch,
  e.g. `if c { if d { a } else { 1i32 } } else { 2i32 }`, all four input combinations. (4)
  JIT tests for negative `i32`/`i64` constants (an `i64` that needs all 64 bits). Files: this
  doc, `common/index_vec.rs`, `cg/llvm/fundef.rs`. Done when: tests pass; no new warnings.
- [x] F6: Remove UDTs from the code for now (Q28). Delete `BaseType::Udt` and every use:
  `parse_basetype` (an identifier in base-type position becomes the ordinary "expected a base
  type" parse error), the `ToX` check and its test in `tc/rules.rs` (and the `//!` line about
  UDT operands), `common/ty.rs` (display arms, `udt_displays_its_name`), the `todo!` in
  `cg/llvm/fundef.rs`. Remove the UDT entry from `doc/glossary.md` (and the "Not to be
  confused with **UDT**" remark) and add a TODO.md item to reintroduce UDTs with a design.
  Files: those named. Done when: `grep -ri udt imp_lang/src` finds nothing; tests pass;
  snapshot unchanged apart from programs that used a UDT (none expected).
- [x] S7: Scalar UDFs, part 2: every scalar `Prf` (D8), `@modSxS` doc. Files:
  `cg/llvm/fundef.rs`, `ast/node/prf.rs`. Done when: JIT tests pass for `wrap(0) =
  4294967295`, `-7 / 2 = -3`, `-7 % 2 = -1`, `@negS(MIN) = MIN`, the saturating
  float-to-int conversions (NaN, ±inf, out of range), `@tobool(NaN) = true`, and the float
  comparisons with NaN.
- [x] F7: Fixes from the S7 and F6 checks. (1) `cg/llvm/fundef.rs` `prf`: assert as an
  invariant (compiler panic) that a binary primitive's operands have the same base type and
  that `@andSxS`/`@orSxS`/`@notS` operands are `bool`; correct the S7 log claim that these
  fail `Module::verify`; TODO.md item for `TI` to check both (and extend the `tc/rules.rs`
  Limitations to and/or/not). (2) Q29: signed `MIN % -1` is undefined like `MIN / -1`; add
  it to the Design's Arithmetic list. (3) `ast/node/prf.rs`: the truncation rule and the
  UB cases (division by zero, `MIN / -1`, `MIN % -1`) go on `@divSxS`; `@modSxS` refers to
  it. (4) TODO.md (or the S14 plan entry): the C backend's `%` is floored
  (`codegen_c.rs:532`, `modulo_is_floored`), so S14 parity differs on negative signed `%`
  by design. (5) JIT tests: `@tousize` of a float (saturating), `usize`→`f32`, and the
  same-width casts `u64`↔`usize`, `i32`↔`u32`. (6) From the F6 check: drop the stale
  "user-defined base type" sentence in `scp/parser.rs:88`; add the error case
  `fn f(boolean b) -> i32 { b }` → "expected a base type, found Identifier(\"boolean\")" to
  `parse.rs`. Files: those named, this doc, TODO.md. Done when: tests pass; `@andSxS(i32, i32)`
  panics in CGL with the invariant message.
- [x] S8: `CGRS` with the D4 ABI and the `#[used]` runtime reference (D6) under
  `Backend::Llvm`. Files: `cg/codegen_ffi.rs`. Done when: text tests for a scalar, an array, an
  AUD and a tuple result pass, and the C output is unchanged.
- [x] F8: Fixes from the F7 and S8 checks. (1) Q30: `cg/llvm/fundef.rs` `check_operands`
  also rejects `bool` operands for `@addSxS`/`@subSxS`/`@mulSxS`/`@divSxS`/`@modSxS`/`@negS`
  (invariant panic); widen the TODO.md item for `TI` and the `tc/rules.rs` Limitations line
  to cover them. (2) `fundef.rs` docs: `arith` lists `MIN % -1` as undefined (Q29);
  `check_operands` says a violation gives "wrong IR or a verifier failure". (3)
  `parse.rs:40` `//!` example: `myty[_]` becomes `i32[_]`. (4) D6 and any Plan/Test plan text:
  `#[used] static mut IMP_RT`, because `*const ()` is not `Sync` (the static is never
  read). Files: those named, this doc, TODO.md. Done when: tests pass; `@addSxS(bool, bool)`
  panics in CGL with the invariant message.
- [x] S9: Arrays: `%ImpArrayRaw`, boxing and unboxing, `imp.alloc` (D7), a literal of scalar
  elements and `[]`, `@dimA`, `@shapeA`, `@selVxA` and `@reshapeVxA` with their `ctx.checks`
  checks, array parameters and results in thunks. Files: `cg/llvm/{fundef,rt}.rs`. Done when:
  JIT tests pass, including the aborts for out-of-bounds selection, reshape count and
  `AllocFailed`.
- [x] F9: Fixes from the S9 and F8 checks. (1) `cg/llvm/fundef.rs` `check_operands`: assert
  that every scalar-primitive operand is surely a scalar ("invariant violated: `<prf>` takes
  scalar operands"), and the same for a `Cond` predicate; should_panic tests (e.g.
  `@addSxS(i32[d:s] a, i32 x)`); extend the TODO.md item and `tc/rules.rs` Limitations. (2)
  `fundef.rs` `//!`: only an *array* primitive's operands are boxed/unboxed. (3)
  `cg/llvm/rt.rs` `define_alloc`: an overflowing byte count no longer reports a fake shape;
  pass `[count, elem_size]` with its own message ("allocation of <count> elements of <size>
  bytes overflows usize") in `imp_core::rt`. (4) `tc/rules.rs:52`: reshape counts are
  checked by CGL under `--checks`. (5) `imp_core`: `ImpArray::into_raw` passes a null `data`
  for an empty `Vec` and `from_raw` does not free a null/empty buffer (TODO.md item
  removed), with a unit test round-tripping an empty array. (6) From F8: in `tc/rules.rs`
  Limitations and TODO.md, drop "other" and note that `TI` rejects a `bool` first operand of
  `@modSxS`, so only the second gets through. (7) `cargo fmt` on `fundef.rs`. Files: those
  named, `imp_core/src/{lib,rt}.rs`, TODO.md, this doc. Done when: tests pass; `cargo fmt
  --check` is clean for the touched files.
- [x] S10: Smoke test of a real host link: `examples/cells` (always LLVM, `build_module_llvm`)
  with `wrap` and a function taking and returning an array, in the workspace and in
  `scripts/test.sh`. Files: `examples/cells/*`, `Cargo.toml`, `scripts/test.sh`. Done when:
  `cargo run -p cells` links (the `imp_rt_*` symbols resolve) and its asserts pass in debug
  and release.
- [x] F10: Fixes from the F9 and S10 checks. (1) `imp_core` `from_raw`: free any non-null
  buffer, also of length 0 (only `into_raw` passes null, and `imp.alloc`'s `malloc(1)` must
  be freed); test that a boxed scalar and `[]` from IMP are freed (no leak). (2)
  `cg/llvm.rs` `//!`: the invariant bullet names all four `check_operands` panics (or points
  to it). (3) `fundef.rs`: a should_panic test with the array as the *second* operand
  (`@addSxS(x, a)`); fix the `conversion_of_an_array_panics` doc. (4) Q31 answered entries
  for F9's deviations (no `Cond` assert because `TI` rejects it; new `AllocOverflow` kind).
  (5) `scripts/test.sh:17` comment: errors arrive as a `build.rs` panic, or as `cc` warnings
  for C. (6) `examples/cells/src/cells.imp` header: a smoke test now, grows into the
  Design's examples. (7) `examples/README.md` lists `cells`. Agents: put probe programs in
  the scratchpad, not the repo root. Files: those named, TODO.md if needed, this doc. Done
  when: tests pass.
- [x] S11: Comprehensions with scalar cells (D9). Files: `cg/llvm/tensor.rs`. Done when: JIT
  tests cover per-axis and flat loops, several partitions overwriting, `lb > ub`, `iv < []`, a
  zero extent, the three bound-check aborts and the `ShapeOverflow` abort.
- [x] S12: Folds (CGC semantics, `FoldSplit`). Files: `cg/llvm/fold.rs`. Done when: JIT tests
  for `sum` over rank 1 to 3, `sumlast`, an empty frame, and the split abort pass.
- [x] F11: Fixes from the S12 check. (1) A non-scalar fold cell is a view into the array's
  buffers; copy its shape and data so a cell that escapes (as the accumulator, and from there
  to the host) never makes the host free an interior pointer. Copying every view cell is
  acceptable. (2) Q33: `extent_product` uses `umul.with.overflow` and fails with `ShapeOverflow`;
  fix its doc comment. (3) Correct the S12 log, and add JIT tests for a fold with a fixed
  argument (`fold(0i32, mad(k, _, _, m), a)`) and a fold over `bool` elements. Files:
  `cg/llvm/fold.rs`. Done when: a JIT test where the fold function returns its cell
  (`second`/`last` from the S12 check) runs and drops the result without a crash, a JIT test
  for the overflow abort passes, and the two new tests pass.
- [x] F12: Fixes from the F11 check. (1) `@reshapeVxA` (`fundef.rs`) shares `arr`'s data buffer
  with its result, so both can reach a free (Q32: a double free is a bug). First reproduce it
  with a JIT test where the argument and the result are both freed; then copy the data, or show
  in the doc comment why the case cannot arise. (2) `sum_of_rows` doc in `fold.rs`: the cells
  are rows, not views. (3) Merge `extent_product` (`fold.rs`) and `shape_count` (`tensor.rs`)
  into one helper, so the two overflow checks cannot drift apart. Files: `cg/llvm/fundef.rs`,
  `cg/llvm/fold.rs`, `cg/llvm/tensor.rs`. Done when: the reshape JIT test runs and drops both
  arrays without a crash, and the existing overflow tests still pass.
- [x] F13: Fixes from the F12 check. (1) Design, Performance model: one line saying that
  `@reshapeVxA` copies its data until reference counting exists (Q32); in `TODO.md`'s refcount
  item, note that this copy can be dropped once refcounting exists. (2) `reshape` doc in
  `fundef.rs`: one sentence on why it has its own product loop rather than `extent_product`
  (it saturates rather than failing). (3) A `copy_elems(dst, src, count, base)` helper next to
  `copy_usizes` in `fundef.rs`, used by both the alloc+memcpy in `fold.rs` and the one in
  `reshape`. Files: `doc/design/llvm-codegen.md`, `TODO.md`, `cg/llvm/fundef.rs`,
  `cg/llvm/fold.rs`. Done when: both copies go through `copy_elems` and `scripts/test.sh` passes.
- [x] S13: Dispatch wrappers (D12), `Reached` and `scalar_positions` moved to `cg.rs`. Files:
  `cg.rs`, `cg/llvm/dispatch.rs`, `cg/codegen_{c,ffi}.rs`. Done when: JIT tests for a dispatch
  through a wrapper, a fold function through a wrapper, a fold with a neutral of run-time rank
  (CGC test `g`, S12 check finding 4), and the `NoMatchingUdf` abort pass.
- [x] F14: Fixes from the S13 check. (1) `call_wrapper`: when a wrapper position is scalar but
  the argument is not surely a scalar, test `dim == 0` before unboxing and fail with
  `NoMatchingUdf` at the call site (family name and call-site loc, as the wrapper does). Amend
  D12 to state this rule. (2) `dispatch.rs` `//!` header: say where the rank of a scalar
  position is checked. (3) Add a line to D12 saying the call site reaches the wrapper as two
  trailing `<file>:<line>` parameters. (4) `///` doc on `cg.rs` `scalar_positions` (panics on a
  bad family; `ret` is `false` for tuples). (5) Rewrap the `//!` lines over 100 columns in
  `codegen_ffi.rs` and `llvm.rs`. (6) TODO.md: for `same(i32[d:s], i32[d:s])` next to
  `same(i32[d:s], i32[n])`, dispatch resolution always picks the second, so the first is
  unreachable (overload ordering in TC?). Files: `doc/design/llvm-codegen.md`, `TODO.md`,
  `cg.rs`, `cg/codegen_ffi.rs`, `cg/llvm.rs`, `cg/llvm/dispatch.rs`. Done when: a JIT
  `assert_aborts` test for `fn bar(i32 a) -> i32 { a }  fn g(i32[d:s] x) -> i32 { bar(x) }`
  with `g([1,2,3])` passes, and `scripts/test.sh` passes.
- [x] S14: Parity: `scripts/diff-backends.sh`; every workspace example builds and runs with
  `IMP_BACKEND=llvm`. Each difference is triaged with the user and logged in the
  Implementation log: a C bug (logged) or a CGL bug (fixed in this step). Files: the script,
  CGL fixes. Done when: no untriaged difference is left.
- [x] F15: S14 check fixes. (1) Save the C backend's debug-profile stdout of `basics` as a
  tracked reference file (e.g. `examples/basics/expected_debug.stdout`), and add to S20's
  "Done when" that the LLVM debug stdout of `basics` matches it. (2) `diff-backends.sh`: when
  both backends exit with the same non-zero code, report it as a shared failure, not plain
  "same". (3) Usage comment in `diff-backends.sh`: stderr is not compared, and `cells` is
  always built with LLVM. Files: the script, the reference file, this doc's S20. Done when:
  the reference file exists, `diff-backends.sh matmul` reports the shared crash in release,
  and `scripts/test.sh` passes.
- [x] F16: F15 check fixes (user-confirmed). (1) Delete the four `Hello, arr_0` lines (C's
  placeholder `debug_print` output) from `examples/basics/expected_debug.stdout`, so it holds
  only what LLVM's stdout must contain (`debug_print` goes to stderr, Q5). (2) Reword S20's
  "Done when" to an exact match of LLVM's debug stdout of `basics` against the file. (3)
  `diff-backends.sh`: stop bash's own crash messages ("Segmentation fault ...") reaching the
  script's stderr. Files: the reference file, the script, this doc's S20. Done when: the file
  has no `Hello, arr_0` line, `diff-backends.sh --release matmul` prints no shell crash
  message, and `scripts/test.sh` passes.
- [x] S15: Delete C: `codegen_{c,h}.rs`, `CGH`, `CGC`, `Backend`/`--backend`, `IMP_BACKEND`,
  `build_module_llvm`, `cc`, `Native`, the C path in `CGRS`, `diff-backends.sh`, and the C-only
  TODO.md items. `run.sh`'s default phase becomes `CGL`; `tests/cli.rs` and the `scripts/` docs
  are updated. Files: as listed. Done when: tests and all examples pass with LLVM only.
- [x] F17: S15 check fix. `codegen_ffi.rs` test `llvm_tuple_result`: add the two asserts the
  deleted C `tuple_result` test had, for the emitted `#[repr(C)] struct IMP_tuple__i32_arr__i32
  { f0: ImpArrayRaw, f1: i32 }` and the `pub fn f(...) -> Result<(ImpArray<i32>, i32), ImpError>`
  signature (adjusted to what CGRS emits now). Files: `cg/codegen_ffi.rs`. Done when: the test
  passes and `scripts/test.sh` passes.
- [x] S16: Docs for the switch: `CLAUDE.md`, `doc/architecture.md`, `cg.rs` and the phase
  headers, `scripts/README.md`, `tutorial/`, and TODO.md rewritten against `CGL` (zero-fill,
  repeated bound checks, fold check; new: Rust-to-LLVM triple mapping). From the S15 check:
  (1) the headers of `cg/llvm.rs`, `cg/llvm/tensor.rs`, `cg/llvm/fold.rs` (and `tc/type_infer.rs`,
  `tc/rules.rs`, `cg/names.rs`, `cg/dispatch_plan.rs`) still name CGC's Edge cases as the
  specification (D15). Copy the parts still needed from `git show HEAD:imp_lang/src/cg/codegen_c.rs`
  into the `CGL` headers instead of only rewording. (2) TODO.md: the `sumlast_on_2x2x3` item
  (that test was deleted with `codegen_c.rs`; re-point at `CGL` or drop) and the `lb`/`ub`
  abort-message item (re-check against `CGL`). Done when:
  `grep -ri '\bC\b\|codegen_c\|CGC'` finds only intended history.
- [x] S17: `TI` meet (D10): `rules::meet_type`, used by `array_type` and `tensor_type`; the
  `TI` and `rules` headers. Files: `tc/rules.rs`, `tc/type_infer.rs`. Done when: the meet tests
  in the test plan pass, every example still builds and passes, and every snapshot change is a
  cell or literal type (listed in the Implementation log; existing examples may change).
- [x] F18: fixes from the S17 check. (a) The `array_type` literal error names the conflicting
  types: the meet of the earlier elements and the offending element's type, as `BodiesDiffer`
  does. (b) The test comment at `tc/rules.rs` (~1660) says "meet", not "join". (c) The Design
  wording on unknown rank: the result is `T[_:_]` only when the length of `ub` is unknown; a
  cell of unknown rank stays a segment after the frame axes; the known rank wins (D10).
  Files: `tc/rules.rs`, `tc/type_infer.rs` (formats the message), this doc. Done when: a unit test checks the
  new message, and `scripts/test.sh` passes as it did after S17. The stdlib/basics `include_str!`
  tests were removed by the user on purpose; do not restore them.
- [x] S18: Stdlib partial `sel` with `cat` (Q17); the same instances in `examples/cells`.
  Partial `sel` itself has a scalar body, but `rows`/`whole`/`colsum` have array cells and wait
  for S23. Files: `stdlib/src/stdlib.imp`, `examples/cells/*`. Done when: the stdlib and
  `examples/cells` build, and a JIT test of `sel([1], [[1, 2], [3, 4]]) = [3, 4]` passes.
- [x] F19: fixes from the S18 check. (a) A host assertion in `examples/cells/src/main.rs` that
  `sel([0, 0, 0], m)` (index longer than the rank) returns `Err(NoMatchingUdf)`. (b) A JIT
  test that `sel([0], i32[2,0])` gives an empty cell of shape `[0]`. (c) A comment on the `SEL`
  test source in `cg/llvm/tensor.rs` naming `examples/cells/src/cells.imp` as the reference
  copy (no `include_str!`, see F18). (d) The S18 Implementation log names `cg/llvm/tensor.rs`
  as an unplanned, test-only file. Files: `examples/cells/src/main.rs`, `cg/llvm/tensor.rs`,
  this doc. Done when: both new tests pass and `scripts/test.sh` passes as it did after S18.
- [x] S19: The `debug_print` formatter in `imp_core::rt` (the Design's format, numpy layout,
  truncation, `{:?}` floats, tuples). Files: `imp_core/src/rt.rs` (perhaps `rt/print.rs`).
  Done when: the format tests in the test plan pass.
- [x] F20: fixes from the S19 check. (a) Empty values with large extents: build strides with
  `wrapping_mul` (or skip them when there are no elements), and truncate empty axes longer than
  6 like any other axis (`[], [], [], ..., [], [], []`); add this rule as a Design line. (b)
  `imp_rt_debug_print` checks `len == product(shp)` and prints `<header> ? = ?` on a mismatch,
  like an unknown base code; the `//!` header of `rt.rs` lists it as an edge case and its long
  line is wrapped at 100 columns. (c) An exact-string test of a truncated rank-3 value
  (`i32[7,2,72]`). (d) The doc comment at `rt/print.rs:21-22` says columns are counted from
  where the value starts. Files: `imp_core/src/rt.rs`, `imp_core/src/rt/print.rs`, this doc.
  Done when: tests for `[usize::MAX, 0]`, `[0, 2^33, 2^33]` and a mismatched `len` print without
  hanging or panicking, the new rank-3 test passes, and `scripts/test.sh` passes as after S19.
- [x] S20: `debug_print` codegen (D13), and a `TI` test that `debug_print` of a tuple is
  accepted. Files: `cg/llvm/fundef.rs`, `tc/type_infer.rs` (test only). Done when: a child test
  captures stderr for a scalar and a matrix (the tuple child test is in S21, Q39), and nothing is printed without
  `ctx.debug_print`; the LLVM debug-profile stdout of `basics` matches
  `examples/basics/expected_debug.stdout` exactly (the C reference without C's placeholder
  `debug_print` lines, since LLVM prints those entries on stderr; see Q34, Q35). Replaces
  S15's placeholder no-op for `Stmt::DebugPrint` (Q36).
- [x] F21: fixes from the S20 check. (a) Reword D13's "Emitted only when `ctx.debug_print`":
  `LOWER` drops the statement when `ctx.debug_print` is off, so CGL never sees it and does not
  check the flag. (b) The doc of `loc` (`cg/llvm/fundef.rs`, near line 943) says it is used for
  `imp_rt_fail` and `imp_rt_debug_print`. Files: this doc, `cg/llvm/fundef.rs` (comment only).
  Done when: both texts match the code; `scripts/test.sh` passes as after S20.
- [x] S21: Tuples: `Tuple`, `Proj`, tuple results in `.body` and in thunks (D4); `divmod` in
  `examples/cells`. Files: `cg/llvm/fundef.rs`, `cg/llvm/test_jit.rs`, `examples/cells/*`.
  Done when: JIT tests for a tuple from a `Cond` and `let a, b = f(x)` pass, `divmod(7, 2)`
  passes on the host, and a child test captures stderr for `debug_print` of a tuple `(x, y)`
  with a scalar `x` and an array `y`, printed as one tuple entry (D13).
- [x] F22: fixes from the S21 check. (a) Tuple results through dispatch wrappers (Q40):
  `Wrapper` gets `ret: ValueType`, built in `declare_wrapper` (array family: scalar or AUD
  per `scalar.ret`; tuple family: one type per field of the family's `TupleStruct`, AUD if
  the field is an array, scalar otherwise); the wrapper's LLVM return type is
  `value_type(&w.ret)` (make `value_type` `pub(super)`); `emit_wrapper` uses
  `represent_as(result, &f.ret, &w.ret)` and `call_wrapper` ends like `call_udf`
  (`store(lhs, represent_as(result, &w.ret, &vars[lhs].ty))`). Remove both `todo!("tuples in
  CGL (S21)")` and the stale S21 text in the `cg/llvm.rs` header. Add one line to D12: a
  tuple result is a struct whose elements follow the same per-position scalar rule, and
  update the `dispatch.rs` `//!` header to match. (b) A limitation line in the
  `cg/llvm/fundef.rs` header: a tuple result whose array elements share a buffer is freed
  twice by the host (TODO.md, Q32, Q41). (c) Fix the Design's `divmod` host line to
  `(3u32, 1u32)`, matching what `CGRS` returns for scalar fields. (d) Wrap the 127-column
  `//!` line in `cg/llvm/fundef.rs` at 100. (e) `debug_print` in `cg/llvm/fundef.rs`: drop
  the repeated `into_struct_value()` inside the map and the closure variable that shadows
  `tuple`. (f) `tuple_struct_fields_follow_the_family`: drop the weak `store i8` IR assert.
  Files: `cg/llvm/dispatch.rs`, `cg/llvm/fundef.rs`, `cg/llvm.rs` (header),
  `cg/llvm/test_jit.rs`, this doc. Done when: a JIT test with two overloads
  `f(i32[5] a) -> (i32, i32[5])` and `f(i32[n] a) -> (i32[n], i32)`, called through
  `g(i32[n] a)` doing `let x, y = f(a)` with an `i32[5]` and an `i32[3]`, takes each
  overload once and checks both elements; `scripts/test.sh` passes.
- [x] F23: fixes from the F22 check. (a) A JIT test in `cg/llvm/dispatch.rs` next to
  `tuple_result_through_a_wrapper`, for a wrapper whose tuple result has fields that stay
  scalar in the wrapper, one of them a `bool` (`i1` in registers, one byte in the host
  struct): two overloads such as `f(i32[5] a) -> (i32, bool)` and `f(i32[n] a) -> (i32,
  bool)` returning different constants, called through `g(i32[n] a)` doing `let x, y =
  f(a)`, checked through the caller's thunk. (b) Note in the F22 Implementation log that
  the test's placement in `dispatch.rs` is a placement choice: the wrapper tests live there
  and `test_jit.rs` holds only helpers. Files: `cg/llvm/dispatch.rs` (tests), this doc.
  Done when: the new test calls `g` with an `i32[5]` and an `i32[3]`, takes each overload
  once and checks both fields, including the `bool`; `scripts/test.sh` passes.
- [x] F24: fixes from the F23 check. (a) In `scalar_tuple_result_through_a_wrapper`, read the
  `bool` field of the thunk struct as `u8` rather than Rust `bool` (a byte other than 0/1
  would be UB, not a failure) and assert `(1, 1)` and `(2, 0)`. (b) In both
  `scalar_tuple_result_through_a_wrapper` and `tuple_result_through_a_wrapper`, assert on
  the IR (as the other wrapper tests do with `run_to_with`) that `g` calls the wrapper
  `@IMP_f__i32(`, so the tests fail if dispatch ever resolves the call statically. Files:
  `cg/llvm/dispatch.rs` (tests), this doc. Done when: both tests check the wrapper call in
  the IR, the new test checks the raw `bool` byte, and `scripts/test.sh` passes.
- [x] S22: Non-scalar literal elements (D10); `pairs` in `examples/cells`. Files:
  `cg/llvm/fundef.rs`, `examples/cells/*`. Done when: `pairs(5)` passes, and the cell-shape
  abort for a literal fires under `ctx.checks` and not without it.
- [x] F25: fixes from the S22 check. (a) Amend D10's "Literal" bullet to match the code: the
  cell-shape check against element 0 is skipped only when both element 0 and the element are
  AKS, and the literal's element count is overflow-checked (`ShapeOverflow`). (b) In
  `array_of_cells`, replace the `extent_product` loop over the first cell's shape with a
  single overflow-checked multiply of `k` by the already-loaded `cell_len`, still failing
  with `ShapeOverflow`. Files: `cg/llvm/fundef.rs`, this doc. Done when: D10 describes both
  rules, `array_of_cells` emits no loop for the length, the S22 literal tests still pass, and
  `scripts/test.sh` passes.
- [x] F26: fixes from the F25 check. (a) Add an IR test next to
  `literal_cell_check_only_where_needed`: the `[x, a]` literal (dynamic-rank cell) contains
  `umul.with.overflow` and a `@imp_rt_fail` call with `ShapeOverflow`, and computes the length
  without a loop. (b) Pull the repeated `llvm.umul.with.overflow` intrinsic lookup into one
  helper and use it at all four sites (`fundef.rs` twice, `fold.rs`, `rt.rs`). Files:
  `cg/llvm/fundef.rs`, `cg/llvm/fold.rs`, `cg/llvm/rt.rs`, and the file that holds the helper.
  Done when: the new test fails if the overflow check in `array_of_cells` is removed, no
  `Intrinsic::find("llvm.umul.with.overflow")` remains outside the helper, and
  `scripts/test.sh` passes.
- [x] F27: fix from the F26 check. Make `rt::umul_with_overflow` emit the call and return
  `(product, overflowed)`, so the four sites (`fundef.rs` twice, `fold.rs`, `rt.rs` in
  `imp.alloc`) no longer repeat the call and the two `extract_value`s. No change in behaviour.
  Files: `cg/llvm/rt.rs`, `cg/llvm/fundef.rs`, `cg/llvm/fold.rs`. Done when: no call site
  outside the helper extracts fields from the `umul.with.overflow` result, and
  `scripts/test.sh` passes (including `literal_length_overflow_checked_without_loop`).
- [x] S23: Non-scalar comprehension cells with a closed cell or lazy allocation (D10). A space
  where no body runs and whose cell is not closed is `todo!` until S24. Files:
  `cg/llvm/tensor.rs`, `examples/cells/*`. Done when: `rows`, `whole` and `colsum` on non-empty
  inputs, the closed empty case `rows(i32[0,3])`, and the cell-shape abort pass.
- [x] F28: S23 check fixes. (1) Questions: record the two S23 deviations as answered Qs. (a) A
  space where no body runs and whose cell is not closed is known only at run time, so it is a
  run-time abort until S24, not a compile-time `todo!`. (b) An empty frame with a closed cell
  whose element count overflows aborts with `ShapeOverflow`. (2) `tensor.rs`: replace that
  `llvm.trap` with `imp_rt_fail` and a placeholder message, so the abort prints one
  `<file>:<line>` line (Design, Runtime errors). (3) Tests: a closed cell with a segment
  (`fn rep(i32[d:shp] a) -> i32[_:_] { { a | iv < [2] } }`) on a rank-2 and a rank-0 input; a
  `CellShape` abort for a closed cell (`bad`/`g` from the S23 check, finding 3); an abort test
  that calls `twice` with an empty frame. Files: `cg/llvm/tensor.rs`, this doc's Questions.
  Done when: the new tests pass and `scripts/test.sh` passes.
- [x] F29: F28 check fixes (tests only). (1) `closed_cell_with_a_segment` must exercise the
  closed path: also run `rep` over an empty frame (`{ a | iv < [0] }`, result shape
  `[0] ++ shp`, which only works when the cell is closed), and assert that the CGL IR for `rep`
  has no `@imp_rt_fail(i32 11` call, as `lazy_allocation_only_when_not_closed` does. (2) Q43:
  a test that an empty frame whose closed cell has an overflowing element count aborts with
  `ShapeOverflow`. Files: `cg/llvm/tensor.rs`. Done when: the new tests pass and
  `scripts/test.sh` passes.
- [x] S24: Dry run (D11): dry mode, `.dry`/`.shape` clones, the guarded selection, nested dry
  runs; `show` in `examples/cells`. Files: `cg/llvm/{fundef,tensor}.rs`, `cg/llvm/clone.rs` if
  useful, `examples/cells/*`. Done when: an empty space with an AUD cell gets its shape from a
  dry run (`colsum(i32[0,3]) = [0, 0, 0]` through a rank-polymorphic `sel`), a dry run reading
  an empty array does not crash, a dry run through a dispatch wrapper uses its clones, a dry
  run that aborts (Q18) aborts, a dry-run `debug_print` prints nothing, and `-b CGL` shows clones
  only where needed.
- [x] F30: S24 check fixes. (1) Questions: record the four S24 deviations (Implementation log
  S24) as answered Qs: extra files touched (`dispatch.rs`, `fold.rs`, `cg/llvm.rs`,
  `imp_core/src/rt.rs` dropping `NoCellShape`), the shape position rule (last statement, not
  surely scalar), the zero-filled dry-run result, and the `colsum` substitution. (2) Add a
  rank-polymorphic `colsum` (`i32[m,d:shp]`, AUD cell) to `examples/cells` with a host assert
  `colsum(i32[0,3]) = [0, 0, 0]`, so the dry run is exercised end to end through the FFI
  wrapper; keep the Design's `colsum` remark accurate. (3) Pre-existing bug, check finding 2:
  `{ iv | iv < [] }` returns `iv`, whose `shp`/`data` are entry-block allocas, so a returned
  result (and a `.shape` clone) points into a dead frame. Copy the cell in the `iv < []` path
  (`tensor.rs`, `k == Some(0)`) when it would alias `iv`. Files: `doc/design/llvm-codegen.md`,
  `examples/cells/*`, `cg/llvm/tensor.rs`. Done when: the Qs are recorded, the cells host assert
  passes with a dry run visible in `-b CGL`, a test returning `{ iv | iv < [] }` from a function
  (directly and via a dry run) reads valid heap memory, and `scripts/test.sh` passes.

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

### S1
Files: `imp_lang/src/cg.rs`, `imp_lang/src/cg/{names,codegen_h,codegen_c,codegen_ffi}.rs`,
`doc/architecture.md`. Tests: 415 unit tests passed, basics ok; snapshot identical (210 files).
Deviations: `doc/architecture.md` also named `cg::c_names`; renamed there too so it does not go
stale (one line). The C-specific "C name of a variable" (`c_var`) and its test names are unchanged.

### S2
Files: `imp_lang/src/{driver,main,lib}.rs`. Tests: 417 unit tests passed (new: `line_of`,
`line_starts` of empty source), basics ok; snapshot identical (210 files).
Deviations: `Backend` lives in `driver.rs` next to `Ctx` and derives `clap::ValueEnum` (like
`Phase`); `line_starts(src)` is a free `pub fn` in `driver.rs`. `main.rs` sets `ctx.file` from
the input path as given. `--target` is not a CLI flag (the plan names none).

### F1
Files: `doc/architecture.md`, `imp_lang/src/driver.rs`. Tests: 417 unit tests passed, basics ok.
Deviations: both texts also say that the driver sets the current phase, so "`compile` is the
only writer" is not read as excluding it.

### S3
Files: `imp_core/src/{lib,rt}.rs`, `imp_lang/Cargo.toml`. Tests: 421 unit tests passed (new:
every `FailKind` message, an empty `loc`, an unknown kind, code round trip), basics ok.
Deviations: `imp_rt_fail`/`imp_rt_debug_print` are `pub unsafe extern "C"` (they read raw
pointers), not `pub extern "C"`. `NoMatchingUdf` gets no `<loc>: ` prefix, because `loc` is
the family name. The message wording for the other kinds is mine (the plan names only the
numbers); it lives in a pure `rt::fail_message` that the tests call. An unknown `kind` prints
"runtime error of unknown kind <k>" and aborts. Zero-length pointers may be null.

### F2
Files: `imp_core/src/rt.rs`, `doc/design/llvm-codegen.md` (D6). Tests: 423 unit tests passed (new: `NoMatchingUdf` with and
without a loc, short slices), basics ok.
Deviations: none. The fallback for a missing number is `?` (the plan's example); shape
arguments already print a short slice as is.

### S4
Files: `imp_lang/src/{phase,lib,driver,cg}.rs`, `imp_lang/src/cg/{llvm,object}.rs`,
`imp_lang/src/cg/codegen_c.rs` (test helper only). Tests: 429 unit tests passed (new: runtime
declarations and triple, 32-bit `usize`, unknown triple panic, ELF magic, bad IR panic, LLVM
`compile`), basics ok. `--backend llvm -b OBJ` on an empty file prints `object: 480 bytes`.
Snapshot: 238 files; the 28 new `cgl`/`obj` files are empty (C backend, no breakpoint).
Deviations: `Native::Llvm::obj` is a `Vec<u8>` (`Object.0`), so the public `Output` does not
name a type of the private `cg` module. `lib.rs` calls `cg::llvm::codegen_llvm` and
`cg::object::emit_object` by path, so `scripts/phases.sh` finds the modules unchanged. `OBJ`
takes `&str` (like `RD`), so the IR text is kept for the output. The target machine uses the
`generic` CPU with no features (the plan names none). The runtime declarations are in
`cg/llvm.rs` for now (the plan later puts them in `cg/llvm/rt.rs`); `imp_rt_fail` is
`noreturn cold`, the `tuple` parameter of `imp_rt_debug_print` is `i1 zeroext`. A program
with a UDF is `todo!("UDFs in CGL (S6)")`. `codegen_c.rs`'s `run_c` test helper destructures
`Native::C`, which it must to compile.

### F3
Files: `imp_lang/src/main.rs`, `imp_lang/src/cg/llvm.rs`, `imp_lang/src/common/index_vec.rs`,
`doc/architecture.md`, `scripts/README.md`. Tests: 432 unit tests passed (new: backend
resolution from `-b`, explicit/default backend, the conflict error), basics ok.
`scripts/run.sh <empty file> cgl` prints the IR; `--backend c -b cgl` exits 2 with "phase CGL
does not run with --backend c". `-b cgl` on every existing program (all have UDFs) hits the
S6 `todo!`, so the snapshot's `cgl`/`obj` files show that panic until S6.

Deviations: `IndexVec` had no `is_empty`, so (3) adds one next to `len`. `--backend` is now
`Option<Backend>`; a free `resolve_backend` in `main.rs` picks it, and a conflict is a clap
`ArgumentConflict` error (exit 2, usage line). Besides the diagram, `architecture.md` gets one
sentence on the `-b` rule.

### S5
Files: `imp_lang/src/{build,lib}.rs`, `imp_lang/Cargo.toml` (`ar 0.9`, `cc`), `Cargo.lock`,
`examples/{basics,conway,mandelbrot,matmul,stencil,xoshiro}/build.rs`, `stdlib/build.rs`, the
`Cargo.toml` of every example and `stdlib`. Tests: 433 unit tests passed (new: the archive
holds the object, also for a name over 16 bytes), basics ok; `conway`, `stencil` and the
`stdlib` tests build and run as before. `IMP_BACKEND=llvm` reaches CGL (the S6 `todo!`).
Deviations: the C path calls `cc` with `cargo_metadata(false)`, so the link lines are printed
once by `build`, as D14 says, and not also by `cc`. The archive uses `ar::GnuBuilder` (GNU
name table), since `ar 0.9` writes no symbol index; GNU `ld` links an index-less archive
(checked with `ar rcS`), and S10 checks the real link. `nbody` and `perlin` have no `build.rs`
but listed `cc`; it is dropped there too. `matmul` now builds but segfaults in the generated C
(`IMP_sel__usize_0__usize_n_i0_ishp` from `reverse`/`transpose`); its C is identical to the
CLI's, so this is not S5 (TODO.md still says it does not build).

### F4
Files: `doc/design/llvm-codegen.md` (Implementation log, D14), `TODO.md`. Tests: 433 unit
tests passed, basics ok.
Deviations: none.

### S6
Files: `imp_lang/src/cg/llvm.rs`, `imp_lang/src/cg/llvm/{fundef,test_jit}.rs`,
`imp_lang/src/test_util.rs`. Tests: 438 unit tests passed (new: thunk and body text, `bool`
as `i1 zeroext` in the thunk only, JIT: constants of every scalar type, both branches of a
conditional, nested calls with arguments in order), basics ok.
Deviations: the JIT harness runs the real pipeline to `CGL` (so `CF` and `DCR` run too)
through a new `test_util::run_to_with(src, phase, ctx)`, instead of extending `cg`'s
`test_util::typed`, which stops at `DR`. The harness leaks one LLVM `Context` per `jit` call,
because the `ExecutionEngine` borrows it. `debug_print` without `ctx.debug_print` emits
nothing already (D13); with it, it is `todo!` (S20). Every variable gets its alloca up front,
so a dead array variable that `DCR` left in `Vars` also hits the S9 `todo!`. A UDT base type
is `todo!` (no step covers it). Removing F3's `!p.fundefs.is_empty()` leaves
`IndexVec::is_empty` unused (a dead-code warning); it is kept.

### F5
Files: `doc/design/llvm-codegen.md` (Test plan), `imp_lang/src/common/index_vec.rs`,
`imp_lang/src/cg/llvm/fundef.rs`. Tests: 440 unit tests passed (new: a `Cond` nested in a
branch, all four inputs; negative `i32::MIN`, `i64::MIN` and an `i64` above 32 bits; a
negative literal reaches `CGL` as one constant after `CF`), basics ok. No warnings.
Deviations: none.

### F6
Files: `imp_lang/src/common/ty.rs`, `imp_lang/src/parse/parser.rs`, `imp_lang/src/parse.rs`,
`imp_lang/src/tc/rules.rs`, `imp_lang/src/cg/llvm/fundef.rs`, `doc/glossary.md`, `TODO.md`.
Tests: 439 unit tests passed (removed: `udt_displays_its_name`, the UDT case of `type_of_prf`,
the `boolean` round trip; new: the syntax error for `myty` as a base type), basics ok. `grep
-ri udt imp_lang/src` finds nothing. A fresh snapshot (238 files) has no "expected a base
type" error; it was not diffed against HEAD (that needs a HEAD build).
Deviations: `parse.rs` was not named in the step but its round-trip tests used UDTs (`myty`,
`boolean`): the `myty` cases now use `u32`/`i32`, the `boolean` case is deleted. `Symbol`'s
import in `ty.rs` moved into the test module, which is its only user now.

### S7
Files: `imp_lang/src/cg/llvm.rs` (header), `imp_lang/src/cg/llvm/fundef.rs`,
`imp_lang/src/ast/node/prf.rs`. Tests: 448 unit tests passed (new JIT tests: `wrap(0) =
4294967295`, wrapping `+`/`*`, `@negS(MIN) = MIN` for `i32`/`i64`, `-7 / 2 = -3`, `-7 % 2 =
-1`, unsigned `/` and `%`, float arithmetic and `fneg` of `0.0`, saturating float-to-int
against Rust's `as` (NaN, ±inf, out of range), int/float conversions, `@tobool` of NaN and
`-0.0`, every float comparison with NaN, signed vs unsigned comparisons, `and`/`or`/`not`),
basics ok.
Deviations: integer conversions use `build_int_cast_sign_flag`, which emits D8's
`trunc`/`sext`/`zext` (none for the same width, such as `u64` to `usize`); float to float uses
`build_float_cast` (`fpext`/`fptrunc`). `@modSxS`'s doc also names signed `MIN % -1` as
undefined, as LLVM's `srem` makes it. `TI` does not check that the operands of a binary
primitive share a base type, or that `@andSxS`/`@orSxS`/`@notS` get `bool`s. (Corrected in
F7: only mixed widths fail `Module::verify`; `and`/`or`/`not` on integers and mixed
signedness of one width pass it with wrong IR. F7 makes all of them a `CGL` panic.)
CGC's `%` is still floored, so S14 will see a difference for negative signed operands.

### F7
Files: `imp_lang/src/cg/llvm.rs` (header), `imp_lang/src/cg/llvm/fundef.rs`,
`imp_lang/src/ast/node/prf.rs`, `imp_lang/src/tc/rules.rs` (Limitations),
`imp_lang/src/parse/parser.rs`, `imp_lang/src/parse.rs`, `TODO.md`, this doc (Arithmetic, S7
log). Tests: 453 unit tests passed (new: `@andSxS(i32, i32)`, `@notS(u32)` and
`@ltSxS(i32, u32)` panic in `CGL` with the invariant message; JIT: saturating `@tousize` of
an `f64`, `usize` to `f32`, `u64`/`usize` and `i32`/`u32` both ways; parse error for
`boolean` as a base type), basics ok.
Deviations: the invariant lives in a new `FunGen::check_operands`, called first in `prf`;
`kind` now goes through a new `FunGen::base`. The CGL header's Edge cases name the panic.
The C backend's floored `%` went into TODO.md, not the S14 entry.

### S8
Files: `imp_lang/src/cg/codegen_ffi.rs` (header, code, tests). Tests: 458 unit tests passed
(new, on the flat form with `Backend::Llvm`: the `IMP_RT` reference only under LLVM, a scalar
and `bool` signature, an array parameter and result, a result that may be a scalar
(`i32[d:s]`, next to a scalar overload) and a tuple result through `out`), basics ok. The
existing C tests are unchanged and pass. A scratch crate with the generated Rust for the
array, AUD and tuple cases type-checks against `imp_core` without warnings (not linked).
Deviations: D6's `#[used] static IMP_RT: [*const (); 2]` does not compile (`*const ()` is not
`Sync`), so it is a `static mut`, which needs no `Sync`, is never read, and gives no warning.
The extern declaration names the out-pointer `out`; the generated call binds `let a<i> =
arg<i>.into_raw()` before the `MaybeUninit`, as in D4.

### F8
Files: `imp_lang/src/cg/llvm/fundef.rs` (`check_operands`, `arith` doc, tests),
`imp_lang/src/tc/rules.rs` (`//!` Limitations), `imp_lang/src/parse.rs` (`//!` example),
`TODO.md`, this doc (D6). Tests: 461 unit tests passed (new: `@addSxS(bool, bool)`,
`@modSxS(i32, bool)` and `@negS(bool)` panic with "invariant violated: `<prf>` does not take
`bool` operands"), basics ok.
Deviations: `TI` already rejects a `bool` dividend of `@modSxS` ("expects integers"), so the
`@modSxS` test uses `@modSxS(i32, bool)`; the `bool` check runs before the one-base-type
check, so it is the one that fires. Earlier log and check text that quotes the old
`static IMP_RT` or `myty` is history and left unchanged.

### S9
Files: `imp_lang/src/cg/llvm/rt.rs` (new), `imp_lang/src/cg/llvm/fundef.rs`,
`imp_lang/src/cg/llvm.rs` (header, `Cx` setup), `imp_lang/src/cg/llvm/test_jit.rs`
(`assert_aborts`), `imp_lang/src/ast/node/prf.rs` (`@selVxA`/`@reshapeVxA` docs), `TODO.md`.
Tests: 475 unit tests passed (new: the thunk and body shapes of an array UDF, a `bool`
parameter after the out-pointer, JIT tests for literals of `i32`, `bool` and `[]`, `@dimA`,
`@shapeA` (also with a zero extent), row-major `@selVxA` of `f64`s and `bool`s,
`@reshapeVxA`, boxing a scalar argument and unboxing the result through
`id(i32[d:s])`, a scalar `Cond` branch boxed for an array result; no selection check without
`ctx.checks`; aborts: out-of-bounds index and short index (with `<input>:<line>`), reshape
count, a reshape whose count overflows to the array's 0, `AllocFailed` and `ShapeOverflow`
from `@shapeA` of a fake raw with a huge rank), basics ok.
Deviations: `declare_runtime` moved from `llvm.rs` to `rt.rs`, as the header draft's
submodule list implies. `Cx` gained `fundefs` (a callee's parameter and result
representations) and `raw_t`. `assert_aborts` (Test plan) lives in `test_jit.rs`, not named in
the step, and is Unix-only (it checks for `SIGABRT`). `imp.alloc`'s `ShapeOverflow` reports
`[count]`, and neither of its failures has a location (D7's signature has none). With
`ctx.checks`, the reshape count saturates at `usize::MAX` instead of wrapping, so an
overflowing shape cannot match. `@selVxA`/`@reshapeVxA`'s `///` docs in `prf.rs` said
"assumed, not checked"; they now name the debug check. Every array primitive boxes an
operand that is surely a scalar (only `@selVxA([], x)` and `@reshapeVxA(s, x)` can have one).
TODO.md: `ImpArray::into_raw` hands out dangling pointers for empty `Vec`s, which `from_raw`
then `free`s (both backends); the tests avoid returning such buffers.

### F9
Files: `imp_lang/src/cg/llvm/fundef.rs` (`check_operands`, `//!`, tests),
`imp_lang/src/cg/llvm/rt.rs` (`define_alloc`), `imp_lang/src/cg/llvm.rs` (`//!` edge case),
`imp_core/src/rt.rs` (`FailKind::AllocOverflow`), `imp_core/src/lib.rs` (`into_raw`,
`from_raw`, tests), `imp_lang/src/tc/rules.rs` (`//!` Limitations), `TODO.md`, this doc (D6,
D7). Tests: 479 unit tests passed (new: `@addSxS(i32[d:s], i32)` and `@toi64(i32[3])` panic
with "invariant violated: `<prf>` takes scalar operands"; the `AllocOverflow` message and its
short-slice placeholder; an empty array and a scalar round-trip with null buffers; an empty
non-null buffer is not freed; the overflow abort now reads "allocation of
4611686018427387904 elements of 8 bytes overflows usize"), basics ok.
Deviations: no `Cond` predicate assertion: `TI` already rejects a predicate that is not a
surely-scalar `bool` ("a condition must be a `bool` scalar"), so the case cannot reach `CGL`
and has no test. The overflow message is a new kind, `AllocOverflow = 10`, rather than a
reuse of `ShapeOverflow`. `cg/llvm.rs`'s header named `ShapeOverflow` for `imp.alloc` and
changed with it. `into_raw` also passes a null `shp` for a scalar (the old TODO.md item named
both), and `from_raw` skips a buffer when its pointer is null or its length (`dim`, `len`) is
0, so `imp.alloc`'s 1-byte buffer for `[]` is leaked rather than freed. `rt.rs` is untracked,
so the hook did not format it; it was formatted by hand.

### S10
Files: `examples/cells/{Cargo.toml,build.rs,src/cells.imp,src/main.rs}` (new), `Cargo.toml`
(workspace member), `scripts/test.sh` (runs `basics` and `cells` in one loop). Tests: 479
unit tests passed, basics ok, cells ok. `cargo run -p cells` passes in debug and release;
`nm` shows `imp_rt_fail` and `imp_rt_debug_print` defined (`T`) in both binaries, so the
`#[used] IMP_RT` reference keeps them on a real link of the index-less archive (default
release profile, no LTO).
Deviations: the array function is `swap(i32[2] a) -> i32[2]`, a literal of two selections,
since only S9's primitives exist yet. `examples/README.md` does not list `cells` (not in the
step's files).

### F10
Files: `imp_core/src/lib.rs` (`from_raw` frees every non-null buffer; the test that an empty
non-null buffer is not freed is gone, since it now would be), `imp_lang/src/cg/llvm/fundef.rs`
(tests), `imp_lang/src/cg/llvm.rs` (`//!` invariant bullet), `scripts/test.sh` (comment),
`examples/cells/src/cells.imp` (header), `examples/README.md` (`Cells`), this doc (D5
rank-0 `shp` sentence). Tests: 481 unit tests passed (new: `@addSxS(x, a)` with the array
second panics; a scalar boxed by IMP and `[]` from IMP have their data freed by `from_raw`,
checked by freeing it again in a child process and expecting glibc's "double free" abort),
basics ok, cells ok.
Deviations: item (4) needed no change, Q31 was already recorded. Item (7) is followed (no
probe programs were written) but not written into the agent files, which are not in the
step's files. The free tests rely on glibc's double-free detection.

### S11
Files: `imp_lang/src/cg/llvm/tensor.rs` (new: `FunGen::tensor`, bound and partition-length
checks, per-axis and flat loops, `shape_count`, tests), `imp_lang/src/cg/llvm/fundef.rs`
(`let_` calls `tensor`; `FunGen`, some fields and helpers, `Cx::usize`, `LEN`/`DIM`/`DATA`
become `pub(super)`), `imp_lang/src/cg/llvm.rs` (`mod tensor`, `//!` edge case,
implementation and limitations). Tests: 492 unit tests passed (new JIT tests: per-axis loops,
the flat loop over rank 3, 1 and a run-time `iv < []`, a flat loop with `lb` and with
`lb > ub`, a zero extent in both loop kinds, three partitions overwriting, zero-fill of
`bool`s, `lb > ub` per axis, a static `iv < []`; aborts `BoundRank`, `BoundLength`,
`PartitionLength` and `ShapeOverflow`), basics ok, cells ok.
Deviations: a run-time `iv` length gets its buffer from `imp.alloc` once before the flat
loop, as in CGC, since an entry-block alloca (D9) needs a size known in the entry block; the
shape `[k]` and a static `iv` are entry-block allocas. The `ShapeOverflow` test uses
`{ 0 | j < [n - 1, 2] }`: the Test plan's one-axis `[n - 1]` has element count `usize::MAX`,
which does not overflow, and fails later in `imp.alloc` (`AllocOverflow`). `same_length` is
copied from `codegen_c.rs` (deleted in S15). A static `iv < []` takes the first body's value
whatever its shape, as in CGC; only the loops need scalar cells (else `todo!` for S23). Bound
elements are read as `usize` whatever the bound's base type, as in CGC (`TI` does not check
it).

### S12
Files: `imp_lang/src/cg/llvm/fold.rs` (new: `FunGen::fold`, `split_check`,
`extent_product`, tests), `imp_lang/src/cg/llvm/fundef.rs` (`let_` calls `fold`; `call`'s
argument conversion moves into a new `call_udf`, which takes values so a fold can pass its
accumulator and cell; `elem_ptr` and `SHP` become `pub(super)`),
`imp_lang/src/cg/llvm/tensor.rs` (`ty`, `usize_at`, `load_usize` become `pub(super)`),
`imp_lang/src/cg/llvm.rs` (`mod fold`, `//!` edge case, implementation, limitations).
Tests: 498 unit tests passed (new JIT tests: a scalar neutral over rank 0 to 3 and with an
extra parameter passed as the neutral (not a fixed argument of the fold function; F11 adds
that test), `colsum` and `sumlast` over rank 2 and 3, empty frames with a scalar
and a vector neutral and an empty cell; aborts `FoldSplit` for a mismatched extent, an empty
frame and an array of lower rank), basics ok, cells ok.
Deviations: the split check tests the rank first with its own `fail_unless`, then each
trailing extent in a loop, so no `NULL + 0` special case is needed as in C. The abort tests
use fold functions with one overload (`first(i32[5], i32[_])`, `keep(i32[2,2], i32[_,_])`),
because CGC's tests fold through dispatch wrappers (S13). A frame whose extent product
overflows while the cell length is 0 (shape `[huge, huge, 0]`, neutral rank 1) wraps, as in
CGC; not handled.

### F11
Files: `imp_lang/src/cg/llvm/fold.rs` (a non-scalar cell is a copy of its shape and data;
`extent_product` uses `umul.with.overflow` and fails with `ShapeOverflow`, reporting the
array's shape; `//!` and doc comments; tests), `imp_lang/src/cg/llvm/fundef.rs`
(`Cx::elem_size` and `copy_usizes` become `pub(super)`), `imp_lang/src/cg/llvm/tensor.rs`
(`no_numbers` becomes `pub(super)`), `imp_lang/src/cg/llvm.rs` (`//!` fold bullet), this doc
(S12 log corrected). Tests: 502 unit tests passed (new JIT tests: `last` folding with
`second` returns its last row, which the host drops without a crash; a fixed argument
`fold(0i32, mad(k, _, _, m), a)`; a fold over `bool` elements, including `[]`; the frame of
shape `[usize::MAX, 2, 0]` aborts with `ShapeOverflow`), basics ok, cells ok.
Deviations: the cell data is copied with `memcpy` at alignment 1, since an element's size is
not its alignment on every target. The overflow test builds the array through a test-local
`#[repr(C)]` mirror of `ImpArrayRaw`, because `ImpArray::new` overflows computing such a
shape's product. Each iteration leaks its cell copy (Q32). Every overflow is checked, also
the cell length's, which only an empty frame lets through.

### F12
Files: `imp_lang/src/cg/llvm/fundef.rs` (`reshape` copies `arr`'s data into a fresh buffer
with `memcpy`; its doc comment; the `reshape` JIT test also frees the argument),
`imp_lang/src/cg/llvm/fold.rs` (`extent_product` becomes `pub(super)`, its doc names it the
one overflow check; `sum_of_rows` doc), `imp_lang/src/cg/llvm/tensor.rs` (`shape_count`
removed, `tensor` calls `extent_product(shp, 0, dim, dim, span)`), `imp_lang/src/cg/llvm.rs`
(`//!` reshape bullet). Tests: 502 unit tests passed, basics ok, cells ok. The extended
`reshape` test aborted with `free(): chunks in smallbin corrupted` before the fix, and passes
after it; the overflow tests (`ShapeOverflow` in folds and comprehensions) still pass.
Deviations: none. The merged helper lives in `fold.rs`, where `extent_product` was, rather
than in a new shared place.

### F13
Files: `doc/design/llvm-codegen.md` (Performance model line on `@reshapeVxA`'s copy, Q32),
`TODO.md` (refcount item: the copy can be dropped), `imp_lang/src/cg/llvm/fundef.rs` (new
`copy_elems(dst, src, count, base)` next to `copy_usizes`, used by `reshape`; one sentence in
the `reshape` doc on why it has its own saturating product loop), `imp_lang/src/cg/llvm/fold.rs`
(the non-scalar cell copy uses `copy_elems`). Tests: 502 unit tests passed, basics ok, cells
ok. No new tests: a refactor of two existing copies, covered by the `reshape` and fold JIT
tests. Deviations: none.

### S13
Files: `imp_lang/src/cg.rs` (`Reached`, now with `Reached::families`, moved from
`codegen_c.rs`; new `ScalarPositions` and `scalar_positions`; `//!`),
`imp_lang/src/cg/codegen_c.rs` (uses `Reached::families`), `imp_lang/src/cg/codegen_ffi.rs`
(uses `scalar_positions`; `array_ret` removed), `imp_lang/src/cg/llvm/dispatch.rs` (new:
`Wrapper`, `declare_wrapper`, `emit_wrapper`, `FunGen::call_wrapper`, the plan's tests, JIT
tests), `imp_lang/src/cg/llvm/fundef.rs` (`Callees` holds the UDFs and the wrappers;
`FunGen::new`; `call` takes the `Let`'s span; `call_callee` picks `.body` or the wrapper;
`loc` extracted from `fail_unless`; `FASTCC`, `array_type`, `scalar_type`, `represent` become
`pub(super)`), `imp_lang/src/cg/llvm/fold.rs` (calls through `call_callee`),
`imp_lang/src/cg/llvm/rt.rs` (`call_fail` takes a `name`), `imp_lang/src/cg/llvm.rs` (declares
and emits the wrappers; `//!`). Tests: 509 unit tests passed (new: the wrapper exists only for
a family reached through it; dispatch in plan order; a family mixing scalar and array
positions (unbox the argument, box the result); segment equality of two arguments; a fold
function through a wrapper; a fold with a neutral of run-time rank (CGC's `g`, ranks 0 to 2);
the `NoMatchingUdf` abort with the family and the call site), basics ok, cells ok.
Deviations: (1) The call site for `NoMatchingUdf` is passed to the wrapper as two trailing
parameters (`ptr`, `usize`), since one wrapper serves every call site; the plan did not say
how `loc` reaches it. (2) `FunGen` emits the wrapper too (with an empty `Vars` owned by the
family's first UDF), to reuse boxing, `count_loop` and `field`; for that, `udfs` became
`Callees { udfs, wrappers }` and slot creation moved into `FunGen::new`. (3) `Reached` gained
`families(p)`, so C and LLVM share the six lines that collect the reached families.

### F14
Files: `imp_lang/src/cg/llvm/dispatch.rs` (`Wrapper::name`; `call_wrapper` tests `dim == 0` of
every argument at a scalar position that is not surely a scalar, and fails with
`NoMatchingUdf` through the new `fail_no_matching_udf_unless`; `//!` says where the rank of a
scalar position is checked; JIT tests), `imp_lang/src/cg.rs` (`///` on `scalar_positions`),
`imp_lang/src/cg/codegen_ffi.rs` and `imp_lang/src/cg/llvm.rs` (`//!` rewrapped to 100
columns), `doc/design/llvm-codegen.md` (D12: the call-site rank check and the two trailing
call-site parameters), `TODO.md` (`same` overloads: the first is unreachable). Tests: 511 unit
tests passed (new: a scalar position of the wrapper given a run-time-rank argument of rank 0
passes it; of rank 1 aborts with `NoMatchingUdf` for `bar` at `<input>:3`), basics
ok, cells ok. Deviations: none.

### S14
Files: `scripts/diff-backends.sh` (new; `--release` selects the release profile; per-example
program arguments (`conway -s 0`) and output files (`stencil`'s `assets/blurred.png`, compared
and then restored)), `scripts/README.md`, `TODO.md` (the `matmul` item gets its cause and the
LLVM behaviour). Parity, debug: `cells`, `conway`, `stencil` same; `basics` does not build with
LLVM (`todo!("debug_print in CGL (S20)")`); `matmul` differs: C segfaults (139), LLVM aborts
(134) with "src/matmul.imp:41: index [1, 0] out of bounds for shape [2]". Release: all five
same (`matmul` segfaults in both). Triage (user-confirmed, Q34): `matmul` is the `ATP`
segment-binding bug (`ishp = @shapeA(arr)` in `sel(usize idx, usize[n,i:ishp] arr)`, see
`-b DCR`), shared by both backends; CGL's abort is the Q11 debug check, not a CGL bug.
`basics` is compared in release only until S20, then fully in debug. No CGL fixes were
needed. Tests: 511 unit tests passed, basics ok, cells ok. Deviations: (1) `--release` flag,
since `basics` can only be compared in release until S20 (see Q34).

### F15
Files: `examples/basics/expected_debug.stdout` (new: the C backend's debug-profile stdout of
`basics`, 20 lines), `scripts/diff-backends.sh` (equal non-zero exits are reported as
`same, both FAILED (exit N)` and make the script fail; the usage comment says stderr is not
compared and `cells` is always built with LLVM), `doc/design/llvm-codegen.md` (S20's "Done
when" compares the LLVM debug stdout of `basics` with the reference). Tests:
`diff-backends.sh --release matmul` prints `matmul: same, both FAILED (exit 139)`; 511 unit
tests passed, basics ok, cells ok.
Deviations: (1) The C reference holds four `Hello, arr_0` lines from C's placeholder
`debug_print`, which LLVM prints on stderr in the Design's format, so S20 compares stdout
without those lines. The file is kept as C's raw output rather than edited.

### F16
Files: `examples/basics/expected_debug.stdout` (the four `Hello, arr_0` lines removed, 16
lines left, Q35), `doc/design/llvm-codegen.md` (S20's "Done when" is an exact match against
the file), `scripts/diff-backends.sh` (the run is wrapped in a `{ ...; } 2>"$out.stderr"`
group, so bash's "Segmentation fault ..." notice goes into the per-example stderr file rather
than the script's stderr). Tests: `diff-backends.sh --release matmul` prints only
`matmul: same, both FAILED (exit 139)`; 511 unit tests passed, basics ok, cells ok.
Deviations: none.

### S15
Files: deleted `imp_lang/src/cg/codegen_c.rs`, `imp_lang/src/cg/codegen_h.rs`,
`scripts/diff-backends.sh`; `imp_lang/src/phase.rs` (`CGH`, `CGC` gone),
`imp_lang/src/driver.rs` (`Backend` and `Native` gone; `Output { ir, obj, rs }`;
`write_output` writes `.ll`, `.o`, `.rs`), `imp_lang/src/lib.rs` (one pipeline tail
`CGL, OBJ, CGRS`), `imp_lang/src/main.rs` (`--backend` and `resolve_backend` with its tests
gone), `imp_lang/src/build.rs` (`build_module` only, no `IMP_BACKEND`, no `cc`; `//!`),
`imp_lang/Cargo.toml` (`cc` dropped), `examples/cells/build.rs` (`build_module`),
`imp_lang/src/cg.rs` (`//!`, module list), `imp_lang/src/cg/codegen_ffi.rs` (the C ABI path
gone, always the D4 thunk ABI; `//!`; tests now expect the D4 ABI, the C tuple test dropped),
`imp_lang/src/cg/llvm/fundef.rs` (`Stmt::DebugPrint` is a no-op, Q36; new test),
`imp_lang/src/cg/llvm.rs` (`//!`: `debug_print` emits nothing yet), the LLVM tests
(`fundef.rs`, `dispatch.rs`, `test_jit.rs`: no `ctx.backend`), `imp_lang/src/common/ty.rs`
(the now unused `c_str` methods), `imp_lang/src/test_util.rs` (doc), `scripts/run.sh` (default
`CGL`), `scripts/test.sh` (cc comments and filter), `scripts/README.md`, `TODO.md` (nine C-only
items removed; the `Reached` path updated). Tests: 473 unit tests passed (the C tests and the
three `resolve_backend` tests are gone; new: `debug_print_emits_nothing_yet`), basics ok,
cells ok; `conway -s 0` and `stencil` run; `matmul` aborts at `matmul.imp:41` as triaged in
Q34; the debug stdout of `basics` already matches `examples/basics/expected_debug.stdout`.
Deviations: (1) `CGL` treats `Stmt::DebugPrint` as a no-op until S20, even with
`ctx.debug_print`, so `basics` builds in the debug profile (see Q36). (2) `tests/cli.rs`
needed no change: it only breaks at `LOWER`. (3) TODO.md items that S16 rewrites against
`CGL` (zero-fill, repeated bound checks, fold split check, the `lb`/`ub` abort message, the
`matmul` item) were left for S16.

### F17
Files: `imp_lang/src/cg/codegen_ffi.rs` (`llvm_tuple_result` also asserts the
`#[repr(C)] struct IMP_tuple__i32_arr__i32 { f0: ImpArrayRaw, f1: i32 }` and the
`pub fn f(arg0: ImpArray<i32>, arg1: i32) -> Result<(ImpArray<i32>, i32), ImpError>` signature,
both unchanged from the C test). Tests: `llvm_tuple_result` passes; basics ok, cells ok;
459 unit tests passed, 4 failed, all pre-existing: `imp_files_parse`, `imp_files_lower_and_validate`,
`imp_files_pass_atp` and `stdlib_is_fully_typed_and_resolved` read `stdlib.imp` raw, which is a
minijinja template since commit 0e60d20 ("expected a function definition, found LBrace").
Deviations: none.

### S16
Files: `CLAUDE.md` (the compiler emits LLVM IR and an object; `imp_core::rt`; `test.sh` runs
`cells`), `doc/architecture.md` (one pipeline tail `CGL, OBJ, CGRS`, no `--backend`; the code
generation section names `CGL`/`OBJ`/`CGRS` and `imp_core::rt`; the "Adding an `Expr` node"
checklist), `doc/glossary.md` (dispatch wrapper generated by `CGL`), `imp_lang/src/cg/llvm.rs`,
`imp_lang/src/cg/llvm/{tensor,fold,dispatch}.rs`, `imp_lang/src/cg/{names,dispatch_plan}.rs`,
`imp_lang/src/tc/{type_infer,rules}.rs` (docs only: `CGC` becomes `CGL`, and the `CGL` headers
state CGC's still-relevant Edge cases themselves: row-major cell position, a run-time
`iv < []` running once, no wrapper for a family reached only through `Callee::Udf`, a fold's
wrapper reaching its family), `TODO.md` (zero-fill, repeated bound checks, fold split check
and `fold_cells` items rewritten against `CGL`; `sumlast_on_2x2x3` re-pointed at
`fold::sum_of_rows`; the `lb`/`ub` abort-message item dropped, because `CGL`'s `BoundLength`
reports the comprehension's `<file>:<line>`; the `matmul` item without C; new: mapping Rust
triples to LLVM triples). Tests: 457 unit tests passed, imp_core 7 passed, basics ok, cells
ok; `tests/cli.rs` `lower_breakpoint_on_stdlib_shows_the_ir` fails, pre-existing (it lowers
`stdlib.imp` raw, a minijinja template since commit 0e60d20, as in F17).
Deviations: (1) The old `codegen_c.rs` is not in `HEAD` (S15 is committed), so it was read from
`278f8b0^`. (2) There is no `tutorial/` directory, so nothing changed there (`CLAUDE.md` still
names it). (3) `scripts/README.md` needed no change (S15 updated it). (4) Remaining grep hits
are intended: `extern "C"`/`repr(C)`/"C calling convention" (the ABI), "like C's `uint32_t`"
in `CF`, "C standard library" in `doc/intrinsic.md`, single-letter `c` variables, and the
design docs' history. Not changed, outside the step's files: `.claude/agents/critic.md`
(`codegen_c`), `.claude/agents/reviewer.md` and `.claude/skills/refine/SKILL.md` still speak
of a C backend and "a later LLVM backend".
### S17
Files: `imp_lang/src/tc/rules.rs` (`meet_type`, used by `array_type` and `tensor_type`; header
and docs; tests `meet_types`, `type_of_array_meets_its_elements`, and updated
`type_of_array`/`type_of_tensor_with_several_partitions` assertions), `imp_lang/src/tc/type_infer.rs`
(header only). Tests: 459 unit tests passed, basics ok, cells ok; `conway` and `stencil` run;
`matmul` aborts as before (Q34); `tests/cli.rs` `lower_breakpoint_on_stdlib_shows_the_ir` fails,
pre-existing (as in S16). Snapshot: no change other than panic thread ids (270 files), so no
existing example has a non-scalar cell or literal whose type changes. The stdlib is not covered
by the snapshot (it is a minijinja template), but it builds for basics and cells.
Deviations: (1) `array_type` drops its separate `same_rank` check, which `meet_type` subsumes.
(2) Its error message becomes "array element <i> differs from an earlier element in base type,
rank or a constant extent": two constants are now an error, and the element is compared with
the meet of the earlier elements, not with element 0. (3) `meet_type` keeps identical patterns
as they are (like `join_type`), so `i32[d:s]` with itself stays a segment instead of failing
the "known axes" rule.
### F18
Files: `imp_lang/src/tc/rules.rs` (new `TypeError::ElementsDiffer { index, earlier, other }`
returned by `array_type`, `earlier` being the meet of the elements before `index`; the
`type_of_array` and `type_of_array_meets_its_elements` assertions check it; the "join" test
comment says "meet"), `imp_lang/src/tc/type_infer.rs` (formats it as "array element <i>
differs from the earlier elements in shape or base type: `<earlier>` and `<other>`", like
`BodiesDiffer`; header; new test `array_literal_elements_that_differ`), this doc's Typing
paragraph. Tests: 460 lib unit tests passed, basics ok, cells ok; `tests/cli.rs`
`lower_breakpoint_on_stdlib_shows_the_ir` fails, pre-existing (as in S17).
Deviations: (1) `type_infer.rs` was not in the step's files, but only `TI` can name pattern
variables, so the message is formatted there as for `BodiesDiffer`. (2) (c): the step's wording
("`T[_:_]` only when the cell's rank is unknown") does not match the code either: the result
is `T[_:_]` only when the length of `ub` is unknown, and a cell of unknown rank stays a
segment (`i32[_,d:s]`, check finding 5). The Design now says that, plus the known rank wins.
### S18
Files: `examples/cells/src/main.rs` (asserts `sel([1], [[1, 2], [3, 4]]) = [3, 4]` and
`sel(0, [[1, 2], [3, 4]]) = [1, 2]` through the host wrapper), `imp_lang/src/cg/llvm/tensor.rs`
(JIT tests `partial_sel`: `[1]` gives the row `[3, 4]`, `[]` the whole array, `[1, 0]` the
rank-0 cell `3`; `partial_sel_with_a_scalar_index`). The stdlib's `cat`/`sel` and the cells
instances were already in place (Q37) and needed no change; they work now that atp-segments
fixed the segment binding. Tests: `scripts/test.sh`: 547 unit tests passed, basics ok, cells ok.
Deviations: `imp_lang/src/cg/llvm/tensor.rs` is not in the step's files; it is an unplanned,
test-only file (the JIT tests live there because the comprehension runs them).
### F19
Files: `examples/cells/src/main.rs` (asserts that `sel([0, 0, 0], m)`, an index longer than
the rank, returns `Err(NoMatchingUdf { function: "sel" })`), `imp_lang/src/cg/llvm/tensor.rs`
(the `SEL` comment names `examples/cells/src/cells.imp` as the reference copy; new JIT test
`partial_sel_of_an_empty_cell`: `sel([0], i32[2,0])` gives shape `[0]`, no data), this doc
(the S18 log names `tensor.rs` as an unplanned test-only file). Tests: `scripts/test.sh`:
548 unit tests passed, basics ok, cells ok.
Deviations: none.

### S19
Files: `imp_core/src/rt.rs` (`mod print`, `BaseCode::from_u32`, `imp_rt_debug_print` now
formats the whole entry; an unknown base code prints `<header> ? = ?`), new
`imp_core/src/rt/print.rs` (the formatter on safe slices, with the Design's format tests:
scalar, vector, rank 2, 3 and 4, empty `i32[2,0]` and others, truncated `i32[1000,1000]`, an
axis of 7, no truncation at exactly 1000, floats, bool, every base name, tuples),
`imp_core/src/array.rs`. Tests: `scripts/test.sh`: 565 unit tests passed, basics ok, cells ok.
Deviations: (1) `ImpArrayRaw`'s fields became `pub(crate)` (`array.rs`, not in the Files list)
so `rt` can read a raw value. (2) Two layout cases the Design leaves open, decided by its
"sit under the opening brackets" rule: a multi-line array inside a tuple is indented from its
own start column (`([[1, 2],⏎  [3, 4]], [[1, 2],⏎            [3, 4]])`); an array with no
elements prints every level on one line (`i32[2,1,0]` is `[[[]], [[]]]`), generalising the
Design's `[[], []]`.

### F20
Files: `imp_core/src/rt/print.rs` (strides wrap, the element count saturates; an empty value
truncates every axis longer than 6 through the shared `shown`; header and tuple doc reworded;
tests `empty_with_huge_extents` for `[usize::MAX, 0]`, `[0, 2^33, 2^33]`, `[7, 1, 0]`, and the
exact-string `truncated_rank_3` for `i32[7,2,72]`), `imp_core/src/rt.rs` (`value` returns
`None` when `len` is not the checked product of the extents, so the entry is `<header> ? = ?`;
header edge case added and its long line wrapped; test `debug_print_len_mismatch`), this doc
(the Design's empty-array line). Tests: `scripts/test.sh`: 568 unit tests passed, basics ok,
cells ok.
Deviations: none.

### S20
Files: `imp_lang/src/cg/llvm/fundef.rs` (`FunGen::debug_print` replaces the Q36 no-op: the
header from `loc`, an entry-block array of `{ i32 base, %ImpArrayRaw }` values, a scalar boxed
into an entry-block slot as a rank-0 raw, one value per tuple element; `base_code`; tests
`debug_print_only_with_the_flag` and `debug_print_writes_entries_to_stderr`, the exact stderr
of an `i32`, a `bool` and an `i32[2,2]`, replacing `debug_print_emits_nothing_yet`),
`imp_lang/src/cg/llvm/test_jit.rs` (`child_stderr`: re-runs one test in a child and returns its
stderr), `imp_lang/src/cg/llvm.rs` (header edge case), `imp_lang/src/tc/type_infer.rs` (test
`debug_print_of_a_tuple_is_accepted`). Tests: `scripts/test.sh`: 570 unit tests passed, basics
ok, cells ok; `cargo run -p basics` stdout matches `examples/basics/expected_debug.stdout`
exactly, and its stderr holds the four `basics.imp:65` entries.
Deviations: (1) `test_jit.rs` and `cg/llvm.rs` are not in the step's files (test helper,
header). (2) CGL does not test `ctx.debug_print` itself: `LOWER` already drops the statement
without it. (3) No tuple stderr test: a tuple cannot reach CGL before S21. Resolved by Q39
(a): the tuple path stays in `debug_print` (D13), marked as reachable from S21, and the tuple
child test moved to S21's "Done when"; S20's "Done when" now names a scalar and a matrix.

### F21
Files: this doc (D13 says `LOWER` drops `debug_print` without `ctx.debug_print`, so `CGL`
does not check the flag), `imp_lang/src/cg/llvm/fundef.rs` (the doc of `loc` names
`imp_rt_fail` and `imp_rt_debug_print`; comment only). Tests: `scripts/test.sh`: 570 unit tests passed, basics ok,
cells ok.
Deviations: none.

### S21
Files: `imp_lang/src/cg/llvm/fundef.rs` (`Cx::value_type` gives a tuple an LLVM struct of its
elements, `Cx::is_scalar` is `false` for a tuple, `Cx::tuple_struct_type`; `FunGen::tuple`,
`FunGen::proj`, `FunGen::represent_as` (boxing per tuple element) used by calls, `Cond`
branches and the body's result; `FunGen::store_tuple` fills the family's tuple struct in the
thunk; `base` panics on a tuple instead of `todo!`; header; tests
`debug_print_of_a_tuple_is_one_entry`, `tuple_from_a_conditional`,
`tuple_result_and_projections`, `tuple_struct_fields_follow_the_family`),
`imp_lang/src/cg/llvm.rs` (passes each UDF's family tuple struct to `emit_udf`; header),
`imp_lang/src/cg/codegen_ffi.rs` (two stale comments about S21 removed),
`examples/cells/src/{cells.imp,main.rs}` (`divmod(7, 2) = (3, 1)`). Tests: `scripts/test.sh`:
574 unit tests passed, basics ok, cells ok.
Deviations: (1) `cg/llvm.rs` and `cg/codegen_ffi.rs` are not in the step's files: `emit_udf`
needs the family's `TupleStruct`, which only `codegen_llvm` has (via `link_names`), and both
headers named S21 as missing. (2) `test_jit.rs` is unchanged: the existing `jit` and
`child_stderr` sufficed. (3) The thunk now emits through a `FunGen` with no variables (as
dispatch wrappers do), so it can box a tuple element. (4) Tuple results through a dispatch
wrapper are still `todo!` (Q40). (5) The Design's host result `(ImpArray::scalar(3),
ImpArray::scalar(1))` is `(3u32, 1u32)` on the host, since `CGRS` returns a scalar field as a
plain scalar (D4).

### F22
Files: `imp_lang/src/cg/llvm/dispatch.rs` (`Wrapper::ret`, built in `declare_wrapper` from
`scalar_positions` or the family's `TupleStruct`; `emit_wrapper` and `call_wrapper` convert
with `represent_as`; both `todo!`s gone; header; test `tuple_result_through_a_wrapper`),
`imp_lang/src/cg/llvm/fundef.rs` (`Cx::value_type` is `pub(super)`; header wrapped and the
shared-buffer limitation added; `debug_print` converts the tuple once; the `store i8` IR assert
dropped), `imp_lang/src/cg/llvm.rs` (header: stale S21 limitation removed, tuple results of
wrappers), this doc (D12, the `divmod` host line). Tests: `scripts/test.sh`: 575 unit tests
passed, basics ok, cells ok.
Deviations: the new JIT test sits with the other wrapper tests in `dispatch.rs`, so
`test_jit.rs` is unchanged (its helpers sufficed). This is a placement choice, not a change of
scope: the wrapper tests live in `dispatch.rs`, and `test_jit.rs` holds only helpers (F23).

### F23
Files: `imp_lang/src/cg/llvm/dispatch.rs` (test `scalar_tuple_result_through_a_wrapper`: two
overloads of `f -> (i32, bool)` through a wrapper, the `bool` read as one byte from `g`'s thunk
struct), this doc (F22 log note). Tests: `scripts/test.sh`: 576 unit tests passed, basics ok,
cells ok.
Deviations: none.

### F24
Files: `imp_lang/src/cg/llvm/dispatch.rs` (tests: `scalar_tuple_result_through_a_wrapper`
reads the `bool` field as `u8` and asserts `(1, 1)` and `(2, 0)`; both tuple wrapper tests
check through a new helper `assert_g_calls_the_wrapper_of_f` that the CGL IR of `g` holds a
`call fastcc ... @IMP_f__i32(` line). Tests: `scripts/test.sh`: 576 unit tests passed, basics
ok, cells ok.
Deviations: none.

### S22
Files: `imp_lang/src/cg/llvm/fundef.rs` (`array` takes the `Let`'s span and hands a literal
whose elements are not all surely scalars to the new `array_of_cells`: shape `[k] ++` the
first element's shape, element count by `extent_product`, each element's data `memcpy`'d,
scalars boxed; new helpers `is_aks` and `cell_shape_check`, which tests the rank before the
extents; tests `literals_of_cells` (`pairs(5)`, run-time-shaped and empty cells, a scalar boxed
next to an any-rank element), `literal_cell_check_only_where_needed` (IR),
`literal_cell_shape_aborts`, `literal_cell_rank_aborts`, `literal_cell_shape_unchecked`),
`imp_lang/src/cg/llvm.rs` (header: literal edge case, the `CellShape` check, S22 removed
from Limitations), `examples/cells/src/{cells.imp,main.rs}` (`pairs`). Tests:
`scripts/test.sh`: 581 unit tests passed, basics ok, cells ok.
Deviations: (1) D10 says each element whose type is not AKS is compared with element 0. The
check is skipped only when both element 0 and the element are AKS, because a non-AKS element
0 next to an AKS element is not proven equal by `TI` either (the meet keeps the constant).
(2) The element count of the literal's shape uses `extent_product` (`ShapeOverflow`), which
D10 does not mention; `k * cell_len` could otherwise wrap, e.g. `[r, r]` of a huge `bool`
array.

### F25
Files: `imp_lang/src/cg/llvm/fundef.rs` (`array_of_cells`: the element count is one
`umul.with.overflow(k, cell_len)`, failing with `ShapeOverflow` and reporting the result's
shape, instead of the `extent_product` loop), this doc (D10's "Literal" bullet: the
overflow-checked element count and the both-AKS rule for skipping the cell-shape check).
Tests: `scripts/test.sh`: 581 unit tests passed, basics ok, cells ok.
Deviations: none.

### F26
Files: `imp_lang/src/cg/llvm/rt.rs` (new `umul_with_overflow(module, usize_t)`, the one lookup
of the intrinsic; used by `imp.alloc`; header mentions it), `imp_lang/src/cg/llvm/fundef.rs`
(`reshape` and `array_of_cells` use it; new IR test
`literal_length_overflow_checked_without_loop`: the `[x, a]` literal's `.body` holds
`umul.with.overflow` and the `ShapeOverflow` fail call and no `loop:` block, checked without
`ctx.checks`), `imp_lang/src/cg/llvm/fold.rs` (`extent_product` uses it). Tests:
`scripts/test.sh`: 582 unit tests passed, basics ok, cells ok. The new test fails when the
`fail_unless` in `array_of_cells` is removed (tried, then restored).
Deviations: none.

### F27
Files: `imp_lang/src/cg/llvm/rt.rs` (`umul_with_overflow(b, module, usize_t, x, y)` now emits
the call and returns `(product, overflowed)` as `IntValue`s; header and `///` doc updated; used
by `imp.alloc`), `imp_lang/src/cg/llvm/fundef.rs` (`reshape`, `array_of_cells`),
`imp_lang/src/cg/llvm/fold.rs` (`extent_product`). No call site outside the helper extracts
fields from the `umul.with.overflow` result. Tests: `scripts/test.sh`: 582 unit tests passed
(including `literal_length_overflow_checked_without_loop`), basics ok, cells ok.
Deviations: the product in `imp.alloc` loses its IR value name `%bytes` (the helper names
nothing); no test or code reads it.

### S23 2026-12-16
Files: `imp_lang/src/cg/llvm/tensor.rs` (`tensor` hands a comprehension whose cells are not
all surely scalars to the new `tensor_of_cells`: the cell type is the `meet_type` of the bodies'
types; `closed_cell_shape` builds a closed cell's shape from the pattern variables and the
result (frame ++ cell) is allocated up front by `alloc_cells`, otherwise the first body that
runs allocates it from its cell's shape; each cell is `memcpy`'d at `position * cell length`;
with `ctx.checks`, a cell whose body type is not AKS is compared with the result's cell shape;
header; tests `closed_cells` (`rows`, `rows(i32[0,3])`, `whole`, `colsum`, with and without
checks), `lazily_allocated_cells` (with zero fill), `lazy_allocation_only_when_not_closed`,
`cell_shape_aborts` (the Design's `g(0)`/`g(1)` example)), `imp_lang/src/cg/llvm/fundef.rs`
(`is_aks` and `cell_shape_check` become `pub(super)`), `imp_lang/src/cg/llvm.rs` (header:
edge case and limitation), `examples/cells/src/{cells.imp,main.rs}` (`add` for `i32`, `rows`,
`whole`, `colsum`; host asserts for `rows` on `[[1, 2], [3, 4]]` and `i32[0,3]`, `whole([1, 2,
3])`, `colsum([[1, 2, 3], [4, 5, 6]])`). Tests: `scripts/test.sh`: 586 unit tests passed,
basics ok, cells ok.
Deviations: (1) A space where no body runs and whose cell is not closed cannot be a
compile-time `todo!`, since whether a body runs is only known at run time; it emits
`llvm.trap` instead (SIGILL), to be replaced by the dry run in S24. (2) `fundef.rs` and
`cg/llvm.rs` are not in the step's files (two visibility changes; the header named S23 as
missing). (3) A closed cell's element count is overflow-checked by `extent_product` even when
the frame is empty, so a cell shape whose count overflows fails with `ShapeOverflow` although
no cell is built.

### F28 2026-12-16
Files: `imp_core/src/rt.rs` (new `FailKind::NoCellShape = 11`, its message and a case in the
message table test), `imp_lang/src/cg/llvm/tensor.rs` (the `llvm.trap` for a space where no
body runs and whose cell is not closed is now `fail_unless(..., NoCellShape, ...)`; header;
`lazy_allocation_only_when_not_closed` greps for the `imp_rt_fail` call; new tests
`empty_space_without_closed_cell_aborts`, `closed_cell_with_a_segment` (`rep` on rank 2 and
rank 0, with and without checks), `closed_cell_shape_aborts` (`bad`/`g`)),
`imp_lang/src/cg/llvm.rs` (header: "traps" becomes "fails with `NoCellShape`"), this doc
(Q42, Q43, D6). Tests: `scripts/test.sh`: 589 unit tests passed, basics ok, cells ok.
Deviations: (1) The placeholder message needs a `FailKind` of its own, since no existing kind
fits, so `imp_core/src/rt.rs` and D6 change although not in the step's files; S24 may drop
the kind again. (2) `cg/llvm.rs`'s header also said "traps" and is updated. (3) The abort
test does not call `twice`, whose frame is always `[2]`; it uses `none`, the same comprehension
over `iv < [0]`.

### F29 2026-12-17
Files: `imp_lang/src/cg/llvm/tensor.rs` (tests only: `closed_cell_with_a_segment` now uses a
`REP` source with `rep` and `rep0` (`{ a | iv < [0] }`, results `[0, 2, 3]` and `[0]`), and
asserts that its CGL IR has no `NoCellShape` `imp_rt_fail` call; new test
`closed_cell_overflow_in_empty_frame_aborts`). Tests: `scripts/test.sh`: 590 unit tests
passed, basics ok, cells ok.
Deviations: (1) The overflow test gets its closed cell from a constant extent
(`fn mk() -> i32[usize::MAX, 2]`, whose body never runs), not from pattern variables: a
pattern-variable extent can only come from a real argument array, and the host cannot build
one whose shape overflows. A cell type `i32[k:s]` with `s` a vector argument is not closed
(it took the `NoCellShape` path).

### S24 2026-12-17
Files: `imp_lang/src/cg/llvm/clone.rs` (new: `CloneKind`, `Original`, `Clones` (declared map
and worklist), `emit_pending`; `FunGen::{callee_fn, shape_position, store_shape, shape_of,
dry_run, load_elem_if, null}`; tests `dry_selection_of_an_empty_array` (with and without
checks), `clones_only_where_needed`, `dry_run_through_a_wrapper` (`.shape` and `.dry` wrapper
clones calling the UDFs' clones), `nested_dry_run_and_conditional`, `dry_run_that_aborts`
(Q18, `AllocOverflow`), `dry_run_prints_nothing`), `imp_lang/src/cg/llvm/fundef.rs`
(`FunGen::{dry, shape_var}`, `Cx::shape_t`, `Callees::clones`, `emit_body` takes the clone
kind, `call`/`call_callee`/`call_udf` take `shape` and call through `callee_fn`, `cond`
passes the shape position to its branches, `debug_print` emits nothing in dry mode, `sel`
guards its load in dry mode and skips its check; header), `imp_lang/src/cg/llvm/tensor.rs`
(the `NoCellShape` failure becomes the dry run, into a block named `dry`; `branch_if_null`
names its block; `set_iv` is `pub(super)`; `null` moved to `clone.rs`; header; tests
`empty_space_without_closed_cell` (replaces the abort test; an empty frame and a frame no
partition covers), `dry_run_through_partial_sel` (`sums(i32[0,3]) = [0, 0, 0]` through the
rank-polymorphic `sel`, with and without checks), `lazy_allocation_only_when_not_closed` and
`closed_cell_with_a_segment` look for the `dry` block), `imp_lang/src/cg/llvm/dispatch.rs`
(`emit_wrapper` takes the function and the clone kind; `call_wrapper` takes `shape`;
header), `imp_lang/src/cg/llvm/fold.rs` (passes `shape = false`), `imp_lang/src/cg/llvm.rs`
(`mod clone`, drains the clone worklist; header), `imp_core/src/rt.rs` (`NoCellShape`
removed), `examples/cells/src/{cells.imp,main.rs}` (`show`; host asserts for
`colsum(i32[0,3])` and `show`), this doc (D6). Tests: `scripts/test.sh`: 597 unit tests
passed, basics ok, cells ok.
Deviations: (1) `dispatch.rs`, `fold.rs`, `cg/llvm.rs` and `imp_core/src/rt.rs` are not in
the step's files: wrapper clones, the new `shape` argument of `call_callee`, draining the
worklist, and dropping `NoCellShape`, which D6 and Q42 limit to before S24. (2) A variable is
in shape position only if the block's last statement defines it and it is not surely a
scalar, so no other statement can read the placeholder raw (null `data`) that a `.shape`
call leaves. (3) The dry run's result is allocated zero-filled, since its frame may be
non-empty with no partition covering it. (4) `examples/cells`'s `colsum(i32[m,n])` has the
closed cell `i32[n]`, so `colsum(i32[0,3])` needs no dry run there; the dry run through the
rank-polymorphic `sel` is tested by the JIT test `dry_run_through_partial_sel` with
`sums(i32[m,d:shp])`, whose cell is `i32[_:_]`.

### F30 2026-12-17
Files: this doc (Q44-Q47; the Design's `colsum` example is rank-polymorphic,
`i32[m,d:shp]`), `examples/cells/src/cells.imp` (`colsum` is rank-polymorphic, so the
existing host assert `colsum(i32[0,3]) = [0, 0, 0]` runs a dry run through `sel.shape`,
visible in `-b CGL`), `imp_lang/src/cg/llvm/tensor.rs` (the `iv < []` path takes `iv`'s
buffers from `imp.alloc` where the body's value is a `usize` array; header; test
`empty_iv_returned_from_a_function`, directly and through a `.shape` clone; it segfaults
without the fix; the `cells()` doc notes its rank-2 `colsum`). Tests: `scripts/test.sh`:
598 unit tests passed, basics ok, cells ok.
Deviations: (1) The `iv < []` path puts `iv` on the heap instead of copying the cell: a
copy keyed on `ret == iv` misses a value that aliases `iv` through a call (`id(iv)`) or a
`Cond`, and copying `iv` costs the same two allocations. Only a `usize` array body can be
`iv`, so other bodies keep the allocas. (2) `examples/cells`'s rank-2 `colsum` is replaced,
not joined by an overload: with both, dispatch could pick the rank-2 instance for
`i32[0,3]`, which needs no dry run. The rank-2 `colsum` stays in the JIT tests' `cells()`.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-15

Verdict: pass
Tests: scripts/test.sh gives 415 unit tests passed, 0 failed, and basics ok. There are no pre-existing failures.

S1 is a pure rename, and it is complete. `grep` finds no `c_names` or `CNames` left in any `.rs` file. No string literal or emitted output changed, so the generated `.h`/`.c`/`.rs` cannot differ.

I did not re-run `scripts/snapshot.sh` against HEAD. Comparing would need a HEAD build, and I could not make one without writing to git. I relied on the log's "snapshot identical (210 files)", which is plausible because only identifiers changed.

Findings:
1. [docs] doc/design/llvm-codegen.md, S1 Implementation log: the log lists `doc/architecture.md` as changed and records its rename as a deviation. The working tree has no change to that file. HEAD (105c94a) already says `cg::link_names` at architecture.md:169. Either the edit was committed along with the plan, or the log describes work that is not in this diff. The deviation claim is harmless but inaccurate. Fix: drop `doc/architecture.md` and the deviation from the S1 entry, or say it was already done in HEAD.
2. [nit] imp_lang/src/cg/names.rs:1-12: the first line of the `//!` header now says "Link names", but the body still says "C has no overloading" and "returns a C struct named after its layout". The plan's D15 says "C names" becomes "link names". Both statements are still true while the C backend exists, and S16 rewrites headers anyway. Optional: change "C has no overloading" to "Symbols have no overloading" now, so the header does not depend on C.
3. [nit] TODO.md:120 and TODO.md:138 still say "C names" / "mangled C name". They are outside S1's file list, so leave them for S16.

### S2 2026-12-15

Verdict: pass (two small doc fixes suggested)
Tests: scripts/test.sh: 417 unit tests passed, 0 failed; basics ok. I did not re-run snapshot.sh. The implementation log says the snapshot is identical (210 files), and none of the changed code affects `-b` output for existing flags.

Checked:
- `Ctx` has the planned fields `checks`, `file`, `target`, `backend` and `line_starts`, with the right defaults (`<input>`, `None`, `C`).
- `line_starts` uses byte offsets, and `Span` positions are byte offsets from the lexer too. `line_of` is 1-based. The unit test covers an offset on the newline itself, an empty line, the end of input after a final newline, and an empty source.
- `compile` fills `line_starts` right after `RD`, and it is the only place that writes it.
- In the CLI, `--checks` and `--backend c|llvm` (case-insensitive, default `c`) work. An invalid value is rejected with the list of possible values.
- `main.rs` sets `ctx.file` to the input path as given.
- Every deviation in the log is minor and changes no semantics: where `Backend` and `line_starts` live, and no `--target` flag (the plan names none). None of them needs a question.

Findings:
1. [docs] /home/jordy/Documents/imp-lang/doc/architecture.md:56: it still says "`Ctx` is read-only: `--debug-print`, `validate`, the module name, and the current phase". That is now incomplete, and `compile` writes `line_starts`. D2's rule is that `compile` is the only writer and phases only read `Ctx`. Fix: one line naming the new fields and that rule. It could also wait for S16, but S1 already kept this file current.
2. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs:45: the `Ctx` doc ("CLI options, the module name, and the phase that runs") does not mention the source data (`file`, `line_starts`) or that `compile` writes `line_starts`. `target` has no CLI flag, so "CLI options" does not cover it either. Fix: extend the sentence.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/main.rs:32: `--backend llvm` is accepted but has no effect until S4; it silently produces C output (checked with `-b CGC`). This is expected from the plan's step order. A comment saying "until S4" on `Backend` would make that clear.

### F1 2026-12-15

Verdict: pass
Tests: scripts/test.sh reports 417 unit tests passed, 0 failed, and basics ok. There are no failures, pre-existing or new.

Both F1 "Done when" items are met.
- /home/jordy/Documents/imp-lang/doc/architecture.md (around line 56) now names the new `Ctx` fields and states D2's rule: phases only read `Ctx`, and `compile` is the only writer (it fills `line_starts` after `RD`). This matches the code: lib.rs:24 is the only place that assigns `line_starts` outside the tests, and the driver sets `phase`.
- The `Ctx` doc comment in /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs covers `file`, `line_starts` and `target`, not only the CLI options.
- No unplanned files were touched for F1. The only deviation in the log is the clarification that "the driver sets the current phase". It is a factual refinement, not a design change, so it needs no question.

Findings:
1. [nit] doc/architecture.md:56: `validate` is written without its `--` prefix, while the other entries in the same list (`--debug-print`, `--checks`, `--backend`) are written as flags. The CLI flag is `--validate` (main.rs:37). Write it as `--validate`.
2. [nit] imp_lang/src/driver.rs:61: the `backend` field (and `module_name`, which was already undocumented before this change) has no `///` doc, although every other new field has one. Suggest something like "Which code generator ends the pipeline (`--backend`), until S15."
3. [nit] doc/architecture.md:56–58: "`compile` is the only writer" reads as covering all of `Ctx`, but `main.rs` (and later `build_module`) set `file`, `checks`, `backend` and so on before `compile` runs. The intent is clear from context. Optionally say "during compilation, `compile` is the only writer".

### S3 2026-12-15

Verdict: pass (with small fixes recommended)
Tests: scripts/test.sh: 421 unit tests passed, 0 failed; basics ok. The 4 new tests in `imp_core::rt` pass (`cargo test -p imp_core`). No pre-existing failures.

Step S3 is met. `/home/jordy/Documents/imp-lang/imp_core/src/rt.rs` has `FailKind` (all 10 D6 kinds), `BaseCode`, `#[repr(C)] ImpRtVal` and `imp_rt_fail` (one message per kind, a single `write_all` on locked stderr, then `abort`). It also has the stub `imp_rt_debug_print` that prints only the header. `imp_lang` now depends on `imp_core`, and there is no dependency cycle. `ImpArrayRaw` is `#[repr(C)]` with fields `{len, dim, shp, data}`, which matches D5. No unplanned files changed. The other modified files belong to S1, S2 and F1.

Findings (most severe first):
1. [design] imp_core/src/rt.rs:105-107 (plan D6): `NoMatchingUdf` carries the family name in `loc`, so a failed dispatch inside IMP can never report where it happened. The Design (Runtime errors) says every runtime error names "where known, the IMP source location", and the call site's span is known at codegen time. Fix: before S13 makes this ABI fixed, pass the name separately, for example as a second string or in `loc` as "<file>:<line>: `name`". This needs a plan or question entry.
2. [bug, minor] imp_core/src/rt.rs:109-121: `a[0]` / `b[0]` panic when the IR passes a shorter slice than the kind expects (a codegen bug). In `extern "C"` the panic becomes an abort with "panic in a function that cannot unwind", and the intended line is lost. The header promises this robustness only for an unknown `kind`. Fix: use `a.first()` and fall back to `shape(a)`, or print "?".
3. [docs/process] Implementation log S3 lists four deviations, and none has an answered question in Questions: `unsafe extern "C"`, no prefix for `NoMatchingUdf`, self-chosen message wording, and the unknown-kind message. The log template says the user must approve deviations before check. The wording choice is the one that matters, because these lines are what users see. Fix: add an answered Q, or have the user confirm.
4. [test, nit] rt.rs:205 `assert_eq!(cases.len(), FailKind::ALL.len())` checks only the count, so a duplicated kind could hide a missing one. Comparing the set of kinds would catch that. `imp_rt_fail` itself (stderr line plus abort) is untested. The plan only asks for message tests here, so that coverage is expected later through `assert_aborts` (S9).
5. [nit] rt.rs:181-183: the stub writes the header and the newline with two `write_all` calls. stderr is locked, so it is harmless, but the Design requires a single write per entry. Make sure S19 builds one buffer.

### F2 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 423 unit tests passed, 0 failed (imp_lang and imp_core); basics ok. `cargo test -p imp_core`: 6 rt tests pass. No failures, including pre-existing ones.

F2 meets its plan. In /home/jordy/Documents/imp-lang/imp_core/src/rt.rs, `imp_rt_fail` now takes `name, name_len` right after `loc`, in the order D6 gives. `NoMatchingUdf` puts the call site first as `<loc>: ` and uses `name` for the family. The number kinds read `a`/`b` with `first()` and print `?` when a slice is too short, so a short slice no longer panics. The `//!` header has the Edge cases/Limitations layout from doc/conventions.md. The planned tests are there: `NoMatchingUdf` with and without a loc, and short slices. The log reports no deviations, which matches the code, and D6 in the design doc was updated to the same signature. Nothing outside the planned files changed.

Findings (both minor):
1. [nit] imp_core/src/rt.rs `shape()` / D6 "a missing number ... prints as `?`": for the shape-valued kinds (OutOfBounds, CellShape, ReshapeCount, FoldSplit, ShapeOverflow), a short slice is printed as it is. A slice that is wrongly empty because of a codegen bug therefore prints `[]`, which looks the same as a real rank-0 shape, so the message can mislead without showing that anything is wrong. The implementation log chose this on purpose. Suggested fix: change the wording in D6 and the header to "a missing *number* prints as `?`; shapes are printed as passed". The code can stay as it is.
2. [nit] imp_core/src/rt.rs `fail_message` `NoMatchingUdf`: an empty `name` prints "no UDF of `` accepts these arguments". This only happens through a codegen bug, so it is harmless. If you want a fix, fall back to "no UDF accepts these arguments".

### S4 2026-12-15

Verdict: pass

Tests: `scripts/test.sh` passed: 429 unit tests, 0 failed; basics ok. `cargo build --workspace` builds. There are no pre-existing failures.

All of S4's "Done when" criteria are met:
- `--backend llvm -b obj` on an empty file prints `object: 480 bytes` (rc 0).
- `-b cgl` prints IR that has the triple, the data layout and the runtime declarations.
- `--backend llvm -o <dir>` writes `.ll`, `.o` and `.rs`.
- The ELF magic test, the 32-bit `usize` test and the unknown-triple panic test (D2 message) all pass.
- The C path is unchanged apart from destructuring `Native::C` in the `run_c` test helper.
- A program with a UDF hits `todo!("UDFs in CGL (S6)")` (D16).
- `scripts/phases.sh` lists CGL and OBJ with their headers without needing a change.

Findings (most severe first):
1. [bug, minor] `imp_lang/src/main.rs` / `driver.rs`: a breakpoint on a phase the selected backend does not run exits 0 and prints nothing. Both `-b cgl` (default C backend) and `--backend llvm -b cgc` do this. `scripts/run.sh f.imp cgl` cannot pass `--backend`, so it also prints nothing until S15. The 28 empty `cgl`/`obj` snapshot files the log mentions are this symptom. A user or agent will read empty output as "CGL emits nothing". Suggested fix: in `main.rs`, reject a `-b` phase that is outside the backend's tail (CGH/CGC need C, CGL/OBJ need LLVM). Or have `run.sh` add `--backend llvm` for `cgl`/`obj`.
2. [docs] `doc/design/llvm-codegen.md`, Implementation log S4: the template says deviations need the user's approval before check, but no S4 deviation has a matching answered question. Most are harmless:
   - `obj` is a `Vec<u8>`.
   - OBJ takes `&str`.
   - The runtime declarations stay in `llvm.rs` for now.

   One is a real choice: the `generic` CPU with no target features. It sets codegen quality (no AVX and so on) for every module. That is consistent with rustc's default, but it was never asked. Record it as a question, or add it to D1 as a decision.
3. [docs] `doc/architecture.md:13`: the pipeline diagram still shows only `CGH, CGC, CGRS → .h, .c, .rs`. Line 198 and `scripts/README.md:31` still say `CGC`. The plan defers the docs to S16, but the diagram now misdescribes the `--backend llvm` tail. A one-line mention of the alternative tail would keep it accurate until then.
4. [test, nit] `imp_lang/src/cg/object.rs` tests: the ELF test hard-codes `x86_64-unknown-linux-gnu`, so it fails on an LLVM built without the X86 target. Acceptable for now, but host-only CI on another arch would break.
5. [nit] `imp_lang/src/cg/llvm.rs:45`: `p.fundefs.len() > 0` should be `!p.fundefs.is_empty()` (clippy `len_zero`).
6. [nit] `imp_lang/Cargo.toml:18`: cargo warns that `imp_core` is an unused dependency. It is carried over from S3; S6/S9 will use it, but the warning shows on every build until then.

### F3 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 432 unit tests passed, 0 failed; basics ok. No failures.

I checked all three items against the "Done when" criteria, and each works:
- `scripts/run.sh <empty>.imp cgl` prints the IR (triple, data layout, the runtime declarations) and `OBJ` prints `object: 480 bytes`.
- `--backend c -b cgl` and `--backend llvm -b cgc` both exit 2 with "phase X does not run with --backend Y".
- `--backend LLVM -b cgrs` works, and with no `-b` the default (C) backend runs.
- `resolve_backend` covers every combination, and its unit tests would fail if the rule broke.
- `IndexVec::is_empty` is a small unplanned addition, and the implementation log records it.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/scripts/snapshot.sh: no existing program is free of UDFs, so every new `cgl`/`obj` snapshot file now holds the S6 `todo!` panic. That panic text includes `llvm.rs:46:9`, so the line number will change with any edit to llvm.rs before S6 and show up as snapshot diffs that mean nothing. The log mentions this. Possible fix: add a UDF-free fixture under imp_lang/tests/snapshot/ so CGL/OBJ get real coverage until S6, or just accept the churn.
2. [nit] /home/jordy/Documents/imp-lang/doc/architecture.md:17: the new sentence describes how `-b` picks the backend, but not that an explicit `--backend` that conflicts with `-b` is an error. Adding half a sentence would keep the doc in line with `resolve_backend` in /home/jordy/Documents/imp-lang/imp_lang/src/main.rs.
3. [nit] Not part of F3, noted for scope only: the untracked /home/jordy/Documents/imp-lang/tools/pipeline (a hello-world stub) is listed as a workspace member in /home/jordy/Documents/imp-lang/Cargo.toml. No plan step or log entry mentions it. It looks like your own work rather than the implementer's. If so, ignore this.

### S5 2026-12-15

Verdict: pass

Tests: `scripts/test.sh` passes: 433 unit tests, 0 failed, and basics ok. I also built `stdlib`, `conway`, `matmul` and `stencil`, and the `stdlib` tests pass (18). `conway -i 3 -s 0` gives byte-identical output in the working tree and in a `git archive HEAD` export (built under the scratchpad). `matmul` dumps core at HEAD too, so that is pre-existing and not caused by S5. `mandelbrot`, `nbody`, `perlin` and `xoshiro` are not workspace members and cannot be built on their own, also pre-existing.

S5 meets its "Done when": every workspace member builds and runs as before on C. `build.rs` follows D14: it reads `OUT_DIR`, `PROFILE`, `TARGET` and `IMP_BACKEND`, sets both `debug_print` and `checks` from the profile, sets `file` to the given path, prints the D14 cargo lines once, and builds the `ar` archive with one `<module>.o` member. The rustc default linker here is lld, so I also tried an archive with no symbol index on a small scratch crate: it links with both lld and `-fuse-ld=bfd`. That backs the log's claim until S10 tests the real link.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md:902-914: the new "### S5" log entry was inserted in the middle of the F3 entry. F3's own "Deviations: `IndexVec` had no `is_empty`..." paragraph now comes after S5's deviations, so it reads as S5's. Fix: move the S5 block below that paragraph.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/build.rs:57 (`cargo_metadata(false)`): this also drops all of `cc`'s `cargo:rerun-if-env-changed` lines (`CC`, `CFLAGS`, `AR`, ...; checked in the build-script stdout). Changing the C compiler or its flags therefore no longer reruns the build script. The log does not mention this. It only matters until S15, so either log it or set `.cargo_metadata(true)` and drop the duplicate link lines instead.
3. [nit] Implementation log, S5 deviations: none of the three has an answered question. They are: `cargo_metadata(false)`, an archive with no symbol index (D14 does not mention one), and dropping `cc` from the non-member crates `nbody` and `perlin`. All three are implementation choices within the Plan's scope, so a sentence in D14 would be enough, at least for the missing index.
4. [nit] /home/jordy/Documents/imp-lang/TODO.md:148: the entry still says `examples/matmul` does not build. It now builds (also at HEAD) but segfaults in the generated C. The log notes this, but TODO.md was not updated, which CLAUDE.md asks for with known problems that are not fixed.

### F4 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 433 unit tests passed, 0 failed; basics ok. No failures.

F4 does everything the Plan asks for. (1) The "### S5" log entry now comes after F3's `IndexVec::is_empty` deviation paragraph, so the log reads in order. (2) D14 now says that the archive has no symbol index (lld and GNU ld both link it, and S10 tests the real link). It also says that `cargo_metadata(false)` drops `cc`'s `rerun-if-env-changed` lines until S15, and that `cc` is dropped from nbody/perlin. (3) TODO.md:148 now says matmul builds but segfaults in the generated C, also at HEAD. Only the design doc and TODO.md changed for this step, and the F4 log entry is there.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md:931: the S5 log entry still ends with "(TODO.md still says it does not build)". F4 changed TODO.md, so this remark is out of date. Fix: drop the parenthetical, or add "(fixed in F4)".

### S6 2026-12-15

Verdict: pass
Tests: scripts/test.sh reports 438 unit tests passed, 0 failed, and basics ok. There are no failures, pre-existing or new. `cargo build` gives 2 warnings: `IndexVec::is_empty` is never used (new in S6), and `imp_core` is an unused dependency (pre-existing since S3, because it is used only in tests).

Every file and "Done when" item of S6 is met. The JIT tests for constants of all 8 scalar types, both branches of a conditional, and nested calls pass. The thunk and `.body` follow D4/D5 for scalars: the thunk is exported with the C calling convention, `bool` is `i1 zeroext` there, and the body is internal `fastcc` with a plain `i1`. I also ran a nested `if` inside `let` through `scripts/run.sh <f> cgl` (scratch file `/tmp/claude-1000/s/360638531970/scratchpad/a.imp`). The IR is correct: the inner join stores into the outer slot, then branches to the outer join.

Findings (most severe first):
1. [docs] doc/design/llvm-codegen.md, S6 Implementation log: two deviations have no answered question in Questions:
   - The JIT harness runs the full pipeline to `CGL` through a new `test_util::run_to_with`. The Test plan says "`test_util::typed`, extended to take a `Ctx`". Running the real pipeline is arguably better, because `CF`/`DCR` then run as in a real build.
   - The `IndexVec::is_empty` warning is kept on purpose.
   Both are minor, but the process asks for a question per deviation. Add one, or amend the Test plan line.
2. [nit] imp_lang/src/common/index_vec.rs:116: S6 removed the only caller of `is_empty`, which F3 added, so the build now has a new dead-code warning. Either delete the method or use it again. Leaving the warning makes later new warnings easy to miss.
3. [test] imp_lang/src/cg/llvm/fundef.rs:347-380: no JIT test covers a `Cond` nested in a branch. That is the one case where `cond` repositions the builder mid-block before storing the outer result. It is correct today (checked in the IR), but a regression here would silently drop the outer store. Add one case, e.g. `if c { if d { a } else { 1i32 } } else { 2i32 }` with all four inputs.
4. [nit] imp_lang/src/cg/llvm/fundef.rs:298-345: the constant tests use only MAX values. Add a negative constant such as `-1i32`, if `CF` can produce one, so `Const::I32`/`I64` with negative values is exercised. A wrong sign-extend flag is harmless at 32 bits, but checking that `i64` keeps all 64 bits is cheap.

### F5 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 440 unit tests passed, 0 failed; basics ok. `cargo build -p imp_lang` shows only the old "unused dependency `imp_core`" warning, which dates from S3. The `IndexVec::is_empty` dead-code warning is gone.

All four F5 items are done. (1) The Test plan in /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md now says the harness runs the real pipeline to `CGL` through `test_util::run_to_with`. (2) `IndexVec::is_empty` is deleted, and no caller is left. `cargo clippy` does not flag `IndexVec` for having `len` without `is_empty`. Its only `len_without_is_empty` warning is on `ImpArray` in imp_core, which was already there. (3) `conditional_nested_in_a_branch` in /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs tests all four combinations of `c` and `d`. (4) `negative_constants` covers `i32::MIN`, `i64::MIN` and `-4294967297i64`, which needs more than 32 bits. No unplanned files were changed; the diffs to `test_util.rs` and `cg/llvm.rs` belong to S6. The F5 Implementation log lists no deviations, which matches the diff.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:348 and the F5 log entry: both say that a negative literal "reaches `CGL` as one constant after `CF`", and the log lists this as a new test. No test asserts it directly; the JIT test only checks the values after O2. It does hold for now, because `@negS` in CGL is still a `todo!` until S7, so an unfolded negation would have panicked. Once S7 lands, the test will pass even if `CF` stops folding the negation. To keep the claim, assert on the `CGL` IR text (e.g. `ret i32 -2147483648` in `.body`); otherwise drop it from the doc comment and the log.

### F6 2026-12-15

Verdict: pass (one docs nit to fix)
Tests: scripts/test.sh: 439 unit tests passed, basics ok. `cargo test --no-run` gives one warning, "unused dependency `imp_core`" in imp_lang/Cargo.toml. It was there before this step and is not part of F6.

What I checked: `BaseType::Udt` and every use are gone. That covers the parser, the `ToX` check and its test in tc/rules.rs, its `//!` line, the display arms in common/ty.rs, `udt_displays_its_name`, and the glossary entry with its "Not to be confused" remark. The TODO.md item is added. `grep -ri udt imp_lang/src` finds nothing. The only `todo!`s left in cg/llvm/fundef.rs are for later steps. `git grep -i udt HEAD` finds nothing in stdlib/, examples/ or tutorial/, so no source program changes meaning. The new parse-error test (`fn f(myty x)` gives "expected a base type, found Identifier(\"myty\")") pins the new behaviour.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:88: the `///` on `base_type_keyword` still says "A user-defined base type is an identifier instead." That is no longer true. The grep missed it because it spells out "user-defined" rather than "udt". Fix: drop the second sentence, or write "An identifier is not a base type (UDTs were removed, TODO.md)."
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs:466: the `boolean` round trip was deleted without a replacement. It was added after an ast-refactor review (finding 4) to catch a parser regression where `boolean` is read as the `bool` keyword. The lexer test at parse.rs:345 still covers the lexer only. Fix: add `("fn f(boolean b) -> i32 { b }", "expected a base type, found Identifier(\"boolean\")")` to the error table. It checks the word-wise lexing through the parser and the new rejection in one case.
3. [nit] Implementation log F6: "snapshot unchanged" was not diffed against HEAD. The log says only that the fresh snapshot has no base-type error. Since no stdlib or example uses an identifier base type, I accept that as enough. The parse.rs edit is an unnamed file, but it follows from the step, so it needs no question.

### S7 2026-12-15

Verdict: changes needed (small)
Tests: scripts/test.sh: 448 unit tests passed, basics ok. No failures.

Every "Done when" criterion for S7 has a JIT test: `wrap(0)`, `-7/2`, `-7%2`, `@negS(MIN)` for i32 and i64, saturating float-to-int checked against Rust's `as` (NaN, ±inf, ±1e10), `@tobool(NaN)`, and all six float comparisons with NaN. D8's instruction choice matches the code: no nsw/nuw, sdiv/srem vs udiv/urem, fptosi/fptoui.sat, `une` for `!=` and for tobool, sext/zext by source signedness, bool as unsigned.

Findings (most severe first):
1. [bug] imp_lang/src/cg/llvm/fundef.rs:287-306, and the log's S7 deviation paragraph. The log says that `@andSxS`/`@orSxS`/`@notS` on non-bools "fails `Module::verify` in CGL (a panic)". That is false. `fn f(i32 a, i32 b) -> bool { @andSxS(a, b) }` passes the verifier and emits `and i32` followed by `store i32 %5, ptr %2` into a 1-byte `alloca i1`. That is a stack overflow write, i.e. UB, and no panic happens. `fn n(i32 a) -> bool { @notS(a) }` emits `xor i32 %2, -1` into the i1 slot, so the result is bitwise, not logical. TI accepts both (tc/rules.rs:289-297 types them as `bool` without checking the operands). CGC emitted C `&&`/`!`, which is logical and correct. Only the mixed-width case (`@ltSxS(i32, i64)`) really panics in the verifier. Mixed signedness of the same width (`@ltSxS(i32, u32)`) silently picks the first operand's signedness. Fix: in `prf`, assert as an invariant that both operands have the same base type and that and/or/not operands are bool, so the gap becomes a compiler panic instead of silent UB. Correct the log entry. Add a TODO.md item for TI to check these operands. The rules.rs Limitations only mention arithmetic, not and/or/not.
2. [design] imp_lang/src/ast/node/prf.rs:108-110. The new doc makes signed `MIN % -1` undefined. Design/Q15 only names `MIN / -1` (and division by zero) as undefined. `MIN % -1` has a well-defined mathematical result (0), so this widens UB with no answered question; the log records it only as a deviation. Either ask the user and add it to Q15 and the Design's Arithmetic list, or keep `%` defined: guard `y == -1` and emit 0, or use `srem` on a select.
3. [docs] imp_lang/src/ast/node/prf.rs:102-104. `@modSxS` is now documented as "truncating like `@divSxS`", but `@divSxS`'s own doc still says only `S / S`. The Design's truncation rule and the UB on zero / `MIN / -1` belong on `@divSxS`. Put them there and have `@modSxS` refer to it.
4. [docs] imp_lang/src/cg/codegen_c.rs:532 and its test `modulo_is_floored` still describe and test floored `%`. This is fine while C runs side by side, but `@modSxS`'s semantic doc now contradicts the active default backend. The log mentions the S14 difference. Add a TODO.md line, or a note in S14's triage, so the C backend's floored `%` is not mistaken for a CGL bug.
5. [test] fundef.rs tests. Nothing covers `usize` conversions in both directions (`@tousize` of a float, which saturates to the pointer-width int, and `usize`→`f32`). Same-width casts (`u64`↔`usize`, `i32`↔`u32`), which the log calls no-ops, are also untested. Add one assertion each.

### F7 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 453 unit tests passed, 0 failed; basics ok. No failures, so none are pre-existing.

I checked all six items of the F7 plan entry and they are done:
- (1) The invariant is in `check_operands`, and the TODO.md and rules.rs Limitations entries are there.
- (2) The Design's Arithmetic section now has `MIN % -1` (Q29).
- (3) The UB cases are on `@divSxS`, and `@modSxS` refers to them.
- (4) The TODO.md entry about CGC's floored `%` is there.
- (5) The JIT tests for the casts are there.
- (6) The parser.rs sentence is gone, and the parse.rs `boolean` error case is added.

Done when is met. `@andSxS(i32, i32)` panics with the invariant message (test `and_of_integers_panics`). I also ran `@addSxS(i32, i64)` through `scripts/run.sh ... CGL`, and it panics with "expects operands of one base type, got `i32` and `i64`". The S7 log correction matches what I saw, and the log's deviations (the new `check_operands` and `base` helpers) need no question.

Findings:
1. [design] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:290: the invariant does not cover arithmetic on `bool`. TI accepts `fn f(bool a, bool b) -> bool { @addSxS(a, b) }`, and CGL emits `add i1` without any error, which is effectively xor (true+true = false). CGC's `_Bool` conversion gives true for the same program. In the same way, `@negS(bool)` is the identity, and `@divSxS` / `@modSxS` on bool is `udiv`/`urem i1`, so dividing by `false` is UB. This is the same class of silently wrong IR that F7 set out to remove. Fix: either reject bool operands for Add/Sub/Mul/Div/Mod/Neg in `check_operands` (and widen the TODO.md entry to cover them), or define bool arithmetic in the Design.
2. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:361-362: the `arith` doc still lists only "a zero divisor and signed `MIN / -1`" as undefined. Add `MIN % -1` (Q29), as prf.rs now does.
3. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:270-273: the `check_operands` doc says every violation "would give wrong or undefined IR that passes `Module::verify`". The corrected S7 log says operands of mixed widths fail verify. Reword it to "wrong IR or a verifier failure".
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs:40: the `//!` header still uses the UDT example `let y: myty[_] = x;`, which F6/F7 made a parse error. Replace it with something like `let y: i32[_] = x;`.
5. [nit] /home/jordy/Documents/imp-lang/b.imp is an untracked file in the repo root, and no step names it. Check whether it is a leftover from the implementer.

### S8 2026-12-15

Verdict: pass

Tests: `scripts/test.sh` gives 458 unit tests passed, 0 failed, and basics ok. There are no failures, so none are pre-existing.

I checked step S8 against the "Done when" criteria, which are all met:
- **Text tests:** there are LLVM tests for a scalar/`bool` signature, an array parameter and result, an any-rank result `i32[d:s]` next to a scalar overload, and a tuple result. Each one asserts the exact extern declaration and the call sequence, so each would fail if the ABI broke.
- **C output unchanged:** with `llvm == false`, every new branch produces the same text as before (`format!(" -> {ret}")`, `arg{i}.into_raw()`), and the existing C tests pass.
- **Runtime reference:** `IMP_RT` is only emitted under `Backend::Llvm`, and a test checks that.
- **CLI run:** `--backend llvm -b cgrs` on a scalar program (`/tmp/claude-1000/s/360638531970/scratchpad/s8/a.imp`) gives the expected output.
- **Compile check:** I compiled the generated Rust for the array and tuple cases, plus the `IMP_RT` static, in a scratch crate against `imp_core` (edition 2024): `/tmp/claude-1000/s/360638531970/scratchpad/s8/host`. It type-checks with no warnings. `fn as *const ()` works in a static initializer, and `MaybeUninit` infers its type from the extern parameter.
- **Ownership:** `ImpArrayRaw` has no `Drop`, so binding `let a{i} = arg{i}.into_raw()` and passing `&a{i}` cannot double-free.
- **Scalar test:** `scalar()` (`is_array() == Some(false)`) gives the same answer as `CGL`'s `is_definitely_scalar` for every shape, so the Rust and object sides agree on which positions are passed by value.

Findings:
1. [docs] `/home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md`, D6 and the Test plan/Plan text: they still say `#[used] static IMP_RT: [*const (); 2]`. The code uses `static mut` because `*const ()` is not `Sync`. The Implementation log lists this as a deviation, but there is no answered question for it, and D6 was not updated, so the Plan and the code disagree. The change is forced and harmless (the static is never read). Suggested fix: update D6 to `static mut` with the reason, or record a short answered question.
2. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:199` (`scalar`) and `/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:61` (`is_definitely_scalar`) are two predicates that must agree for the ABI to match. They are equivalent today. When S13 moves `scalar_positions` into `cg.rs`, the scalar test could move there too, so `CGRS` and `CGL` share one definition.

Not verified here, as planned for S10: that the `#[used]` reference actually makes the linker keep `imp_rt_*` on a real host link, including release/LTO.

### F8 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 461 unit tests passed, 0 failed; basics ok. No failures, so nothing pre-existing to flag.

All four F8 items are done:
- **Q30:** `check_operands` now rejects `bool` operands for `@addSxS`, `@subSxS`, `@mulSxS`, `@divSxS`, `@modSxS` and `@negS`. The TODO.md item and the `tc/rules.rs` Limitations line are widened to match.
- **`fundef.rs` docs:** the `arith` doc lists `MIN % -1` as undefined (Q29), and the `check_operands` doc says "wrong IR or a verifier failure".
- **`parse.rs` example:** the `//!` example now uses `i32[_]` instead of `myty[_]`.
- **D6:** now reads `static mut IMP_RT` and gives the reason. This matches `cg/codegen_ffi.rs:90`, and no stale `static IMP_RT` is left in the Plan or Test plan.

"Done when" is met, checked directly as well as by the unit tests:
- `scripts/run.sh` on `fn f(bool a, bool b) -> bool { @addSxS(a, b) }` at CGL panics with "invariant violated: `@addSxS` does not take `bool` operands".
- A mixed `@subSxS(i32, bool)` panics with the `bool` message, not the one-base-type message, because the `bool` check runs first, as the log says.

The Implementation log's deviation (the `@modSxS` test uses `@modSxS(i32, bool)` because `TI` already rejects a `bool` dividend) is about test choice only and fits Q30. No unanswered semantic deviation.

Findings:
1. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:48-51` and `/home/jordy/Documents/imp-lang/TODO.md:61-65`:
   - **rules.rs:** it says "the other arithmetic primitives (`@addSxS` .. `@modSxS`, `@negS`)". "Other" reads oddly, since that list includes the `@modSxS` the line above talks about.
   - **Both files:** they say `TI` does not reject `bool`s for `@modSxS`, but `TI` does reject a `bool` first operand there ("expects integers"); only a `bool` second operand gets through.
   - **Suggested fix:** drop "other" and add "(`@modSxS`: only the second operand)".

Outside F8: the working tree also changes `/home/jordy/Documents/imp-lang/doc/intrinsic.md`, `/home/jordy/Documents/imp-lang/examples/mandelbrot/src/mandelbrot.imp` and `/home/jordy/Documents/imp-lang/examples/nbody/*`. These are not in the F8 plan or log, so they look like separate edits. I did not review them.

### S9 2026-12-15

Verdict: pass (with small fixes recommended)
Tests: scripts/test.sh: 475 unit tests passed, 0 failed; basics ok. No pre-existing failures seen. `cargo fmt --check` reports `cg/llvm/fundef.rs` as unformatted (the import list and `assign`).

S9 meets its "Done when" criteria. The `%ImpArrayRaw` layout, boxing and unboxing, `imp.alloc` (D7), scalar and `[]` literals, `@dimA`, `@shapeA`, `@selVxA` and `@reshapeVxA`, and the array thunks (D4) all match the Plan. JIT tests cover the out-of-bounds, short-index, reshape-count, `AllocFailed` and `ShapeOverflow` aborts. Every deviation in the log is an implementation detail inside the Plan's decisions, so none needs a new question.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:503 (and `prf`/`arith`/`compare`/`convert` generally): `TI` accepts a scalar primitive whose operand is not surely a scalar. Repro: `fn f(i32[d:s] a, i32 x) -> i32 { @addSxS(a, x) }` reaches CGL as `_4: i32 = @addSxS(a, x)`, and CGL panics with inkwell's "Found StructValue ... but expected the IntValue variant". Before S9 this hit a `todo!` naming S9; now it is an opaque panic. The same applies to a `Cond` predicate that is not surely a scalar (`self.load(c.cond)`). Fix: in `check_operands`, assert that every operand is surely a scalar ("invariant violated: `@addSxS` takes scalar operands"), add a should_panic test, and extend the TODO.md / `tc/rules.rs` Limitations entry. Unboxing silently instead would be wrong, because the value may have rank > 0 at run time.
2. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs `//!` header: it says a value is boxed or unboxed where it moves to "a primitive's operand or result". Only the array primitives box their operands (`array_prf`); the scalar primitives assume scalars. Say "an array primitive's operand", as llvm.rs's header already does.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/rt.rs (`define_alloc`): an overflowing byte count reports `ShapeOverflow` with `a = [count]`, so the message reads "the size of shape [4611686018427387904] overflows usize" even though that number is an element count, not a shape. The log records this, but users will misread it. Either add a separate kind or message ("allocation of <count> elements of <size> bytes overflows usize"), or pass `[count, elem_size]`.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:52: the Limitations line "The element counts are assumed, not checked, to agree" is now only true of `TI`. Add "(CGL checks them with `--checks`)" so it does not contradict `prf.rs`'s new `@reshapeVxA` doc.
5. [nit] Unplanned and unlogged edits that look like the user's own: `doc/intrinsic.md` (parameter names dropped, a `sqrt` example rewritten) and a "TODO: it might turn out that we only ever need the scalar cases" comment on `Prf` in `ast/node/prf.rs`. Confirm they are intended to sit in this change. They are not part of S9.
6. [nit] The pre-existing dangling-pointer problem in `ImpArray::into_raw`/`from_raw` is now in TODO.md. Note that it becomes easy to hit once S10's `examples/cells` passes a scalar or empty array to an AUD identity such as `whole`. S10 should either fix `into_raw` (pass null for an empty `Vec`) or avoid such calls on purpose.

Semantics checked and found correct:
- Row-major flat index in `@selVxA`.
- Length check before the per-axis check, at the `Let`'s line.
- `bool` elements stored as i8 with zext/trunc.
- A boxed rank-0 array has a null `shp`, which `from_raw` handles.
- `[]` gets a 1-byte buffer and shape `[0]`.
- `@shapeA` with rank 0 (memcpy of length 0).
- The reshape count saturates, so a wrapped product cannot match.
- A `bool` thunk parameter after the out-pointer keeps `zeroext`.
- Call arguments and results, `Cond` branches and the fundef result are boxed or unboxed according to the callee's or the variable's representation.

Note: I ran `touch` on imp_lang/src/lib.rs to force a rebuild while checking for warnings. That changed only its modification time, not its content.

### F9 2026-12-15

Verdict: pass

Tests: scripts/test.sh reports 479 unit tests passed, 0 failed, and basics ok. `rustfmt --check` is clean on every F9 file. `imp_lang/src/cg/llvm/test_jit.rs:99` is not formatted, but that file was changed by an earlier step and is not an F9 file.

All seven plan items are done. Two of them deviate from the plan, and the Implementation log records both:
- There is no `Cond` predicate assert. I checked this: `TI` already rejects it at `imp_lang/src/tc/rules.rs:181` ("a condition must be a `bool` scalar"), and a `bool[d:s]` predicate gives that `TI` error. So the code cannot reach `CGL`, and leaving the assert out is sound.
- The overflow uses a new kind, `AllocOverflow`, instead of reusing `ShapeOverflow`.

The Questions section has no entry for either deviation. Both are minor and stay within the plan's intent, but by the review rules each still needs an answered question.

Findings (most severe first):
1. [docs] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm.rs` `//!`, the last invariant bullet before `ctx.target`: it still lists only two of the four panics (mixed base types, and `@andSxS`/`@orSxS`/`@notS` on non-bools). F9 added `bool` operands of the arithmetic primitives and operands that may be arrays, and TODO.md and the `rules.rs` Limitations now say "all four". The phase header is out of sync with them. Fix: extend the bullet, or point it to `check_operands`.
2. [test] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs` around line 1428, `conversion_of_an_array_panics`: its doc says "The second operand is checked too", but `@toi64` is unary. No test passes the array as the second operand (e.g. `@addSxS(x, a)`), so a loop that checked only the first operand would still pass. Fix: add that case and correct the doc.
3. [nit] `/home/jordy/Documents/imp-lang/imp_core/src/lib.rs` `from_raw`: `into_raw` now passes null for every empty buffer. So a non-null buffer that is empty can only be `imp.alloc`'s `malloc(1)`, which `free` could release safely. The `|| raw.dim == 0` / `|| raw.len == 0` guards therefore leak 1 byte for every scalar shape or empty data that IMP allocates. This is what the plan asked for and the log records it, so it is a design note rather than a bug: the guards protect against an input that can no longer happen. A null check alone would be enough, unless a pointer to a stale or foreign buffer is still possible.

### S10 2026-12-15

Verdict: pass

Tests: `scripts/test.sh` gives 479 unit tests passed, 0 failed, with `basics: ok` and `cells: ok`. I also ran `cargo run -p cells --release` and it passes: `wrap(0) = 4294967295` and `swap([1, 2]) = [2, 1]`. The release build prints one warning, an unused import `FundefId` at `imp_lang/src/ast/show.rs:41`. That file is not touched by this change, so the warning is pre-existing.

What I checked:
- **Planned files:** S10's files match the plan exactly. They are the new `examples/cells/{Cargo.toml,build.rs,src/cells.imp,src/main.rs}`, the workspace member line in `Cargo.toml` (plus its `Cargo.lock` entry), and the `basics`/`cells` loop in `scripts/test.sh`. Nothing unplanned is changed for S10. The other modified files belong to earlier steps.
- **Real link:**
  - The generated `cells.o` has `IMP_wrap__u32_0` and `IMP_swap__i32_2` as `T` and `imp_rt_fail` as `U`.
  - The generated `cells.rs` has the `#[used] static mut IMP_RT` reference and the D4 thunks: a scalar passed by value, and arrays through `out`/`*const ImpArrayRaw`.
  - The binary links and runs in both profiles.
  - In debug, `swap` emits the `--checks` bounds checks (`imp_rt_fail` kind 7). So the debug link also covers a runtime-symbol call from IMP code, not only the `#[used]` table.
- **Build call:** `build_module_llvm` hard-codes `Backend::Llvm`, so an `IMP_BACKEND=c` in the environment cannot switch `cells` back to C. This matches "always LLVM".
- **Implementation log:** the S10 entry's one deviation (`swap`) is within the plan's wording ("a function taking and returning an array"), so no question is needed. The `examples/README.md` remark is only a note.

Findings (most severe first):
1. [nit] `/home/jordy/Documents/imp-lang/scripts/test.sh:17`: the comment "The build.rs compiles .imp files; C compiler errors arrive as cargo warnings." is now only half true. `cells` never runs `cc`; its LLVM/compile errors arrive as a `build.rs` panic, which the existing `panicked` grep does catch. Suggested fix: reword the comment, e.g. "compile errors arrive as a build.rs panic, or as cargo warnings from cc for C".
2. [nit] `/home/jordy/Documents/imp-lang/examples/cells/src/cells.imp:1`: the header says "The examples of the llvm-codegen design", but `swap` is not a Design example (the Design examples arrive in later steps). Suggested fix: say "smoke test now; grows into the Design's examples" or similar.
3. [nit] `/home/jordy/Documents/imp-lang/examples/README.md`: `cells` is not listed, while `basics` is, along with its role in `scripts/test.sh`. Suggested fix: add a line in a later step or a doc fix-up.
4. [nit, not S10] There are stray untracked files `/home/jordy/Documents/imp-lang/b.imp`, `/home/jordy/Documents/imp-lang/c.imp` and `/home/jordy/Documents/imp-lang/d.imp` in the repo root. They are dated before S10 and look like F9 should_panic probes. Suggested fix: the user should delete them before committing.

### F10 2026-12-15

Verdict: pass

Tests: `scripts/test.sh` reported 481 unit tests passed and 0 failed, and both `basics` and `cells` ran ok. I also ran the 7 `imp_core` tests on their own and they all passed. The two new free tests, `boxed_scalar_is_freed` and `empty_array_is_freed`, passed when I ran them in isolation. Nothing failed, so there are no pre-existing failures to mark.

All seven plan items are met:
1. `from_raw` is now the same as HEAD: it frees every buffer that is not null. `into_raw` now passes an empty `shp` or `data` buffer as null rather than as a dangling pointer, so `from_raw` cannot free a pointer Rust never allocated. I checked that the JIT tests would catch a regression. If `from_raw` stopped freeing a buffer, the test's second `free` would succeed, the child would panic with "did not abort", and the parent's check for signal 6 would fail. Nothing runs between the two frees that could reuse the chunk, so the result is deterministic.
2. The `//!` header in `/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm.rs` names all four panics in `check_operands`.
3. The `@addSxS(x, a)` test (array as second operand) is present. The doc on `conversion_of_an_array_panics` is accurate.
4. The Q31 entry was already recorded.
5. The `scripts/test.sh` comment is updated.
6. The header in `examples/cells/src/cells.imp` is updated.
7. `examples/README.md` lists `Cells`.

No probe files are left in the repo root. The Implementation log lists three deviations: Q31 was already recorded, the agent instruction about probe programs was not added to the agent files, and the free tests depend on glibc. None of them changes semantics, and each is justified.

Findings (most severe first):
1. [nit] `/home/jordy/Documents/imp-lang/imp_core/src/lib.rs`, `leak_or_null`: it returns null when the Vec is empty, but it checks `is_empty` and ignores capacity. An empty Vec that still has capacity (for example after `Vec::with_capacity(n)` or `clear()`) has that allocation leaked. Suggested fix: drop the Vec normally in the empty branch. As written, `v` is already dropped there, so check that the allocation really is released.
2. [nit] The Implementation log says F10 made `from_raw` free every non-null buffer. The net diff against HEAD only touches `into_raw` (null for empty buffers) plus docs, and that `into_raw` change is not mentioned in the log. Suggested fix: name the `into_raw` change in the log so the reason for it is recorded.
3. [design, forward note] Ownership of host-allocated buffers:
   - `from_raw` hands result buffers to libc `free`. When IMP returns an argument's buffer (the identity case, or `@reshapeVxA`, which shares data), that buffer came from Rust's global allocator. This is only sound while the host uses the default `System` allocator; a host using mimalloc or jemalloc would hit UB.
   - Once tuples arrive (S21), a result like `(a, a)` returns the same buffer twice and the host would free it twice.

   Suggested fix: decide and document the buffer-ownership rule before S21. Not a finding against F10.
4. [test, nit] The free tests depend on glibc's tcache double-free detection. The log states this, but the doc of `assert_data_freed` (in `/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs`) should also say the tests are invalid on musl or other allocators.

### S11 2026-12-15

Verdict: changes needed
Tests: scripts/test.sh: 492 unit tests passed, 0 failed; basics ok; cells ok. rustfmt and clippy are clean for tensor.rs.

Findings (most severe first):
1. [bug] imp_lang/src/cg/llvm/tensor.rs:58-65: when `iv` has static length 0, the body's value is returned without being copied. But `iv`'s data and shape are entry-block allocas (lines 60 and 231). So `fn e() -> usize[_] { { iv | iv < [] } }` returns a `%ImpArrayRaw` whose `shp` and `data` point into the callee's stack frame. I confirmed this with `-b CGL`: it returns `insertvalue ... ptr %iv_shp ... ptr %iv1`. The host's `from_raw` then reads dangling pointers and frees a stack address (UB, likely a crash). The same happens to any body value that aliases `iv`. D9's safety argument ("only the body's value outlives the iteration, and it is copied") does not hold on this path, and the `//!` header (lines 13-17) repeats it. Fix: in the k == 0 path, heap-allocate `iv` (`imp.alloc` for data and shape, as the flat loop does), or copy a non-scalar result. Add a JIT test that returns `iv` from `iv < []`.
2. [bug] tensor.rs:286-317 `shape_count`: a shape with a zero extent after two large ones, e.g. `{ 0 | j < [@subSxS(n,1), 2, 0] }` with n = 0, aborts with `ShapeOverflow`. Its element count is 0, and the Design aborts only when the element count overflows. `reshape` in fundef.rs (line 937 onward) already saturates, which gives the right answer here. Fix: saturate (or keep an overflow flag) and fail only if the final count overflowed and no extent is 0. The comment at line 176 ("No overflow: ... shape_count checked") depends on this check, so reword it if the check changes. Add a test.
3. [docs] Implementation log, S11 deviations: none has a matching answered question in Questions. The last entry is Q31 (F9). Three need one:
   (a) a run-time `iv` buffer comes from `imp.alloc` instead of D9's entry-block alloca;
   (b) the `ShapeOverflow` test differs from the Test plan's `{ 0 | j < [n - 1] }` (the Test plan text still names the old form);
   (c) bound elements are read as `usize` whatever their base type.
   Add a Q for each and update D9 and the Test plan text.
4. [docs] Deviation (c) is a real hole that is not recorded in TODO.md. `TI` accepts `{ 1 | iv < [2i32] }` and types `iv: i32[1]`. CGL then loads 8 bytes from a 4-byte `i32` buffer: an out-of-bounds read, so a wrong shape. Add a TODO.md entry: `TI` should require `usize` bounds. Do not fix it in this step.
5. [test] tensor.rs tests: several partitions overwriting each other are tested only with per-axis loops (`p`). Add one case with two partitions of different `ub`s in a flat loop (run-time length), so `position` is checked against a result shape larger than the partition's. Also missing: a mix of a static and a run-time `iv` length across partitions (`k` from `find_map`, `dim` from `bounds[0]`).
6. [nit] tensor.rs:174: the flat loop's `iv` buffer is allocated even when the partition is empty. This is harmless while memory is never freed.

Everything else matches D9 and CGC's Edge cases:
- partitions run in reverse source order
- the result is zero-filled unless it has a single partition without `lb`
- extents are clamped to 0
- `iv < []` runs once, both static and run-time
- the bound checks are skipped exactly when the types show them

The step's other "Done when" criteria are met.

### S12 2026-12-15

Verdict: changes needed (small; the one serious problem predates this step)
Tests: scripts/test.sh: 498 unit tests passed, 0 failed; basics ok; cells ok. No failures.

Findings (most severe first):

1. [bug, comes from CGC] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs:73-76: a non-scalar cell is a view, with `shp + lead` and `data + k*clen` pointing into the array's buffers. If the fold function returns its cell, the view becomes the accumulator, and from there the thunk's result reaches the host. Under D4/D6, `ImpArray::from_raw` frees every non-null buffer, so the host frees an interior pointer. I reproduced it with a scratch host crate in the scratchpad:
   `fn second(i32[n] a, i32[n] b) -> i32[n] { b }`
   `fn last(i32[n] z, i32[m,n] arr) -> i32[n] { fold(z, second, arr) }`
   `last([0,0], [[1,2],[3,4],[5,6]])` aborts with "free(): invalid pointer" when the result is dropped. The C backend (IMP_BACKEND=c) does exactly the same, so S12 did not introduce it. But CGL owns the host ABI, so this is a crash on a valid program, not merely a leak. TODO.md's new "Memory" item does not list it. Fix: copy a view cell's shape and data when it escapes (simplest is to copy every view cell; cheaper is to copy at the thunk when the result may alias), or at least add a TODO.md entry and an Implementation log note.

2. [docs/process] Implementation log, S12 deviations: "A frame whose extent product overflows while the cell length is 0 ... wraps ... not handled". This is a known semantic gap, but no answered question in Questions covers it, and the Design says an overflowing shape aborts. Also, the `extent_product` doc (fold.rs:123-124) says the product "does not overflow where it is used", which this case contradicts. Fix: ask a question and record the answer (e.g. use `umul.with.overflow` and fail with `ShapeOverflow`, or accept it and add a TODO.md entry), and correct the doc comment.

3. [docs] The S12 Implementation log says the tests include a scalar neutral "with an extra fixed argument". They don't: `h(i32 z, i32[d:t] a) { fold(z, add, a) }` passes no fixed argument, so the `Some(v)` path at fold.rs:81 is never exercised. I checked by hand that it works: `fold(0i32, mad(k, _, _, m), a)` gives 30 for k=10, m=1, a=[1,2,3]. Fix: add such a JIT test, or correct the log.

4. [test] The run-time neutral rank path (`neutral_rank == None`: the `DIM` read at fold.rs:60, a split check with a dynamic `dn`, view cells of run-time rank) has no test. Every program I tried that reaches it (an AUD neutral such as `g(i32[d:s] z, i32[k,d:t] a)`) resolves the fold function through a dispatch wrapper and hits the S13 `todo!`. Fix: add a test here if any program reaches this path with a direct callee, otherwise put the C test `g` into S13's "Done when".

5. [test] There is no fold over `bool` elements, which take the i8 load and trunc path. I checked it by hand: `fold(false, anyb, a)` returns true for [f,t,f] and false for []. A one-line JIT test would cover it.

6. [nit] fold.rs:1 says "CGC's Edge cases are the specification". That reference stops resolving after S15 deletes CGC. tensor.rs has the same wording. S16 should rewrite both so they stand alone.

Everything else matches D9/D15 and the CGC spec:
- The accumulator starts as the neutral and is boxed or unboxed as `lhs` needs.
- An array that is surely a scalar is boxed once, before the loop.
- The split check runs before the loop and also for an empty frame. It tests the rank first, so no extent past the end of the shape is read.
- Spans and messages match the abort tests.
- Plan scope: fold.rs is new, and fundef.rs and tensor.rs only get visibility changes and the `call_udf` extraction.

Scratch reproduction: /tmp/claude-1000/s/999075388202/scratchpad/fr (outside the repo).

### F11 2026-12-15

Verdict: pass

Tests: `scripts/test.sh` reports 502 unit tests passed, 0 failed; basics ok; cells ok. There were no failures, pre-existing or new. `rustfmt --check` is clean on fold.rs.

I checked all three F11 items against the Plan and Q33, and all "Done when" criteria are met:
- (1) A non-scalar fold cell is now a fresh `%ImpArrayRaw`. Its `dn` shape entries are copied with `copy_usizes`. Its data is a `clen` element `imp.alloc` filled by memcpy from `data + k*clen`. On a bool rank-2 cell probe, `-b CGL` gives the expected IR: an align 1 data memcpy, then a call with the accumulator first and the cell second. `returned_cell_is_owned` runs `last`/`second`, and the host drops the result without a crash.
- (2) `extent_product` uses `llvm.umul.with.overflow` and fails with `ShapeOverflow`, reporting the whole array shape. Its doc comment is fixed. `frame_overflow_aborts` covers `[usize::MAX, 2, 0]`.
- (3) The S12 log is corrected. New JIT tests cover the fixed-argument `mad(k, _, _, m)` fold (57 for k=10, m=1, a=[1,2,3]) and a bool fold, including `[]`. The F11 log deviations (align 1 memcpy, the test-local `#[repr(C)]` mirror because `ImpArrayRaw`'s fields are private, the per-iteration leak) are implementation choices, not semantic ones. Q32/Q33 cover what needs a question.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs:242: the `sum_of_rows` doc still says "the cells are views of the trailing axis". After F11 they are copies. Suggested fix: "the cells are rows of the trailing axis".
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs:140-174: `extent_product` is a near-copy of `tensor.rs` `shape_count` (lines 284-316). `shape_count(shp, dim)` is exactly `extent_product(shp, 0, dim, dim)`. Suggested fix: keep one helper, for example in tensor.rs or fundef.rs, so the two overflow checks cannot drift apart.
3. [test] fold.rs:344: only the frame overflow path is tested. The cell-length overflow, an empty frame with an overflowing cell such as `[0, MAX, 2]` with a rank-2 neutral, has no test. It is the same helper, so this is low priority.
4. [design, minor] Because of Q33, whether a zero-element shape aborts depends on axis order and on the split. `[MAX, 2, 0]` with a vector neutral aborts. `[0, MAX, 2]` with a scalar neutral does not, because the running product is 0 before `MAX`. This follows from the user's answer and matches tensor.rs's left-to-right product. If it matters, the Design's "a shape whose element count ... overflows" sentence could say that the product is taken left to right.

### F12 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 502 unit tests passed, basics ok, cells ok. No failures. rustfmt --check is clean for fold.rs, fundef.rs and tensor.rs.

Findings (most severe first):
1. [design, minor] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:1008-1013: `@reshapeVxA` now copies the whole data buffer, which is O(n). CGC shares the buffer instead. The Design's Performance model says "Same as C" and lists the cell copies, but it does not mention this copy. The only user today is examples/matmul/src/matmul.imp:53. Suggested fix: add one line to the Performance model ("`@reshapeVxA` copies its data until reference counting, Q32"), and a note in the TODO.md refcount item that the copy can be dropped once refcounting exists.
2. [nit] fundef.rs:976-997: `reshape` still has a third `umul.with.overflow` product loop of its own. Its semantics differ (it saturates rather than failing), so keeping it separate is defensible. The doc on `extent_product` ("The one overflow check for folds and comprehensions") is accurate. Suggested fix: one sentence in the `reshape` doc saying why it does not use `extent_product`, so a later reader does not "merge" it by mistake.
3. [nit] fold.rs:141: the shared helper is still in fold.rs, but tensor.rs now calls it as well. Other cross-file array helpers (`alloc`, `copy_usizes`, `elem_size`) are in fundef.rs. The log states this choice, and it is not wrong, but fundef.rs would be easier to find.
4. [nit] fold.rs:82-88 and fundef.rs:1008-1013 repeat the same "alloc + bytes = len*elem_size + memcpy(align 1)" sequence. A `copy_elems(dst, src, count, base)` next to `copy_usizes` would stop these two from drifting apart, which is the same reason item (3) of this step merged the overflow checks.
5. [test, low] The `reshape` JIT test (fundef.rs:1672) covers neither an empty operand nor a `bool` operand. An empty array from the host has a null `data` (`into_raw`), so the new `memcpy(dst, null, 0)` path is never run. `llvm.memcpy` with length 0 is defined, so this is a test gap, not a bug.

The plan's items (1)-(3) are all done:
- The reshape test frees both arrays. The log reports glibc's "free(): chunks in smallbin corrupted" abort before the fix.
- The `sum_of_rows` doc is fixed.
- `shape_count` is replaced by `extent_product(shp, 0, dim, dim, span)`, which is equivalent: same products and the same `(shp, dim)` reported.

The `//!` bullet in /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm.rs was updated as well. That file is not in the plan, but it is a necessary doc fix and the log lists it. The log has no deviations, so no answered questions were needed.

### F13 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 502 unit tests passed, basics ok, cells ok. Nothing failed.

I found no bugs. All three F13 items are in place:
- `imp_lang/src/cg/llvm/fundef.rs:801` adds `copy_elems`. Both element copies now go through it: the fold cell copy in `imp_lang/src/cg/llvm/fold.rs:84` and `reshape` in `fundef.rs:1022`. The only other `build_memcpy` left is `copy_usizes`, which is expected.
- The `reshape` doc now explains why it has its own saturating product loop.
- The Performance model line and the TODO.md refcount note are both there, and Q32 is the answered question they refer to.

The Implementation log lists no deviations, and I found none. The working tree also holds the F12 changes (the `shape_count` to `extent_product` merge in `tensor.rs`, and the `llvm.rs` header saying `@reshapeVxA` copies). They were already reviewed, and F13 is consistent with them.

Findings:
1. [nit] `fundef.rs:801`, `copy_elems` doc: `count * elem_size` is an unchecked multiply. It is only safe because `dst` was already allocated through `imp.alloc` with the same `count`, which fails on byte-count overflow. One sentence saying so would stop a future caller from passing a `count` that was never allocated.
2. [nit] `fundef.rs:788`: `copy_usizes` duplicates `copy_elems` except for the alignment (usize alignment there, 1 here). It could be `copy_elems(..., &BaseType::Usize)` if `copy_elems` took the element type's alignment. Not required by the plan.

### S13 2026-12-15

Verdict: changes needed
Tests: scripts/test.sh: 509 unit tests passed, 0 failed; basics ok; cells ok. No pre-existing failures.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:180-185 (`call_wrapper`). This is also a gap in Plan D12. When every UDF of a family has a scalar at a position, the wrapper takes a plain scalar there. But an IMP caller can pass an argument whose rank is unknown. `call_wrapper` then unboxes it with `represent(.., from_scalar=false, to_scalar=true)`, which reads `data[0]` without checking the rank. Inside the wrapper the dims of that position are the constant 0, so its `RankEq(_, 0)` test always passes (the IR shows `br i1 true`). Reproduced with:
   `fn bar(i32 a) -> i32 { a }  fn g(i32[d:s] x) -> i32 { bar(x) }`
   `-b cgl --backend llvm` shows `g` loading `x.data[0]` and calling `@IMP_bar__i32(i32 ...)`. So `g([1,2,3])` returns 1 where it should abort with `NoMatchingUdf`, and `g(i32[0])` reads out of bounds, which is UB. CGC and CGRS do not have this problem: C wrappers take arrays and test the rank, and the host's Rust types guarantee a scalar. So this also breaks the S14 parity. The represent doc's claim that "rank 0 [is] proven by typing" does not hold here.
   Fix, either: (a) in `call_wrapper`, when the argument is not surely a scalar and the position is a scalar, test `dim == 0` before unboxing and fail with `NoMatchingUdf` at the call site, using the name and loc the wrapper already uses; or (b) make a scalar position also require that every call's argument is surely a scalar. (a) is cheap and local. Add a JIT `assert_aborts` test for the repro and amend D12 to state the rule.
2. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:9-13. The header says "A caller converts its arguments ... as for a UDF". That wording hides the unchecked unbox from finding 1. Once fixed, the header should state where the rank of a scalar position is checked.
3. [process] Implementation log S13 lists three deviations with no matching answered question. (1) The call site reaches the wrapper as two trailing parameters. (2) `FunGen` also emits the wrapper, using an empty `Vars` and `Callees`. (3) `Reached::families` is shared by C and LLVM. All three are implementation-level, so (2) and (3) are reasonable without a question. (1) fills a gap in the Plan, since D12/D6 do not say how `loc` reaches the wrapper. It should get a short Q entry, or a line in D12.
4. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/cg.rs:84. `pub fn scalar_positions` has no `///` doc; only `ScalarPositions` is documented. Add a one-line doc. It panics on a bad `fam`, and `ret` is `false` for tuples.
5. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:33 and /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm.rs (the Limitations bullet and the "Submodules:" line). Rewrapped `//!` lines run past 100 columns. rustfmt does not wrap comments, so rewrap them by hand.
6. [nit] The working tree also holds the F12/F13 changes: reshape copy, `copy_elems`, and the `shape_count` to `extent_product` merge. I looked at them only where S13 touches them (`fold.rs` `call_callee`) and saw nothing wrong.

What the step does meet: every planned file is touched and nothing outside the plan is. All four "Done when" JIT tests exist and pass: dispatch through a wrapper, a fold function through a wrapper, the neutral of run-time rank (CGC `g`), and the `NoMatchingUdf` abort with the family and call site. `Reached` walks into folds and nested blocks. Wrappers are declared only for reached families. The segment-equality test's early exit to `next` from inside `count_loop` is sound.

### F14 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 511 unit tests passed, 0 failed; basics ok; cells ok. No failures, so nothing pre-existing to set aside.

All six F14 items are done and match the "Done when" criteria.
- (1) `call_wrapper` (/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:177-212) checks `dim == 0` for every scalar wrapper position whose argument is not surely a scalar. It joins the checks with `and`. It fails with `NoMatchingUdf`, the family name and the call-site loc before `represent` unboxes anything. Folds reach it too, through `call_callee` (fold.rs). D12 has been amended to state the rule.
- (2) The dispatch.rs `//!` header now names `call_wrapper` as the place that checks rank.
- (3) D12 now says the call site goes to the wrapper as two trailing parameters, a `ptr` and a `usize`.
- (4) The `///` doc on `scalar_positions` in /home/jordy/Documents/imp-lang/imp_lang/src/cg.rs covers both the panic and `ret == false` for tuples.
- (5) No `//!` line over 100 columns is left in codegen_ffi.rs or llvm.rs. The only lines still over 100 are IMP source strings inside tests.
- (6) The TODO.md entry has been added under "Overloading and dispatch".
- Tests: `scalar_position_rejects_an_array` is the test the plan asked for, and it would fail without the fix (unboxing would just return `1`). `scalar_position_accepts_rank_zero` covers the path that should pass.
- The Implementation log says "Deviations: none", and I found no unplanned change for this step.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm.rs (`//!` bullet on dispatch wrappers): it describes which positions get boxed but not the call-site rank check, which only the dispatch.rs header covers. If you want the phase header to list every abort site, add a clause like "a scalar position given an argument of run-time rank is checked for rank 0 at the call site".
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:151-168 and :224-238: the code that builds the family-name string and calls `imp_rt_fail(NoMatchingUdf, ...)` appears twice, once in `emit_wrapper` and once in `fail_no_matching_udf_unless`. Both copies could share one helper. Each checked call site also emits its own global for the family name. LLVM can merge those, so this is cosmetic.

### S14 2026-12-15

Verdict: pass (one plan-level issue to settle before S15)
Tests: scripts/test.sh: 511 unit tests passed, 0 failed; basics ok, cells ok. No pre-existing failures.

I reran parity with `scripts/diff-backends.sh basics cells conway matmul`. I left out stencil because it rewrites the tracked `assets/blurred.png`; the implementer's outputs in `target/diff-backends/` show it as the same.
- Debug: cells and conway are the same. basics does not build with LLVM (`todo!("debug_print in CGL (S20)")`). matmul differs: C exits 139, LLVM exits 134 with "src/matmul.imp:41: index [1, 0] out of bounds for shape [2]".
- Release: basics, cells, conway and matmul are the same (matmul exits 139 in both).
- This matches the S14 log. Both differences are triaged in Q34 (answered), and the `--release` deviation is covered by Q34.
- S14 itself needed no CGL changes. The other diffs in the tree belong to S13, F12, F13 and F14.

Findings (most severe first):
1. [design] doc/design/llvm-codegen.md, Q34 and the S15 step: Q34 says basics is "compared in release only until S20, then fully in debug". But S15 deletes the C backend and `diff-backends.sh` before S20, so that debug comparison can never run. As planned, basics' debug parity is silently dropped. Fix: save the C debug stdout of basics as a reference before S15 and compare against it in S20, move S20 before S15, or change Q34's answer to say debug parity of basics is dropped.
2. [test] scripts/diff-backends.sh:58-60: when both backends crash with the same code, the script prints "same", e.g. "matmul: same (exit 139)". A shared crash reads like a pass. Suggest flagging a non-zero exit, e.g. "same (exit 139, both FAILED)".
3. [nit] scripts/diff-backends.sh:50: stderr is captured but never compared or shown. In debug that is right, because abort messages differ by design. But a backend that wrongly prints, or skips a debug_print, will never show up here. One sentence in the usage comment saying stderr is not compared would make that explicit.
4. [nit] The cells member is always built with LLVM (`build_module_llvm`), so comparing it here proves nothing. Either skip it or note it in the usage comment.
5. [nit] Expected but worth noting: no workspace example uses `%` on negative signed values, so the planned C-versus-LLVM difference for floored `%` (F7 item 4) is never exercised by parity. It is recorded in TODO.md, so nothing to fix.

### F15 2026-12-15

Verdict: pass
Tests: scripts/test.sh gives 511 unit tests passed, 0 failed; basics ok; cells ok. No failures.

Checks against F15's "Done when":
- The reference file `examples/basics/expected_debug.stdout` exists. I rebuilt `basics` with `IMP_BACKEND=c` in the debug profile and its stdout matches the file byte for byte.
- `scripts/diff-backends.sh --release matmul` prints `matmul: same, both FAILED (exit 139)` and exits 1. In the debug profile it still reports DIFFERENT (139 vs 134), which is the triaged case in Q34.
- S20's "Done when" in the Plan now compares the LLVM debug stdout of `basics` with the reference.
- The usage comment says that stderr is not compared and that `cells` is always built with LLVM.
- I found no unplanned changes for this step. The other modified files belong to earlier steps.
- The run restores `assets/blurred.png` afterwards, and `git status` shows it clean.

Findings (most severe first):
1. [docs] doc/design/llvm-codegen.md, Implementation log F15, deviation (1): no answered question covers it. S20 compares stdout "without its four `Hello, arr_0` lines", which is a narrower check than F15 asked for. Q34 only says basics is compared fully in debug after S20. The choice is reasonable, since C's placeholder `debug_print` goes to stdout and LLVM's goes to stderr. Fix: add a short question (or amend Q34) and have the user confirm it, so the log matches.
2. [nit] /home/jordy/Documents/imp-lang/scripts/diff-backends.sh:41: when a run crashes, bash prints its own job message ("line 41: ... Segmentation fault (core dumped) IMP_BACKEND=...") to the script's stderr, twice per crashing example. That clutters output that agents read. Fix: wrap the run in a subshell, e.g. `( ... ) || status=$?`, or send the shell's stderr to `$out.stderr` too.
3. [nit] /home/jordy/Documents/imp-lang/examples/basics/expected_debug.stdout: nothing automated reads it. It is only used by hand in S20, and S15 removes C without saying whether the file then stays as a fixture or is removed. Consider noting its fate in S15 or S16, or having `scripts/test.sh` compare against it after S20.

### F16 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 511 unit tests passed, 0 failed; basics ok, cells ok. No failures.

I found nothing wrong in F16. All three "Done when" criteria hold:
- /home/jordy/Documents/imp-lang/examples/basics/expected_debug.stdout has no `Hello, arr_0` line. It is 16 lines, and they are the program's own `println` output.
- In /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md, S20's "Done when" now asks for an exact match against that file. The wording is consistent with Q35, which is answered. The implementation log lists no deviations, which is correct.
- I ran `scripts/diff-backends.sh --release matmul`. It printed only `matmul: same, both FAILED (exit 139)`. The `{ ...; } 2>"$out.stderr"` group in /home/jordy/Documents/imp-lang/scripts/diff-backends.sh works: bash's "Segmentation fault (core dumped) ..." notice now goes to target/diff-backends/matmul.*.stderr and does not reach the script's stderr. This only works because `cargo run` replaces itself with the program on Unix, so bash itself sees the signal. The script comment states the effect correctly.

As expected before S20: `IMP_BACKEND=llvm cargo run -p basics` in the debug profile prints nothing to stdout, because `debug_print` is still a `todo!`. So the reference file cannot be matched yet. This is not an F16 finding.

### S15 2026-12-15

Verdict: pass

Tests: `scripts/test.sh` gives 473 unit tests passed, 0 failed; basics ok; cells ok. `cargo test --test cli` passes, and `cargo build --workspace` gives no warnings. I also ran `conway` and `stencil`, and both work. `matmul` aborts in debug at `src/matmul.imp:41: index [1, 0] out of bounds for shape [2]`. That failure was already there: it is the `ATP` segment-binding bug in TODO.md, not something S15 caused. The release build warns about an unused `FundefId` in `ast/show.rs:41`, a file S15 did not touch.

I checked that S15 did what the Plan lists:
- `codegen_{c,h}.rs` and the `CGH`/`CGC` phases are gone, along with `Backend`, `--backend`, `resolve_backend`, `Native`, `IMP_BACKEND`, `build_module_llvm`, the `cc` dependency, `diff-backends.sh`, the C path in `CGRS`, and the `c_str` methods.
- `run.sh` defaults to `CGL`, and `-b CGC` is now a clap error.
- No `.rs`, `.sh` or `.toml` file outside the docs still names `IMP_BACKEND`, `build_module_llvm` or `--backend`.
- The one deviation in the log (`debug_print` is a no-op until S20) has an answered question, Q36. The other two notes (`tests/cli.rs` needed no change; some TODO items are left for S16) match the Plan's split between S15 and S16.

Findings (most severe first):
1. [docs] `imp_lang/src/cg/llvm.rs:54,61`, `imp_lang/src/cg/llvm/tensor.rs:1`, `imp_lang/src/cg/llvm/fold.rs:1`: these headers still say "CGC's Edge cases are the specification" (D15), but that section was deleted with `codegen_c.rs`. Until S16, the spec for CGL's comprehensions and folds lives only in git history. S16 should copy the parts of CGC's Edge cases still needed into the `CGL` headers (from `git show HEAD:imp_lang/src/cg/codegen_c.rs`), not just reword them.
2. [test] `imp_lang/src/cg/codegen_ffi.rs` tests: the deleted C `tuple_result` test was the only one that checked the emitted `#[repr(C)] struct IMP_tuple__i32_arr__i32 { f0: ImpArrayRaw, f1: i32 }` and the `pub fn f(...) -> Result<(ImpArray<i32>, i32), ImpError>` signature. `llvm_tuple_result` checks only the extern declaration and the call. Fix: add those two asserts to `llvm_tuple_result`.
3. [docs] `TODO.md:22-24`: the item says the "ignored `CGC` test `sumlast_on_2x2x3` should pass", but that test was deleted with `codegen_c.rs`. `TODO.md:144`: the `lb`/`ub` abort-message item still describes `CGC`'s `self.f.name`. The log leaves both for S16, but S16's list (zero-fill, repeated bound checks, fold check, triple mapping) names neither. Fix: add them to S16's list, or re-point them at `CGL` now.
4. [nit] `imp_lang/src/cg/codegen_ffi.rs`: now that only one backend exists, the `llvm_rs` helper and the `llvm_*` test names read as if a second backend remained. `llvm_rs` also differs from `rs` only by running on the flat form directly. Its doc gives the reason (S21), so this can wait for S21.
5. [nit] `doc/generics.md` has an unrelated edit (an empty "## Polymorphism?" section, and a fence fix). The S15 log does not list it and it is probably your own work in progress; it is mentioned only so it does not end up in this step by accident.

Design note, no change needed: until S20, `--debug-print` and the debug profile quietly print nothing. A debug run of `basics` gives no sign that its `debug_print` lines were dropped. Q36 accepts this, so it is fine as long as S20 comes soon.

The only repository file I wrote was a `touch` (timestamp only) of `imp_lang/src/lib.rs`; its contents are unchanged. My test programs are under `/tmp/claude-1000/s/656857871235/scratchpad/r`.

### F17 2026-12-15

Verdict: pass
Tests: `cargo test -p imp_lang --lib llvm_tuple_result` passes (1/1). `scripts/test.sh` gives 459 passed and 4 failed; basics ok, cells ok. The 4 failures are all pre-existing: `scp::tests::imp_files_parse`, `lower::tests::imp_files_lower_and_validate`, `tp::tests::imp_files_pass_atp` and `tc::type_infer::tests::stdlib_is_fully_typed_and_resolved`. They read `stdlib/src/stdlib.imp` raw, and that file has been a minijinja template since commits 72e32b7/0e60d20. F17 does not touch any of that code.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md (F17 "Done when"): the plan requires that `scripts/test.sh` passes, which is literally not true. The cause is the user's stdlib template change, not F17, and the log says so correctly. Someone should add these 4 tests to TODO.md (or deal with them in the step that touches the stdlib, S18) so later steps don't keep tripping over them.

Checked and fine:
- The two new asserts in `llvm_tuple_result` (/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:692-709) are word for word the same as the deleted C `tuple_result` test (checked against `278f8b0^`): the `#[repr(C)] #[allow(non_camel_case_types)] struct IMP_tuple__i32_arr__i32 { f0: ImpArrayRaw, f1: i32 }` block and `pub fn f(arg0: ImpArray<i32>, arg1: i32) -> Result<(ImpArray<i32>, i32), ImpError> {`. Both match what CGRS emits now. They match whole exact strings, so the test would fail if the struct layout, its field types or the family signature changed. The extern and call asserts that were already there still cover the out-pointer ABI.
- rustfmt: the new code adds no formatting diffs. The one rustfmt diff in the file (line 460, `one_udf_family`) is already there in HEAD.
- Only the planned file changed. The design-doc edits are the F17 plan entry, the S16 additions that come from the S15 check findings 1 and 3, the F17 log entry, and the S15 check report. All of them are bookkeeping that matches the earlier review.
- Implementation log: it says "Deviations: none" and that is accurate, so no question was needed. The pre-existing failures are recorded with their cause.

### S16 2026-12-15

Verdict: changes needed. The docs work in S16 is good. The problem is test deletions that the log does not mention, and they contradict the new TODO item.

Tests: `scripts/test.sh` gives unit tests FAILED on one test, `tests/cli.rs` `lower_breakpoint_on_stdlib_shows_the_ir`. That failure was already there: it parses `stdlib.imp` raw, and that file has been a minijinja template since 0e60d20. basics ok, cells ok. The lib unit tests pass, but only because 5 tests were deleted (finding 1).

Findings (most severe first):

1. [test] Five tests were deleted outside the step's files, and the plan does not include this:
   - `imp_lang/src/parse.rs` (`imp_files_parse`)
   - `imp_lang/src/lower.rs` (`imp_files_lower_and_validate`)
   - `imp_lang/src/tp.rs` (`imp_files_pass_atp`)
   - `imp_lang/src/tc/type_infer.rs` (`stdlib_is_fully_typed_and_resolved` and `basics_imp_is_typed_and_add_demo_goes_through_the_wrapper`)

   The S16 log does not mention them, and no question covers them. The file timestamps put the deletions in S16's time window, so if the user made them, take this as a stale-TODO finding only. Three problems:
   - The new item at `TODO.md:179-183` says these four tests "should read the rendered stdlib", as if they still exist. The tree contradicts it.
   - `basics.imp` is not a template (it has no `{%`/`{{`). The basics half of the first three tests and the whole of `basics_imp_is_typed_and_add_demo_goes_through_the_wrapper` were passing and covered things no other test does: the print/parse fixpoint on basics, and `add_demo` going through the dispatch wrapper. That coverage is now lost for no reason.
   - The F17 log counted 459 passed and 4 failed; S16 reports 457 passed. The drop hides the failures instead of tracking them.

   Fix:
   - Restore the tests with only the basics input.
   - Either restore the stdlib variants as `#[ignore]` pointing at the TODO item, or have them render the template.
   - Add `tests/cli.rs` `lower_breakpoint_on_stdlib_shows_the_ir` to that TODO item, since it has the same cause.
   - Log the change.

2. [docs] Some workflow docs still describe a C backend:
   - `.claude/skills/refine/SKILL.md:40-41` ("generated C", "Keep a later LLVM backend in mind")
   - `.claude/skills/design/SKILL.md:41` ("design for C now and LLVM later"; the log misses this one)
   - `.claude/agents/reviewer.md:32` and `.claude/agents/critic.md:23` (`codegen_c`)

   The log calls these "outside the step's files", but they still steer future design and refine stages toward C. Nothing records them, so they will be forgotten. Fix: ask the user whether to update them, or at least add a TODO.md item.

3. [nit] `CLAUDE.md` still points to `tutorial/`, which does not exist. The log notes this, and TODO.md already has an item for it, so no action is needed in S16.

Checked and fine:
- The CGL headers now carry what is still needed from CGC's Edge cases (I compared them against `278f8b0^:imp_lang/src/cg/codegen_c.rs`). Covered: row-major position, a run-time `iv < []` running once, clamping, reverse partition order, the zero-fill rule, bound checks, `Reached` (a family reached only through `Callee::Udf` gets no wrapper, and a fold reaches its family), the fold split check still emitted because of the ATP bug, and copied cells. Neutral boxing is handled by `assign`. Nothing still says "CGC's Edge cases are the specification".
- The other doc edits are accurate: the `cg.rs` header, `architecture.md` (pipeline, the `Ctx` options, the `.ll`/`.o`/`.rs` outputs, which match `driver.rs:108-112`), the glossary, and the `CGC`→`CGL` rewordings in `rules.rs`, `type_infer.rs`, `names.rs` and `dispatch_plan.rs`.
- The TODO.md rewrites match: the `sumlast` item now points at `fold::sum_of_rows`, whose `i32[2,3,3]` input matches the text. Dropping the `lb`/`ub` message item is justified, because `BoundLength` reports `<file>:<line>`. The `matmul` item and the new triple-mapping item are right.
- The "Done when" grep: the remaining hits are the ABI (`extern "C"`, `repr(C)`), CF's "C's `uint32_t`", `doc/intrinsic.md`, and design-doc history. I consider these intended, apart from finding 2.
- `scripts/README.md` is already up to date.
- The log's deviations are docs-only and need no question. The one change that does need one, the test deletions, is not in the log (finding 1).

### S17 2026-12-15

Verdict: pass (with small fixes)
Tests: `scripts/test.sh`: 459 lib unit tests pass, basics ok, cells ok. `tests/cli.rs` `lower_breakpoint_on_stdlib_shows_the_ir` fails. That failure is pre-existing: since commit 0e60d20, stdlib.imp is a minijinja template.
Semantics: checked by hand with `scripts/run.sh <f> TI`.
- `[a, b]` with `i32[2]` and `i32[n]` gives `i32[2,2]`.
- `[a, b]` with `i32[2,m]` and `i32[k,3]` gives `i32[2,2,3]`.
- `i32[2]` with `i32[3]` is an error, and so is `[n-elt, i32[2], i32[3]]` (element 2).
- A comprehension with bodies `i32[n]` and `i32[2]` gives `i32[4,2]`.
- `[i32[d:s], i32[2]]` gives `i32[2,2]`.
`tensor_type`'s `expect("no two bodies provably differ")` cannot fire: it checks every pair of bodies with `provably_differs`, and that and `meet_type` both work from `axes_of`, so they agree.

Findings (most severe first):
1. [test] imp_lang/src/tc/type_infer.rs (tests at the end of the file, removed): S17's file also deletes `stdlib_is_fully_typed_and_resolved` and `basics_imp_is_typed_and_add_demo_goes_through_the_wrapper`. The same kind of `include_str!` tests are removed in lower.rs, parse.rs and tp.rs, which are not S17 files. The S17 log does not mention any of these deletions, and S16/F17 recorded those tests as failing, not removed.
   - The basics test does not read the stdlib, and it would still pass: `run.sh basics.imp TI` still shows `add@wrapper(four, five)` in `add_demo`. Deleting it loses a passing regression test.
   - Fix: if the implementer made these deletions, restore the basics-only tests (the basics halves of `imp_files_*` and the `add_demo` test). Drop only the stdlib parts, or render the template first. Then log the change. If the user made them, ignore this finding.
2. [docs] doc/design/llvm-codegen.md, S17 log lines 455-460: three deviations are listed, but none has a matching answered question.
   - (1) and (3) are not real deviations. Dropping `same_rank` is a refactor, and D10's "otherwise `a`" already gives (3).
   - (2) is a user-visible change: a new error message that names neither the conflicting earlier element nor the extents. Either record a question, or keep a message that names both elements.
3. [nit] imp_lang/src/tc/rules.rs:1660: the test comment still says "the cell is the join of the bodies". It should say meet; the assertions further down already do.
4. [nit] rules.rs `array_type`: "differs from an earlier element in base type, rank or a constant extent" does not help the user much. For `[a, b, c]` with `n`, `2`, `3`, the user cannot tell which earlier element conflicts. Showing the met type and the element's type, as `BodiesDiffer` does, would be clearer.
5. [design, pre-existing, not S17] Design: "If the length of `ub` or a body's rank is unknown, the result is `T[_:_]`". Two things do not match this:
   - `meet_type`'s rule that "the known rank wins" (D10) makes the result rank known when only some bodies have an unknown rank. That is more precise, but the Design's wording should say "the cell's rank".
   - A body `i32[d:s]` still gives `i32[_,d:s]`, not `i32[_:_]`. That is the same as before S17.
Everything else holds. `meet_type` follows D10 in its precision order, in "two different pattern variables keep `a`'s" and in the `None` cases. The unit tests cover the cases the Test plan asks for: `i32[2]`/`i32[n]`, `i32[2,_]`/`i32[_,3]`, two constants, and either argument order. The `TI`/`rules` headers and the `///` docs match the code.

User on finding 1: the test deletions were the user's (stdlib became a template); ignore them. F18 covers findings 2-5.

### F18 2026-12-15

Verdict: pass. Only nits and one process gap below.

Tests: `scripts/test.sh` gives 460 lib unit tests passing, basics ok, cells ok. One test fails, and it is pre-existing and unrelated: `tests/cli.rs` `lower_breakpoint_on_stdlib_shows_the_ir` stops on "expected a function definition, found LBrace". It lowers the raw `stdlib.imp`, which has been a minijinja template since 0e60d20, and it failed the same way after S16 and S17.

What I checked for F18:
- **(a) Error names the meet and the element type.** `TypeError::ElementsDiffer { index, earlier, other }` comes from `array_type`, with `earlier` being the meet of the elements before `index`. `TI` formats it the same way it formats `BodiesDiffer`. I ran `fn g(i32[n] x, i32[2] y, i32[3] z) -> i32[_, _] { [x, y, z] }` and got "array element 2 differs from the earlier elements in shape or base type: `i32[2]` and `i32[3]`". A base-type mismatch (`i32[2]` with `f64[2]`) is reported the same way. `TypeError::at` panics on the new variant, but the only caller that reaches `at` with a `type_of` error goes through `TI`'s `map_err`, which converts it first, so the panic cannot happen.
- **Unit tests for the message.** `rules.rs` has `type_of_array` and `type_of_array_meets_its_elements`, including the case where the meet differs from element 0. `type_infer.rs` has `array_literal_elements_that_differ`, which checks the exact text. All of them would fail if the feature broke.
- **(b) Test comment.** It now says "meet", as the Plan asks.
- **(c) Design wording.** The text now says the result is `T[_:_]` only when the length of `ub` is unknown, and a cell of unknown rank stays a segment after the frame axes. I confirmed this with `-b TI`: `{ x | iv < [n] }` with `x: i32[d:s]` types as `i32[_,d:s]`. I also confirmed the known rank wins: `[y, z]` with `y: i32[d:s]` and `z: i32[3]` types as `i32[2,3]`.
- **Removed tests.** The stdlib/basics `include_str!` tests are gone and were not restored, as the step requires.

Findings:
1. [docs] `doc/design/llvm-codegen.md`, Implementation log F18: both deviations lack a matching answered question.
   - Deviation (2) rewrites the Design's sentence differently from what the Plan's step (c) prescribes. The new wording is the correct one, since it matches the code, but the Plan text and the Design now disagree and nobody signed that off.
   - Deviation (1) changes `type_infer.rs`, which is not in the step's file list. This one is minor and well justified, because only `TI` can name pattern variables.
   - Suggested fix: add a short answered Q, or amend the F18 Plan text, so that the Plan, Design and log agree.
2. [nit] `imp_lang/src/tc/type_infer.rs:251`: for `index == 1`, "differs from the earlier elements" is plural even though only element 0 came before. It is harmless; "from the elements before it" would read correctly for every index.
3. [nit] `imp_lang/src/tc/type_infer.rs:251`: the `format!` string goes past 100 columns. rustfmt will not wrap a string literal. `BodiesDiffer`'s message just above it is shorter and stays within the limit.

### S18 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 547 unit tests passed, basics ok, cells ok. `cargo build -p stdlib` builds. matmul, conway and stencil also run cleanly now (matmul aborted before atp-segments, Q34).

S18 is complete. The stdlib (`/home/jordy/Documents/imp-lang/stdlib/src/stdlib.imp`, generated for every base type) and `/home/jordy/Documents/imp-lang/examples/cells/src/cells.imp` already held `cat` and both partial `sel` overloads (Q37). `-b dcr` shows the segment binding is now correct: `i = @dimA(arr) - o`, and `ishp = take(i, drop(o, shape(arr)))`. The JIT test `partial_sel` covers `[1]` giving `[3, 4]`, plus `[]` (whole array) and `[1, 0]` (rank-0 cell). The cells host test goes through the generated dispatch wrapper, which checks the scalar overload first and then `shp1.len() >= shp0[0]`, so the overloads are exercised as a family too.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/tensor.rs:559: the JIT tests sit in `tensor.rs`, which is not in S18's Files list (only `stdlib/src/stdlib.imp` and `examples/cells/*` are). The log lists the file but still says "Deviations: none". It is harmless, since the comprehension is what runs the tests. For accuracy, the log could call it an unplanned test-only file.
2. [test] /home/jordy/Documents/imp-lang/examples/cells/src/main.rs:14: nothing covers the partial-`sel` failure cases or empty arrays:
   - an index vector longer than the rank (`sel([0,0,0], m)`) should give `Err(NoMatchingUdf)` at the host;
   - an empty cell (`sel([0], i32[2,0])`) should give shape `[0]`;
   - a rank-0 `arr` with `idx = []`;
   - an out-of-bounds index (`sel([5], m)`) should abort under checks.
   S18's "Done when" does not require these, but adding one host assertion for the `Err` case and one JIT test for an empty cell would be cheap, and both would catch regressions in the new atp-segments binding.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/tensor.rs:560: the `SEL` test source repeats `cells.imp` word for word. If either copy changes, they can drift apart unnoticed. Consider `include_str!` of the cells file, or a comment saying which copy is the reference.

Implementation log: it lists no deviations, which is accurate apart from finding 1. The step needed no new question beyond Q37, which is answered.

### F19 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 548 unit tests passed, 0 failed; basics ok; cells ok. There are no pre-existing failures.

F19's four items are all done:
- (a) /home/jordy/Documents/imp-lang/examples/cells/src/main.rs:24-26 checks that `sel([0, 0, 0], m)` returns `Err(ImpError::NoMatchingUdf { function: "sel" })`. This goes through the generated dispatch wrapper: the scalar overload is ruled out by rank, and the vector overload's `len(shape(arr)) >= idx[0]`-style test fails. The test passes under test.sh.
- (b) /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/tensor.rs:597 `partial_sel_of_an_empty_cell` checks that `sel([0], i32[2,0])` gives shape `[0]` with no data. It would fail if the `ishp` binding or the empty-space shape were wrong.
- (c) The `SEL` doc comment names `examples/cells/src/cells.imp` as the reference copy. I compared the two by hand and the function text is identical. It uses no `include_str!`, as F18 requires.
- (d) The S18 log now records `cg/llvm/tensor.rs` as an unplanned, test-only file. The F19 log entry matches the diff, and "Deviations: none" is accurate.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/tensor.rs:597-614: the new test repeats the `jit(SEL)` and `j.get::<Out2<...>>("IMP_sel__usize_o__i32_o0_oshp_i0_ishp")` setup from `partial_sel`. A small shared helper would keep the mangled name in one place. This is optional.
2. [scope note] The working tree also has changes outside F19: `imp_lang/src/common/derivation.rs` (only Q-reference prefixes in `//!` comments), `TODO.md` (an atp-segments check item), and `doc/design/atp-segments.md`. They belong to the atp-segments feature, not to this step, so I did not review them.

S18 check finding 2 left two cases uncovered: a rank-0 `arr` with `idx = []`, and an out-of-bounds `sel([5], m)` aborting under checks. F19 did not plan them, so they are not findings here.

### Feature 2026-12-16

Verdict: changes needed. The feature is not finished, and there is one memory-safety bug.

Tests: `scripts/test.sh` gives 548 unit tests passed, 0 failed; basics ok, cells ok. No pre-existing failures. The Design's literal-typing examples behave as specified at `TI`: `[a, b]` with `i32[2]`/`i32[n]` is typed `i32[2,2]`, and two different constants give the new error message. `whole` compiles. The others (`pairs`, `rows`, `colsum`, `divmod`, `show`) still hit their `todo!` in CGL.

Findings (most severe first):

1. [design] /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md (Plan, S19–S24): six steps are still unchecked, so the steps do not yet add up to the Design.
   - Missing: `debug_print` output, tuples, non-scalar literal elements, non-scalar comprehension cells, and the dry run (D11).
   - The Design's examples `pairs`, `rows`, `colsum`, `divmod` and `show` and both abort examples can't run yet. `Stmt::DebugPrint` is still the Q36 no-op.
   - The doc's Stage correctly still says "implement". A whole-feature review only makes sense after S24; please re-run it then.

2. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/tensor.rs:60-67 (the `k == Some(0)` branch): with `iv < []`, the result is the body's value. That value can be `iv` itself (or a call that returns it), and `iv`'s `data` and `shp` are entry-block allocas (`set_iv`).
   - Reproduced: `fn f() -> usize[_] { { iv | iv < [] } }`. Running it to CGL shows `@IMP_f__void.body` returning `%ImpArrayRaw` with `ptr %iv_shp` and `ptr %iv1`, both stack slots.
   - The thunk hands these to the host, and `ImpArray::from_raw` then reads and `free`s stack memory. That is UB, which Q32 says remains a bug. `{ id(iv) | iv < [] }` has the same problem.
   - The module header's claim that "only the body's scalar value outlives the iteration" (tensor.rs:18-19) is false for this branch.
   - Fix: copy the value into fresh `imp.alloc` buffers when the body's result may alias `iv`, or always for a non-scalar result in this branch. Add a JIT test that frees the result.
   - S23's cell copy will need the same care for the dynamic-length flat loop, whose `iv` buffer is reused across iterations.

3. [docs] Implementation log deviations that change behaviour have no answered question (only Q31, Q34–Q36 cover logged deviations):
   - S11: a run-time `iv` buffer comes from `imp.alloc`, not an entry-block alloca as D9 says. Also, bound elements are read as `usize` whatever the bound's base type.
   - S12/F11: alignment-1 memcpy, and a leaked cell copy per iteration.
   - S17 (2): a new "differs" error semantics, comparing against the meet of the earlier elements.
   - S17 (3): identical patterns are kept rather than meeting by axes.
   - F18 (1): the message is formatted in `type_infer.rs`.
   - Fix: add one batched answered question, as atp-segments Q46/Q47 did.

4. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm.rs:34-37: the Design's build-profile table (lines 26-31) lists three debug-only checks. CGL also checks `@takeSxV`/`@dropSxV` counts under `--checks` and reports them as `OutOfBounds`. Add that row to the Design table, or reference it from D2, so the Design and the code agree on what is undefined in release.

5. [test] There is no test for a body that returns `iv`, or for the `k == 0` branch with a non-scalar body. A test such as `{ a | iv < [] }` returning `a` exists only implicitly, through `whole` (untested). Add JIT tests that free the result of both, including the case in finding 2.

6. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/tensor.rs:559-576: the `SEL` copy of `cells.imp` is fine per F18/F19. Note that `cells.imp`'s header still says "smoke test… grows into the examples", which stays accurate only once S21–S24 land.

The S18/F19 working-tree changes themselves (partial `sel` JIT tests, host asserts, the `derivation.rs` doc citations, the TODO.md line) are correct and do not need changes.

### S19 2026-12-16

Verdict: changes needed
Tests: `cargo test -p imp_core` passes 24 of 24. `scripts/test.sh` gives 565 unit tests passed, basics ok, cells ok. No failures.

Findings (most severe first):
1. [bug/design] imp_core/src/rt/print.rs:131-141 and 164-171: an empty array with large extents is not safe to print.
   - `{ x | iv < [n - 1, 0] }` with `n = 0` gives shape `[usize::MAX, 0]`. Its element count is 0, so D7 does not fail with `ShapeOverflow`. The empty branch then loops `usize::MAX` times writing `[]`, so the process hangs or runs out of memory. The Design's rule "`[]` at the first zero axis" never caps the number of entries, and empty values are never truncated (`product` is 0). Wrapped bounds are exactly the case the Design calls out.
   - The strides loop in `write_value` uses checked `*`. For `[0, 2^33, 2^33]` (also a legal count of 0) it overflows. In a debug-built `imp_core` that is a panic inside an `extern "C"` function, so the process aborts with a panic message instead of printing. Debug builds are exactly the profile in which `debug_print` runs.
   - Fix: build strides with `wrapping_mul` (or skip them when the value has no elements). In the empty branch, truncate axes longer than 6 to `[], [], [], ..., [], [], []`. That second part is a layout decision, so record a question and add a Design line.
2. [docs/process] Implementation log, S19, deviation (2): the indent of a multi-line array inside a tuple, and `[[[]], [[]]]` for `i32[2,1,0]`, are layout choices the Design leaves open. Neither has an answered entry in Questions. Deviation (1) (`ImpArrayRaw` fields made `pub(crate)` in imp_core/src/array.rs, a file the Plan does not list) has no question either. It is harmless, but by the workflow it still needs one. Add the questions (or Design lines) so the user confirms them.
3. [docs] imp_core/src/rt.rs:3-5 and 15: two gaps in the `//!` header.
   - Line 4 runs well past 100 columns.
   - The edge cases cover an unknown `base` but not a `len` that disagrees with the shape. That case is only a `# Safety` precondition, and `s[i]` would panic across the FFI boundary. Say in the header that a mismatched `len` is a codegen bug and aborts (through the panic). Alternatively, check `len == product(shp)` and print `?`, as the code already does for an unknown base code.
4. [test] imp_core/src/rt/print.rs:305-313: `short_axes_are_whole_in_a_truncated_value` checks only a prefix and counts `...` and blank lines. No test checks the exact layout of a truncated rank-3 value, where `...` stands between blocks with a blank line on each side. Numpy has that case and the code produces it through `sep`. Add one exact-string test, for example `i32[7,2,72]`.
5. [nit] imp_core/src/rt/print.rs:21-22: "its rows still sit under its brackets" holds only in the Design's coordinates, where columns count from where the value starts. On the entry's first line the header shifts everything to the right. Say "counted from where the value starts" so the doc does not promise visual alignment on the first line.

Apart from these, the step meets the Plan. Every format example the Test plan lists has an exact-string test: scalar, vector, rank 2/3/4, `i32[2,0]`, the truncated `i32[1000,1000]`, an axis of 7, floats `1.0 0.1 NaN inf -inf`, bool and tuples. The numpy rules are implemented as designed: the threshold of 1000, 3 entries kept at each end, and blank lines per axis beyond the last two. The entry is written with a single `write_all`.

### F20 2026-12-16

Verdict: pass
Tests: `scripts/test.sh` reports 568 unit tests passed, basics ok, cells ok. `cargo test -p imp_core` passes 27 of 27. No failures, pre-existing or new.

F20 meets all four parts of the Plan and its "Done when" criteria:
- (a) Strides now use `wrapping_mul`, and the element count saturates. Long empty axes are truncated through the shared `shown(true, n)`. The Design line is added at doc/design/llvm-codegen.md:148-150. I traced `[usize::MAX, 0]`: it prints 7 entries. For `[0, 2^33, 2^33]` the stride wraps to 0 and is never used. Both have exact-string tests.
- (b) `value()` in /home/jordy/Documents/imp-lang/imp_core/src/rt.rs uses a checked product, so a mismatched or overflowing `len` gives `None`, and `imp_rt_debug_print` then prints `<header> ? = ?`. A rank-0 value needs `len == 1`, which matches the `# Safety` text. The `//!` header now covers this case, and its long line is wrapped.
- (c) `truncated_rank_3` (`i32[7,2,72]`) checks the numpy layout exactly: a blank line on each side of `...` between blocks.
- (d) The doc in /home/jordy/Documents/imp-lang/imp_core/src/rt/print.rs now says columns are counted from where the whole value starts.

No file outside the Plan was changed. The Implementation log lists no deviations, and Q38 records the user accepting the S19 layout choices and the F20 empty-axis truncation.

Findings (most severe first):
1. [test] imp_core/src/rt.rs:421-430: `debug_print_len_mismatch` only checks that `value()` returns `None`. It never checks the `? = ?` line built in `imp_rt_debug_print`. The risk is low because that line is a one-line `format!`. Optional fix: move the line into a small pure function and test the exact string.
2. [nit] imp_core/src/rt.rs:16-18: the header says a bad value "prints as type and value `?`". For a tuple, one bad element turns the whole entry into `? = ?`, including the good elements. This is not new: the unknown-base case already worked this way. Saying "the whole entry prints `<header> ? = ?`" would be clearer.
3. [nit/design] An empty value is still not bounded in size. Axes of length 6 or less are never truncated, so a shape like `[6,6,...,6,0]` of high rank prints 6^(rank-1) copies of `[]`. Non-empty values below the truncation rule's reach (all axes 6 or less) behave the same way, as numpy's rule does. Realistic ranks cannot reach this, so it does not need a fix now. If you want a hard bound, a TODO.md line would do.

### S20 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 570 unit tests passed, basics ok, cells ok. No failures. I also checked by hand: the debug `cargo run -p basics` stdout matches /home/jordy/Documents/imp-lang/examples/basics/expected_debug.stdout exactly. Its stderr holds the four `src/basics.imp:65` entries in the Design's numpy layout. A `--release` run prints no entries; its stderr has only an unrelated compiler warning (unused `FundefId` import in ast/show.rs, which predates S20).

Every "Done when" criterion of S20 is met. Codegen follows D13: the header comes from `loc`, there is one `{i32 base, %ImpArrayRaw}` per value in an entry-block array, a scalar is boxed as a rank-0 raw over an entry-block slot (`bool` goes through `store_elem`, so it is stored as i8 and matches Rust's `bool`), and `tuple` is passed as `i1 zeroext` as declared. Null data with len 0 is handled in the runtime (rt.rs:200). A dry-run `debug_print` being dropped is planned for S24 (Plan line ~607), so it is correctly absent here.

Findings (most severe first):
1. [docs] doc/design/llvm-codegen.md, Implementation log S20, deviations (1) and (2): no answered question covers either one. (1) Unplanned files: test_jit.rs (`child_stderr`) and the cg/llvm.rs header. (2) CGL does not test `ctx.debug_print` itself and relies on LOWER dropping the statement, while D13 says "Emitted only when `ctx.debug_print`". Both are harmless and the header documents (2), but by process each deviation needs a Q entry, or D13 should be reworded to say "LOWER drops it without `ctx.debug_print`".
2. [docs] imp_lang/src/cg/llvm/fundef.rs:943: the doc of `loc` still says "for `imp_rt_fail`", but `debug_print` now uses it for its header too. Reword it to "for `imp_rt_fail` and `imp_rt_debug_print`".
3. [nit] imp_lang/src/cg/llvm/test_jit.rs:103-124: `child_stderr` copies most of `assert_aborts` (name stripping, re-exec, args). A shared `rerun_in_child(test, env_var) -> Output` helper would keep the two in step.
4. [nit] fundef.rs:316-319: the tuple branch calls `value.into_struct_value()` on every iteration of the map, and the loop variable shadows the outer name `tuple` (the bool). This code is unreachable until S21 (Q39), so it only needs tidying when S21 tests it.

### F21 2026-12-16
Verdict: pass
Tests: scripts/test.sh: 570 unit tests passed, 0 failed; basics ok; cells ok. No failures.
Findings: none. Both parts of F21 are done, and no code changed.
- (a) D13 in /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md:508 now says that `LOWER` drops the statement when `ctx.debug_print` is off, and that `CGL` does not check the flag. The code agrees: imp_lang/src/lower.rs:222 is the only place the flag is tested. The old wording "Emitted only when `ctx.debug_print`" no longer appears anywhere in the doc. The wording at fundef.rs:312, fundef.rs:1274 and cg/llvm.rs:54 matches it.
- (b) The doc of `loc` at /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:943 now names `imp_rt_fail` and `imp_rt_debug_print`. That is correct: its callers are dispatch.rs:196 (dispatch failure), fundef.rs:352 (debug_print) and fundef.rs:970 (fail).
- The F21 Implementation log says "Deviations: none". That is accurate, since only the planned files changed.

### S21 2026-12-16

Verdict: changes needed
Tests: scripts/test.sh: 574 unit tests passed, 0 failed; basics ok; cells ok. No pre-existing failures.

S21's code matches D4 and D5 where it reaches:
- `value_type`/`is_scalar` for tuples are correct.
- `tuple_struct_type` mirrors `names.rs::tuple_struct`. A field is scalar only if every UDF's element is surely scalar, and `bool` is stored as i8.
- `represent_as` is used for call results, both `Cond` branches and the body result.
- The thunk boxes per field. I checked it in the IR of `fn e() -> (i32, i32[_:_]) { (1i32, 2i32) }`.

All three "Done when" items have passing tests that would fail if tuples broke: the Cond tuple, `let q, r = divmod(..)`, and the tuple stderr child test. Host `divmod(7, 2)` passes. Two questions are still open, though, and one of them is UB.

Findings (most severe first):
1. [bug] Q41 is open and the bug is live. In /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs, `store_tuple` copies the same `%ImpArrayRaw` into two fields.
   - The IR of `fn h(i32[n] a) -> (i32[n], i32[n]) { (a, a) }` stores `%ImpArrayRaw` twice into the out struct.
   - The host's two `ImpArray::from_raw` then free one buffer twice. That is UB, and the memory-leaks policy still counts UB as a bug.
   - Q41's first option ("copy an element that repeats an earlier one") cannot work, because aliasing is not visible from `VarId`s. `(a, id(a))`, where `id` returns its parameter, aliases too, and so does any parameter passed through.
   - A fix has to compare `data`/`shp` pointers at run time in the thunk, or copy every array field. Otherwise, record it in TODO.md as a known UB and have the user answer Q41.
2. [bug/process] Q40 is open. A tuple family reached through a dispatch wrapper makes the compiler panic.
   - Repro: `fn f(i32 x) -> (i32, i32) {(x, x)}`, `fn f(i32[n] x) -> (i32[n], i32) {(x, 1i32)}`, `fn g(i32[d:s] a) -> i32 { let p, q = f(a); q }`. `CGL` panics with "not yet implemented: tuples in CGL (S21)" at /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:80 (the same `todo!` is also at :153).
   - S21 is ticked, but its `todo!` labels still name S21, and the llvm.rs header (line 95) says "still a `todo!` naming S21".
   - The user needs to answer Q40, by adding a fix step or a later step. The label and header should then name that step, or list this as a real limitation.
3. [docs/process] Implementation log S21: deviations (1), (3) and (5) have no answered question.
   - (1): unplanned files cg/llvm.rs and codegen_ffi.rs.
   - (3): the thunk now goes through `FunGen`.
   - (5): the host gets `(3u32, 1u32)`. The Design's example, /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md (`divmod` block, "host: divmod(7, 2) == Ok((ImpArray::scalar(3), ImpArray::scalar(1)))"), no longer matches what the host gets. Fix the Design line, or add a Q entry and have the user answer it.
4. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:14: the `//!` header line added in S21 is 127 columns. Wrap it at 100.
5. [test] `tuple_struct_fields_follow_the_family` asserts `ir.contains("store i8")`. Other code can emit that store, so the IR check proves little; the JIT check of `r.f1 == true/false` already covers it. Optional: drop the IR assert or make it specific to the thunk.
6. [test] Nothing tests a tuple whose element must be unboxed (an array-typed element proven rank 0 that is projected into a scalar). Nothing tests a tuple holding a `bool` passed through `debug_print` either. Both are low risk, since they go through the same `represent` path.
7. [nit] `debug_print` (fundef.rs, near line 346) still calls `value.into_struct_value()` inside the map, and the closure variable shadows the `tuple` bool. The S20 check already raised this for S21 to tidy.

The Implementation log appeared in the doc diff before I had formed my findings, so my reading was not fully independent of it. The findings above are based on the code, the IR and the repro runs.

### F22 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 575 unit tests passed, 0 failed; basics ok, cells ok. `cargo test --lib cg::llvm`: 92 passed. No failures, so nothing pre-existing to mark.

All six F22 items are done:
- (a) `Wrapper::ret` is built in `declare_wrapper`. For an array family it is a scalar or AUD per `scalar.ret`. For a tuple family it follows the `TupleStruct` fields: a scalar unless `array`. `value_type` is `pub(super)` and handles tuples. `emit_wrapper` and `call_wrapper` both convert with `represent_as`. Both `todo!("tuples in CGL (S21)")` are gone, and grepping for `S21` in imp_lang/src finds nothing.
- D12 has the tuple-result line. The `dispatch.rs` and `cg/llvm.rs` headers match it.
- Consistency: `TupleField::array` (`!all(is_definitely_scalar)`, cg/names.rs:129) uses the same rule as `scalar_positions`, so the wrapper struct agrees with the host struct.
- (b) The limitation line about a shared buffer being freed twice is in the `//!` header of fundef.rs. (c) The `divmod` host line now reads `Ok((3u32, 1u32))`. (d) The fundef.rs header fits in 100 columns. The only longer lines left are panic strings at fundef.rs:596 and :1932, and in dispatch.rs:567-568, which rustfmt does not wrap. They are outside this step. (e) `debug_print` calls `into_struct_value()` once, and no closure shadows `tuple`. (f) The `store i8` IR assert is gone.
- Done-when: `tuple_result_through_a_wrapper` (dispatch.rs) calls `f` with `i32[5]` and `i32[3]`. Each overload returns a different constant (1 or 2), so the test fails if dispatch picks the wrong overload. It checks the shape and data of both elements. I confirmed with `-b CGL` that `g` really calls the wrapper `@IMP_f__i32` with the return type `{ %ImpArrayRaw, %ImpArrayRaw }`.
- Extra probe at `CGL`: a wrapper whose tuple has one array field and one scalar field (`h(i32 c) -> (bool[d:s], i32)`, called from `i32[d:s]`). It produced `{ %ImpArrayRaw, i32 } @IMP_h__i32(i32, ptr, i64)` and the module verified. I did not run it in the JIT.

Findings:
1. [nit] doc/design/llvm-codegen.md (F22 Implementation log): the log lists one deviation: the new JIT test is in `dispatch.rs`, not in the planned `test_jit.rs`. No answered question covers it. It does not matter in practice, because `test_jit.rs` holds only helpers and the wrapper tests live in `dispatch.rs`. To follow the rule, the log could name it as a placement choice, or the Plan could list `dispatch.rs` (tests) as the file.
2. [test] imp_lang/src/cg/llvm/dispatch.rs (`tuple_result_through_a_wrapper`): no test covers a wrapper's tuple result with a field that stays scalar in the wrapper, or a `bool` field (an `i1` in registers, one byte in the host struct). In this test both fields are boxed. Suggested fix: a second family such as `f(i32[5]) -> (i32, i32)` / `f(i32[n]) -> (i32, bool)` (or one with a `bool` field), checked through the thunk of a caller.

### F23 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 576 unit tests passed, 0 failed; basics ok; cells ok. No failures, pre-existing or new.

Both parts of F23 are done, and the step's "Done when" holds:
- (a) There is a new test, `scalar_tuple_result_through_a_wrapper`, at /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:756. It has two overloads `f -> (i32, bool)` that return different constants. They are called through `g(i32[n])` via `let x, y = f(a)`, with an `i32[5]` and an `i32[3]`. The test checks both fields through `g`'s thunk, so each overload is taken once.
- I confirmed with `scripts/run.sh ... CGL` that the call really goes through the wrapper. `g.body` calls `@IMP_f__i32(..., ptr @loc, i64 50)`, which returns `{ i32, i1 }` and dispatches to `IMP_f__i32_5.body` or `IMP_f__i32_n.body`. The thunk stores the `bool` as `zext i1 -> i8`.
- (b) The F22 Implementation log now says the test's placement is a placement choice. The F23 log entry lists only the planned files and says "Deviations: none", which matches the diff. Nothing outside the plan was changed for this step.

Findings:
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:760-763: the thunk struct reads `f1` as Rust `bool`. If the thunk ever wrote a byte other than 0 or 1 (for example `sext i1`, giving 0xFF), reading it as `bool` is undefined behaviour in the test. The test would then not reliably fail, so it guards the "one byte in the host struct" encoding weakly. Suggested fix: declare `f1: u8` and assert `(1, 1)` and `(2, 0)`.
2. [nit] Same test: nothing in it asserts that `f` is reached through a wrapper. If a later dispatch improvement resolved the call statically, the test would still pass without exercising the wrapper. The sibling test `tuple_result_through_a_wrapper` has the same gap. Suggested fix: add one IR assert, as the file's other wrapper tests do with `run_to_with`, that `@IMP_f__i32(` is called from `g`.

### F24 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 576 unit tests passed, 0 failed; basics ok; cells ok. No failures, so none are pre-existing.
Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:789: `assert_g_calls_the_wrapper_of_f` looks for a `call fastcc ... @IMP_f__i32(` line anywhere in the module, not only inside `g`'s body. This is correct today because only `g` calls `f`. The check still separates the wrapper from a static call, because a static call ends in `@IMP_f__i32_5.body(`/`_n.body(` and so never contains `@IMP_f__i32(`. I confirmed in the CGL output that line 280 is `call fastcc { i32, i1 } @IMP_f__i32(%ImpArrayRaw %43, ptr @loc, i64 50)` inside `@IMP_g__i32_n.body`. To make the helper match its name, you could limit the search to the lines between `define ... @IMP_g__i32_n.body(` and the closing `}`. This is optional.

Every "Done when" criterion for F24 is met:
- `scalar_tuple_result_through_a_wrapper` reads the bool field as `u8` (`#[repr(C)] struct IntBool { f0: i32, f1: u8 }`) and asserts `(1, 1)` and `(2, 0)`.
- `scalar_tuple_result_through_a_wrapper` and `tuple_result_through_a_wrapper` both call the IR helper.
- The changes are limited to tests in dispatch.rs and to the design doc.
- The Implementation log records "Deviations: none", which matches the diff.

### S22 2026-12-16

Verdict: pass

S22 meets both "Done when" criteria. `pairs(5)` passes in the JIT test `literals_of_cells` and in the `examples/cells` host run. The literal cell-shape abort fires when `ctx.checks` is on and is absent when it is off: `literal_cell_check_only_where_needed` checks the IR, and `literal_cell_shape_aborts`, `literal_cell_rank_aborts` and `literal_cell_shape_unchecked` check the run.

Tests: `scripts/test.sh` gave 581 unit tests passed, 0 failed; basics ok; cells ok. No failures, so nothing pre-existing to mark.

What I checked in `/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs` (`array`, `array_of_cells`, `is_aks`, `cell_shape_check`):
- **Shape:** the result is `[k] ++ shape(elems[0])`, and each element's data is `memcpy`'d at `i * cell_len`.
- **Edge cases:** `[]` still takes the scalar path, so `elems[0]` never panics on an empty literal. Scalar elements are boxed through `raw_of`. Rank-0 and AUD elements work.
- **Order of checks:** the rank is compared before any extent is read.
- **Overflow:** the element count goes through `extent_product`, which fails with `ShapeOverflow`. `alloc` separately guards the byte count.
- **Skipping the check:** it is skipped only when both element 0 and the element are AKS. That is sound, because `meet_type` rejects two different constants.
- **Front end:** I ran `-b TI` on a nested literal of cells (`[[a,b],[a,b]]` of `i32[m,n]`), on AUD and AUD, and on `[b, a]` with `i32[n]`/`i32[2]`. All three typed as expected.
- **Docs:** the `cg/llvm.rs` `//!` header and the `///` docs match the code.

Findings:
1. [docs] `/home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md`, S22 Implementation log: the log lists two deviations from D10, but the Questions section has no answered question for either.
   - (1) The check is skipped only when both elements are AKS, where D10 says to check any element that is not AKS.
   - (2) The literal's element count goes through `extent_product` / `ShapeOverflow`, which D10 does not mention.
   Both are corrections that make the code safer, and I agree with them. Still, the workflow expects a matching question for each deviation. Suggested fix: record both as answered questions, or amend D10's "Literal" bullet to say the same thing.
2. [nit] Same doc, S22 plan step: the Files list names `cg/llvm/fundef.rs` and `examples/cells/*`. The step also edited the `//!` header of `imp_lang/src/cg/llvm.rs` (the literal edge case, the `CellShape` check, and removing S22 from Limitations). That edit is correct and the conventions require it, but the plan does not list it.
3. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:1323`: `extent_product` recomputes the product of the first cell's extents in a run-time loop, though that cell's `len` (`cell_len`) is already loaded. A single `umul.with.overflow(k, cell_len)` would give the same `ShapeOverflow` check without the loop. O2 may not simplify the loop when the rank is dynamic. This is about speed only.

The diff also contains `divmod` in `examples/cells`, which belongs to earlier, already-reviewed steps; I did not review it.

### F25 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 581 unit tests passed, 0 failed; basics ok; cells ok. No failures, so none are pre-existing.

F25 meets every "Done when" criterion:
- D10's "Literal" bullet (/home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md:456-459) now covers both rules. The element count `k * len(a)` is overflow-checked (`ShapeOverflow`), and the `CellShape` check is skipped only when element 0 and the element are both AKS. This matches the code in `array_of_cells` (/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:1312-1362) and its `///` doc.
- `array_of_cells` now does one `llvm.umul.with.overflow(k, cell_len)` and fails with `ShapeOverflow`, reporting the result's shape, which is fully written before the check. I ran `scripts/run.sh` to CGL on `fn m(i32 x, i32[d:s] a) -> i32[_] { [x, a] }`, which has a dynamic-rank cell and a boxed scalar first element. The IR has one `umul.with.overflow(2, len)` and no loop for the length.
- The S22 literal tests (`literals_of_cells`, `literal_cell_check_only_where_needed`, `literal_cell_shape_aborts`/`_unchecked`, `literal_cell_rank_aborts`) all pass.
- No files outside the plan changed for this step. The Implementation log lists "Deviations: none", and that is accurate.

Semantics: one multiply is enough, because `cell_len` is the length of a cell that already exists. The later offsets (`i * cell_len`) and the per-cell byte counts (`cell_len * size`) are bounded by `len`. `imp.alloc` already overflow-checks the byte size of `len`. Without checks, a later cell of another shape is undefined behaviour, as Q12 says. With checks, equal shapes mean equal lengths, so copying `cell_len` elements is safe.

Findings:
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:2190: no test covers the two things F25 changed. Nothing checks that a literal's IR calls `@imp_rt_fail(i32 <ShapeOverflow>`, and nothing checks that the length needs no loop. If the overflow check were lost, every test would still pass. Testing it at run time is not practical, because it needs a cell longer than usize::MAX/k. Suggested fix: an IR assert next to `literal_cell_check_only_where_needed` that the `[x, a]` literal contains `umul.with.overflow` and the `ShapeOverflow` fail call.
2. [nit] fundef.rs:1327, fundef.rs:1210, fold.rs:143, rt.rs:119: the `Intrinsic::find("llvm.umul.with.overflow")...get_declaration` lookup is now repeated in four places. A small helper (for example `self.cx.umul_overflow()`) would remove the duplication. This is not a correctness issue.

### F26 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 582 unit tests passed, 0 failed; basics ok; cells ok. No pre-existing failures.
Findings (most severe first):
1. [nit] imp_lang/src/cg/llvm/fundef.rs:1210, :1325, imp_lang/src/cg/llvm/fold.rs:145, imp_lang/src/cg/llvm/rt.rs:131: the new `rt::umul_with_overflow` helper only looks up the intrinsic. The four call sites still each repeat the same call followed by `extract_value` 0 and 1, about 10 lines each. F26 asked only for the lookup to be shared, so this meets the plan. A helper that returns `(product, overflowed)` would remove the rest of the duplication. Optional.

What I checked:
- (a) I ran the Design's `[x, a]` literal to CGL with checks off. `@IMP_m__i32_0__i32_d0_s.body` has exactly one `umul.with.overflow` and one `imp_rt_fail(i32 6, ...)` (`ShapeOverflow`), and it has no `loop:` block.
- The new test `literal_length_overflow_checked_without_loop` reads only that `.body` function, so it does not match the copies of the intrinsic and of `imp_rt_fail` inside `imp.alloc`.
- If the overflow check in `array_of_cells` were removed, both the intrinsic assert and the fail-call assert would fail. If the old `extent_product` loop came back, the `loop:` assert would fail, because `count_loop` names its block `loop`.
- (b) `Intrinsic::find("llvm.umul.with.overflow")` now appears only in `rt::umul_with_overflow`, and all four sites use the helper. The unused `Intrinsic` import was removed from fold.rs.
- The `//!` header and the `///` doc of rt.rs match the code.
- No files outside the plan were changed. The implementation log lists no deviations, so no answered question is needed.

### F27 2026-12-16

Verdict: pass
Tests: scripts/test.sh gives 582 unit tests passed and 0 failed (this includes `literal_length_overflow_checked_without_loop`). basics ok, cells ok. There are no pre-existing failures.

Both "Done when" criteria are met. `rt::umul_with_overflow` (/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/rt.rs:33-54) now emits the call and returns `(product, overflowed)`. Its four callers no longer extract fields themselves: `imp.alloc` (rt.rs:143), `extent_product` (fold.rs:151), `reshape` (fundef.rs:1216) and `array_of_cells` (fundef.rs:1318). Every caller uses the overflow bit as before (fail, saturate via select, or fail), so behaviour is unchanged. The `//!` header and the `///` doc match the code. No file outside the plan was changed for this step.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/dispatch.rs:333-353: `len` still builds `llvm.uadd.with.overflow` by hand with the same call-plus-two-`extract_value` pattern that F27 removed for umul. This is outside F27's scope, which was umul only. A sibling `rt::uadd_with_overflow` would remove the duplication, either in a later fix step or as a TODO.md entry.
2. [nit] The log's only deviation is that the product in `imp.alloc` loses its IR name `%bytes`. That only makes `-b CGL` output slightly harder to read, and no test reads the name. The log has no answered question for it, but it is cosmetic and does not need one. If readable IR matters, the helper could take a name argument.

### S23 2026-12-16

Verdict: changes needed (doc and test only; the code itself looks right)
Tests: scripts/test.sh: 586 unit tests passed, basics ok, cells ok. No failures, so none are pre-existing.

Findings (most severe first):
1. [docs] doc/design/llvm-codegen.md:1758-1763 (S23 Implementation log): none of the three deviations has an answered question.
   - Deviation (1) changes the plan's semantics. Plan S23 says a no-body, non-closed space is a `todo!`; the code emits a run-time `llvm.trap`.
   - The plan as written could not have worked. A compile-time `todo!` would have rejected every lazily allocated comprehension, which contradicts the step's own title. So the change is justified, but it needs a recorded Q.
   - That Q should also decide the failure mode. Right now the host gets a SIGILL with no stderr line. That breaks the Design's "Runtime errors" promise of an abort with one `<file>:<line>` message, even if only until S24.
   - Fix: add the Q. Consider `imp_rt_fail` with a placeholder message instead of `llvm.trap`.
   - Deviation (3) changes ShapeOverflow semantics: an empty frame with a closed cell whose count overflows now fails. That also wants a one-line Q, or a Design line.
2. [test] imp_lang/src/cg/llvm/tensor.rs:897-918 (`closed_cells`): the `Segment { shp: Some(_) }` branch of `closed_cell_shape` (tensor.rs:~265-300) is never run.
   - `whole` uses `iv < []`, which takes the static-0 path in `tensor` and never reaches `tensor_of_cells`.
   - `rows` and `colsum` only produce `Extent::Var` cells.
   - I checked by hand that `fn rep(i32[d:shp] a) -> i32[_:_] { { a | iv < [2] } }` gives sensible IR (closed, no trap). But a break in segment handling would not fail any test.
   - Fix: add a JIT case like `rep` on a rank-2 input and on a rank-0 input (cell rank 0).
3. [test] tensor.rs `cell_shape_aborts`: it only covers the lazy path, because `g` returns `i32[_]`. The Design's reason for checking closed cells too (Q92) is untested.
   - `fn bad(i32[k] x) -> i32[k] { [1i32, 2i32, 3i32] }` and `fn g(i32[n] a) -> i32[_,_] { { bad(a) | iv < [2] } }` pass TI as a closed `i32[2,n]` (I checked with `-b TI`).
   - Fix: add an assert_aborts test that `g([1, 2])` with checks fails with `CellShape`.
4. [test] No test runs the empty-space trap itself. `lazy_allocation_only_when_not_closed` greps the IR for `@llvm.trap`; nothing calls `twice` with a frame of 0. If finding 1 switches to `imp_rt_fail`, an assert_aborts test becomes easy.
5. [nit] tensor.rs `closed_cell_shape` allocates a heap buffer for the cell shape that `alloc_cells` immediately copies into the full shape. That is one extra leaked allocation per comprehension. Building frame ++ cell directly would avoid it. It also takes `&mut self` without needing it.
6. [nit] tensor.rs `tensor_of_cells`: in a mixed comprehension, a surely-scalar body is boxed with an `imp.alloc` on every iteration. Because `is_aks` is false for `ValueType::Scalar`, it also gets a rank check under `ctx.checks`. Both are harmless but cost something per cell. Either skip the check for scalar bodies, or store the scalar directly at `pos * clen`.
7. [nit] tensor.rs `alloc_cells` carries `#[allow(clippy::too_many_arguments)]`. Grouping `(result, cell_len)` as one "result slot" pair would remove it.

Checked and fine:
- Plan files and the "Done when" items: `rows`, `whole` and `colsum` (host and JIT), `rows(i32[0,3])`, and the `CellShape` abort.
- Lazy allocation resets the slot per evaluation, so nested comprehensions are fine. `cell_len` is only read after it is stored.
- Zero-fill follows `single`. Partitions run in reverse order.
- The `meet_type` choice prefers constants, so AKS bodies are not checked needlessly. A body whose callee return type has a value-dependent extent (`mk(n) -> usize[n]`) becomes `usize[_]` in TI and is correctly lazy.
- The `//!` headers of tensor.rs and cg/llvm.rs match the code.

### F28 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 589 unit tests passed, 0 failed; basics ok; cells ok. No pre-existing failures.

What I checked:
- The `llvm.trap` in `tensor.rs` is gone. A space where no body runs and whose cell is not closed now calls `fail_unless(ran, FailKind::NoCellShape, span, ...)`, which prints one `<file>:<line>` line. `empty_space_without_closed_cell_aborts` confirms the message `<input>:2: no cell was computed, ...`.
- Q42 and Q43 are recorded, and D6 lists `NoCellShape`.
- The `imp_core/src/rt.rs` change is outside the step's files. It is logged as deviation (1), and Q42's answer covers it ("F28 adds the kind NoCellShape").
- The message table test covers the new kind. `FailKind::ALL` grew to 12.
- The `tensor.rs` and `cg/llvm.rs` headers match the code.
- I compiled `rep` with `-b CGL`: it takes the closed path, with no kind-11 fail, and so does `rep0` over `iv < [0]`.

Findings:
1. [test] imp_lang/src/cg/llvm/tensor.rs:953 (`closed_cell_with_a_segment`): the test would still pass if a segment cell were wrongly treated as not closed. The frame is `[2]`, so a body always runs, and the lazy path gives the same result. The step meant to test the closed path for segments. Suggested fix: also call `rep` over an empty frame (`{ a | iv < [0] }` returns shape `[0] ++ shp`, which only works if the cell is closed). Alternatively, assert that the CGL IR for `rep` has no `@imp_rt_fail(i32 11` call, as `lazy_allocation_only_when_not_closed` does for `cells()`.
2. [nit] doc/design/llvm-codegen.md, Implementation log F28: deviations (2) and (3) have no matching question. Both are trivial: a header word changed in `cg/llvm.rs`, and `none` over `iv < [0]` stands in for `twice`, because `twice`'s frame is always `[2]`. I accept both as written. No question is needed unless the process requires one for every deviation.
3. [test, minor] Q43 (an empty frame whose closed cell has an overflowing element count aborts with `ShapeOverflow`) has no test. The Plan did not ask for one. It would be cheap to add next to `closed_cell_with_a_segment`.

### F29 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 590 unit tests passed, basics ok, cells ok. No failures.
Findings (most severe first):
1. [nit] doc/design/llvm-codegen.md, Implementation log F29, Deviation (1): no answered question in Questions matches it. The deviation is that the overflow test builds its closed cell from a constant extent (`fn mk() -> i32[usize::MAX, 2]`) and not from pattern variables. The Plan never said where the closed cell should come from, so the test still meets the plan. Either drop the "Deviation" label or record a one-line answered Q. The reasoning given holds: a real host array whose element count overflows cannot be built, and any zero extent makes the product 0.

Checked, no problems found:
- Part (1) of the plan is met. In imp_lang/src/cg/llvm/tensor.rs, the `REP` constant and `closed_cell_with_a_segment` (around lines 955-988) now include `rep0` with `{ a | iv < [0] }`. It runs on a rank-2 input, giving `[0,2,3]`, and on a rank-0 input, giving `[0]`, under both the plain and the `checked()` contexts. The test also asserts that the CGL IR has no `@imp_rt_fail(i32 <NoCellShape>` call.
- The new `rep0` cases would fail if the cell were not treated as closed. That path aborts with NoCellShape when no body runs, as `empty_space_without_closed_cell_aborts` shows, so the test exercises the closed path as asked.
- Part (2) of the plan (Q43) is met by `closed_cell_overflow_in_empty_frame_aborts` (around lines 990-1013). It expects the exact message `<input>:2: the size of shape [0, MAX, 2] overflows usize`. `mk`'s body never runs, so this abort can only come from the `extent_product` check on the cell count in `alloc_cells`. If that check were skipped for an empty frame, the total length would be 0 and nothing would abort, so the test would catch a regression.
- Only test code in tensor.rs changed for this step. The doc comments on the new tests match what the tests do.

### S24 2026-12-17

Verdict: pass. Only the doc fix in finding 1 is needed; the S24 code matches D11.
Tests: scripts/test.sh: 597 unit tests passed, basics ok, cells ok. No failures.

What I checked:
- **Clone selection:** clones are declared on demand, deduplicated by (original, kind), and drained by `emit_pending`. Each wrapper clone calls the same clone of its UDFs. `.shape` of a scalar result returns `{0, null}`.
- **Shape position:** a call's result counts as shape-only only when the block's last statement defines it and it is not surely a scalar. So nothing can read the placeholder raw whose `data` is null. Cond branches get their own shape position, and `dry`/`shape_var` are saved and restored around dry runs and branches.
- **Guarded selection:** the loop length is selected down to 0 when the index length is wrong, so no extent past the rank is read. The JIT tests pass empty arrays whose data pointer is dangling, so they would crash if the guard were removed. The `OutOfBounds` check is off only in dry mode.
- **Dry run:** its result is zero-filled, which also covers a frame that no partition reaches. Nested dry runs stay in dry mode. The `NoCellShape` kind is gone and the closed path is unchanged.
- **Done-when criteria:** all are covered by tests. The colsum one is met through `sums` instead; see finding 1.

Findings (most severe first):
1. [docs] doc/design/llvm-codegen.md, S24 Implementation log: none of the four deviations it lists has a matching answered question. Q42 and Q43 are the last ones; there is no Q44 or later. Two of them matter:
   - Deviation (4) departs from the Done-when criterion. `examples/cells`' `colsum(i32[m,n])` has the closed cell `i32[n]`, so `colsum(i32[0,3])` there never does a dry run. The rank-polymorphic dry run is only exercised by the JIT test `dry_run_through_partial_sel` (`sums`). The Design's Alternatives also cite `colsum` as the reason for dry runs, which is now misleading.
   - Deviation (1) touches files outside the step's list: `imp_core/src/rt.rs` (drops `NoCellShape`), `dispatch.rs`, `fold.rs` and `cg/llvm.rs`.
   Fix: record answered Qs for deviations (1)–(4). For (4), either add a rank-polymorphic `colsum` (`i32[m,d:shp]`) to `examples/cells`, or have the user accept the substitution and reword the Design's colsum remark.
2. [bug, pre-existing, not S24] imp_lang/src/cg/llvm/tensor.rs:79-86 (the `k == Some(0)` path): `{ iv | iv < [] }` returns `iv` itself, whose `shp` and `data` are entry-block allocas of the current function. If a function returns it, the caller gets pointers into a dead stack frame, and the host's `ImpArray::from_raw` would free stack memory. S24 passes the same dangling `shp` on: `fn f(usize x) -> usize[_:_] { { iv | iv < [] } }` called in a dry run gives `IMP_f__usize_0.shape` returning `ptr %iv_shp` (checked with `-b CGL`). Fix: copy the cell in the `iv < []` path when the body result is `iv`, or put `iv` on the heap there. Otherwise add it to TODO.md.

No other problems found. The `//!` headers of `clone.rs`, `tensor.rs`, `dispatch.rs` and `cg/llvm.rs` match the code. State is per `FunGen`, so it resets per function.

### F30 2026-12-17

Verdict: pass. The code is fine. The only gap is a docs/process one: two F30 deviations have no recorded Questions (finding 1).

Tests: `scripts/test.sh` gives 598 unit tests passed, 0 failed, and basics and cells both ok. I also ran `cargo run -p cells --release`: every assert passes, including `colsum(i32[0,3]) = [0, 0, 0]`. I found no pre-existing failures.

Done-when criteria:
- (1) Q44–Q47 are recorded as answered.
- (2) `colsum(i32[m,d:shp])` is in `examples/cells` with its host assert. `-b CGL` on `examples/cells/src/cells.imp` shows the dry run: `@IMP_sel__usize_o__i32_o0_oshp_i0_ishp.shape` and `@IMP_cat__usize_n__usize_m.dry`. The Design's `colsum` example (doc line 269) and its "dry run" remark are accurate.
- (3) The new test `empty_iv_returned_from_a_function` in `imp_lang/src/cg/llvm/tensor.rs` covers the case directly and through a `.shape` clone. It checks the IR of both `ivs` clones for `iv` allocas.

On the fix itself (`tensor.rs:80-99`): moving `iv` to the heap whenever the body's value is a non-scalar `usize` is sound. It is keyed on the type, so it also covers aliasing through a call (`id(iv)`) or a `Cond`, which a copy keyed on `ret == iv` would miss. I checked the nearby paths and found no new escape:
- Nested `iv < []` inside `iv < []`: the outer `iv` also goes to the heap.
- `iv < [k]` around an `iv < []` body: the outer comprehension copies the cell with `copy_elems`.
- A run-time empty `ub`: it goes through `tensor_of_cells`, which copies.

Findings (most severe first):
1. [docs] `doc/design/llvm-codegen.md`, Implementation log F30 (Deviations 1 and 2): neither deviation has a matching answered Question. The Questions list ends at Q47.
   - (1) The Plan says "copy the cell when it would alias `iv`". The code instead puts `iv`'s buffers on the heap.
   - (2) The rank-2 `colsum` in `examples/cells` is replaced rather than kept as an overload.

   Both are reasonable, but the workflow needs every deviation recorded and answered. Fix: add Q48 and Q49 with their answers.
2. [nit] `doc/design/llvm-codegen.md`, Q44–Q47: the answers ("Yes (F30)", "No: F30 makes ...") do not say who decided, while the other Qs say "(user, date)" or "(fixer)". Add the decider so it is clear these were not self-approved.
3. [nit] `tensor.rs:84-92`: the heap path also runs for `usize` array bodies that never alias `iv` (e.g. `{ [1usize, 2] | iv < [] }`). That costs two small extra allocations that are never freed. This is acceptable under Q32 (leaks deferred) and needs no fix now; reference counting should remove it later.

### Feature 2026-12-17

Verdict: pass

Tests: `scripts/test.sh` gives 598 unit tests passed, basics ok, cells ok. I also ran `cargo run -p cells --release` and every Design example asserted there passes. That includes `colsum(i32[0,3]) = [0, 0, 0]`, which goes through a dry run and `sel.shape`. In the debug build, `show` writes `src/cells.imp:65 i32[2,2] = [[1, 2],\n [3, 4]]` to stderr. One warning was already there before this feature: an unused import `FundefId` in imp_lang/src/ast/show.rs:41, a file the feature does not touch.

Note: while I was reviewing, the working tree was committed as b25fc71 ("finalize llvm cg implementation step"). I reviewed `git diff HEAD~1 HEAD` (S21 to F30, plus clone.rs) and checked the earlier steps through the Plan and the Implementation log.

What I checked and found consistent with the Design and Plan:
- Lazy versus closed cells (D10). The cell type is the meet of the bodies' types, so one AKS body makes it closed. A dry run happens only when the cell is not closed and no body ran, and its result is zero-filled.
- Dry mode (D11).
  - Guarded `sel`: the extent loop is skipped when the index has the wrong length.
  - `debug_print` is suppressed, also inside clones.
  - `dry` and `shape_var` are saved and restored around nested dry runs and `Cond` branches, and `FunGen::new` resets them for each function, so state does not leak between fundefs.
  - Wrapper clones call the same kind of clone of each UDF.
  - The shape-position rule (Q45) means no other statement can read a null-data placeholder. A tuple can never be in shape position, because a comprehension body is never a tuple.
- I probed TI to see whether closed-cell pattern variables could name variables local to the body. They cannot: return types are not substituted with the caller's arguments (`mk(k+1)` is typed `i32[_]`).
- The F30 heap allocation of `iv` covers aliasing through a call, a `Cond` and `@shapeA(iv)`. The other `iv` allocas never escape, because cells are copied.
- Every deviation in the Implementation log (S23, F28, F29, S24, F30) has a matching answered question (Q42 to Q49). The `//!` headers of llvm.rs, tensor.rs, clone.rs, dispatch.rs and fundef.rs match the code.

Findings (most severe first):
1. [design, nit] imp_lang/src/cg/llvm/clone.rs (D11, "the data stores ... are dead and O2 removes them"). A `.shape` clone whose result is a comprehension still calls `imp.alloc` and fills the data. `imp.alloc` is an internal wrapper around malloc that may call `imp_rt_fail`, so LLVM likely cannot treat it as an allocator and drop the allocation and the stores. I did not check this in the O2 output. Correctness is unaffected, because the selections are guarded anyway. Suggested fix: soften the D11 and clone.rs wording, or add a TODO.md item to compute a `.shape` result's shape directly (frame ++ cell) instead of building the value.
2. [test, nit] examples/cells/src/main.rs: the host run of `show` checks only the returned value, not the stderr entry the Design gives as the expected result. The JIT test `debug_print_writes_entries_to_stderr` covers the same case, so this is minor. Option: say in the cells.imp comment that the JIT test asserts the stderr.
3. [nit] The commit includes changes that belong to no step: TODO.md (the `quote`/`prettyplease` line), doc/closure.md (a new paragraph) and examples/matmul/src/matmul.imp (a closure comment). They look like the user's own notes. Fine if that is intended, but they are not part of llvm-codegen.
