# tensor-partitions

**Stage:** done
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

A tensor comprehension gets one or more **partitions**, separated by `;`. Each partition has its
own range and body: `{ e1 | lb1 <= i < ub1; e2 | lb2 <= j < ub2 }`. When partitions overlap,
the **first** one in source order gives the value. This lets a comprehension be written by cases
without conditionals in the body. For example, `cat` becomes two partitions, and a
rank-polymorphic stencil becomes an interior partition plus a single fallback partition that
covers everything. Without priority, the number of edge and corner partitions would grow with the
rank. The source idea is [doc/tensor.md](../tensor.md). Step and width are a separate, later
feature.

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] Which partition fixes the result's shape? (asked in: design) → The element-wise maximum of all partitions' upper bounds.
- Q2 [answered] How is coverage (every element is assigned by some partition, as doc/tensor.md requires) enforced? (asked in: design) → "Unchecked (zero-fill) for now. Will be implemented in the future."
- Q3 [answered] Today a single partition with a lower bound zero-fills below `lb`. Under a coverage rule this is an error. What happens to it? (asked in: design) → "Error if statically decidable, otherwise keep the zero-fill case for now."
- Q4 [answered] Are step and width part of this feature? (asked in: design) → No, a separate later feature.
- Q5 [answered] How is priority implemented? (asked in: design, from doc/tensor.md) → One loop nest per partition, run in reverse source order so that earlier partitions overwrite later ones. No conditionals in the loops. Optimisations (decomposition, merging, concurrency) are later work and must preserve priority.
- Q6 [answered] Which cases are "statically decidable" for Q3? Proposal: exactly those where every `lb` and `ub` is defined (directly or through a `let`, by the Q90 def lookup) by a vector literal whose elements are integer constants. No arithmetic, so `[2 + 2]` does not count. Then the covered set is a union of boxes, which the compiler can compare with the result shape exactly. The check is decided in TI, so acceptance does not depend on optimisation (CF, inlining). Any other bound means zero-fill. The error reports the first uncovered index in row-major order. (asked in: design) → Deferred (refine, user accepted the recommendation): no static coverage check yet. Neither motivating example (`cat`, stencil) has constant bounds, and the later coverage feature will likely prove symbolic cases and replace a constants-only rule. Every uncovered element is zero-filled. TODO.md entry.
- Q7 [answered] Q3 talks about a single partition. Should the same static error apply to several partitions that provably leave a gap, e.g. `{ 1 | i < [1]; 2 | [3] <= i < [4] }`? Proposal: yes, one rule for any number of partitions. Otherwise adding a partition would turn an error into silent zeros. (asked in: design) → Deferred with Q6. When the check comes, one rule for any number of partitions.
- Q8 [answered] Must all bounds of all partitions have the same length (the result's leading rank)? Proposal: yes. A static error when two lengths are provably different, otherwise a run-time check that aborts, like today's `lb`/`ub` check (ast-refactor Q109). A max over vectors of different lengths has no sensible meaning. (asked in: design) → Yes. A `TI` error when two lengths are different constants; otherwise a run-time abort in `CGC`, comparing every bound with the first partition's `ub`.
- Q9 [answered] Terms. Proposal: **partition** for one `body | range` unit, and **range** for `lb <= iv < ub`. Avoid SaC's "generator" and "part", whose meanings differ slightly. Add both terms to doc/glossary.md. (asked in: design) → Yes: **partition** and **range**.
- Q10 [answered] May the partition list end with a trailing `;` before `}`? Proposal: no. A `;` always separates two partitions. (asked in: design) → No trailing `;`.
- Q11 [answered] Does the `ub` of an empty partition (some axis has `lb >= ub`) still count in the shape max? For `{ 1 | [5] <= i < [3]; 2 | i < [1] }` the shape is [3] if it counts and [1] if not. Proposal: it counts. The shape then depends only on the `ub`s, so TI can reason about it without looking at the `lb`s. (asked in: design review finding 2) → It counts. The shape depends only on the `ub`s.
- Q12 [answered] Should bodies whose cell rank or constant extents provably differ be a type error (as with fold Q4)? Proposal: yes. Otherwise a ragged result would be type-correct. A difference that is not provable needs no run-time check yet, because code generation supports only scalar bodies. (asked in: design review finding 4) → Yes, a type error (`rules::provably_differs`, as for `Cond` branches).
- Q13 [answered] With the stencil bound `[1,1] <= iv < [n-1,n-1]` and `n = 0`, `n - 1` wraps around to SIZE_MAX. Under max-of-ubs that bound then fixes the shape, which means a huge allocation. Is this acceptable as unspecified behaviour (like any other wraparound in IMP today), or should it abort? Proposal: unspecified for now, with a TODO.md entry. Does this change your Q1 choice? (asked in: design review finding 6) → Unspecified for now, with a TODO.md entry. Q1 stays. Since every `ub` is at most the shape, no partition writes outside the result.
- Q14 [answered] D8 gives every comprehension one C path, so single-partition C output changes (shape before `<x>__len`, writes via `<x>__shp`) and exact-text CGC tests and snapshots change. Accept? (asked in: implement S4) → Yes. "Single-partition tests still pass" means after updating their expected C text.
- Q15 [answered] The Design example `fn h(usize[_] s, usize[_] t) -> ...` cannot be written: TI types the result `i32[_:_]` (unknown k), and neither `i32[_]` nor `i32[_:_]` is an accepted return type. Proposal: rewrite the example to reduce the result to `i32` with a `fold`, as the S4 test does, plus a TODO.md entry. (asked in: S4 check finding 1) → Yes.

## Design

### Syntax

```bnf
<tensor>    = "{" <partition> (";" <partition>)* "}"
<partition> = <body> "|" (<expr> "<=")? <id> "<" <expr>
```

`<body>` is as today: zero or more `let` statements followed by the result expression. The
grammar is unambiguous. An upper bound ends at `;` or `}`, and a statement in the next body
starts with `let`. A one-partition comprehension is exactly today's syntax.

```imp
{ a[i]     | i < [n];
  b[i - n] | [n] <= i < [n + m] }
```

### Scope

Each partition binds its own index variable. It is in scope only in that partition's body, not
in any bounds and not in other partitions. Partitions may use different names, or the same name.
Bounds are evaluated in the enclosing scope, as today. A `let` in a body is local to that
partition. One body cannot see another body's `let`s.

A *partition* is one `body | range` unit, and a *range* is `lb <= iv < ub` (Q9).

### Typing

- Every bound is a vector (rank 1) of the index type, as today. All bounds of all partitions
  have the same length `k`, which is the result's leading rank (Q8).
- Each partition's index variable is typed from its own upper bound, as today.
- All bodies have the same base type, otherwise there is a type error. The cell (the body's
  shape) is taken from the bodies when their shape patterns agree, and `_` axes or `_:_`
  otherwise. A provable difference in rank or constant extents is an error (Q12). The existing limitations still hold: code generation supports only scalar bodies,
  and tuple bodies are not supported.
- Result type: `k` leading `_` axes (when `k` is a known constant, else `_:_`) followed by the
  cell. The leading extents are computed one axis at a time, from each `ub` that is an array
  literal (found through the def lookup of ast-refactor Q90). If on that axis every partition's
  `ub` element is a constant, the extent is their maximum. If every element is the same pattern
  variable, the extent is that variable. Otherwise it is `_`. With one partition this is today's
  rule. Without this rule, an annotated stencil such as `i32[3,3]` would fail the return check,
  because constant extents are not erased (Q92). (Design review finding 1.)
  - *Pushback, accepted by the user:* a max-of-ubs shape costs static extent information and a
    run-time max. The alternative was the last partition's `ub`, which is the fallback in the
    stencil idiom. The user chose the max.

### Semantics

1. The result's shape is the element-wise maximum of all upper bounds (Q1).
2. A partition's index set is `{ iv | lb <= iv < ub }`, with `lb` defaulting to zeros. On any
   axis where `lb >= ub`, the set is empty and the partition contributes nothing.
3. Each element of the result at index `iv` has the value of the body of the **first** partition
   (in source order) whose index set contains `iv` (Q5).
4. An element that no partition covers is 0 of the base type (Q2). This is not yet the intended
   final semantics. When coverage is checked, uncovered elements will be an error.
5. When non-coverage is statically decidable (Q6, Q7), it is a compile-time error. *Deferred in
   refine (Q6): not part of this feature.*
6. A body is evaluated **only** at indices in its own partition's index set. So `a[iv - 1]` in
   an interior partition is safe. At an index where an earlier partition wins, a later body may
   or may not be evaluated. Since IMP has no effects, this can only be observed through a
   run-time abort in that body, and a program must not depend on it.
7. Allocation: the result must be zero-filled unless coverage is proven, e.g. by a partition
   without `lb` whose `ub` equals the shape. How the compiler proves this is left to the Plan.

### Examples (expected results)

```imp
// Overlap: the first partition wins.
{ 1 | i < [4]; 2 | i < [4] }                      // [1, 1, 1, 1]

// Shape is the max of the ubs; the first partition wins on [0,2).
{ 1 | i < [2]; 2 | i < [4] }                      // [1, 1, 2, 2]

// cat, replacing the `if` in example/src/simple.imp.
fn cat(usize[n] a, usize[m] b) -> usize[nm] {
    { a[i]     | i < [n];
      b[i - n] | [n] <= i < [n + m] }
}
// cat([1, 2], [3]) = [1, 2, 3]

// Stencil with a fallback, a = [[1,2,3],[4,5,6],[7,8,9]]:
{ 0i32 | [1, 1] <= i < [2, 2];
  a[i] | i < [3, 3] }                            // [[1,2,3],[4,0,6],[7,8,9]]

// Statically uncovered: compile-time error (Q6). Deferred: for now [0, 0, 7, 7].
{ 7 | [2] <= i < [4] }                           // error: index [0] is not covered

// Empty ub = [] (k = 0): one element, the first partition wins.
{ 1 | i < []; 2 | i < [] }                       // 1 (a scalar, as today)

// All ubs zero: an empty result.
{ 1 | i < [0]; 2 | i < [0, 0] }                  // error: lengths 1 and 2 differ (Q8)
{ 1 | i < [0, 3]; 2 | i < [0, 0] }               // shape [0, 3], no elements

// Unknown k: max taken at run time, after the length check (Q8). The result has type
// i32[_:_], which no return type can state yet (Q15), so `h` sums it.
// With s = [2], t = [3]: the comprehension is [1, 1, 2], and h returns 4.
fn h(usize[_] s, usize[_] t) -> i32 { fold(0i32, add, { 1i32 | i < s; 2i32 | i < t }) }

// Not decidable: zero-filled (Q2, Q3). With lb = [2]:
fn f(usize[1] lb) -> i32[_] { { 7 | lb <= i < [4] } }   // [0, 0, 7, 7]
```

### Interaction with existing features

- **fold** (fold-array): a partitioned comprehension is an array like any other, so
  `fold(n, f, { ... ; ... })` folds the built array. fold-array Q2 expected uncovered ranges to
  become errors with partitions. Under Q2 that is postponed.
- **Host language**: none. Partitions are internal to a function.
- **Step and width**: later (Q4). The syntax leaves room for them after each range.

### Alternatives considered

- *Last partition fixes the shape*: rejected by the user in favour of max (Q1).
- *Explicit shape clause* (`genarray(shp)`-like): adds syntax, and is not needed yet.
- *Disjoint partitions only*: needs a partition for every edge and corner, and the number grows
  with the rank. That defeats the stencil use case.
- *A conditional per element in one loop*: possible as a later optimisation (doc/tensor.md),
  not as the definition.

### Doc changes in this feature

- doc/tensor.md: the stencil example reads `arr[iv]` while `arr` is the result being defined.
  Use an input array. State that the shape is the max of the upper bounds, and that coverage is
  not enforced yet (uncovered elements are 0).
- doc/glossary.md, "Tensor comprehension": partitions, the shape as the max of the ubs, priority,
  and zero-fill. Add the terms from Q9.

## Plan

<!-- Stage: refine. Compiler-level: AST node and invariant changes, new or changed phases (position in
     the pipeline, input and output invariants), which visit_*/rebuild_* methods change, drafts of
     the `//!` headers, test plan, and implementation steps small enough to review one by one.
     Every step compiles and passes tests on its own. Format each step as "- " followed by:

### Steps

  [ ] S1: <title>. Files: <paths>. Done when: <observable result>.
-->

### Decisions

- **D0 Scope.** Static non-coverage errors (Design Semantics 5, the `{ 7 | [2] <= i < [4] }`
  example) are deferred (Q6, Q7). Every uncovered element is 0. Two TODO.md entries: the
  coverage check, and the `n - 1` wraparound under max-of-ubs (Q13).
- **D1 AST.** `Tensor<I> { parts: Vec<Partition<I>> }` (never empty) and a new
  `Partition<I> { iv: VarId, lb: Option<VarId>, ub: VarId, body: Block<I> }`, both in
  `ast/node/tensor.rs`. Parse form: `ParseTensor { parts: Vec<ParsePartition> }` and
  `ParsePartition { iv: Symbol, lb: Option<Box<ParseExpr>>, ub: Box<ParseExpr>, body: ParseBlock }`.
  No new invariant slot or associated type: partitions carry nothing invariant-specific beyond
  their `Block<I>`. *Reason:* one uniform list. A special first partition (`rest: Vec<..>`)
  would make every phase handle two cases.
- **D2 `Partition` is a `Node<I>`** (like `Block`): `walk`/`walk_mut` visit `lb`, `ub`, def
  `iv`, then `visit_block(body)`. `Tensor::walk` calls `v.visit_partition(p)` for each partition
  in source order. So Q85 holds per partition. `clone_fresh` copies in that order.
  `blocks()` on `Tensor` returns every body in source order; `Partition::blocks` returns its
  body. `Partition::validate` has no checks; `Tensor::validate` checks that `parts` is not
  empty (`v.fail`). `ParseTensor::validate` panics on empty `parts`.
- **D3 Traversal hooks.** New `visit_partition` (`Visit`) and `visit_partition_mut`
  (`VisitMut`), default: walk. Added to the hook-order test macros in `visit.rs` and
  `visit_mut.rs`. Overrides:
  - `Validator::visit_tensor` is removed; `Validator::visit_partition` opens a scope, walks,
    closes. Each `iv` is then scoped to its own partition.
  - `TypeInfer::visit_tensor_mut` becomes `visit_partition_mut`: types `iv` from its own `ub`
    (`iv_type`), then walks.
  - No `Rebuild` hook: `Tensor::rebuild` maps each partition, rebuilding its body through
    `rebuild_block`. `rebuild_tensor` is unchanged.
- **D4 Phases.** No new phase. SCP, LOWER, TI and CGC change. DCR, CF, DR, CGH and CGRS
  reach partitions through the traversal and need no change beyond compiling.
- **D5 SCP.** `parse_tensor` parses `<partition> (";" <partition>)*` then `}`. The existing
  body + range parse becomes `parse_partition`. A `;` must be followed by a partition (Q10):
  `{ 1 | i < [2]; }` reports the existing "expected expression"-style error at `}`.
- **D6 LOWER.** Per partition in source order: lower `lb` and `ub` into `out` (the enclosing
  block), then push a scope, bind a fresh `iv`, lower the body, pop. Bounds of a later
  partition never see an earlier `iv`. Every `iv` gets the comprehension's span (as today).
- **D7 TI.** `rules.rs`:
  - `bounds(p: &Partition<I>, ty)` keeps today's per-partition checks (rank 1, `lb`/`ub`
    lengths, Q109) and returns `p`'s `ub` type.
  - New check in `tensor_type` (Q8): over all bounds of all partitions, two lengths that are
    different constants are an error: "the bounds of a comprehension must have equal lengths,
    but they have lengths {m} and {n}".
  - Bodies (Q12): any body type `Err` → `FromErrorOperand`; a tuple → today's error; base types
    differ or `provably_differs` between any two bodies → error "the bodies of
    a comprehension differ in shape or base type: `{a}` and `{b}`". The cell is the fold of
    `join_type` over all bodies.
  - Leading rank `k`: the first constant length among all `ub`s. None → result is `_:_`
    (with the joined base type). Constant `lb` lengths are ignored for `k`, as today (they
    are checked against the others by the Q8 check).
  - Each `iv` is typed from its own `ub` only (`iv_type`): a partition whose `ub` has
    unknown length gets an `iv` of type `usize[_]`, even when another partition fixes `k`.
    This is intended and sound; do not refine it.
  - Leading extents, per axis `d < k`: if every `ub` is `Def::Array` in `defs`, take
    `Defs::extent` of each `ub`'s element `d`. All `Const` → `Const(max)`; all the same
    `Var(v)` → `Var(v)`; otherwise `Any`. If some `ub` is not `Def::Array`, or `defs` is
    `None`, `Any`. With one partition this is today's result.
