# TODO

Known problems and work to look at later. The project is not stable, and this list is the
place for things we noticed but chose not to fix yet. Small items can go through `/quick`, and
larger ones get a design doc. Each phase's `//!` header also lists its limitations.

## Towards a stable `main`

Pause new features and optimisations until `main` is a stable, human-verified target.

- [ ] Manually check the code: much of it is AI generated and not yet carefully reviewed, so it
      likely contains unnecessary decisions.
- [ ] Reduce the unit tests in the compiler sources to internal logic and state. Behaviour is
      covered by the golden cases (`imp_lang/tests`), `examples` and `stdlib`.
- [ ] The `codegen::llvm` unit tests (`codegen/llvm/*.rs`, run through `test_jit`) mostly test
      run-time behaviour: wrapping, selection, comprehension bounds, the abort paths. Move them to
      the tests in `stdlib/src/lib.rs`, which cover only a few functions so far.
- [ ] Add CI pipelines.
- [ ] Once `main` is stable, make changes through merge requests to keep it so.

## Memory

- [ ] A result can hold the same buffer twice: `fn dup(i32[n] a) -> (i32[n], i32[n]) { (a, a) }`
      returns two arrays with the same `shp` and `data`, and the host's `ImpArray::from_raw`
      frees both, a double free. Belongs with reference counting.

## Type patterns

- [ ] Return patterns are trusted, never checked at run time. Add post-checks of results (debug
      builds at least), as in the type-patterns paper.
- [ ] `typecheck::type_infer`: return-type and annotation checks ignore pattern variables:
      `fn f(i32[n] a, i32[m] b) -> i32[n] { b }` is accepted. The same erasure drops minimum
      ranks, so `fn f() -> i32[_>0:_] { 5i32 }` is accepted. Fix together with symbolic segment
      bindings (below); then `type_infer.rs`'s `return_type_check_drops_its_minimum_rank` flips.
- [ ] Symbolic segment bindings: a call's result type does not keep the caller's segment pattern
      variables, so with `a, b: usize[d:shp]` and an `add` that returns `usize[d:shp]`, `add(a, b)`
      is typed `usize[_:_]`. A segment binds only to a fully known shape.
      The same gap hits value occurrences: with `t(usize[j] s, i32[j:s] b)`,
      `fn g(usize[j] s, i32[j:s] b) { t(s, b) }` always takes the dispatch wrapper.
- [ ] `rules::fold_cells` never proves a split shared through a segment shape variable: with
      neutral `i32[2:s]` and array `i32[d:shp,2:s]`, the cell is typed `i32[_,_]` and the
      run-time split check stays needed. Conservative and sound.

## Overloading and dispatch

- [ ] Reject every ambiguous pair of instances (doc/tutorial.md section 10).
      `typecheck::sort_overloads` only reports pairs that tie in shape knowledge. Pairs that it
      compares per parameter are silently accepted, and equal-length vectors match both in:
      - `foo(i32[5] a, i32[n] b)` with `foo(i32[n] a, i32[5] b)` (length 5): picks the first.
      - `same(i32[d:s] a, i32[d:s] b)` with `same(i32[d:s] a, i32[n] b)`: picks the second.
- [ ] Together with the item above: accept an ambiguous pair when a third instance covers exactly
      their overlap (decided, see doc/tutorial.md section 10). Such families compile today only
      because the pair is not rejected.
- [ ] `typecheck::sort_overloads` rejects some families that do have an order, when the axis
      patterns do not line up one to one: `q(usize n, usize k, i32[n:s, k:t] a)` next to
      `q(usize n, usize k, i32[_:_] a)` is reported as having no order, although the first is
      more precise.
- [x] doc/tutorial.md section 10 ("Not checked yet") is outdated: instances that differ only in
      shared variables or value occurrences are now ordered, and some ambiguous pairs are
      rejected.

## Type inference

- [ ] Folds: check each call result against the neutral's type, not only against the current
      (possibly widened) accumulator, so that neutral `i32[5]`, a first result `i32[_]`, then a
      result `i32[6]` is rejected, as the intended `foldfun :: (T[d:shp], T[d:shp]) -> T[d:shp]`
      requires. Currently a Limitation in the `type_infer.rs` header.
- [x] The number of names in an index vector is not checked against the length of the bounds:
      `[j : [i, j] < [m]]` compiles, and `@selVxA([1], iv)` reads past the one-element `iv`
      without a diagnostic. `typecheck::type_infer` knows `iv: usize[d]` and should require `d`
      to equal the number of names.
- [ ] Comprehension coverage is not checked: an element that no partition covers is 0. A
      statically uncovered element, as in `[7 : [2] <= [i] < [4]]`, should be a compile-time
      error, with one rule for any number of partitions. Needs a coverage proof in
      `typecheck::type_infer`.
- [ ] A comprehension bound such as `[n - 1]` with `n = 0` wraps around to the largest `usize`.
      That bound then fixes the shape, so the result needs a huge allocation. Unspecified for
      now, like any other wraparound.
- [ ] A comprehension result of unknown rank has no useful return type: with
      `[1i32 : i < s; 2i32 : i < t]` and `s, t: usize[_]`, the result is typed `i32[_:_]`, so a
      return type `i32[_]` is not provable. `i32[_:_]` is accepted, but says nothing about the
      rank. Decide whether results need a rank capture.

## Code generation

- [ ] `codegen::llvm` zero-fills every comprehension except one with a single partition without
      `lb`, so the stencil idiom (an interior partition plus a fallback `iv < shp`) is always
      zero-filled, although the fallback covers everything. Skipping the fill needs a proof
      that a partition without `lb` has the max `ub`; the other `ub`s (`[n - 1, ...]`) are not
      provably smaller because of wraparound.
- [ ] With-loop folding: a fold over a comprehension builds the comprehension first and then
      folds it, so `fold(0i32, +, [arr[iv] : iv < shp])` copies `arr`. Fuse the two loops.

## Language and infrastructure

- [ ] Tuple parameters (`fn f((i32, i32) t)`) are planned but not supported: parameters
      (`ParseParam.ty`, `Param.ty`) are array types only, so this gives "expected a base type".
      Needs a design doc (AST change).
- [ ] Intrinsics: `freeze` is not supported, because inkwell 0.11 has no `build_freeze`. Call
      `LLVMBuildFreeze` unsafely if it is needed.
- [ ] Intrinsics: the stdlib conversion table assumes a 64-bit `usize` (`usize`↔`u64` is a
      `bitcast`, and `usize` is 64 bits wide in the `width` table). Make it target-dependent.
- [ ] Generate `compile` from `Pass` instead of writing one line per pass by hand. Hard part: the
      passes have different shapes (in place, by value, emit) and representations, so this needs
      a typed table or a macro. Is it possible at all without losing the types?
