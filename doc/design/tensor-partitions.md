# tensor-partitions

**Stage:** design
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

The terms *partition* and *range* are provisional until Q9 is answered.

### Typing

- Every bound is a vector (rank 1) of the index type, as today. All bounds of all partitions
  have the same length `k`, which is the result's leading rank (Q8).
- Each partition's index variable is typed from its own upper bound, as today.
- All bodies have the same base type, otherwise there is a type error. The cell (the body's
  shape) is taken from the bodies when their shape patterns agree, and `_` axes or `_:_`
  otherwise. A provable difference in rank or constant extents is an error (Q12, proposed). The existing limitations still hold: code generation supports only scalar bodies,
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

// Unknown k: max taken at run time, after the length check (Q8).
fn h(usize[_] s, usize[_] t) -> i32[_:_] { { 1 | i < s; 2 | i < t } }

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
    differ or `provably_differs` between the first body and any other → error "the bodies of
    a comprehension differ in shape or base type: `{a}` and `{b}`". The cell is the fold of
    `join_type` over all bodies.
  - Leading rank `k`: the first constant length among all `ub`s. None → result is `_:_`
    (with the joined base type).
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
     known/unknown partitions work. Known `k`: `size_t <x>__shp[d]` assignments with a chain
     of `IMP_MAX`; unknown: a loop over `d`. A new macro `IMP_MAX(a, b)` in the C prelude.
  4. **Allocation**: `IMP_ALLOC_DATA` iff exactly one partition and it has no `lb`; otherwise
     `IMP_ALLOC_ZEROED` (Design Semantics 7: the coverage proof is "one partition, no `lb`").
  5. **Loops**: partitions in **reverse** source order (Q5), one loop nest each, nested or flat
     according to that partition's own `iv` length (`open_loops` unchanged). The write
     position is always the row-major position of `iv` in the **result** shape
     (`<x>__shp`), not in the partition's `ub`. Exception kept from today: one partition
     without `lb`, flat loop → the position is `<iv>__flat`.
  6. **k = 0** (static): bounds and checks for every partition, then only the first
     partition's body, as today's rank-0 path.
  *LLVM note:* nothing here is C-specific beyond the existing `calloc`/loop emission.
- **D9 Printing.** Flat and parse printers: `;` after every partition but the last, then a
  newline; each later partition is printed one indent deeper than the line holding `{`. With
  one partition the output is unchanged (snapshot-identical).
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
  inside partition 2's body fails validation.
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
  - `{ 1 | i < []; 2 | i < [] }` → `1`.
  - `{ 1 | i < [0, 3]; 2 | i < [0, 0] }` → shape `[0, 3]`, no elements.
  - Unknown `k`: `fn h(usize[_] s, usize[_] t) -> i32[_:_] { { 1 | i < s; 2 | i < t } }` with
    `s = [2]`, `t = [3]` → `1 1 2`; with `s = [2]`, `t = [3, 1]` → aborts with the Q8 message.
  - Mixed: `{ 1 | i < [2]; 2 | i < t }` with `t: usize[_]`, `t = [3]` → `1 1 2`.
  - `fn f(usize[1] lb) -> i32[_] { { 7 | lb <= i < [4] } }` with `lb = [2]` → `0 0 7 7`
    (unchanged behaviour).
- S5: `scripts/test.sh` passes; `example/src/simple.imp` `cat` uses partitions and `main.rs`
  asserts `cat(iota(3), iota(4))` is `[0,1,2,0,1,2,3]`.

### Steps

- [ ] S1: Refactor `Tensor`/`ParseTensor` to `parts: Vec<Partition>`/`Vec<ParsePartition>`,
  with `Partition` as a `Node<I>`, the `visit_partition`/`visit_partition_mut` hooks, and the
  Validator and TI moved to them (D1–D3). Everything still builds one partition (parser,
  LOWER, `rules::bounds`/`tensor_type` and CGC read `parts[0]`); multi-partition printing per
  D9. Files: `ast/node/tensor.rs`, `ast/node.rs`, `ast/visit.rs`, `ast/visit_mut.rs`,
  `ast/validate.rs`, `ast/show.rs` (tests), `ast/clone.rs` (tests), `ast/rebuild.rs` (tests),
  `scp/parser.rs`, `lower.rs`, `tc/rules.rs`, `tc/type_infer.rs`, `cg/codegen_c.rs`. Done when:
  `scripts/test.sh` passes and `scripts/snapshot.sh` output is identical to before. (Likely over
  200 lines, but mechanical; the reviewer should check field moves only.)
- [ ] S2: Parse and lower several partitions (D5, D6). Until S3/S4, TI and CGC still reject
  more than one partition with a "not supported yet" error at the `Let` (TI) so nothing
  miscompiles. Files: `scp/parser.rs`, `lower.rs`, `ast/validate.rs` (test), `tc/rules.rs`.
  Done when: the S2 tests pass and `scripts/run.sh` on a two-partition program prints both
  partitions after `LOWER`.
- [ ] S3: Type several partitions (D7), removing the S2 rejection from TI; CGC rejects more
  than one partition with a "not supported yet" diagnostic until S4. Files: `tc/rules.rs`,
  `tc/type_infer.rs`, `cg/codegen_c.rs`. Done when: the S3 tests pass.
- [ ] S4: Generate C for several partitions (D8), removing the S3 rejection. Files:
  `cg/codegen_c.rs`. Done when: the S4 `run_c` tests pass and single-partition tests still
  pass.
- [ ] S5: Examples, headers and docs. `example/src/simple.imp` `cat` with partitions (and a
  `main.rs` assertion); the `//!` header changes above; doc/tensor.md (shape is the max of the
  ubs, coverage not enforced yet; the stencil fix is already in the working tree);
  doc/glossary.md ("Tensor comprehension": partitions, range, max shape, priority, zero-fill;
  new entries **Partition** and **Range**); TODO.md entries from D0. Files: those named.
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
