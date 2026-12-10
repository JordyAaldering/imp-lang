# TODO

Known problems and work to look at later. The project is not stable, and this list is the
place for things we noticed but chose not to fix yet. Small items can go through `/quick`, and
larger ones get a design doc. Each phase's `//!` header also lists its limitations.

## Type patterns

- [ ] `ATP` defines pattern variables at their first occurrence, not at their defining
      occurrence (see glossary). Redesign variable resolution as dependency solving.
- [ ] `CTP` is order-dependent and counts unconstrained rank captures per function instead of
      per argument. `foo(i32[d1:shp1,d2:shp2] a, i32[d1] b)` is rejected but should be accepted.
- [ ] `ATP` binds segment variables to the whole argument (`d = @dimA(a)`), reads extent
      variables at the wrong axis after a variable-rank segment, and declares shape variables
      as scalars.
- [ ] `ShapeFacts` are recorded but never used: clean up or remove.
- [ ] Naming: `AxisPattern::FixedDim`/`VarDim` versus "extent pattern", and
      `FixedShape`/`VarShape` versus "segment pattern" (glossary proposal). The `VarDim` doc
      comment is copied from `FixedDim`, and the `RankCapture` TODO above `AxisPattern` is
      stale.
- [ ] `Phase::CTP` still stands for "check type pattern". Rename it to `VTP`?

## Overloading and dispatch

- [ ] Reject ambiguous instances (doc/overloading.md), such as `foo(int[5] a, int[n] b)` with
      `foo(int[n] a, int[5] b)`. Today `SO` panics through `expect` instead of reporting an
      error, and only for the cases it can see.
- [ ] `SO` compares precision per argument using shape knowledge only. That ignores shared
      pattern variables: `foo(int[n] a, int[n] b)` and `foo(int[n] a, int[m] b)` compare as
      "equal" (treated as disjoint), although the first is more precise and they overlap.
- [ ] `SO` sorts with a comparator that is not a total order (`Equal` for unordered
      instances). `sort_by` may panic on that since Rust 1.81. Use a topological sort of the
      "more precise than" relation instead.
- [ ] Accept an ambiguous pair when a third instance covers exactly their overlap (decided,
      see doc/overloading.md). Not implemented.
- [ ] `TI::resolve_overload` is a stub: it takes the last candidate without checking shapes.
- [ ] Dispatch wrappers in `CGC` and `CGRS` are incomplete (conditions and shape checks).

## Phases

- [ ] `DCR::trav_tensor` may drop uses of outer variables inside a comprehension. Write a
      test.
- [ ] `CF` folds only `u32` arithmetic (`add`, `sub`, `mul`, `div`).
- [ ] `FLT` leaves copy assignments (`y = flt7`). Add copy propagation?
- [ ] `SSA` renames pattern variables, which makes `-b` output hard to read.
- [ ] Generated code order is nondeterministic: the families are a `HashMap`, which
      `SSA`, `DR`, `CGC` and `CGRS` iterate.
- [ ] Errors: a mix of panics, `String`s and enums, and no source spans after parsing.
- [ ] Generated C never frees memory.
- [ ] `CGC` emits unused shape-prelude variables (`shp_2`, `d_1`, `n_5`, ...), so building
      `example`/`stdlib` gives dozens of gcc `-Wunused-variable` warnings. Either `CGC` skips
      unread prelude variables or `DCR` drops unused prelude statements (ast-refactor F33
      check, finding 1).
- [ ] `cargo check --release -p imp_lang --tests` warns about unused imports `BaseType` and
      `Type` in `ir/vars.rs:144`, used only by `#[cfg(debug_assertions)]` tests. Move them into
      the cfg'd tests (ast-refactor F33 check, finding 2).
- [ ] `SCP` overflow edge cases (deferred, ast-refactor Q72): a rank bound `d>k` with
      `k = usize::MAX` panics on `k + 1`; an overflowing literal outside an expression (for
      example an extent) shows the token's Debug name instead of "does not fit its type".
- [ ] Dependent return extents (`fn iota(usize n) -> usize[n]`) are accepted by `CTP` but
      lowered to `_`, so the dependency on the argument's value is lost (ast-refactor Q28, Q81).