- **D8 CGC.** `tensor()` is restructured around the partitions.
  1. **Bounds**: `bounds(p)` per partition, in source order, as today (vector checks, `lb`/`ub`
     length check, declarations `<iv>__lb*`/`<iv>__ub*`, `<iv>__n`, `<iv>__count`).
  2. **Cross-partition length check (Q8)**: for each partition `p` after the first, unless
     `same_length(ty(ub_0), ty(ub_p))`, emit `if (ub_p.len != ub_0.len) { fprintf(stderr,
     "bounds of different lengths in {fn}: %zu and %zu\n", ...); abort(); }`.
  3. **Shape**: the leading rank `k` is the static `iv` length of the first partition that
     has one (equal for all, by TI and step 2); if none has one, `<x>__n = ub_0.len` at run
     time. Each extent is the max over the
     partitions of `((size_t *)ub_p.data)[d]`, read from the bound arrays so mixed
     known/unknown partitions work. The shape stays heap-allocated, because `IMP_MK_ARRAY`
     takes ownership of it. Known `k`: `<x>__shp = IMP_ALLOC_SHAPE_VEC(k)`, then
     `<x>__shp[d] = IMP_MAX(...)` chained over the partitions. Unknown `k`:
     `<x>__shp = IMP_ALLOC_SHAPE_VEC(<x>__n)` and a loop over `d`. `<x>__len` is the product of
     the max extents. `IMP_MK_ARRAY` gets `k`, or `<x>__n` (not `<iv>__n`) as its dim. A new
     macro `IMP_MAX(a, b)` in the C prelude.
  4. **Allocation**: `IMP_ALLOC_DATA` iff exactly one partition and it has no `lb`; otherwise
     `IMP_ALLOC_ZEROED` (Design Semantics 7: the coverage proof is "one partition, no `lb`").
  5. **Loops**: partitions in **reverse** source order (Q5), one loop nest each, nested or flat
     according to that partition's own `iv` length (`open_loops` unchanged). The write
     position is always the row-major position of `iv` in the **result** shape
     (`<x>__shp`), not in the partition's `ub`. Exception kept from today: one partition
     without `lb`, flat loop → the position is `<iv>__flat`. `require_scalar` runs on
     **every** partition's `body.ret`, since a body that is not surely scalar can join
     with scalar bodies into a scalar cell.
  6. **k = 0** (static): bounds and checks for every partition, then only the first
     partition's body, as today's rank-0 path.
  *LLVM note:* nothing here is C-specific beyond the existing `calloc`/loop emission.
