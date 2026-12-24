# TODO

Known problems and work to look at later. The project is not stable, and this list is the
place for things we noticed but chose not to fix yet. Small items can go through `/quick`, and
larger ones get a design doc. Each phase's `//!` header also lists its limitations.

The scope of the project is quickly growing out of hand due to feature creep.
Once the mandelbrot example is working; that is, foldfix is implemented, we will pause new feature and optimisation implementation.
At that point, considerable effort should be put in:
1. Refactoring the testing suite (started: golden cases for every phase from `parse` to `codegen::ffi`, see doc/testing.md). `examples` and `stdlib` should serve as system tests. We should add a `tests` directory for integration tests, these should test actual code snippets. Unit tests in code sources should only test internal logic, and the amount of these tests should be significantly reduced. For example, the parser really does not need to test basic parsing behaviour; these are all captured by the integration tests and system tests anyway. What should be tested is whether internal logic and state is correct. As for logical behaviour, like the wrapping of numbers, whether selection works, etc, these can be tested in the standard library.
2. Attempt a bit of code reduction by using libraries, such as `internment` and `quote`.
3. Remove no longer necessary claude memory.
4. Remove the old `cells` and `basics` smoke tests from the examples, these really should be in the inttests.
5. Add git pipelines for CI/CD.
6. Make `main` a stable target: future changes should go through a merge request to keep the main branch stable.
7. Start refactoring the actual code, lots it AI generated and not yet carefully checked, so it is likely that lots of unnecessary decisions have been made. We have to bite the bullet here and manually check everything.
8. Now, `main` should be a stable, human-verified target, and we can start adding new features and optimisations again.

## Other notes

LLVM codegen documentation says it is IEEE-compliant.
This is not a requirement.
Not adhering to IEEE can actually be better.
It can improve performance, but even numerical accuracy.
For example, in a summation of similar numbers, the end of the summation will have a large accumulator but the next number to add will be small, so it will be lost.
Say we instead do this pairwise, then we will always add similar numbers, and the result will be more accurate, albeit not IEEE-compliant.

## Type patterns

- [x] `typepattern::validate` is order-dependent and counts unconstrained rank captures per function
      instead of per argument. `foo(i32[d1:shp1,d2:shp2] a, i32[d1] b)` is rejected but should be
      accepted.
- [x] `codegen::llvm` can skip a fold's run-time split check when `rules::fold_cells` proves the
      split (fold-array Q13), now that `typepattern::analyse` binds extents correctly (atp-segments
      S4).
- [ ] Return patterns are trusted, never checked at run time (atp-segments Q6, Q12). Add
      post-checks of results (debug builds at least), as in the type-patterns paper.
- [x] `derive` reports only the clash when a signature has both an underived parameter and a
      clash among its parameters (`f(i32[d1:s1, d2:s2] a, i32[n] b, i32[_:n] c)` gives only
      the `n` error), while a clash completed by the return type is reported alongside the
      ambiguous split (atp-segments F4 check). Return both errors from `derive`?

## Overloading and dispatch

- [ ] Reject ambiguous instances (TUTORIAL.md section 10), such as `foo(int[5] a, int[n] b)` with
      `foo(int[n] a, int[5] b)`. Today `typecheck::sort_overloads` panics through `expect` instead
      of reporting an error, and only for the cases it can see.
- [ ] `typecheck::sort_overloads` compares precision per argument using shape knowledge only. That
      ignores shared pattern variables: `foo(int[n] a, int[n] b)` and `foo(int[n] a, int[m] b)`
      compare as "equal" (treated as disjoint), although the first is more precise and they overlap.
      Value occurrences (atp-segments Q7, `foo(usize n, i32[n] a)` vs `foo(usize n, i32[m] a)`)
      make this worse: precision must compare match conditions, including argument values.
- [ ] `typecheck::sort_overloads` panics with "No clear ordering" on a value-occurrence instance
      next to an `_:_` fallback, such as `q(usize n, usize k, i32[n:s, k:t] a)` with
      `q(usize n, usize k, i32[_:_] a)` (atp-segments Q42). New since atp-segments S8, which
      accepts such signatures. Belongs with precision of value occurrences (item above).
- [ ] With `same(i32[d:s] a, i32[d:s] b)` next to `same(i32[d:s] a, i32[n] b)`, dispatch
      always picks the second, so the first is unreachable (llvm-codegen S13 check). Probably
      the overload ordering in `typecheck::sort_overloads`, like the item above.
- [ ] The duplicate-signature check in `typecheck::validate_overloads` compares patterns
      syntactically, so members that match the same arguments (`h(i32[d:s] a)` next to
      `h(i32[_:_] a)`, `i32[n]` vs `i32[_]`, `i32[1:s]` vs `i32[n]`) pass it and then panic in
      `typecheck::sort_overloads` with "No clear ordering" instead of a diagnostic. Belongs with
      precision and ambiguity (items above).
- [x] `typecheck::sort_overloads` sorts with a comparator that is not a total order (`Equal` for
      unordered instances). `sort_by` may panic on that since Rust 1.81. Use a topological sort of
      the "more precise than" relation instead.
