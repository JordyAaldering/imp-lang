# fold-array

**Stage:** refine
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

Let `fold`'s third argument be any array expression, not only a tensor comprehension:
`fold(0f64, +, arr)`. The neutral element fixes the shape of the cells being folded: the
array is split into a frame and cells of the neutral's shape, and the cells are folded in. This
is the TODO in [doc/fold.md](../fold.md), and it is what `examples/matmul` and `examples/blur`
already write (TODO.md, Infrastructure). It removes the boilerplate
`{ arr[iv] | iv < shp }` from every reduction in `stdlib.imp`.

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] How is the array split into the frame being folded over and the cells being folded? (asked in: design) → By the neutral's rank: the cells are the trailing `rank(neutral)` axes of the array, the frame is the rest (as doc/fold.md proposes). Dynamic when the neutral's rank is not statically known.
- Q2 [answered] Is a tensor comprehension as the third argument just an array (so elements below `lb` are zeros that get folded), or does it keep today's range semantics? (asked in: design) → "In future when I have partitions it will be disallowed to leave ranges empty. For now, just assume that the lower bound is zeros." So the comprehension is just an array value; a non-zero `lb` in fold position is out of scope for this feature and gets no special handling.
- Q3 [answered] What may the compiler assume about the fold function: evaluation order, associativity, commutativity? (asked in: design) → Associative and commutative, as in SaC. The order and bracketing of calls are unspecified; the compiler may reorder and parallelise. If `f` is not, the result is unspecified (but is one of the possible orders).
- Q4 [answered] What happens when the cells cannot have the neutral's shape (neutral rank larger than the array's, or trailing extents differ)? (asked in: design) → `TI` reports an error when provably different; otherwise the generated code checks before the loop and aborts with a message on stderr, like the Q109 `lb`/`ub` check (ast-refactor) and failed dispatch.
- Q5 [answered] (follows from Q3) Must the neutral be an identity of `f`? A reordered or parallel fold starts each chunk from the neutral, so `fold(5, +, arr)` would add 5 once per chunk. (asked in: design) → Yes: `f(neutral, x) = x` for every cell `x`, otherwise the result is unspecified. Not checked by the compiler.
- Q6 [answered] Scope: does this feature also rewrite the stdlib reductions to `fold(0i32, +, arr)` and make `examples/matmul` and `examples/blur` build again? (asked in: design) → No need to change the IMP examples (stdlib, `simple.imp`, `examples/`). New behaviour is tested by the feature's own tests.

## Design

### Syntax

```imp
fold(neutral, f, arr)
```

`arr` is any expression of array type: a variable, a call, a selection, a tensor
comprehension. A tuple (a call with several results) is a compile error, "the folded value
is a tuple" (tuples are not arrays, ast-refactor Q75). The fold function `f` keeps today's forms: a name (`+`, `max`) or a partial
application with two placeholders (`frt(p, q, _, _)`, doc/fold.md). Nothing else changes in the
grammar; the parser stops requiring a tensor comprehension as the third argument.

### Semantics

Let `neutral` have shape `nshp` (rank `dn`) and `arr` shape `ashp` (rank `da`). The array is
split into a **frame** and **cells** (Q1):

- the cells are the trailing `dn` axes of `arr`, and must have shape `nshp`;
- the frame is the leading `da - dn` axes, `fshp = take(da - dn, ashp)`.

The result is the fold of `f` over all cells `arr[iv]` for `iv < fshp`, starting from
`neutral`. It is defined as equal to

```imp
fold(neutral, f, { arr[iv] | iv < fshp })
```

written with today's comprehension form, so fold-array adds no new meaning, only a new way to
write it.

- **Order** (Q3): `f` must be associative and commutative. The order and bracketing of the
  calls are unspecified; the compiler may reorder, chunk, and parallelise. If `f` is not
  associative and commutative, the result is that of some bracketing and order of the calls,
  with `neutral` inserted at most once per chunk; which one is unspecified.
- **Neutral** (Q5): `neutral` must be an identity of `f`: `f(neutral, x) = x` for every cell
  `x`. A chunked fold may use it once per chunk. Otherwise the result is unspecified. The
  compiler does not check this. Write `5 + fold(0, +, arr)`, not `fold(5, +, arr)`.