- **D9 Printing.** Flat and parse printers: `;` after every partition but the last, then a
  newline; each later partition is printed one indent deeper than the line holding `{`. A
  later partition whose body has statements starts right after the `;` instead, since its body
  opens its own lines. With one partition the output is unchanged (snapshot-identical).
- **D10 No host-interface change.** `imp_core`, CGH, CGRS untouched.

### Header changes

- `ast/node/tensor.rs` `//!`: "`{ body | lb <= iv < ub; ... }`: a tensor comprehension of one or
  more partitions. The first partition (in source order) whose range contains an index gives
  its value."
- `ast/visit.rs` `//!`: uses `Partition::lb`/`ub` and def `Partition::iv` (instead of
  `Tensor::`); order: "a comprehension's partitions in source order, each its `lb`, `ub`, then
  `iv`, then its body".
- `ast/validate.rs` `//!` line 37: "`visit_block` and `visit_partition` open a scope ..., so an
  `iv` is in scope only in its own partition's body".
- TI (`tc/type_infer.rs`), Edge cases, add: "- The bounds of all partitions of a comprehension
  must have equal lengths: two different constants are an error, other lengths are checked
  at run time by `CGC` (Q8). - The bodies of a comprehension's partitions must not provably
  differ in base type, rank or a constant extent (Q12); the cell is their `join_type`. - A
  comprehension's leading extent on axis `d` is the max of the partitions' `ub` elements when
  all are constants, the pattern variable when all are the same one, else `_`." Implementation:
  "`visit_partition_mut` types each `iv` from its own `ub` before its body".
- CGC (`cg/codegen_c.rs`), Edge cases, replace the "result has shape `ub`" item: "- A
  comprehension's result has the element-wise max of its partitions' `ub`s as its shape. It is
  zero-filled unless it has a single partition without `lb`. Partitions are emitted in reverse
  source order, one loop nest each, so earlier partitions overwrite later ones (Q5). Each
  element is written at the row-major position of `iv` in the result's shape. - Unless the
  types show it, a run-time check aborts if two partitions' bounds differ in length (Q8).
  - With static length 0, only the first partition's body is emitted." Implementation:
  mention reverse order.
- SCP: the `<tensor>`/`<partition>` grammar in `parse_tensor`/`parse_partition` doc comments.

### Test plan

- S1: existing tests, plus `scripts/snapshot.sh` before and after: `diff -r` is empty.
- S2: parser unit tests: two partitions, same `iv` name in both, mixed `lb`/no `lb`, trailing
  `;` rejected, a `let` in a body. Parse printer round trip. LOWER test: a later partition's
  bound cannot use an earlier `iv` (unknown-name error), and two partitions with the same `iv`
  name get different `VarId`s. Validator test (`validate.rs`): a use of partition 1's `iv`
  inside partition 2's body fails validation. Flat-form printer test in `ast/show.rs`: two
  partitions (one with `lb`, one with a `let` in its body), checking the `;`, the newline, the
  deeper indent and each partition's typed `iv` (D9).
- S3: `rules.rs` unit tests of `tensor_type`: per-axis extents (`[3,3]` and `[2,2]` →
  `[3,3]`; `[n]` and `[n]` (same var) → `[n]`; `[n]` and `[4]` → `[_]`; non-literal `ub`
  → `_`); length mismatch error (`[0]` vs `[0,0]`); body mismatch error (scalar vs `i32[2]`);
  bodies `i32[n]` and `i32[_]` join to `i32[_]`. `type_infer.rs` tests: the annotated stencil
  `fn g(i32[3,3] a) -> i32[3,3] { { 0i32 | [1,1] <= i < [2,2]; @selVxA(i, a) | i < [3,3] } }`
  types; each `iv` gets its own `ub`'s length.
- S4: `run_c` tests in `codegen_c.rs`, each with expected output:
  - `{ 1 | i < [4]; 2 | i < [4] }` → `1 1 1 1`.
  - `{ 1 | i < [2]; 2 | i < [4] }` → `1 1 2 2`.
  - `{ 1 | [5] <= i < [3]; 2 | i < [1] }` → shape `[3]`, `2 0 0` (Q11).
  - `cat([1,2],[3])` → `1 2 3`, with
    `{ @selVxA(iv, a) | iv < [n]; @selVxA([@subSxS(@selVxA([0], iv), n)], b) | [n] <= iv < [@addSxS(n, m)] }`.
  - The stencil with fallback on `[[1,2,3],[4,5,6],[7,8,9]]` → `1 2 3 4 0 6 7 8 9`.
  - A non-scalar body in a later partition (e.g. `{ 1 | i < [2]; x | i < [2] }` with
    `x: i32[_:_]`) is reported as not yet supported by `require_scalar`.
  - `{ 1 | i < []; 2 | i < [] }` → `1`.
  - `{ 1 | i < [0, 3]; 2 | i < [0, 0] }` → shape `[0, 3]`, no elements.
  - Unknown `k`: `fn h(usize[_] s, usize[_] t) -> i32[_] { { 1 | i < s; 2 | i < t } }` with
    `s = [2]`, `t = [3]` → `1 1 2`; with `s = [2]`, `t = [3, 1]` → aborts with the Q8 message.
  - Mixed: `{ 1 | i < [2]; 2 | i < t }` with `t: usize[_]`, `t = [3]` → `1 1 2`.
  - `fn f(usize[1] lb) -> i32[_] { { 7 | lb <= i < [4] } }` with `lb = [2]` → `0 0 7 7`
    (unchanged behaviour).