- [ ] Accept an ambiguous pair when a third instance covers exactly their overlap (decided,
      see TUTORIAL.md section 10). Not implemented.
- [ ] Symbolic segment bindings (ast-refactor Q52): a call's result type does not keep the
      caller's segment pattern variables, so `a + b` with `a, b: usize[d:shp]` is typed
      `usize[_:_]`, not `usize[d:shp]`. A segment binds only to a fully known shape. Belongs to
      pattern-variable resolution.
      The same gap hits value occurrences (atp-segments check, finding 2): `rules::equal_vec` and
      `rules::axes` cannot prove `Elems(p)` equal to a segment that is the same caller shape
      variable, so `g(usize[j] s, i32[j:s] b) { t(s, b) }` and `h(i32[2:q] b) { t(q, b) }`
      always take the wrapper's run-time check, with result `usize[_:_]` / `usize[_,_]`.
- [ ] `rules::fold_cells` never proves a split shared through a segment shape variable: with
      neutral `i32[2:s]` and array `i32[d:shp,2:s]`, the cell is typed `i32[_,_]` and the
      run-time split check stays needed. Conservative and sound (fold-array, S2 check finding 3).

## Phases

- [x] `codegen::llvm` panics on nested array literals ("non-scalar literal elements in codegen::llvm
      (S22)") (found in atp-segments S7 check).
- [ ] Dependent return extents (`fn iota(usize n) -> usize[n]`) are accepted by
      `typepattern::validate` but lowered to `_`, so the dependency on the argument's value is lost
      (ast-refactor Q28, Q81).
- [x] Float literals have no exponent notation: `1e5f32` lexes as `1` and the name `e5f32`.
- [x] Fresh names from `let (a, b) = e;` (`__parse1`, `__parse2`, ...) can clash with user names, and a
      clash silently changes the program: `let __parse1 = x; let (a, b) = g(x); __parse1` returns the
      tuple, not `x` (deferred, ast-refactor Q76; F10 check, finding 1).
- [x] Nothing can follow an array literal, conditional or comprehension: `[x].0` and `[x][0]`
      give "expected RBrace, found Dot" (`parse_expr` does not call `parse_operators` after
      them; F10 check). This covers binary operators too: `parse_expr` returns right after
      `parse_bracket`, so `[a : i < n][k]` and `[n] + 1` do not parse, while `shp - [1, 1]`
      does (tensor-brackets S2 check).
- [x] `lower`: an unbound name in a body annotation (`let i32[nn] z = a;`) gets "pattern
      variable `nn` in a body annotation: not supported yet" instead of the unbound-name
      diagnostic used everywhere else (`lower.rs`, `annotate`; ast-refactor F24 check).
- [ ] `typecheck::type_infer`: return-type and annotation checks ignore pattern variables
      (ast-refactor Q92): `fn f(i32[n] a, i32[m] b) -> i32[n] { b }` is accepted. Revisit with
      pattern-variable resolution (Q32, Q52). The same erasure drops minimum ranks, so
      `fn f() -> i32[_>0:_] { 5i32 }` is accepted (while F3, Q24); fix together with symbolic
      segments (Q52), then `type_infer.rs`'s `return_type_check_drops_its_minimum_rank` flips.
- [x] `typecheck::type_infer` folds: the cells are checked against the neutral's type
      (`rules::fold_cells`), but each call result only against the current (possibly widened)
      accumulator. So neutral `i32[5]`, a first result `i32[_]`, then a result `i32[6]` is accepted:
      sound for dispatch, but looser than the intended `foldfun :: (T[d:shp], T[d:shp]) ->
      T[d:shp]`. The `type_infer.rs` header and `fold` doc should say which type each is checked
      against (ast-refactor F27 check, finding 1).
- [ ] `typecheck::type_infer` folds: check each call result against the neutral's type, not
      only against the current (possibly widened) accumulator, so that neutral `i32[5]`, a
      first result `i32[_]`, then a result `i32[6]` is rejected, as the intended
      `foldfun :: (T[d:shp], T[d:shp]) -> T[d:shp]` requires. Currently a Limitation in the
      `type_infer.rs` header.
- [ ] Comprehension coverage is not checked (tensor-partitions Q2, Q6, Q7): an element that no
      partition covers is 0. A statically uncovered element, as in `[7 : [2] <= i < [4]]`,
      should be a compile-time error, with one rule for any number of partitions; and once
      coverage is checked, uncovered elements become an error. Needs a coverage proof in
      `typecheck::type_infer`.
- [ ] A comprehension bound such as `[n - 1, n - 1]` with `n = 0` wraps around to `SIZE_MAX`;
      under the max-of-ubs shape that bound then fixes the shape, so the result needs a huge
      allocation. Unspecified for now, like any other wraparound (tensor-partitions Q13).
- [ ] `codegen::llvm` zero-fills every comprehension except one with a single partition without
      `lb`, so the stencil idiom (an interior partition plus a fallback `iv < shp`) is always
      zero-filled, although the fallback covers everything. Skipping the fill needs a proof
      that a partition without `lb` has the max `ub`; the other `ub`s (`[n - 1, ...]`) are not
      provably smaller because of wraparound (tensor-partitions D8.4, Q13).
- [ ] The number of names in an index vector is not checked against the length of the
      bounds: `[j : [i, j] < [m]]` compiles, and `@selVxA([1], iv)` reads past the
      one-element `iv` without a diagnostic (the same hole as a handwritten `@selVxA`).
      `typecheck::type_infer` knows `iv: usize[d]` and should require `d` to equal the number of
      names; a typing rule.
- [ ] A function cannot return a comprehension result of unknown rank: with bounds of unknown
      length (`[1 : i < s; 2 : i < t]`, `s, t: usize[_]`) `typecheck::type_infer` types the result
      `i32[_:_]`, but `i32[_]` is not provable and `_:_` is an unconstrained rank capture. Needs a
      rank capture for such results (tensor-partitions Q15).
- [ ] With-loop folding: a fold over a comprehension builds the comprehension first and then
      folds it, so `fold(0i32, +, [arr[iv] : iv < shp])` copies `arr`. Fuse the two loops
      (fold-array, Performance model).
- [x] `codegen::ffi` does not check generated Rust function names for clashes (`foo_i32` from
      overloading next to a UDF called `foo_i32`) or for Rust keywords. Same problem as Q98
      solved for link names (ast-refactor S20, listed under Limitations in `codegen/ffi.rs`).
- [x] `codegen::ffi`: a position that is a scalar in every UDF still gets `let shp0: &[usize] =
      &[];` and an always-true `shp0.len() == 0` test. Cosmetic (ast-refactor F32 check, finding 3).
- [x] `codegen::llvm` repeats its bound checks: an always-true `BoundLength` comparison of a length
      with itself when `lb` and `ub` are the same variable (`lb <= iv < lb`), a `BoundRank`
      check on that variable for each of `lb` and `ub`, and rank checks re-run on every
      iteration when a nested comprehension or fold uses a bound already checked outside. O2
      likely folds the first two, not the last. Skip a rank/length check on a variable already
      checked in an enclosing scope, or when `lb == ub` (ast-refactor F36 check, finding 3;
      F38 check, finding 1).

## Infrastructure

- [x] `ctx.target` is handed to LLVM unchanged, so `build.rs` passes Rust's `TARGET` as an
      LLVM triple. Most agree, but some Rust triples are unknown to LLVM (`riscv64gc-*`, where
      LLVM wants `riscv64-*` plus target features) and `codegen::llvm` panics. Map Rust triples to
      LLVM triples (and CPU features) before cross-compiling to such targets (llvm-codegen S16).
- [ ] Tuple parameters (`fn f((i32, i32) t)`) are planned but not supported: parameters
      (`ParseParam.ty`, `Param.ty`) are array types only, so this errors at 1:6 with "expected a
      base type". Needs a design doc (AST change). The `parse` golden cases use `let t = (a, b)`
      instead (scp-integration-tests check, finding 2).
- [ ] Intrinsics: `freeze` is not supported, because inkwell 0.11 has no `build_freeze`. Call
      `LLVMBuildFreeze` unsafely if it is needed (intrinsics Q14).
- [ ] Intrinsics: the stdlib conversion table assumes a 64-bit `usize` (`usize`↔`u64`/`i64` are
      `bitcast`, and `usize` is 64 bits wide in the `width` table). Make it target-dependent
      (intrinsics P11).
- [x] The compiler does not reject two members of one function family with the same signature,
      whether or not one is an intrinsic (intrinsics plan review, finding 3).
- [x] `scripts/run.sh` cannot open a relative file path when run from another directory
      (integration-tests S4 check).
- [x] Golden `.out` fragments match in order, so an IR (`codegen/llvm`) case pins the order in which
      LLVM emits functions. Add an unordered-fragment form (integration-tests F8 check).
- [ ] The `codegen::llvm` unit tests (`codegen/llvm/*.rs`, run through `test_jit`) mostly test
      run-time behaviour: wrapping, selection, comprehension bounds, the abort paths. Move them to
      stdlib tests once the stdlib has a test harness; the examples cover only happy paths.
- [x] `codegen::test_util::typed` repeats the pipeline of `compile` up to
      `typecheck::resolve_dispatch` (and skips `typecheck::validate_intrinsics`). A driver call that
      returns the `Program` after a pass would replace it.
- [ ] Generate `compile` from `Pass` instead of writing one line per pass by hand. Hard part: the
      passes have different shapes (in place, by value, emit) and representations, so this needs
      a typed table or a macro. Is it possible at all without losing the types?

## Code duplication

- [x] `Printer` and `ParsePrinter` (`ast/show.rs`) each have `write`, `indent` and `nested`, so
      a layout that is the same in both forms is written twice: `Tensor::show` and
      `ParseTensor::show` are identical. A shared layout trait would let one generic function
      print both.
- [x] `Prf` lists its unary and binary variants three times (`operands`, `operands_mut`,
      `split`). A macro could list them once.
