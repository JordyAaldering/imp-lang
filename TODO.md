# TODO

Known problems and work to look at later. The project is not stable, and this list is the
place for things we noticed but chose not to fix yet. Small items can go through `/quick`, and
larger ones get a design doc. Each phase's `//!` header also lists its limitations.

## Memory

- [x] A result can hold the same buffer twice: `fn dup(i32[n] a) -> (i32[n], i32[n]) { (a, a) }`
      returns one descriptor twice for one reference, so dropping the host's second `ImpArray` is
      a use after free. With `dup(a.clone())` the host's own `a` can dangle too. Belongs with
      reference counting. Fixed: `dup` now takes a second reference.
- [ ] `refcount`: a call whose tuple result is taken apart and rebuilt
      (`let (x, y) = f(i - 1, b); (x, y)`) is not a tail call, so arrays released after it stay
      alive at every level of the recursion. Treat it as a tail call.
- [ ] Question from Jordy: is it possible to somehow add memory validation
      like valgrind or ASan to the generated code or directly
      as a feature to imp/imp_lang? This would be useful for debugging memory
      issues in the generated code and as extra tests.

## Type patterns

- [ ] Return patterns are trusted, never checked at run time. Add post-checks of results (debug
      builds at least), as in the type-patterns paper. Note from Jordy: we should not do checking
      in the compiled imp code. Ideally, type patterns are expressive enough to prove in most cases
      that the return type is correct. For performance reasons, we should only check the return
      type in the generated rust wrapper code. This is an idea, not a strict requirement.
      Suggested by the check of `return-patterns`: let the existing `--checks` flag enable it. To
      decide: the wrapper sees only calls from the host, so a wrong promise between IMP functions
      stays undetected unless the compiled code checks it too.
- [ ] Error messages name a copy by what it copies:
      `fn m(usize n, i32[m] b) -> i32[o] { let o = n; b }` reports "return type `i32[n]`" while
      underlining `i32[o]`. Add a note such as "`o` is a copy of `n`".
- [x] `typecheck::type_infer`: return-type and annotation checks ignore pattern variables:
      `fn f(i32[n] a, i32[m] b) -> i32[n] { b }` is accepted. The same erasure drops minimum
      ranks, so `fn f() -> i32[_>0:_] { 5i32 }` was accepted (a return type may no
      longer contain `_`). Fixed: a return type that the body's type contradicts is rejected.
      Annotations cannot name pattern variables.
- [ ] `typecheck::type_infer`: a return type's pattern variable or minimum rank is trusted where
      the body's type shows no difference, mostly `_` and `_:_`. Requiring a proof there needs
      symbolic segment bindings (below), since most calls on segments return `_:_`: with
      `rules::refines` as the proof, the stdlib and 8 of the 12 examples are rejected. Also
      accepted: a repeated body variable, `fn f() -> i32[o,o]` with `let o = 2;` and a 2x3 literal,
      because `typecheck::type_infer` does not compare body variables.
- [ ] Prove constants in return types again. When the body's rank is unknown,
      `typecheck::type_infer` trusts a constant extent or a rank (`rules::may_have_rank`), so a
      wrong one is undefined behaviour in callers. Needs a better type system.
- [x] `rules::contradicts`: accepted although the body's type shows the difference: segments in
      another order (`i32[b:t,a:s]` for `-> i32[a:s,b:t]`), one segment against several
      (`i32[2:t,3:u]` for `-> i32[5:s]`, or the reverse), and `i32[2:s]` for `-> i32[n,m]`.
      Fixed: compared axis by axis, from the front and from the back.
- [ ] Reject combining arrays whose extents have different names (needs its own design doc).
      Arrays are homogeneous, so in `fn f(i32[n] a, i32[m] b) -> i32[2,m] { [a, b] }` `n` and
      `m` may not differ, and the signature should say so: `i32[n] a, i32[n] b`. Today
      `[a, b]` is accepted with a run-time check and typed `i32[2,n]` (`rules::meet_type` keeps
      the first name), so `-> i32[2,n]` passes and `-> i32[2,m]` does not. The same holds for
      the partitions of a comprehension. To decide: a name against a constant
      (`i32[n]` with `i32[5]`), and calls (`a + b` with `+(i32[k] a, i32[k] b)`).