- S5: `scripts/test.sh` passes; `example/src/simple.imp` `cat` uses partitions and `main.rs`
  asserts `cat(iota(3), iota(4))` is `[0,1,2,0,1,2,3]`.

### Steps

- [x] S1: Refactor `Tensor`/`ParseTensor` to `parts: Vec<Partition>`/`Vec<ParsePartition>`,
  with `Partition` as a `Node<I>`, the `visit_partition`/`visit_partition_mut` hooks, and the
  Validator and TI moved to them (D1–D3). Everything still builds one partition (parser,
  LOWER, `rules::bounds`/`tensor_type` and CGC read `parts[0]`); multi-partition printing per
  D9. Files: `ast/node/tensor.rs`, `ast/node.rs`, `ast/visit.rs`, `ast/visit_mut.rs`,
  `ast/validate.rs`, `ast/show.rs` (tests), `ast/clone.rs` (tests), `ast/rebuild.rs` (tests),
  `scp/parser.rs`, `lower.rs`, `tc/rules.rs`, `tc/type_infer.rs`, `cg/codegen_c.rs`. Done when:
  `scripts/test.sh` passes and `scripts/snapshot.sh` output is identical to before. (Likely over
  200 lines, but mechanical; the reviewer should check field moves only.) Hand-built
  `Tensor { .. }` literals in tests are expected to change: `ast/show.rs`, `ast/clone.rs`,
  `ast/validate.rs` (around lines 557 and 799), `ast/visit_mut.rs` (around 137),
  `ast/rebuild.rs`, and `tc/rules.rs` (around 1409).
- [x] F1: Fix S1 check findings 2 and 3. (1) In both `ParseTensor::show` and `Tensor::show`
  (`ast/node/tensor.rs`), a later partition without statements must start exactly one indent
  deeper (4(depth+1) columns), as D9 says, not 4(depth+1)+1: drop the doubled space from the
  block's own leading space. Update the S1 log entry's D9 deviation note to match.
  (2) Add `Partition` to the `RebuildNode` doc list in `ast/node.rs` (~line 88).
  No new tests (S2 adds the printer tests). Done when: `scripts/test.sh` unit tests pass.
- [x] S2: Parse and lower several partitions (D5, D6). Until S3/S4, TI and CGC still reject
  more than one partition with a "not supported yet" error at the `Let` (TI) so nothing
  miscompiles. Files: `scp/parser.rs`, `lower.rs`, `ast/validate.rs` (test), `tc/rules.rs`.
  Done when: the S2 tests pass and `scripts/run.sh` on a two-partition program prints both
  partitions after `LOWER`.
- [x] S3: Type several partitions (D7), removing the S2 rejection from TI; CGC rejects more
  than one partition with a "not supported yet" diagnostic until S4. Files: `tc/rules.rs`,
  `tc/type_infer.rs`, `cg/codegen_c.rs`. Done when: the S3 tests pass.
- [x] F2: Fix S3 check findings 1, 3 and 4. (1) `tensor_type` in `tc/rules.rs` must compare
  every pair of bodies with `provably_differs` (each body with each earlier one), not only the
  first with the rest (D7, Q12). Add the checker's case to
  `type_of_tensor_with_several_partitions`: `fn f(i32[d:s] x, i32[5] y, i32[6] z) -> i32[_]
  { { x | i < [2]; y | i < [2]; z | i < [2] } }` must be a Q12 error. (3) Reword the `//!`
  Comprehensions paragraph in `tc/rules.rs` (~36-40): "axis `d` is the max of the `ub`s'
  elements `d` when all are `usize` constants, that variable when all are the same pattern
  variable, else `_`". (4) Add a `///` note on `TypeError::BodiesDiffer` saying TI is the only
  place that formats it (`TypeError::at` panics on it). Done when: `scripts/test.sh` unit
  tests pass.
- [x] S4: Generate C for several partitions (D8), removing the S3 rejection. Files:
  `cg/codegen_c.rs`. Done when: the S4 `run_c` tests pass and single-partition tests still
  pass.
- [x] S5: Examples, headers and docs. `example/src/simple.imp` `cat` with partitions (and a
  `main.rs` assertion); the `//!` header changes above; doc/tensor.md (shape is the max of the
  ubs, coverage not enforced yet; the stencil fix is already in the working tree);
  doc/glossary.md ("Tensor comprehension": partitions, range, max shape, priority, zero-fill;
  new entries **Partition** and **Range**); TODO.md entries from D0, plus one for D8.4
  (the stencil idiom is always zero-filled; skipping it needs a proof that a partition
  without `lb` has the max `ub`). Design touch-ups: Scope "provisional until Q9" and Typing
  "(Q12, proposed)" become settled text. Files: those named, and this design doc.
  Also (Q15, S4 check): rewrite the Design example `h` to fold its result to `i32` as the S4
  test does, and add a TODO.md entry: a function cannot return a comprehension result of
  unknown rank (unknown k) without a rank capture. Add one case to
  `partition_bounds_of_different_lengths_abort_at_run_time` where the Q8 check runs against a
  static `ub` (e.g. `mixed` with `t = [3, 1]`).
  Done when: `scripts/test.sh` passes and the docs say what D0–D9 say.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-14

Verdict: revise
Findings (most important first):
1. [usability] Typing, "With several partitions, the extents are `_` ... unless every partition uses the same `ub` variable": this loses constant extents even when they are known. For example, `fn g(i32[3,3] a) -> i32[3,3] { { 0i32 | [1,1] <= i < [2,2]; a[i] | i < [3,3] } }` gives a body of type `i32[_,_]`. That fails the return check, because constant extents are not erased (Q92), and it fails any `i32[3,3]` annotation (Q32). So the design's own stencil example would not compile when annotated. Suggested change: compute each axis separately. If every partition's `ub` element on that axis is a constant, take the max. If every one is the same pattern variable, use that variable. Otherwise use `_`. This also fixes the ambiguity in "same ub variable": in the flat form each `[n]` literal gets a fresh VarId, so does "same" mean the same VarId or equal elements found through the Q90 def lookup?
2. [ambiguity] Semantics 2 against 1: when one axis has `lb >= ub`, the partition "contributes nothing". Does its `ub` still count in the shape max? Example: `{ 1 | [5] <= i < [3]; 2 | i < [1] }` gives shape [3] if it counts and [1] if not. State which, and add this as an example.
3. [ambiguity] Semantics 6, "may or may not be evaluated at that index": does this allow a body to be evaluated outside its own index set? Stencil interior bodies such as `a[iv - 1]` are only safe if they are not. Both the reverse-loop implementation and a later merged-loop implementation evaluate a body only inside its own range. State this as a guarantee: a body is evaluated only at indices in its own index set, and the earlier partitions' bodies may also be skipped.
4. [gap] Typing, cell: a different shape pattern per body gives a `_` or `_:_` cell. That makes a ragged result type-correct, for example a scalar body in one partition and an `i32[2]` body in another. Make a provable rank or constant-extent mismatch between bodies a type error, as with fold Q4. Anything else would be a run-time check, or is unreachable while code generation supports only scalar bodies. Say which.
5. [ambiguity] Q6, "a vector literal of integer constants": is this the source text, or the flat form after the Q90 def lookup? Do the cases `let ub = [4]; ... < ub` and `[2 + 2]` count? Which phase decides? Whether a program is accepted must not depend on optimisation (constant folding or inlining). Recommend: TI, through the `Defs` lookup, with `Array` elements that are integer constants only, and no arithmetic.
6. [risk] Edge case: the doc/tensor.md stencil idiom `[1,1] <= iv < [n-1,n-1]` with `n = 0` underflows `usize` to SIZE_MAX. Under max-of-ubs, that bound then fixes the result shape, which means a huge allocation. Add it to the edge cases, together with the outcome you intend (unspecified, or abort). This is also a case to weigh against the Q1 decision.
7. [gap] Missing edge-case examples: `k = 0` (`ub = []`, one element, the first partition wins); all ubs zero (an empty result); unknown `k` (`ub: usize[_]` in every partition, where the max is computed at run time after the Q8 length check).
8. [gap] The allocation rule is not stated. Today the result is zero-filled iff `lb` is present. With partitions, it must be zero-filled unless coverage is proven, for example by a partition with no `lb` whose `ub` is the max. Say so, or defer it explicitly to the Plan.
9. [nit] Examples: the message "elements [0, 2) are not covered" only fits rank 1. Say what the message reports for rank > 1: the first uncovered index, or a box.
10. [nit] Scope: say that `let`s in a body are local to that partition, so one body cannot see another body's `let`.
11. [nit] Q9: the Summary and Design already use "partition" and "range" as settled. Either resolve Q9 or mark the terms provisional. Q7, Q8 and Q10 look sound. Q7's "one rule" argument is right.

