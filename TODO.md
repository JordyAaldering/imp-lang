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
- [ ] `CF` folds only `u32` arithmetic, and can overflow in the compiler.
- [ ] `FLT` leaves copy assignments (`y = flt7`). Add copy propagation?
- [ ] `SSA` renames pattern variables, which makes `-b` output hard to read.
- [ ] Generated code order is nondeterministic: the families are a `HashMap`, which
      `SSA`, `DR`, `CGC` and `CGRS` iterate.
- [ ] Errors: a mix of panics, `String`s and enums, and no source spans after parsing.
- [ ] Generated C never frees memory.

## Infrastructure

- [ ] Snapshot tests (for example with `insta`) of `-b` output per phase, before the AST
      refactor.
- [ ] AST and traversal refactor: doc/design/ast-refactor.md.
- [ ] `example/` does not build (dispatch wrappers).