- **Comprehension argument** (Q2): a tensor comprehension in the third position is just an
  array value; `fold(n, f, { e | iv < ub })` and `let t = { e | iv < ub }; fold(n, f, t)` mean
  the same. The comprehension's cells are split off by the neutral's rank like any array, so
  a comprehension with a non-scalar body folded with a scalar neutral folds every element (today
  this is a type error). A comprehension's shape is `ub ++ shape(body)`, so the frame may
  take in leading axes of the body: in `fold({ 0i32 | _ < [2] }, +, { [[1i32, 2i32], [3i32,
  4i32]] | iv < [3] })` the comprehension is `i32[3,2,2]`, the frame `[3,2]`, the cells
  `i32[2]`, and the result `[12, 18]`. The fold does not look at the comprehension's bounds:
  it gets an array and folds all of it. A non-zero `lb` is out of scope (review finding 1,
  skipped by the user): partitions will later make empty ranges impossible.

### Typing

With `neutral : T[...]` and `arr : U[...]`:

- `T` and `U` must be the same base type; otherwise a compile error.
- The cell type is `arr`'s type with the frame axes dropped, as far as it is known: with
  `arr : i32[d:shp,n]` and `neutral : i32[n]`, the cells are `i32[n]`; when `dn` is not
  statically known, the cells are `i32[_:_]`. Like any fold element (ast-refactor Q94), a cell
  type that is less precise than the accumulator's is accepted, and one that provably differs
  is an error.
- Provable mismatches are compile errors (Q4): `dn > da` when both ranks are known, or a
  known extent of the cells that differs from the neutral's on the same axis.
- The result type is the accumulator type, as today: the neutral's type, widened by the
  fold function's results (ast-refactor Q91).
- Type patterns, overloading and dispatch are unchanged: `f` is resolved on
  (accumulator, cell) as today.
- Implicit assumption (review finding 3): `f` gives the same result type on (accumulator,
  cell), (cell, accumulator) and (accumulator, accumulator), as doc/fold.md's
  `(T[d:shp], T[d:shp]) -> T[d:shp]` already says. The compiler neither resolves nor checks
  the other two combinations; a parallel fold, when it exists, may rely on the assumption.

### Runtime checks and the host

When the typing rules do not prove the split valid, the generated code checks, before the
loop and also when the frame is empty, that `da >= dn` and that the trailing `dn` extents of `arr` equal `nshp`. On failure it
prints the function name and both shapes to stderr and aborts, like the `lb`/`ub` length check
(ast-refactor Q109) and a failed dispatch wrapper (Q4). The host sees nothing new: an abort,
as with any other runtime shape error. (Turning aborts into an `Err` at the host interface is a
separate, wider question.)

### Edge cases

| Case | Result |
|---|---|
| Frame empty (some frame extent is 0) | `neutral`, `f` never called; the shape check still runs, so `i32[0,3]` with neutral `i32[5]` aborts |
| `dn = da` (one cell, empty frame shape `[]`) | `f(neutral, arr)`, which is `arr` by Q5 |
| `arr` and `neutral` both scalars | `f(neutral, arr)` |
| Cells with a zero extent (`nshp` contains 0), frame non-empty | `f` called on empty cells |
| `dn > da` | compile error if known, else abort |
| Trailing extents differ from `nshp` | compile error if known, else abort |
| Neither rank known (AUD) | split computed at runtime; cell type `T[_:_]` |

### Performance model

- The cells are the trailing axes, so in row-major layout each cell is contiguous and the frame
  is a flat range: the fold is a single loop over `prod(fshp)` cells of `prod(nshp)` elements
  each, whatever is known about the ranks. Unknown rank costs only the up-front check.
- A comprehension as the third argument is an ordinary array: it is built, then folded.
  Fusing the two loops (with-loop folding) is a later optimisation and not part of this
  feature, so `fold(0i32, +, { arr[iv] | iv < shp })` now builds a copy of `arr`; write
  `fold(0i32, +, arr)` instead.