Resolution: 1 → extents computed per axis (Typing). 2 → Q11. 3 → Semantics 6 is now a guarantee. 4 → Q12, with the proposal in Typing. 5 → Q6 proposal sharpened (TI, def lookup, no arithmetic). 6 → Q13. 7 → examples added. 8 → Semantics 7, with the proof method deferred to the Plan. 9 → the error reports the first uncovered index. 10 → Scope. 11 → terms marked provisional until Q9.

### Plan review 2026-12-14

Verdict: ready. Five small fixes below; none of them blocks implementation.
Findings (most important first):
1. [ambiguity] D8.3, "Known `k`: `size_t <x>__shp[d]` assignments": this reads as a stack array. The result's shape has to stay heap-allocated with `IMP_ALLOC_SHAPE_VEC(k)`, as `tensor()` does today (imp_lang/src/cg/codegen_c.rs:583 onward), because `IMP_MK_ARRAY` takes ownership of it. A stack `x__shp` would dangle. Say "`<x>__shp = IMP_ALLOC_SHAPE_VEC(k)`, then `<x>__shp[d] = IMP_MAX(...)`". Also say that `<x>__len` is the product of the max extents, and that `IMP_MK_ARRAY` gets `<x>__n` (not `<iv>__n`) as its dim when `k` is unknown.
2. [gap] D8.5: `require_scalar` must run on every partition's `body.ret`, not only the first. A body that is not surely scalar can join with scalar bodies into a scalar cell. Add this to D8.5, plus a test.
3. [ambiguity] D7/D3: a partition whose `ub` has unknown length gets an `iv` of type `usize[_]` from `iv_type`, even when another partition fixes `k` (the S4 "Mixed" test). That is sound, but say that it is intended, so nobody "improves" it into a mismatch with the TI rule. The same goes for D7 "Leading rank `k`": it ignores constant `lb` lengths, as today. State that too.
4. [gap] Test plan, S2: there is a parse printer round-trip test, but no flat-form printer test for D9's multi-partition layout (the `;`, newline and deeper indent, typed `iv` per partition). Add one, in `ast/show.rs` tests or as a `scripts/run.sh ... LOWER` expected-output check.
5. [nit] The Design has stale text that S5 should fix: Scope says "provisional until Q9 is answered" (Q9 is answered), and Typing says "(Q12, proposed)". The Examples still show `{ 7 | [2] <= i < [4] }` as an error. Add these Design touch-ups to S5's file list, or say the Design is frozen and D0 overrides it.
6. [risk] S1 is large (12 files). Its "Done when" (tests pass, `snapshot.sh` identical) is good. Also list the hand-built `Tensor { .. }` literals in the tests of `ast/show.rs`, `ast/clone.rs`, `ast/validate.rs` (lines 557 and 799), `ast/visit_mut.rs:137` and `tc/rules.rs:1409`, so the checker knows they are expected to change. `ast/visit_mut.rs` is already named; `tc/rules.rs` is named but its test-literal change is not mentioned.
7. [nit] D8.4: always zero-filling the stencil (a final fallback without `lb` whose `ub` equals the shape) is a deliberate simplification of Design Semantics 7. Record this as a TODO.md entry next to the D0 ones, so it is not forgotten.

I checked these claims against the code, and they hold:
- the Validator scope move and the `visit_tensor_mut` → `visit_partition_mut` move;
- no `Rebuild` hook is needed, because `iv`/`lb`/`ub` pass through unchanged;
- `same_length`, `flat_extent` and `open_loops` are reusable per partition;
- only TI and CGC read `Tensor` fields, so DCR, CF and DR need no change;
- the S2/S3 "not supported yet" stopgaps fit the existing diagnostic paths (TI's error at the `Let`, CGC's `self.errors`).
Questions for the user:
- None blocking. Optional: should D8.4 already skip zero-fill when the last partition has no `lb` and its `ub` is the same `VarId` (or equal constants) as the shape? It is cheap, and it covers the stencil idiom.

Resolution: 1 → D8.3 rewritten (heap shape, `<x>__len`, `<x>__n` dim). 2 → D8.5 requires scalar for every body; test added to S4. 3 → D7 states both as intended. 4 → flat-form printer test added to S2. 5 → Design touch-ups added to S5. 6 → test literals listed in S1. 7 → TODO.md entry added to S5. Optional question → declined: the shape is a max, not a variable, so "its `ub` equals the shape" needs every other `ub` proven smaller. In the stencil idiom the other `ub` is `[shp[0] - r, ...]`, which is not provably smaller (wraparound, Q13), so the cheap rule would not cover it. Left to the TODO entry.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: `imp_lang/src/ast/node/tensor.rs`, `ast/node.rs`, `ast/visit.rs`, `ast/visit_mut.rs`,
`ast/validate.rs`, `ast/show.rs` (tests), `ast/clone.rs` (tests), `lower.rs`, `scp/parser.rs`,
`tc/rules.rs`, `tc/type_infer.rs`, `cg/codegen_c.rs`. Tests: unit tests 393 passed, 0 failed;
`example` fails before and after (pre-existing: package `example` is not a workspace member);
`scripts/snapshot.sh` before and after: `diff -r` empty. New test: `validate.rs`
`tensor_without_partitions`.
Deviations:
- `ast/rebuild.rs` needed no change (its tests build no `Tensor` literal).
- `Partition` implements `RebuildNode` (no hook), which `Tensor::rebuild` maps over (D3).
- LOWER maps every partition through a new `partition` helper instead of reading
  `parts[0]`; with the S1 parser there is always exactly one, so behaviour is unchanged and
  D6 is already in place.
- `rules::bounds` and CGC's `bounds`/`flat_extent`/`open_loops` now take a `&Partition`
  (D7, D8 are per partition); `tensor_type` and CGC's `tensor` read `parts[0]`.
- D9 layout detail (no longer a deviation: the first case matches D9 since F1, the second was
  added to D9 by the user on 2026-12-14): a later partition whose body has no statements
  starts on a new line exactly one level deeper (4(depth+1) columns, the body's own leading
  space completing the indent); one whose body has statements starts right after `;`, as the
  body begins its own line. Untested until S2.
- TI `//!` Implementation: `visit_tensor_mut` renamed to `visit_partition_mut` (the rest of
  the header changes stay in S5).

### F1
Files: `imp_lang/src/ast/node/tensor.rs`, `ast/node.rs`. Tests: unit tests 393 passed, 0
failed; `example` fails before and after (pre-existing: package `example` is not a workspace
member).
Deviations: none. The printers write the outer indent plus three spaces, so the body's
leading space makes exactly one level deeper.

### S2
Files: `imp_lang/src/parse/parser.rs`, `parse.rs` (tests), `lower.rs` (tests), `ast/validate.rs`
(test), `ast/show.rs` (test), `tc/rules.rs`. Tests: unit tests 401 passed, 0 failed; `example`
fails before and after (pre-existing: package `example` is not a workspace member).
`scripts/run.sh` on a two-partition program prints both partitions after `LOWER`.
Deviations:
- LOWER needed no code change (D6 was already in place since S1); only tests were added.
- The parser tests live in `parse.rs`, where the existing parser tests are.
- The TI rejection is a check at the top of `rules::tensor_type`, so it is reported at the
  comprehension's `Let` like every other `tensor_type` error.