- [ ] Symbolic segment bindings: a call's result type does not keep the caller's segment pattern
      variables, so with `a, b: usize[d:shp]` and an `add` that returns `usize[d:shp]`, `add(a, b)`
      is typed `usize[_:_]`. A segment binds only to a fully known shape.
      The same gap hits value occurrences: with `t(usize[j] s, i32[j:s] b)`,
      `fn g(usize[j] s, i32[j:s] b) { t(s, b) }` always takes the dispatch wrapper.
- [ ] `rules::fold_cells` never proves a split shared through a segment shape variable: with
      neutral `i32[2:s]` and array `i32[d:shp,2:s]`, the cell is typed `i32[_,_]` and the
      run-time split check stays needed. Conservative and sound.

## Overloading and dispatch

- [ ] Reject every ambiguous pair of instances (docs/tutorial/overloading.md).
      `typecheck::sort_overloads` only reports pairs that tie in shape knowledge. Pairs that it
      compares per parameter are silently accepted, and equal-length vectors match both in:
      - `foo(i32[5] a, i32[n] b)` with `foo(i32[n] a, i32[5] b)` (length 5): picks the first.
      - `same(i32[d:s] a, i32[d:s] b)` with `same(i32[d:s] a, i32[n] b)`: picks the second.
- [ ] Together with the item above: accept an ambiguous pair when a third instance covers exactly
      their overlap (decided, see docs/tutorial/overloading.md). Such families compile today only
      because the pair is not rejected.
- [ ] `typecheck::sort_overloads` rejects some families that do have an order, when the axis
      patterns do not line up one to one: `q(usize n, usize k, i32[n:s, k:t] a)` next to
      `q(usize n, usize k, i32[_:_] a)` is reported as having no order, although the first is
      more precise.
- [x] docs/tutorial/overloading.md ("Not checked yet") is outdated: instances that differ only in
      shared variables or value occurrences are now ordered, and some ambiguous pairs are
      rejected.

## Type inference

- [x] Folds: check each call result against the neutral's type, not only against the current
      (possibly widened) accumulator, so that neutral `i32[5]`, a first result `i32[_]`, then a
      result `i32[6]` is rejected, as the intended `foldfun :: (T[d:shp], T[d:shp]) -> T[d:shp]`
      requires.
- [ ] Folds are still looser than the intended `foldfun` type. Decide whether to reject these
      (a Limitation in the `type_infer.rs` header):
      - A neutral `i32[n]` accepts a result `i32[6]` or `i32[m]`. Folds use
        `rules::provably_differs`; a declared return type `i32[n]` uses `rules::contradicts`,
        which rejects both.
      - A UDF whose result provably differs from the neutral's type is hidden behind a dispatch
        wrapper, whose type is the join of the selectable UDFs' results: neutral `i32[5]` with
        `foo(i32[5], i32[5]) -> i32[k]`, with a body variable `k`, and
        `foo(i32[n], i32[5]) -> i32[6]`. The second UDF may never run, so rejecting it could
        reject valid programs.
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
- [ ] A comprehension result of unknown rank cannot prove its return type: with
      `[1i32 : i < s; 2i32 : i < t]` and `s, t: usize[_]`, the result is typed `i32[_:_]`. A
      return type such as `i32[n]` is now trusted, but nothing proves it. Decide whether results
      need a rank capture.

## Code generation

- [ ] A dry run can execute undefined behaviour in a correct program: it evaluates the body on
      placeholder values, and integer division by zero is undefined in the generated code. With
      `fn g(usize x) -> usize[o] { let r = mk(x); let o = @divSxS(12, x); r }`, the comprehension
      `[g(@selVxA(iv, a)) : iv < [n]]` over an empty `a` divides by `x = 0` in `g.dry`. This holds
      for any value used in a dry run, and also for the `let`s of body variables, which are kept
      even when only the return type uses them. Possible fix: let division by zero yield 0 in dry
      mode, as selections outside the array do. A call that aborts or recurses on placeholder
      values needs a separate solution.
- [ ] A call followed by the `let` of a body variable that reads its result
      (`let r = g(a); let d = @dimA(r); r`) is not a tail call in the generated code, because these
      `let`s are kept. Ownership inference in `refcount` still treats it as one.
- [ ] `sel` allocates its index and shape vectors on every call, and the rank-polymorphic `sel`
      is not inlined, so `naive_matmul` pays this for every element it reads (`a[[i,k]]`,
      `b[[k,j]]`). Four of matmul's `sel` functions make one `malloc` more than before reference
      counting.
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