- Whether a cell passed to `f` is a view into `arr` or a copy is not visible in the language
  (values are immutable). A view is intended, to avoid one allocation per cell; refine decides
  (review finding 6).
- Q3 and Q5 allow parallel and vectorised folds; nothing in this feature implements them.

### Examples

Expected results assume the stdlib's `+` and `max` on the given base types.

```imp
fn total(i32[d:shp] arr) -> i32 {
    fold(0i32, +, arr)
}
// total([[1, 2], [3, 4]]) = 10
// total(7) = 7                  (dn = da = 0)
// total(i32[0,3] empty) = 0     (empty frame)

fn colsum(i32[m,n] arr) -> i32[n] {
    fold({ 0i32 | _ < [n] }, +, arr)
}
// colsum([[1, 2, 3], [4, 5, 6]]) = [5, 7, 9]   (frame [2], cells i32[3])

fn sumlast(i32[d:shp,n] arr) -> i32[n] {
    fold({ 0i32 | _ < [n] }, +, arr)
}
// sumlast on an i32[2,2,3] array of 1s = [4, 4, 4]

fn summat(i32[m,n] arr) -> i32 {
    fold(0i32, +, { arr[iv] * 2i32 | iv < [m, n] })
}
// summat([[1, 2], [3, 4]]) = 20                (comprehension as an array)

fn stacked() -> i32[2] {
    fold({ 0i32 | _ < [2] }, +, { [[1i32, 2i32], [3i32, 4i32]] | iv < [3] })
}
// stacked() = [12, 18]           (frame [3,2] spans the body's first axis, cells i32[2])

fn bad(i32[m,n] arr) -> i32[n] {
    fold({ 0i32 | _ < [5] }, +, arr)
}
// bad on an i32[2,3]: compile error if n is known to differ from 5; here n is a pattern
// variable, so it compiles and aborts at runtime: trailing extent 3 is not 5.

fn tooBig(i32[n] arr) -> i32[2,2] {
    fold({ 0i32 | _ < [2, 2] }, +, arr)
}
// compile error: the neutral has rank 2, the array rank 1.
```

### Alternatives considered

- **Scalar cells only** (Q1): the neutral must be a scalar and every element is folded.
  Rejected: `sumlast`-style folds would still need a comprehension.
- **An explicit rank argument** (Q1): `fold(neutral, f, arr, 1)`. Rejected: the neutral's
  shape already determines it, and the two could disagree.
- **Range semantics for a comprehension in fold position** (Q2): a syntactic comprehension
  would fold only `lb..ub`. Rejected: `fold(n, f, t)` and `fold(n, f, {..})` would differ for
  the same `t`.
- **Sequential left fold in row-major order** (Q3): fully defined for any `f` and matches
  today's code generation. Rejected: it blocks parallelisation, as in SaC.
- **No runtime check** (Q4): faster, but a mismatch reads out of bounds silently.

### Documentation updates

- doc/glossary.md: **Fold** describes a fold over an array (done in design), **Frame** and
  **Cell** added (done in design).
- doc/fold.md: remove the TODO and rewrite `sum`/`sumlast` in the new form, pointing here for
  the semantics. Part of this feature.

## Plan

<!-- Stage: refine. Compiler-level: AST/IR invariant changes, new or changed phases (position in
     the pipeline, input and output invariants), which visit_*/rebuild_* methods change, drafts of
     the `//!` headers, test plan, and implementation steps small enough to review one by one.
     Every step compiles and passes tests on its own. Format each step as "- " followed by:

### Steps

  [ ] S1: <title>. Files: <paths>. Done when: <observable result>.
-->

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-11