### S3
Files: `imp_lang/src/tc/rules.rs`, `tc/type_infer.rs`, `cg/codegen_c.rs`. Tests: unit tests
404 passed, 0 failed; `example` fails before and after (pre-existing: package `example` is
not a workspace member). New tests: `rules.rs` `type_of_tensor_with_several_partitions`,
`type_infer.rs` `comprehension_with_several_partitions`, `codegen_c.rs`
`several_partitions_are_reported`.
Deviations:
- The body-mismatch error (Q12) is a new `TypeError::BodiesDiffer { first, other }`, which
  `TI::infer` formats with the pattern variables' names, like `CellsDiffer`: `rules` cannot
  name them.
- The CGC rejection is reported at the comprehension's span (its `iv`s' span, D6), since
  `let_` does not receive the `Let`'s span.
- The `rules.rs` `//!` Comprehensions paragraph is updated here; the TI and CGC `//!` header
  changes stay in S5, as planned.
- The TI test for an unknown-length `ub` uses `-> i32[_]`, not `i32[_:_]`: a `_:_` return
  type without a constraining parameter is rejected before TI.

### F2
Files: `imp_lang/src/tc/rules.rs`. Tests: unit tests 404 passed, 0 failed; `example` fails
before and after (pre-existing: package `example` is not a workspace member). The checker's
case (`i32[d:s]`, `i32[5]`, `i32[6]`) is added to `type_of_tensor_with_several_partitions`.
Deviations:
- The checker's case is written as a unit test on `tensor_type` with typed variables, not as
  source, like the rest of that test. `BodiesDiffer::first` now means the earlier of the two
  differing bodies (documented on the variant); the field is not renamed.

### S4
Files: `imp_lang/src/cg/codegen_c.rs`. Tests: unit tests 406 passed, 0 failed; `example`
fails before and after (pre-existing: package `example` is not a workspace member). New
tests: `partitions_fill_the_max_shape_in_priority_order` and
`partition_bounds_of_different_lengths_abort_at_run_time` (`run_c`),
`non_scalar_body_of_a_later_partition_is_reported`; `several_partitions_are_reported` is
removed with the S3 rejection.
Deviations:
- Single-partition C text changes, as D8 prescribes uniform output: `<x>__len` is now the
  product of `<x>__shp[d]` (after the shape), positions use `<x>__shp`, and an unknown `k`
  gives `<x>__n` and a loop over `<x>__d`. The exact-text expectations of four existing tests
  (`comprehension_fills_a_new_array`, `comprehension_of_unknown_length_is_one_flat_loop`,
  `zero_extent_gives_an_empty_index_space`, `comprehension_with_lower_bound_has_shape_ub`)
  are updated accordingly; `scripts/snapshot.sh` output differs for comprehensions.
- Extents are read through each partition's existing `bounds` declarations
  (`<iv>__ub<d>`, or `<iv>__ub[d]` for a flat partition), which are the `ub` arrays'
  elements, instead of `((size_t *)ub_p.data)[d]`. With one partition there is no `IMP_MAX`.
- The unknown-`k` test `h` sums its result with a `fold` (`1 1 2` → 4), and returns `i32`:
  TI types the result `i32[_:_]`, which no return type can state (`i32[_]` is unprovable,
  `_:_` is an unconstrained rank capture). The non-scalar-body test uses a `fold` likewise.
- The Q8 message prints the first partition's `ub` length first: "bounds of different
  lengths in h: 1 and 2".
- The run-time position code is a new `position` helper and the Q8 check a new
  `partition_length_checks`; the `//!` CGC header changes stay in S5, as planned.

### S5
Files: `example/src/simple.imp`, `example/src/main.rs`, `imp_lang/src/tc/type_infer.rs`
(`//!`), `imp_lang/src/cg/codegen_c.rs` (`//!`, test), `doc/tensor.md`, `doc/glossary.md`,
`TODO.md`, this design doc. Tests: unit tests 406 passed, 0 failed; `example` fails before
and after (pre-existing: package `example` is not a workspace member), so the new `cat`
assertion in `main.rs` is not run. `scripts/run.sh example/src/simple.imp ti` types the new
`cat`; `cgc` on that file stops at `sumlast` (pre-existing non-scalar body, TODO.md).
`partition_bounds_of_different_lengths_abort_at_run_time` gains the `mixed` case with
`t = [3, 1]` ("bounds of different lengths in mixed: 1 and 2").
Deviations:
- The `ast/node/tensor.rs`, `ast/visit.rs`, `ast/validate.rs` and SCP header changes were
  already made in S1/S2; only the TI and CGC headers changed here. The CGC rank-0 item is a
  separate line next to the existing "static length 0" item, not merged into it.
- TODO.md gets four entries: coverage check (D0, Q6/Q7), `n - 1` wraparound (Q13), the
  always-zero-filled stencil idiom (D8.4), and unknown-rank results (Q15).
- Design example `h` now returns `i32` through `fold(0i32, add, ...)`, as in the S4 test.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-14

Verdict: pass

S1 does what the plan says, and I found no semantic problems. What remains is small doc and log issues.

Tests: `scripts/test.sh` reports 393 unit tests passed, 0 failed. The `example` step fails because "package `example` not found in workspace". That failure was already there before this step: the workspace `Cargo.toml` is untouched and does not list `example`.

Snapshot: I exported HEAD with `git archive` into /tmp/claude-1000/s/197003848477/scratchpad/head and ran `scripts/snapshot.sh` on HEAD and on the working tree. `diff -r` on the two outputs (210 files each) is empty, so the "Done when" criterion is met.

What I checked:
- **Field moves:** walk/clone order (`lb`, `ub`, def `iv`, body, per partition in source order), `blocks()`, `rebuild` and LOWER scoping per partition all match D1–D6.
- **Hooks:** the Validator and TI overrides moved to `visit_partition`/`visit_partition_mut`, and the hook-order macros include the new hooks.
- **First-partition reads:** `tensor_type` and CGC `tensor` read `parts[0]`, and their docs say so.
- **Overrides:** no stray `visit_tensor` overrides remain.

Printing (D9): I tried a scratch copy (outside the repo) where one comprehension has three partitions, with and without `let`s. The output is well-formed and nested as intended.