- [ ] Float literals have no exponent notation: `1e5f32` lexes as `1` and the name `e5f32`.
- [ ] Fresh names from `let a, b = e;` (`__scp1`, `__scp2`, ...) can clash with user names, and a
      clash silently changes the program: `let __scp1 = x; let a, b = g(x); __scp1` returns the
      tuple, not `x` (deferred, ast-refactor Q76; F10 check, finding 1).
- [ ] Nothing can follow an array literal, conditional or comprehension: `[x].0` and `[x][0]`
      give "expected RBrace, found Dot" (`parse_expr` does not call `parse_operators` after
      them; F10 check).
- [ ] `LOWER`: an unbound name in a body annotation (`let z: i32[nn] = a;`) gets "pattern
      variable `nn` in a body annotation: not supported yet" instead of the unbound-name
      diagnostic used everywhere else (`lower.rs`, `annotate`; ast-refactor F24 check).
- [ ] `TI`: return-type and annotation checks ignore pattern variables (ast-refactor Q92):
      `fn f(i32[n] a, i32[m] b) -> i32[n] { b }` is accepted. Revisit with pattern-variable
      resolution (Q32, Q52).
- [ ] `TI` folds: the element is checked against the neutral's type, but each call result only
      against the current (possibly widened) accumulator. So neutral `i32[5]`, a first result
      `i32[_]`, then a result `i32[6]` is accepted: sound for dispatch, but looser than
      doc/fold.md's same-type rule. The `type_infer.rs` header and `fold` doc should say which
      type each is checked against (ast-refactor F27 check, finding 1).
- [ ] `CGC`'s "not yet supported" diagnostic for a non-scalar array element repeats once per
      occurrence: `[a, a]` reports the same error twice, both at the parameter (the IR has no
      use-site spans). Dedupe by `VarId` within one literal (ast-refactor F31 check, finding 2).
- [ ] The test `wildcard_index_vector_is_not_a_reserved_c_name` only checks `" __"`, so `(__2`
      or `[__2` would pass. Check at an identifier boundary (ast-refactor F31 check, finding 3).
- [ ] `CGC`'s `wrapper_prototype` still writes `()` for a family without parameters, unlike the
      `(void)` UDF prototypes. Probably unreachable; reuse the `void` rule or add a comment
      (ast-refactor F31 check, finding 4).
- [ ] `CGRS` does not check generated Rust function names for clashes (`foo_i32` from
      overloading next to a UDF called `foo_i32`) or for Rust keywords. Same problem as Q98
      solved for C names (ast-refactor S20, listed under Limitations in `codegen_ffi.rs`).
- [ ] `CGRS`: `test_reads`/`len_reads`/`axis_reads`/`measure_reads` repeat by hand which
      arguments `test`/`len`/`pos`/`num` read. If a new `Test` variant updates only one side, the
      host gets "cannot find value `shpN`". Merge them into one function that renders the
      condition and records what it reads (ast-refactor F32 check, finding 1).
- [ ] `CGRS`: a position that is a scalar in every UDF still gets `let shp0: &[usize] = &[];`
      and an always-true `shp0.len() == 0` test. Cosmetic (ast-refactor F32 check, finding 3).

## Infrastructure

- [ ] Snapshot tests (for example with `insta`) of `-b` output per phase, before the AST
      refactor.
- [ ] AST and traversal refactor: doc/design/ast-refactor.md.
- [ ] `example/src/main.rs`: the `sumlast` call is disabled until the `ATP` segment-binding item
      above is fixed; re-enable it then. It aborts with "runtime overload dispatch failed: add",
      because `sel` binds `ishp` to the whole shape and so returns the wrong extent.
- [ ] Release-mode tests do not compile: `legacy/cg/rename_fundefs.rs` reads the debug-only
      field `used_names` inside `debug_assert!`. Goes away with `legacy/` (ast-refactor S21).
- [ ] A validator failure at a breakpoint prints twice on stderr: the default panic hook's
      "thread 'main' panicked at ..." and then "error: validator failed after ...". The driver's
      `catch_unwind` keeps the default hook. A temporary `panic::set_hook` would fix it, but the
      hook is process-global, so it must not race with tests running in parallel (ast-refactor
      S12 check, finding 6).