Verdict: revise
Findings (most important first):
1. [gap] Semantics "Comprehension argument" and Q2: a non-zero `lb` in fold position is "out of scope, no special handling", but the fused codegen ("as today", Performance model) folds only `lb..ub`, while the "just an array" semantics also folds the zero elements below `lb`. The same program would have two meanings, which is exactly what Alternatives rejects. Suggested change: pick one rule. Either `TI` rejects an `lb` that is not provably zero in fold position (with a runtime check otherwise), or the doc states that the fused loop iterates from 0 and folds the zero elements.
2. [inconsistency] Q5 is cited three times (Neutral, Edge cases, Performance), but the Questions list stops at Q4. Suggested change: record Q5 (neutral must be an identity, may be used once per chunk) with the user's answer, or remove the references.
3. [gap] Typing, parallel combination: refine is asked to check whether `f(acc1, acc2)` still type-checks under Q94. That is a language-level decision, not a refinement. With overloading and Q94, `f` on (acc, cell) may resolve to a different instance, or a different result type, than `f` on (acc, acc), and commutativity also implies `f(cell, acc)`. Suggested change: decide in the design. Either the design requires `f`'s instances on (A, C), (C, A) and (A, A) to agree, or it limits Q3's freedom to reordering cells and drops `f(acc1, acc2)` until parallel folds exist.
4. [ambiguity] Edge cases vs Runtime checks: with an empty frame and a cell mismatch (for example `i32[0,3]` with neutral `i32[5]`), the table says the result is `neutral`, but the check runs "before the loop" and would abort. Suggested change: state that the check runs even when the frame is empty.
5. [gap] A fused comprehension with a non-scalar body: the frame can span the comprehension's axes plus leading axes of the body (body `i32[a,b]`, neutral `i32[b]`). Nothing says the comprehension's shape is `ub ++ shape(body)`, nor how the fused loop splits the body into cells, nor where the shape check goes (inside the loop, once per body). Suggested change: specify both, and give an example with an expected result.
6. [gap] Performance model: the doc does not say whether a cell passed to `f` is a view into `arr` or a copied array. This drives allocation cost in C and later LLVM (one allocation per cell). Suggested change: state the intended representation, or name it as a refine decision.
7. [gap] The third argument can be tuple-valued (a multi-result call). No rule or diagnostic covers this. Suggested change: add one line saying it is a compile error, with its message.
8. [inconsistency] The glossary entry for **Fold** still says "a reduction over a comprehension range". doc/fold.md still has its TODO, and its `sum`/`sumlast` examples use the old form. Suggested change: list both as doc updates in the design.
9. [nit] Examples: `rowsum` returns column sums (`[5, 7, 9]`). Rename it, for example to `colsum`.
10. [nit] Semantics: "one of the possible orders" is undefined once chunking may use `neutral` several times. Suggested change: say "the result of some bracketing and order of the calls, with `neutral` inserted at most once per chunk".
Questions for the user:
- Should `TI` (or a runtime check) reject a non-zero `lb` in fold position, or should the zeros below `lb` be folded?
- Must `f` be callable on two accumulators (and on (cell, acc)) with the same result type, or is parallel combination deferred?
- Is a cell passed to `f` a view into `arr` or a copy?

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

Resolution (2026-12-11, with the user):
1. Skipped by the user: the fold no longer looks at bounds, it folds the whole array it gets.
   The "fused as today" claim is removed from the Performance model: a comprehension is built,
   then folded; fusion is with-loop folding, later.
2. Fixed: Q5 and Q6 recorded (an earlier edit had not applied).
3. Implicit assumption, assumed to always hold for now (user): same result type on
   (acc, cell), (cell, acc), (acc, acc); not resolved or checked. Added to Typing.
4. Fixed: the shape check runs even with an empty frame (Runtime checks, Edge cases).
5. Fixed: comprehension shape `ub ++ shape(body)` stated, example `stacked` added. How code
   generation splits a body is for refine.
6. Named as a refine decision, view intended (Performance model).
7. Fixed: tuple third argument is a compile error (Syntax).
8. Glossary **Fold** updated; doc/fold.md rewrite listed under Documentation updates.
9. Fixed: `rowsum` renamed `colsum`.
10. Fixed: reviewer's wording adopted (Semantics, Order).

Follow-up on finding 1 (user, 2026-12-11): the copy made by a comprehension in fold position
(for example today's stdlib `sum`/`prod`) is accepted for now: first get the language working,
then make it fast. The user rewrites the stdlib reductions themselves (outside this feature, Q6).