Findings (most severe first):
1. [docs] `doc/design/tensor-partitions.md`, Implementation log S1: the deviations listed have no matching answered question. Most are mechanical and consistent with D3/D6–D8 (the `RebuildNode` impl, LOWER's `partition` helper, `&Partition` parameters). The D9 layout detail does change D9 as written, which says "one indent deeper". Either record it as a question for the user, or fix the layout (see 2).
2. [nit] `imp_lang/src/ast/node/tensor.rs:56-63` and the flat `Tensor::show` (~line 147): a later partition without statements is printed at column 4(depth+1)+1, because `indent()` is followed by the block's own leading space. My scratch print showed `"         x | [1] <= iv < [n];"` with 9 spaces. This matches neither D9 nor the Design's aligned example (`{ a[i] ...;` / `  b[i - n] ...`). It is cosmetic and has no snapshot impact, but fix it before the S2 printer tests lock it in.
3. [docs] `imp_lang/src/ast/node.rs:88`: the `RebuildNode` doc lists "(`Block`, `Stmt`, `Let`, `DebugPrint`)" and should now include `Partition`.
4. [nit] Lines over 100 columns:
   - `imp_lang/src/ast/visit.rs:182` (137 columns) and `imp_lang/src/ast/visit_mut.rs:198` (115): rustfmt does not wrap these `hooks!` macro lines, so wrap them by hand.
   - `imp_lang/src/tc/type_infer.rs:56` (101): the `//!` line was re-flowed but is still too long.
   - `imp_lang/src/ast/validate.rs:39`: after the edit, the `//!` paragraph has a short broken line ("... The walk order (Q85: a").
5. [test] Nothing tests the multi-partition printing (D9) yet. The plan puts those tests in S2, so this is acceptable. Note only that the S1 printing code ships unverified.

### F1 2026-12-14

Verdict: pass

Tests: scripts/test.sh: 393 unit tests passed, 0 failed. The `example` step fails with "package `example` not found in workspace". That failure was already there: the workspace Cargo.toml is untouched and does not list `example`.

I checked F1 against its plan entry:
- **Indent fix (S1 check finding 2):** in both `ParseTensor::show` and `Tensor::show` (/home/jordy/Documents/imp-lang/imp_lang/src/ast/node/tensor.rs), a later partition with no statements now prints `\n`, then `indent()` (4·depth spaces), then 3 spaces, then the block's own leading space. That puts it at 4(depth+1) columns, as D9 says. I checked this by reading `Printer::indent`/`nested` and `Block::show`/`ParseBlock::show`. I could not run it: the S1 parser still accepts only one partition, and S2 adds the printer tests.
- **RebuildNode doc (S1 check finding 3):** the doc at /home/jordy/Documents/imp-lang/imp_lang/src/ast/node.rs:88 now lists `Partition`.
- **Log:** the S1 log entry's D9 note was updated to match.
- **Scope:** I found nothing unplanned in F1.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/doc/design/tensor-partitions.md, Plan F1: it says "Fix S1 check findings 1 and 2", but the work it describes is S1 check findings 2 and 3 (indent and RebuildNode doc). Fix the numbering so the record is accurate.
2. [nit] Same doc, Implementation log S1: the D9 layout item is still listed under "Deviations", but after F1 it matches D9. Move it out of Deviations, or say it is no longer a deviation. Its remaining part is a real unstated layout choice: a later partition whose body has statements starts right after `;`. D9 does not cover that case, so it should either get an answered question or be added to D9. S1 check finding 1 also asked for answered questions for the other S1 deviations. They are mechanical, but none has been recorded yet.
3. [nit] S1 check finding 4 is still open: lines over 100 columns in visit.rs:182, visit_mut.rs:198 and type_infer.rs:56, and the broken `//!` line in validate.rs:39. F1 did not cover it. Fix it in a later step.

### S2 2026-12-14

Verdict: pass

Tests: `scripts/test.sh` ran 401 unit tests: 401 passed, 0 failed. The `example` run fails with "package `example` not found in workspace". That failure was already there before this feature, and S2 does not touch it.

Checked by running programs: I wrote the plan's two-partition `cat` program, with a different `iv` name per partition and an `lb` on the second partition, to `/tmp/claude-1000/s/197003848477/scratchpad/a.imp` and ran it with `scripts/run.sh`:
- **SCP**: parses it and prints it per D9.
- **LOWER**: prints both partitions. The bounds go into the enclosing block in source order, the two index variables get separate variables (`iv` and `iv#2`), and the second body is indented one level deeper.
- **TI**: stops with "a comprehension with several partitions is not supported yet", with the comprehension's span. So nothing reaches CGC, which still reads only the first partition.

Plan items:
- **D5 (parser)**: matches the plan, and a trailing `;` is rejected (Q10).
- **D6 (LOWER)**: in place since S1. S2 only adds tests, and the implementation log says so.
- **S2 test plan**: every listed test is present.
  - Parser: several partitions, the same `iv` name twice, mixed `lb`, a `let` in a body, and the trailing-`;` error.
  - Two round-trip cases through the parse printer.
  - LOWER: separate scopes with separate variables for the same `iv` name, and a later bound using an earlier `iv` fails with "`i` is not defined".
  - Validator: a use of another partition's `iv` fails.
  - Flat printer: D9's `;`, newline, deeper indent and per-partition `iv` types.

The three deviations in the implementation log are minor: LOWER needed no code change, the parser tests live in `parse.rs`, and TI rejects at the comprehension's `Let`. None of them changes a design decision.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:373: the `///` doc of `tensor_type` says it types "from its first partition only", but the code returns an error when there is more than one partition. Suggested fix: say that more than one partition is rejected as not yet supported (until S3), or leave it if S3 rewrites the doc anyway.
2. [test] No test checks the temporary TI rejection of several partitions; the "several partitions" message appears nowhere in the tests. It is removed in S3, so this is acceptable, but nothing guards against a step after S2 sending several partitions into CGC, which reads only the first partition, before S4 lands. Suggested fix: optional; a short TI or `errors(...)` test would do.

### S3 2026-12-14

Verdict: pass (one small fix recommended)
Tests: scripts/test.sh reports 404 unit tests passed and 0 failed. The `example` build fails with "package `example` not found in workspace". That failure is pre-existing: `Cargo.toml` is unchanged and `example` is not a workspace member.

What I checked: Q8 (equal bound lengths), the per-axis max of the `ub`s, each `iv` typed from its own `ub`, the join of the bodies, and the CGC rejection. All match D7 and the S3 "Done when", and the S2 TI rejection is gone. I ran the stencil, `cat`, the k=0 case and the f32/i32 body mismatch to TI. They type as designed and reach CGC without problems in the opt phases. CGC then reports "comprehensions with several partitions are not yet supported" at the comprehension.

Findings (most severe first):
1. [bug] imp_lang/src/tc/rules.rs, `tensor_type` body loop (`provably_differs(bodies[0], body)`): only the first body is compared with each later one. If the first body has unknown rank, two later bodies can provably differ without an error. Example: `fn f(i32[d:s] x, i32[5] y, i32[6] z) -> i32[_] { { x | i < [2]; y | i < [2]; z | i < [2] } }` gives no Q12 error and types as `i32[2,_:_]`. Design Typing and Q12 say any provable difference is an error. D7's "first body and any other" wording is the source of this. Fix: compare every pair of bodies (or compare each body with each earlier one), then add this case to `type_of_tensor_with_several_partitions`.
2. [design] doc/design/tensor-partitions.md, Design example `fn h(usize[_] s, usize[_] t) -> i32[_:_]` and the S4 `run_c` test that uses it: an unconstrained `_:_` return type is rejected before TI ("unconstrained rank capture"). The S3 log notes this, but the Design example and the S4 test plan still use the invalid signature, and there is no answered question for the change. Fix: update the example and the S4 plan to `-> i32[_]`, or use a constrained return type, and record it as a question or plan note before S4.
3. [nit] imp_lang/src/tc/rules.rs:36-40 (`//!` Comprehensions): "each axis is the max of the elements' values instead: of `usize` constants, or one pattern variable" is hard to read. Suggest: "axis `d` is the max of the `ub`s' elements `d` when all are `usize` constants, that variable when all are the same pattern variable, else `_`".
4. [nit] imp_lang/src/tc/type_infer.rs:231: the `BodiesDiffer` → `Invalid` mapping sits on the generic `rhs =>` arm, and `TypeError::at` panics on `BodiesDiffer`. It is correct today because only TI calls `type_of` on a `Tensor`. A `///` note on `BodiesDiffer` naming the one place that formats it would make this assumption visible.

Process note: `$TMPDIR` is unset in this environment. My first scratch command wrote a stray `b.imp` in the repo root. I deleted it at once, and no tracked file was touched.

### S4 2026-12-14

Verdict: pass
Tests: scripts/test.sh: 406 unit tests passed, 0 failed. The `example` target fails because package `example` is not a workspace member. That failure is pre-existing and not caused by S4.

What I checked in /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs:
- `tensor()` matches D8 points 1 to 6: bounds are emitted per partition in source order, and the Q8 check runs before any extent is read.
- The shape is the `IMP_MAX` chain, or a loop over `<x>__d` when k is unknown.
- The data is zero-filled unless the comprehension is one partition without `lb`.
- Loops run in reverse source order, and every write uses its position in `<x>__shp`. Writes stay in bounds because every `ub` is at most the shape.
- When k = 0, only the first body is emitted.
- I ran two extra programs through CGC and the generated C looks correct for both:
  - A flat first partition with a static `[]` later partition (k = 0): the length check is emitted and only the first body is emitted.
  - A flat first partition followed by a static `[3]` partition: k comes from the later partition, the check is emitted before `i_2__ub[0]` is read, and the flat partition uses `pos` in `<x>__shp`.
- The `extent` closure would build an invalid C name (`iv__ub_x__d`) if a partition with a static length ever met an unknown k. That cannot happen, because k is the first static length, so all partitions are flat when k is unknown.

Findings (most severe first):
1. [design] doc/design/tensor-partitions.md, Design Examples: `fn h(usize[_] s, usize[_] t) -> i32[_] { ... }` cannot be written. TI types the result `i32[_:_]`, which no return type can state. The implementer worked around this in the test (fold to `i32`) and logged it as a deviation, but no question records it, and the Design still shows the example as valid. Fix: add a question, or correct the example in S5 and add a TODO.md entry.
2. [test] codegen_c.rs, `partition_bounds_of_different_lengths_abort_at_run_time`: only the case where both `ub`s are unknown is tested. Two untested paths run the Q8 check against a statically sized `ub`:
   - A static first `ub` with an unknown later one, e.g. `mixed` with `t = [3, 1]`.
   - k = 0 with an unknown first `ub`, e.g. `{ 1 | i < s; 2 | i < [] }` with `s = [2]`.
   Fix: add one abort case to the existing test for one of them.
3. [nit] D8.3 says to read extents as `((size_t *)ub_p.data)[d]`; the code reads them through the `bounds` declarations instead. The values are the same and the change is logged, so this is fine. The `//!` CGC header still says "result has shape ub", which S5 is planned to fix.

Every deviation in the S4 log is an implementation choice within D8, except the `h` return type (finding 1).

### S5 2026-12-14

Verdict: pass

Tests: `scripts/test.sh` ran 406 unit tests, all passed. The `example` stage fails, and the cause is pre-existing: `example` is not a member of the workspace in Cargo.toml (this was already so in HEAD). So the new `cat` assertion in `main.rs` is never run by the suite. I checked it by hand instead. I copied the crate into the scratchpad (/tmp/claude-1000/s/197003848477/scratchpad/ex) and removed `sumlast`, which fails for a pre-existing reason (non-scalar comprehension body, listed in TODO.md). The program prints `cat = [0, 1, 2, 0, 1, 2, 3]` and every assertion holds. I also ran two Design examples. The rewritten `h` (fold to `i32`) compiles to C. `{ 1 | i < [0]; 2 | i < [0, 0] }` gives the Q8 length error. The stencil example in examples/stencil builds.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/tensor.md:27-41: the new "Index vector unpacking" section describes `{ expr(i, j) | [i,j] < [n,m] }` as working syntactic sugar. The parser rejects it: "expected an index variable before `<`". Neither the Plan nor the S5 log mentions this section or the new "Tensor body" section (lines 16-25). The S5 log also leaves out two other working-tree changes: examples/stencil/src/stencil.imp (`outer_product` rewritten, its "Not yet supported" comment removed) and examples/matmul/src/matmul.imp (`sub` return type changed from `f64` to `usize`). If the user made these edits, ignore this finding. If the implementer did, they are unplanned. Either remove them or log them, and mark the unpacking section as "not implemented yet".
2. [test] /home/jordy/Documents/imp-lang/example/src/main.rs:13: the assertion meets the letter of "Done when", but no test ever runs it, for the workspace reason above plus the `sumlast` failure. The log says so honestly. Since this was the only end-to-end check of `cat`, consider a TODO.md entry: the example crate is neither built nor run by `scripts/test.sh`.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:62: the `//!` line now runs past 100 columns after the reflow. Re-wrap it.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs:52 and :59: there are two separate Edge-case bullets about static length 0. The new one ("only the first partition's body is emitted") would read better merged into the existing one at line 59. This is a logged deviation, so it is cosmetic only.

Everything else in S5 matches the Plan:
- **Headers:** the TI and CGC `//!` and `///` texts match D7 and D8.
- **TODO.md:** it has the four entries (D0 coverage check, Q13 wraparound, D8.4 zero-fill of the stencil idiom, Q15 unknown rank).
- **Glossary:** it has the Tensor comprehension, Partition and Range entries.
- **doc/tensor.md:** it states the max-of-ubs shape, that empty ranges still count in the max, equal bound lengths, and that coverage is not enforced yet.
- **Design doc:** the Scope and Typing wording is now settled, and the `h` example is rewritten.
- **Codegen test:** the `mixed` case with `t = [3, 1]` is in `partition_bounds_of_different_lengths_abort_at_run_time`.
- **Log:** every S5 deviation it lists matches the Plan or Q15.

### Feature 2026-12-14

Verdict: pass

Tests: `scripts/test.sh` ran 406 unit tests and all passed. The `example` step fails, but that was already broken: package `example` is not a workspace member, and `Cargo.toml` is unchanged from HEAD. Because of that, the new `cat` assertion in `example/src/main.rs` never runs. I checked it by hand instead: I extracted `cat`/`iota` from simple.imp, built the CGC+CGH output with a C harness, and `cat(iota(3), iota(4))` gives `0 1 2 0 1 2 3`. `cat` with an empty array on either side is also correct.

Other programs I ran beyond the unit tests, all correct (scratch files in /tmp/claude-1000/s/136804925076/scratchpad/):
- 2-D partitions with flat (unknown-length) loops plus `lb`, where shapes differ per axis.
- Three overlapping 2-D partitions.
- Static loops mixed with a run-time `ub`.
- A rank-0 comprehension with bodies `i32[d:s]` and `i32` (only the first body is emitted).
- Comprehensions nested inside a partition body, and folded.
- A `let` that shadows the `iv`.
- Unknown `k` with a `lb` in either partition.

Findings (most severe first):
1. [docs] doc/tensor.md:29-41: the new "Index vector unpacking" section shows `{ expr(i, j) | [i,j] < [n,m] }` as working syntax. The parser rejects it, and it is not in the Design, Plan or Implementation log. examples/stencil/src/stencil.imp (this syntax's "not yet supported" comment removed) and examples/matmul/src/matmul.imp (`sub` return type) also changed with no log entry. These may be your own edits in the working tree. If so, ignore this. If not, mark the syntax as future work and record those changes.
2. [test] imp_lang/src/cg/codegen_c.rs, `PARTITIONS` test: no `run_c` case covers a flat (unknown-length) partition with a `lb` inside a multi-partition comprehension. That is the `position` path that strides by `<x>__shp` instead of the partition's own `ub`. It works by hand (`{ 1 | l <= i < s; 2 | i < t }`, 2-D, gives the expected `2 2 2 / 2 1 2 / 0 1 0`), but nothing would catch a regression. Suggest adding a 2-D case like that.
3. [docs] Implementation log: some deviations have no matching answered question. These are S3 `TypeError::BodiesDiffer`, S4 extents read from the `bounds` declarations instead of `((size_t *)ub.data)[d]`, and S4 the Q8 message order. All three are harmless implementation choices, but the process wants each one acknowledged. Q14 and Q15 do cover the other S4 deviations.
4. [nit] codegen_c.rs, `tensor()` extent: `IMP_MAX` is nested as `IMP_MAX(IMP_MAX(a,b),c)`, and the macro repeats its arguments, so the C text doubles with every extra partition (2^(p-1) copies of the first bound per axis). This only affects compile size and time, not correctness. A `static inline size_t imp_max(size_t, size_t)` would avoid it.
5. [nit] imp_lang/src/ast/node/block.rs:90: the doc still says the parent prints "`Tensor`'s `| iv < ub }`". Now `Partition` prints `| iv < ub` and `Tensor` prints ` }`.
6. [nit] imp_lang/src/ast/visit.rs:182 and visit_mut.rs:198: the hook-list lines inside the macro are over 100 characters. rustfmt does not format macro bodies, so wrap them by hand.

Semantics, Plan D0–D10, traversal and headers all match the Design. Specifically:
- Priority is implemented as reverse-order loops.
- The result shape is the element-wise max of the `ub`s.
- Memory is zero-filled except when there is a single partition without `lb`.
- Q8 lengths are checked both statically and at run time.
- Q12 compares every pair of bodies.
- Q11 empty partitions still count toward the shape.
- Each `iv` is scoped to its own partition in LOWER and the Validator.
- `visit_partition`/`visit_partition_mut` are the only new hooks, and the flat form stays SSA (separate `VarId`s for same-named `iv`s).
