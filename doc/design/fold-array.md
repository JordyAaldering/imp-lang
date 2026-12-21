# fold-array

**Stage:** done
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
- Q7 [answered] IR shape of a fold: `Fold { neutral, fun, arr: VarId, cell: VarId }`, where `cell` is a new def standing for one cell (like a comprehension's `iv`, new `VarKind::Cell`), or no cell variable, with `TI` and `CGC` inventing one? (asked in: refine) → No cell variable: `Fold { neutral, fun, arr }`. `TI` passes the cell to `bind` without a `VarId` (`None`), and `CGC` names it and recomputes its type with `fold_cells`.
- Q8 [answered] Is a cell passed to `f` a view into `arr` (shared shape tail and data, no allocation) or a copy? (asked in: refine, design review finding 6) → A view.
- Q9 [answered] Today `fold(zeros(n), +, { arr[iv] | iv < shp })` (non-scalar body) compiles to C, because the fold loop never builds the comprehension. Under "a comprehension is just an array" it is built first, and `CGC` rejects comprehensions with non-scalar bodies. Accept this regression and add it to TODO.md, or lift the `CGC` limitation in this feature? (asked in: refine) → Accept it and add it to TODO.md; `stacked` is tested up to `TI`.
- Q10 [answered] Order relative to ast-per-node (also in refine, and touching the same files: `ast.rs`, `ir/program.rs`, visits, show, validate, clone, rebuild). Implement fold-array first, then update ast-per-node's plan? (asked in: refine) → fold-array first.
- Q11 [answered] S1 deviation: `TypeInfer::infer` and `TypeInfer::fold` drop their `lhs` parameter, which only served the old accumulator trick. Accept? (asked in: implement S1, checker finding 2) → Yes, follows from Q7.
- Q12 [answered] S4 deviations: the dynamic CGC test uses `g(i32[d:s] z, i32[k,d:t] a)` instead of `i32[_:_] a` (ATP rejects two unconstrained rank captures), and `sumlast` runs on 2x3x3 instead of 2x2x3. Accept? (asked in: implement S4, checker finding 2) → Yes, with an `#[ignore]` 2x2x3 `sumlast` test pointing to the ATP TODO item (S5).
- Q13 [answered] `proven` trusts ATP's pattern-variable bindings, but ATP binds `sumlast`'s `n` at axis 1, so 2x2x3 silently gives a wrong result if the proven check is skipped. Skip the run-time split check when proven? (asked in: implement S4, checker finding 1) → No, not for now: S5 always emits the check; skipping it when proven waits for the ATP fix (TODO.md).
- Q14 [answered] S5 deviation: no split check when the neutral is surely a scalar (static rank 0), since that split can never fail and does not depend on ATP. Accept, as an exception to Q13? (asked in: implement S5, checker finding 2) → Yes.
- Q15 [answered] S6 deviations: `doc/glossary.md`'s IR entry no longer counts fold bodies among nested blocks (not in S6's files), and doc/fold.md's `farthest` example folds `ps` directly instead of a comprehension with a non-scalar body (Q9). Accept? (asked in: implement S6, checker finding 2) → Yes.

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

### Decisions

1. **No new phase.** The change is local to `SCP`, `LOWER`, `TI` and `CGC`; `DR`, `CF`, `DCR`,
   `CGH` and `CGRS` only follow the new node shape through the traversals.
2. **AST:** `ast::Fold { neutral: Box<Expr>, fun: FoldFun, arr: Box<Expr> }` (was
   `selection: Tensor`). `arr` is the glossary's name. The parser calls `parse_expr` and no
   longer checks for a comprehension.
3. **IR** (Q7): `ir::Fold<I> { neutral: VarId, fun: FoldFun<I>, arr: VarId }` (was
   `selection: Tensor<I>`). No cell variable and no new `Inv` slot: the cell's type is a
   function of the neutral's and the array's types (`fold_cells`, decision 5), so `TI` and
   `CGC` each compute it. The fold has no nested block any more, so `defs`, `clone_block_fresh`
   and `DCR` lose their fold cases. Walk order: `neutral`, bound `FoldFun` args, then `arr`,
   all uses. `show` prints `fold(_5, add@0(_, _), arr_3)`.
4. **LOWER:** `arr` is lowered with `lower_expr` like any operand, so a comprehension in the
   third position becomes its own `Let` before the fold (the Design's "just an array").
4a. **Arguments without a `VarId` (refactor, S1).** `bind`, `resolve` and `type_of_call` take
   `&[(Option<VarId>, &Type<VarId>)]`. The `VarId` only lets `bind` prove two arguments equal
   because they are the same variable (`Origin`); `match_param` already takes an
   `Option<VarId>`. `TI` passes `None` for the fold's accumulator, replacing the trick of
   passing the fold's own `lhs`, and (S4) for the cell. Nothing is proven equal through
   either, as today for the accumulator.
5. **One rule for the split, `rules::fold_cells(neutral, arr) -> Result<Cells, TypeError>`**,
   with `Cells { ty: Type<VarId>, proven: bool }`. `TI` uses `ty` for the cell's type and the
   errors; `CGC` calls it again on `IR<Typed>` and emits the run-time check unless `proven`
   (like `bounds`/`same_length` today). Rule, with `dn = neutral.rank()`:
   - base types differ: error;
   - `dn` unknown: cell `T[_:_]`, not proven;
   - otherwise take `dn` axes from the end of `arr`'s pattern: an `Extent` gives itself, a
     constant-rank segment `k` gives up to `k` `_` axes (it may be taken in part), a variable-rank segment stops the walk and
     the rest are `_`. Running out of axes when `arr`'s rank is known is the `dn > da` error;
   - the cell provably differs from the neutral (`provably_differs`): the extent error;
   - `proven` iff the walk did not stop at a variable-rank segment or run out of axes, and every
     cell extent equals the neutral's on that axis as the same constant or the same pattern
     variable.
6. **TI messages** (the Design names only the first):
   - `the folded value is a tuple`
   - `the folded array has base type {U}, but the neutral element {T}`
   - `the neutral element has rank {dn}, but the folded array only {da}`
   - `the folded array's cells ({cell}) differ from the neutral element ({neutral})`

   They replace "a tuple-valued fold body is not supported yet" and "the fold's element type
   differs from the accumulator's type". `TI::fold` fills the placeholders with
   `(None, acc)` and `(None, cell_ty)`; the widening loop is unchanged.
7. **CGC** (Q8: a view): one flat loop over the frame, whatever is known:
   ```c
   // arr surely a scalar: ImpArrayRaw r__arr = imp_box_int32_t(arr); otherwise arr itself
   size_t r__dn = <static dn | neutral.dim>, r__da = <static da | arr.dim>;
   /* check, unless proven (S5) */
   size_t r__frame = 1, r__clen = 1;
   for (k < r__da - r__dn) r__frame *= arr.shp[k];
   for (k = r__da - r__dn; k < r__da) r__clen *= arr.shp[k];
   for (size_t r__k = 0; r__k < r__frame; r__k++) {
       int32_t r__cell = ((int32_t *)arr.data)[r__k];              // cell surely a scalar
       ImpArrayRaw r__cell = IMP_MK_ARRAY(r__clen, r__dn, r__dn ? arr.shp + (r__da - r__dn) : NULL,
                                    (int32_t *)arr.data + r__k * r__clen);  // otherwise: a view
       r = f(r, r__cell);   // through `call`, with the cell's type from `fold_cells`
   }
   ```
   A view allocates nothing per cell. It is safe because values are immutable and memory is
   never freed (the same reasoning as `@reshapeVxA` sharing data). It does not tie us to C: an
   LLVM backend does the same pointer arithmetic. The frame count is a product, not
   `arr.len / clen`, so a cell with a zero extent does not divide by zero. A boxed scalar has
   `shp == NULL`, and `NULL + 0` is undefined before C23, so a rank-0 cell gets `NULL` as its
   shape. A scalar array with a neutral of unknown rank goes through this same path (boxed),
   not a special case.
8. **Run-time check** (S5): unless `proven`, before the loop and also for an empty frame:
   `if (r__da < r__dn || <a trailing extent differs from neutral.shp>)`, print
   `fold in {fn}: array of shape [2, 3] has no cells of the neutral element's shape [5]` and
   abort. A new `HEADER` helper `imp_eprint_shape(size_t dim, const size_t *shp)` prints a
   shape; a scalar neutral prints `[]`. Function name as in the Q109 check (`self.f.name`).
9. **Non-scalar comprehension bodies** (Q9): accept the regression and add it to
   TODO.md. Lifting it needs the comprehension's result shape before the first body is
   evaluated, and a rule for an empty index space with a non-scalar body: a language-level
   decision (SaC's default element), out of scope here. So `stacked` is tested up to `TI`, and
   `simple.imp`'s `sumlast` stops compiling to C (the example is not in the workspace, Q6).
10. **Order** (Q10): fold-array before ast-per-node. It is smaller, and it removes the
    fold's nested block, which simplifies ast-per-node (its `Fold` sketch "its selection's body"
    for `defs` goes away). ast-per-node's plan is then updated to the new `Fold`.
11. **Host interface:** unchanged (`CGH`, `CGRS`, `imp_core`).
12. **S3 interim:** between S3 and S4 the AST accepts any array but the IR still has a
    `Tensor`; `LOWER` lowers a comprehension as before and reports any other array as
    `folding an array that is not a comprehension is not supported yet`. S4 removes this.

### Header changes

- `SCP` (`parse.rs`): the example becomes `let s = fold(0, +, arr);  // any array; ...`; the
  parser's `<fold>` grammar ends in `"," <expr> ")"`.
- `TI` (`type_infer.rs`), Edge cases, replacing the fold bullet and dropping "or fold's" from
  the `lb`/`ub` bullet:
  > - A fold splits its array by the neutral element's rank (`rules::fold_cells`): the cells
  >   are the trailing `rank(neutral)` axes, typed as far as the array's type shows them
  >   (`T[_:_]` when the neutral's rank is not known). A tuple
  >   is an error, and so are a base type other than the neutral's, a neutral rank above the
  >   array's known rank, and a cell extent that provably differs from the neutral's. Anything
  >   else is checked at run time by `CGC`.
  > - A fold function takes exactly two placeholders: the first gets the accumulator, the
  >   second the cell. Neither has a `VarId`, so `bind` proves nothing equal through them.

  Implementation: "`Call`/`Fold`" stays; add "a fold computes its cell type with `fold_cells`
  before resolving its function".
- `CGC` (`codegen_c.rs`), Edge cases: replace "a fold returns its neutral element" in the
  `lb > ub` bullet, and add:
  > - A fold is one flat loop over its frame, the product of the array's leading
  >   `rank(arr) - rank(neutral)` extents. Each cell is a view: an `ImpArrayRaw` sharing the
  >   array's trailing shape and its data at offset `k * cell length`; a cell that is surely a
  >   scalar is read directly, and a scalar array is boxed first. Unless `fold_cells` proves the
  >   split, a check before the loop, run also for an empty frame, prints the function name and
  >   both shapes to `stderr` and calls `abort()` if the array's rank is below the neutral's or
  >   a trailing extent differs.

  Limitations: add "A fold over a comprehension builds the comprehension first (no with-loop
  folding)."
- `ir/visit.rs`: walk order "a fold's `neutral`, then its bound `FoldFun` args, then `arr`"
  (was "then its selection"). `tc/rules.rs`: `bind`'s doc says what a `None` argument means.

### Test plan

- S1: existing tests pass unchanged (pure refactor); one `rules.rs` test: `foo(i32[n] a, i32[n] b)`
  with the same `i32[_]` variable twice surely matches with `Some(v)` twice, and only can-match
  with `None` twice.
- S2 (`rules.rs`): `fold_cells` on (neutral, arr): `i32`/`i32[d:shp]` → `i32`, proven;
  `i32[n]`/`i32[m,n]` → `i32[n]`, proven; `i32[n]`/`i32[d:shp,n]` → `i32[n]`, proven;
  `i32[5]`/`i32[_,3]` → extent error; `i32[2,2]`/`i32[n]` → rank error; `f64`/`i32` → base
  error; `i32[d:s]`/`i32[3,4]` → `i32[_:_]`, not proven; `i32[n]`/`i32[_:_]` → `i32[_]`, not
  proven; `i32[5]`/`i32[2:s]` → `i32[_]`, not proven; `i32[5]`/`i32[m,n]` → `i32[n]`, not proven;
  `i32[n,n]`/`i32[2:s,n]` → `i32[_,n]`, not proven (a segment taken in part).
- S3: parse and print round trip of `fold(0i32, +, arr)` and `fold(0i32, +, f(x))`; the four
  tests failing today on the stdlib's `fold(0i32, +, arr)` get past `SCP`; the `parse.rs` error
  test expecting "the selection of a fold must be a tensor comprehension" is removed (`imp_files_parse`
  passes; the `LOWER`/`ATP`/`TI` ones still fail on the interim diagnostic); a `LOWER` test of
  that diagnostic.
- S4: `LOWER`: a comprehension in fold position is its own `Let` before the fold. `TI`: typed
  text of `total`, `colsum`, `sumlast`, `stacked` (result `i32[2]`, cell `i32[2]`); each error
  message (`tooBig` for rank, `fold(x, add, pair(x))` for tuple, `f64` neutral for base, neutral
  `i32[5]` on `i32[_,3]` for extent). `CGC`
  `run_c`: `total([[1,2],[3,4]]) = 10`, `total(7) = 7`, `total` on `i32[0,3]` = 0,
  `colsum = [5,7,9]`, `sumlast` on 2×2×3 ones = `[4,4,4]`, `summat = 20` (with primitives,
  since tests have no stdlib); `colsum` on `i32[2,0]` gives `[]` (zero-extent cells, non-empty
  frame); `fold({ 0i32 | _ < [3] }, add, [1i32, 2i32, 3i32])` gives `[1,2,3]` (`dn = da > 0`,
  one cell); dynamic path: `fn g(i32[d:s] z, i32[_:_] a) -> i32[_:_] { fold(z, add, a) }` on
  `[0,0,0]` and `i32[2,3]` gives `[5,7,9]` (cell `T[_:_]` as a view through a dispatch
  wrapper), and an AUD array with a scalar neutral. The four stdlib tests pass. Existing fold tests are rewritten
  where their text or messages change.
- S5: C text has the check in `bad` and none in `colsum`; `run_c`: `bad` on `i32[2,3]`
  aborts with the message; `i32[0,3]` with neutral `i32[5]` aborts; an AUD array of rank 1
  with a rank-2 neutral aborts.
- S6: none (docs).

### Steps

- [x] S1: arguments without a `VarId` in `bind`/`resolve`/`type_of_call`. Files:
  `imp_lang/src/tc/rules.rs`, `imp_lang/src/tc/type_infer.rs`. Done when: `TI::fold` passes
  `None` for the accumulator, the S1 test passes, and no other test changes.
- [x] S2: `rules::fold_cells` and `Cells`. Files: `imp_lang/src/tc/rules.rs`. Done when: the
  S2 unit tests pass (no caller yet; a `dead_code` warning is expected until S4).
- [x] F1: fix S2 check findings 1 and 4. Files: `imp_lang/src/tc/rules.rs`. Drop `fold_cells`'s
  `show` parameter: the extent error carries the cell and neutral types and the caller (`TI`)
  formats the message, so the signature is `fold_cells(neutral, arr)` (Decision 5). Add test
  cases: a scalar neutral against `Type::new_aud(I32)` is proven with cell `i32`; neutral
  `i32[_,_,_]` against `i32[2:s]` is a rank error naming rank 3 and only 2 axes. Add a TODO.md
  line for finding 3 (a split shared through a segment shape variable is never proven). Done
  when: the fold_cells test passes with the new cases and no other test changes.
- [x] S3: AST and parser take any array as the fold's third argument. Files: `ast.rs`,
  `ast/show.rs`, `scp/parser.rs`, `parse.rs` (header; remove the "must be a tensor
  comprehension" error test), `lower.rs` (interim diagnostic). `ast.rs`'s validator walks
  `arr` with `validate_expr` instead of `validate_tensor(&fold.selection)`. Done
  when: `scripts/run.sh` on `fold(0i32, +, arr)` prints it after `SCP`; S3 tests pass.
- [x] S4: IR `Fold { arr }`, lowering, typing and the cell loop. Files: `ir/program.rs`,
  `ir/visit.rs`, `ir/visit_mut.rs`, `ir/rebuild.rs`, `ir/clone.rs`, `ir/show.rs`,
  `ir/validate.rs` (tests), `lower.rs`, `tc/type_infer.rs`, `cg/codegen_c.rs`,
  `opt/dead_code_removal.rs` (its `//!` header names folds as nested blocks). Done when: S4
  tests pass and `scripts/test.sh` reports no failing unit test. No S4 test exercises an
  unproven split that fails: without S5's check, `da < dn` underflows `r__da - r__dn`. Larger than ~200 lines (the IR change forces
  `TI` and `CGC` at once); the run-time check is split off into S5 to keep it reviewable.
  `TI::fold` turns `TypeError::CellsDiffer` into an `Invalid` diagnostic at the `fold_cells`
  call (`TypeError::at` panics on it; F1 check finding 1); a TI test with neutral `i32[5]` on
  `i32[_,3]` exercises it.
- [x] S5: run-time split check. Files: `cg/codegen_c.rs`, `TODO.md`. The check is always
  emitted, also when `proven` (Q13). Add a TODO.md line under the ATP segment-binding item:
  skip the check when `proven` once ATP binds extents correctly. Add an `#[ignore]` run test
  for the Design's `sumlast` on 2x2x3 (`[4,4,4]`) pointing to that TODO item (Q12); with the
  always-on check it aborts today. Done when: S5 tests pass.
- [x] F2: fix S5 check findings 1 and 3. Files: `imp_lang/src/cg/codegen_c.rs`. In
  `fold_split_that_fails_aborts_at_run_time`, replace the "fold_rank" case (it calls `g` with
  arguments that break `g`'s own signature) by a valid one: `fn k(i32[d:s] z) -> i32[d:s] {
  fold(z, add, [1i32, 2i32, 3i32]) }` with a rank-2 `z`. Add one sentence to the `///` doc on
  `fn fold`: a split check runs first, skipped when the neutral is surely a scalar (Q14). Done
  when: the test passes with the new case and no other test changes.
- [x] S6: docs. Files: `doc/fold.md` (remove the TODO, rewrite `sum`/`sumlast`, point to this
  doc), `TODO.md` (Q9's regression; with-loop folding; narrow the Infrastructure entry on
  `examples/blur`/`matmul` to what still blocks them), `doc/architecture.md` if it shows
  `Fold`, `doc/design/ast-per-node.md` (its `Fold` sketch and `defs` note: no selection body;
  a note, not a re-plan, Q10). Done when: the docs match the code.
- [x] F3: fix S6 check findings 1, 3 and 4. Files: `doc/fold.md`, `TODO.md`. In doc/fold.md:
  write the examples (`sum`, `sumlast`, `frt`, `farthest`) as valid IMP, with the fold as the
  function's final expression (no `return`, no `;`); say that `arr :: T[e:frame,d:shp]` is
  notation, not a type pattern ATP accepts (Q12); add a one-line pointer from `sumlast` to the
  TODO.md ATP segment-binding item (it aborts today for rank above 2); fix the typo "Is some
  cases". In TODO.md, reword the "`TI` folds" item in terms of cells instead of "element"
  and the old same-type rule. Done when: the docs match the code and `scripts/test.sh` is
  unchanged.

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

### Plan review 2026-12-11

Verdict: revise (small: test gaps and loose ends; the decisions themselves are sound)

Findings (most important first):
1. [gap] Test plan S4/S5: no run_c test succeeds on the dynamic path. Every `run_c` success case has a statically known `dn`. The most intricate codegen is untested: `r__dn = neutral.dim`, a `T[_:_]` cell built as a view and passed through a dispatch wrapper. Add a success case with an AUD neutral, e.g. `fn g(i32[d:s] z, i32[_:_] a) -> i32[_:_] { fold(z, add, a) }` on `[0,0,0]` and `i32[2,3]` giving `[5,7,9]`. Also add one with an AUD array and a scalar neutral.
2. [gap] Test plan: two Design edge-case rows are untested. (a) Cells with a zero extent and a non-empty frame: `colsum` on `i32[2,0]` gives `[]`. Decision 7 uses exactly this case to justify the product over `arr.len / clen`. (b) `dn = da > 0`: one cell, frame `[]`, product of zero axes = 1, e.g. `fold({0|_<[3]}, add, [1,2,3])` gives `[1,2,3]`.
3. [gap] S3: the existing SCP test at `imp_lang/src/parse.rs:382` expects "the selection of a fold must be a tensor comprehension". It must be removed or inverted, and S3 does not say so. Also `ast.rs:187` (`validate_tensor(&fold.selection)`) must become a recursive validate of `arr`. Name both in S3.
4. [risk] S4 ships the flat loop without the check (S5 adds it). If `da < dn` in that window, `r__da - r__dn` underflows (`size_t`) and the loop reads out of bounds. That is acceptable for an interim step, but S4's Done-when should say no S4 test may exercise an unproven split. Alternatively, merge S5's check into S4; it is about 10 lines.
5. [ambiguity] Decision 10 says ast-per-node's plan "is then updated", but no step does it. Add it to S6 (doc/design/ast-per-node.md, the `Fold` sketch and `defs`), or state that it is left to ast-per-node's refine.
6. [nit] Decision 3 says `DCR` loses its fold case. `opt/dead_code_removal.rs` has no `Fold` match, only its `//!` header line 4 ("comprehensions, folds" as nested blocks). S4 should update that header, not "if it names the fold body".
7. [nit] Decision 7: when `arr` is a boxed scalar and `dn` is unknown, the view is `IMP_MK_ARRAY(..., arr.shp + 0, ...)` with `shp == NULL`. `NULL + 0` is UB in C before C23. Use `r__dn ? arr.shp + (r__da - r__dn) : NULL`, or note that the boxed scalar has a non-NULL shp.
8. [nit] Decision 5: a constant-rank segment may be consumed partly, e.g. arr `i32[2:s,n]` with a rank-2 neutral takes one of its 2 axes. Say "up to `k` `_` axes". Also add the S2 case `i32[n,n]` neutral on `i32[2:s,n]` giving `i32[_,n]`, not proven.
9. [nit] Questions: Q9 is still marked `[open]` but has an answer. Mark it answered.

Questions for the user:
- When the neutral's rank is unknown and the array is surely a scalar, should CGC still box it and build a view, or call `f(neutral, arr)` directly after a `neutral.dim == 0` check?

Resolution (2026-12-11, approved by the user):
1. Fixed: dynamic-path `run_c` cases added to the S4 test plan.
2. Fixed: both edge cases added to the S4 test plan.
3. Fixed: named in S3.
4. Fixed by the first option: S4's Done-when forbids a failing unproven split; S5 stays separate to keep S4 reviewable.
5. Fixed: S6 adds a note to ast-per-node.md (no re-plan).
6. Fixed: S4 updates the `DCR` header.
7. Fixed: `NULL` shape for a rank-0 cell (Decision 7).
8. Fixed: "up to `k`" and the extra S2 case.
9. Fixed.
Reviewer question: box and take the general path (Decision 7); a special case is not worth a second code path for a rare case.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: `imp_lang/src/tc/rules.rs`, `imp_lang/src/tc/type_infer.rs`. Tests: 364 passed, 4
failed (`imp_files_parse`, `imp_files_lower_and_validate`, `imp_files_pass_atp`,
`stdlib_is_fully_typed_and_resolved`: pre-existing, the stdlib's `fold(0i32, +, arr)`, fixed by
S3/S4); the `example` package is not in the workspace (pre-existing, Q6). New test
`arguments_without_a_var_prove_nothing_equal`.
Deviations: `TypeInfer::infer` and `TypeInfer::fold` lose their `lhs` parameter, which only
served the old accumulator trick. The fold's element still passes `Some(body)` until S4.

### S2
Files: `imp_lang/src/tc/rules.rs`. Tests: 365 passed, 4 failed (the same pre-existing four as
S1); the `example` package is not in the workspace (pre-existing, Q6). New test
`fold_cells_splits_by_the_neutral_rank` (the plan's eleven cases). `fold_cells` has no caller
yet; no `dead_code` warning appears because it is `pub`.
Deviations (superseded by F1): `fold_cells` takes a third parameter `show: impl Fn(&Type<VarId>) -> String` to
print the cell and neutral types in the extent error: `rules` has no variable names (`TI`
passes its `show_type`; `CGC`, which never sees the error, may pass anything).

### F1
Files: `imp_lang/src/tc/rules.rs`, `TODO.md`. Tests: 365 passed, 4 failed (the same
pre-existing four as S1); the `example` package is not in the workspace (pre-existing, Q6).
`fold_cells_splits_by_the_neutral_rank` gains the two cases (scalar neutral on an AUD array:
`i32`, proven; `i32[_,_,_]` on `i32[2:s]`: rank 3, only 2). `fold_cells(neutral, arr)` as in
Decision 5; S2's `show` deviation is gone.
Deviations: the extent error is a new variant `TypeError::CellsDiffer { cell, neutral }`;
`TypeError::at` panics on it (like `FromErrorOperand`), so `TI` must turn it into an `Invalid`
message with its own names before reporting (S4).

### S3
Files: `imp_lang/src/ast.rs`, `imp_lang/src/ast/show.rs`, `imp_lang/src/parse/parser.rs`,
`imp_lang/src/parse.rs`, `imp_lang/src/lower.rs`. Tests: 371 passed, 2 failed
(`imp_files_lower_and_validate`, `stdlib_is_fully_typed_and_resolved`: the interim `LOWER`
diagnostic, fixed by S4); `imp_files_parse` and `imp_files_pass_atp` now pass; the `example`
package is not in the workspace (pre-existing, Q6). New: two round-trip and two
`operators_are_calls` cases (`fold(0i32, +, arr)`, `fold(0i32, +, f(x))`), and
`folding_a_non_comprehension_is_reported` in `lower.rs`; the "must be a tensor comprehension"
error case is removed.
Deviations: none. `LOWER`'s interim diagnostic returns a fresh variable without lowering the
fold's neutral or arguments (as `lookup` does for an unbound name).

### S4
Files: `imp_lang/src/ir/{program,visit,visit_mut,rebuild,clone,show,validate}.rs`,
`imp_lang/src/lower.rs`, `imp_lang/src/tc/type_infer.rs`, `imp_lang/src/cg/codegen_c.rs`,
`imp_lang/src/opt/dead_code_removal.rs` (header only). Tests: 373 passed, 1 failed
(`stdlib_is_fully_typed_and_resolved`: now past the fold, it fails on `iv[[0]]`, "no matching
instance of `sel` for (usize[1], usize[1])", because the uncommitted `stdlib.imp` edit removed
the scalar `sel` overloads; not caused by this step); `imp_files_lower_and_validate` passes;
the `example` package is not in the workspace (pre-existing, Q6). New: `TI`
`fold_splits_its_array_by_the_neutral_rank` (`total`, `colsum`, `sumlast`, `stacked`) and
`fold_split_errors` (rank, base, extent, plus the Q94 case); the tuple case in
`tuple_misuse_is_reported`; `CGC` `fold_calls_its_function_on_the_accumulator_and_each_cell`
(text) and `fold_runs_over_the_cells` (`run_c`, every S4 case). The `LOWER` interim test is
removed; `nested_blocks_and_comprehensions_are_scopes` shows the comprehension's own `Let`.
Deviations:
- `run_c` dynamic case: `fn g(i32[d:s] z, i32[k,d:t] a) -> i32[d:s]` instead of the plan's
  `g(i32[d:s] z, i32[_:_] a) -> i32[_:_]`, which `ATP` rejects (two unconstrained rank
  captures; `_:_` in a return type). The neutral's rank is still unknown, so the cell is an
  `i32[_:_]` view through the `add` wrapper. The AUD case is `h(i32 z, i32[d:t] a)`.
- `run_c` `sumlast` runs on 2x3x3 ones (`[6,6,6]`), not 2x2x3: `ATP` reads `n` at axis 1, not
  the last axis (the TODO.md `ATP` item), so a 2x2x3 array gives a wrong `n`.
- `CGC` header: the fold bullet omits the run-time check sentence; S5 adds it with the check.
- `TI` header: the accumulator bullet says "cell" instead of "element", and "a tuple-valued
  comprehension body is not supported yet (Q75)" stays as its own bullet.
- Test fixtures: `ir::show::tests::sample`'s `sum@1` and `clone.rs`'s `Nested` put the
  comprehension in its own `Let` (`s`, `w`) before the fold, shifting `sum@1`'s variable
  numbers in the `visit`, `visit_mut` and `rebuild` tests; two `clone.rs` tests are renamed
  `..._comprehension_bodies`. `TI`'s `fold_element_must_have_the_accumulator_type` is replaced
  by `fold_split_errors` (its first case, a scalar neutral on `i32[3,2]`, is now valid). `CGC`'s
  `empty_index_vector_runs_the_body_once` now checks that the fold boxes the scalar.

### S5
Files: `imp_lang/src/cg/codegen_c.rs`, `TODO.md`. Tests: 379 passed, 0 failed, 1 ignored
(`sumlast_on_2x2x3`, which aborts today as Q12/Q13 expect); the `example` package is not in
the workspace (pre-existing, Q6). New: `HEADER` helper `imp_eprint_shape`; `CGC`
`fold_split_is_checked_before_the_loop` (text: a check in `bad` and, per Q13, also in the
proven `colsum`) and `fold_split_that_fails_aborts_at_run_time` (`bad` on `i32[2,3]`, on
`i32[0,3]`, and `g` with an array of rank 1 and a neutral of rank 2). TODO.md: a sub-item under
the `ATP` segment-binding item.
Deviations: the check is not emitted when the neutral is surely a scalar (static rank 0): it
can never fail, and such a neutral has no `ImpArrayRaw` to print. The condition tests
`r__dn` before comparing shapes, so a boxed scalar's `NULL` shape is never offset. The S5 test
plan's "none in `colsum`" is superseded by Q13.

### F2
Files: `imp_lang/src/cg/codegen_c.rs`. Tests: 379 passed, 0 failed, 1 ignored; the `example`
package is not in the workspace (pre-existing, Q6). `fold_split_that_fails_aborts_at_run_time`
replaces its "fold_rank" case (which called `g` against `g`'s own signature) by
`fn k(i32[d:s] z) -> i32[d:s] { fold(z, add, [1i32, 2i32, 3i32]) }` with a rank-2 `z`,
defined in the test's own source; the unused `s3` is dropped from its prelude. The `///` doc on
`fn fold` says a split check runs first, skipped for a surely scalar neutral (Q14).
Deviations: none.

### S6
Files: `doc/fold.md`, `TODO.md`, `doc/design/ast-per-node.md`, `doc/glossary.md`. Tests: 379
passed, 0 failed, 1 ignored; the `example` package is not in the workspace (pre-existing, Q6).
`doc/fold.md`: the TODO is gone; it states the frame/cell split, the typing and run-time check
in short, points to this doc, and gives `sum` and `sumlast` as `fold(.., +, arr)`. TODO.md: Q9's
regression and with-loop folding under Phases; the Infrastructure entry now names only what
blocks `examples/matmul` (its `main.rs` passes `ImpArray<usize>` to `reshape`); `examples/blur`
builds. `ast-per-node.md`: a note at the top of its Design on the new `Fold`, and `blocks()`'s
sketch no longer names a fold body. `doc/architecture.md` names `Fold` only and is unchanged.
Deviations:
- `doc/fold.md`'s `farthest` example folds `ps` directly instead of `{ ps[iv] | [0] <= iv < [n] }`
  (a non-scalar comprehension body, which `CGC` rejects since Q9).
- `doc/glossary.md`'s **IR** entry no longer lists fold bodies among the nested blocks.

### F3
Files: `doc/fold.md`, `TODO.md`. Tests: 379 passed, 0 failed, 1 ignored; the `example`
package is not in the workspace (pre-existing, Q6). `doc/fold.md`: `sum`, `sumlast`, `frt` and
`farthest` end in the fold as the final expression; `arr :: T[e:frame,d:shp]` is called notation
(Q12); `sumlast` points to the TODO.md `ATP` segment-binding item; "Is some cases" fixed. All
four examples parse, and type with stub `add`/`gt`/`dist` overloads. TODO.md: the "`TI` folds"
item speaks of cells (`rules::fold_cells`) and quotes the signature in doc/fold.md.
Deviations: `frt`/`farthest` used a `point` type and a `?:` conditional, neither of which IMP
has: a point is now an `f64[2]` (`ps` an `f64[n,2]`), the conditional an `if`/`else`, and the
comparison calls a `dist` that the prose says is not shown.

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

### S1 2026-12-11

Verdict: pass (one small cleanup below)
Tests: scripts/test.sh gives 364 passed and 4 failed. All 4 failures were there before this step: `scp::tests::imp_files_parse::case_1`, `lower::tests::imp_files_lower_and_validate`, `tp::tests::imp_files_pass_atp` and `tc::type_infer::tests::stdlib_is_fully_typed_and_resolved`. They all fail on the stdlib's `fold(0i32, +, arr)`, which the Plan has S3/S4 fix. The `example` package is not in the workspace, also already known (Q6). The new test `arguments_without_a_var_prove_nothing_equal` passes.

What I checked: the `(Option<VarId>, &Type)` change is threaded through `bind`, `selectable`, `resolve`, `type_of_call` and `TI::call`/`infer`/`fold`. `match_param` already took `Option<VarId>`, so a `None` argument still records its pattern-variable bindings (with `origin: None`). That means `substitute`/`type_of_call` still see the accumulator's extents. Only proof by `Origin` is lost.

The step does not change behaviour. With the old trick (the fold's own `lhs` as the accumulator's VarId), a proof by `Origin` needed two occurrences on the same axes of that one argument. One placeholder parameter cannot record the same variable twice on the same axes, and by SSA `lhs` is never also a bound argument. So nothing could be proven equal through it before either, and the Done-when line "no other test changes" holds.

The new test would catch a regression. It checks `surely_matches` with `Some(v)` twice (control) and with `None` twice (`can_match` but not `surely_matches`). Mapping `None` to any shared id would fail it.

Findings (most severe first):
1. [severity: nit] imp_lang/src/common/symbol.rs:63-72: this file is changed but is not in S1's Files and not in the Implementation log. The change renames the interner test strings from unique names (`symbol_test_a`, ...) back to generic ones (`a`, `b`, `x`, ...). The interner is global and shared across tests, so the unique names isolated the test better. It is harmless now, but it is an unplanned, unlogged change. Fix: drop it from this feature's working tree, or log it if it was intentional (it may be the user's own edit).
2. [severity: nit] doc/design/fold-array.md, Implementation log S1: the logged deviation (`TypeInfer::infer` and `TypeInfer::fold` drop their `lhs` parameter) has no matching question. It follows directly from decision 4a, so accepting it is a formality, but under the rule every deviation needs user approval. Fix: add a one-line answered question, or note it under decision 4a.
3. [severity: nit] imp_lang/src/tc/type_infer.rs:237-242: the edited doc comment on `fold` is badly wrapped ("...through\n/// it. The accumulator starts as\n/// the neutral..."), because rustfmt does not rewrap comments. Fix: rewrap the paragraph by hand.

Resolution S1 (2026-12-11, with the user): 1. `symbol.rs` is the user's own edit, outside this feature. 2. Recorded as Q11. 3. Fixed: doc comment rewrapped.

### S2 2026-12-11

Verdict: pass. Two small items should be settled before check: the unrecorded deviation (finding 1) and the unplanned diffs (finding 2).
Tests: `scripts/test.sh` gives 365 passed, 4 failed. The 4 failures were there before this step: `imp_files_parse`, `imp_files_lower_and_validate`, `imp_files_pass_atp` and `stdlib_is_fully_typed_and_resolved` all fail on the stdlib's `fold(0i32, +, arr)`, and S3/S4 are planned to fix them. The `example` package not being in the workspace is also older (Q6). `fold_cells_splits_by_the_neutral_rank` passes. `rules.rs` passes rustfmt.

Findings (most severe first):
1. [docs] doc/design/fold-array.md, Implementation log S2: the log lists a deviation, the extra `show: impl Fn(&Type<VarId>) -> String` parameter of `fold_cells`, but no answered question covers it. The workflow says the user must approve deviations before check. There is also a design smell: the log says `CGC` "may pass anything", so callers get a parameter that only matters for error text. Fix: add a Q12 and have the user answer it. A cleaner option is to return the cell type in the error (for example an error variant carrying `ty` and `neutral`) and let `TI` format the message. Then the signature is the plan's `fold_cells(neutral, arr)`.
2. [nit] imp_lang/src/common/symbol.rs and stdlib/src/stdlib.imp: these have uncommitted changes that S2 does not plan for and that no log entry mentions. The test symbols are renamed back to `"a"`/`"x"`, and the `sel` overloads are swapped for the commented-out versions. They are probably the user's own edits in the working tree rather than the implementer's. Confirm this, so that check does not credit them to the feature.
3. [nit] imp_lang/src/tc/rules.rs, `fold_cells`: the walk repeats the `axes_of` logic, and it never proves a split through a shared segment shape variable. For example, with neutral `i32[2:s]` and array `i32[d:shp,2:s]`, both sides become `_` axes, so `proven` is false and the run-time check is emitted. This is conservative and sound, so it is fine for now. It could be a TODO.md line if it matters later.
4. [test] imp_lang/src/tc/rules.rs, the fold_cells test: the plan's 11 cases are all there. Two cheap cases are missing:
   - a scalar neutral against `Type::new_aud(I32)`, which should be proven with cell `i32`. This is the AUD path that `CGC` will rely on to skip the check.
   - the rank error against a constant-rank segment, for example `i32[_,_,_]` against `i32[2:s]`, which should give "rank 3, but ... only 2". This exercises the `min(k, ...)` count in the message.

Semantics I checked and found correct:
- Base-type error, and an unknown neutral rank giving `T[_:_]`, not proven.
- A segment is taken in part, and a variable-rank segment stops the walk with no false rank error.
- `dn = 0` against any array is proven.
- Extent error through `provably_differs`.
- `proven` needs equal non-`_` extents, and equality through the same pattern variable is sound, because `substitute` never lets a callee variable leak into the caller.
- The `//!` header line and the `///` docs on `Cells` and `fold_cells` match the code. The new code is all in imp_lang/src/tc/rules.rs.

Resolution S2 (2026-12-11, with the user): 1 and 4: fix step F1. 2. `symbol.rs`, `stdlib.imp` and `mandelbrot.imp` are the user's own edits, outside this feature. 3. TODO.md line, in F1.

### F1 2026-12-11

Verdict: pass
Tests: `scripts/test.sh` gives 365 passed and 4 failed. All 4 failures were there before this step: `imp_files_parse`, `imp_files_lower_and_validate`, `imp_files_pass_atp` and `stdlib_is_fully_typed_and_resolved` all fail on the stdlib's `fold(0i32, +, arr)`, which S3/S4 are planned to fix. The `example` package missing from the workspace is also older (Q6). `fold_cells_splits_by_the_neutral_rank` passes and the build has no warnings.

F1 does what it was asked to do:
- `fold_cells(neutral, arr)` now has the signature from Decision 5. The `show` parameter is gone, and the extent error returns `TypeError::CellsDiffer { cell, neutral }`.
- Both missing test cases from S2 check finding 4 are there and give the expected results:
  - A scalar neutral on `Type::new_aud(I32)` gives `i32`, proven. The walk breaks at `axes.len() == dn == 0` before it reaches the variable-rank segment.
  - `i32[_,_,_]` on `i32[2:s]` gives "rank 3, but the folded array only 2".
- The TODO.md line for finding 3 is added and reads correctly.
- The log lists one deviation, the panicking `CellsDiffer` variant. It is covered by the F1 step text ("the caller (TI) formats the message") and the S2 resolution, so no new question is needed.
- No other file is touched for F1. The changes in `symbol.rs`, `stdlib.imp` and `mandelbrot.imp` are the user's own edits, as the S2 resolution says.

Findings (most severe first):
1. [design] imp_lang/src/tc/rules.rs:84: `TypeError::at` panics on `CellsDiffer`. In S4, `TI` reports errors from `infer` through the generic `Err(e) => self.diags.push(e.at(*span))` (imp_lang/src/tc/type_infer.rs:310). If `TI::fold` passes a `fold_cells` error up without converting it, valid-but-wrong user input crashes the compiler instead of giving a diagnostic. This is sound for now because `fold_cells` has no caller yet. Fix: when S4 is implemented, `TI::fold` should match `CellsDiffer` right at the `fold_cells` call. Add an S4 TI test with neutral `i32[5]` on `i32[_,3]` (already in the plan) so the panic path is exercised.
2. [nit] imp_lang/src/tc/rules.rs:75: the file is not rustfmt-clean under the repo's rustfmt.toml. rustfmt wants the `CellsDiffer { cell: Type<VarId>, neutral: Type<VarId> }` variant split over several lines. `HEAD` was clean, so the format hook should have caught it. Fix: run rustfmt on the file.
3. [nit] doc/design/fold-array.md, Implementation log S2: the entry still describes the `show` deviation as current. F1's entry says it is gone, so this is acceptable as history. A "superseded by F1" note would keep the check stage from looking for a Q12.

Resolution F1 (2026-12-11): 2. Fixed: rustfmt run. 3. Fixed: S2 log entry marked superseded. 1. Carried to S4 (see S4 step).

### S3 2026-12-11

Verdict: pass
Tests: `scripts/test.sh` gives 371 passed and 2 failed. The failures are `lower::tests::imp_files_lower_and_validate` and `tc::type_infer::tests::stdlib_is_fully_typed_and_resolved`. Both stop on the planned interim `LOWER` diagnostic for the stdlib's `fold(0i32, +, arr)`, and S4 removes that diagnostic. Separately, the `example` package is not in the workspace (pre-existing, Q6). `imp_files_parse` and `imp_files_pass_atp` now pass, which matches the Plan.

Checked against the Plan:
- `ast::Fold.arr` is `Box<Expr>`, and the validator walks it with `validate_expr`.
- The parser takes any `<expr>`, and the BNF and the `parse.rs` header example are updated.
- The "must be a tensor comprehension" error test is removed.
- Show/parse round-trip cases and `operators_are_calls` cases are added for `fold(0i32, +, arr)` and `fold(0i32, +, f(x))`.
- The `LOWER` interim diagnostic and its test match Decision 12.

I ran `scripts/run.sh` to `SCP` on `total`, `stacked`, `fold(0i32, max, g(x) + x)` and `fold(zz, +, x)`. All four print correctly after `SCP`. At `LOWER`, each one that is not a comprehension gets the interim diagnostic, with the span on the array. No unplanned files changed for S3. The diffs in `prf.rs`, `symbol.rs`, `stdlib.imp` and `mandelbrot.imp` are not part of this feature.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:271-275: the interim early return skips lowering the neutral and the fold-function arguments. So `fold(zz, +, x)` reports only the interim message and hides "`zz` is not defined". The log names this deviation, and the code is gone in S4. No action is needed unless S4 slips.

### S4 2026-12-11

Verdict: pass. S4 meets its Done-when apart from one failing test that this step did not cause. Two process gaps should be closed before S5.

Tests: `scripts/test.sh` gives 373 passed, 1 failed. The failure is `stdlib_is_fully_typed_and_resolved`, and it is pre-existing: the uncommitted `stdlib/src/stdlib.imp` edit removed the scalar `sel` overloads, so it now fails with "no matching instance of `sel` for (usize[1], usize[1])", not on a fold. The `example` package is not in the workspace (pre-existing, Q6). So S4's Done-when "no failing unit test" and the plan's "the four stdlib tests pass" cannot be fully confirmed while that edit is in the tree.

What I checked by hand with `scripts/run.sh`:
- `fold(x, add, (x, x))` reports "the folded value is a tuple".
- `bad(i32[m,n])` with neutral `i32[5]` compiles, as the Design says it should.
- A scalar array folded with a neutral of unknown rank is boxed and its cells are passed as views to the wrapper (`k(i32[d:s] z, i32 a)`).
- Through `IR`, `visit`/`visit_mut`/`rebuild`/`clone`/`show`, `LOWER` and `DCR`, the fold no longer has a nested block, and every `Let` still has one `VarId` (SSA holds).

Findings (most severe first):

1. [design] `imp_lang/src/cg/codegen_c.rs` `fold` (and S5's plan to skip the check when `proven`): `proven` assumes that `ATP` binds pattern variables correctly, and it does not yet. `ATP` binds `sumlast`'s `n` as `@selVxA([1], @shapeA(arr))` for any rank (a known TODO.md `ATP` item).
   - On the Design's own example, `sumlast` on 2x2x3, `n` = 2 while the cells are `i32[3]`. The split counts as proven, so S5 will emit no check, and `add(i32[n], i32[n])` silently returns a wrong `i32[2]`.
   - Fix: decide before S5 whether to also check splits proven only through segment-adjacent extent variables, or record in TODO.md that this `ATP` bug now yields silently wrong fold results.

2. [docs/process] `doc/design/fold-array.md` Implementation log, S4: it lists deviations, but no question records them as answered (Q11 covers only S1). Two of them change the plan's tests:
   - The dynamic case `g(i32[d:s] z, i32[k,d:t] a)` replaces `i32[_:_] a`, because `ATP` rejects two unconstrained rank captures.
   - `sumlast` runs on 2x3x3 (`[6,6,6]`) instead of the Design's 2x2x3 `[4,4,4]`, so the run test no longer covers the example as written.

   Add a Q12 and get the user's answer.

3. [test] `imp_lang/src/cg/codegen_c.rs`, `fold_runs_over_the_cells`: the `sumlast` case was picked so that axis 1 and the last axis have the same extent. It therefore hides finding 1 instead of exposing it. Prefer a test that records the current wrong result, or one that fails until `ATP` is fixed and is marked `#[ignore]` with a pointer to TODO.md.

4. [nit] `imp_lang/src/cg/codegen_c.rs` `fold`: the comment "A rank-0 cell gets `NULL`" sits only on the view branch, which is right, but `r__da - r__dn` can still underflow on an unproven split until S5. This is documented in the plan, so it is fine to land as an interim state.

Everything else matches the plan:
- The `//!` headers of `TI`, `CGC`, `visit.rs` and `DCR` match the code. The `CGC` run-time-check sentence is deferred to S5, as the log says.
- All four `TI` messages are tested.
- `CellsDiffer` is turned into an `Invalid` diagnostic in `TI` before it is reported.
- The `LOWER` test shows the comprehension as its own `Let` before the fold.

The unrelated uncommitted edits (`prf.rs`, `symbol.rs`, `lexer.rs`, `stdlib.imp`, `examples/`) are not part of S4.

Resolution S4 (2026-12-11, with the user): 1. Q13: the check is always emitted (S5). 2. Q12. 3. Ignored 2x2x3 test in S5. 4. Fixed by S5. The stdlib failure was the user's own edit; the user has fixed it.

### S5 2026-12-11

Verdict: pass

Tests: `scripts/test.sh` ran 379 unit tests: 379 passed, 0 failed, 1 ignored. The ignored test is `sumlast_on_2x2x3`, and when I ran it with `--ignored` it fails (the check aborts), which is what Q12 and Q13 expect. The "package `example` not found" failure was already there before this step (Q6).

S5 matches Plan decision 8 and Q13. The check comes before the frame computation, so `da - dn` can no longer underflow. It also runs for an empty frame, and it tests `dn` before offsetting `shp`, so a boxed scalar's `NULL` shape is never offset. The message text matches the Plan exactly. `imp_eprint_shape` is in `HEADER`, the TODO.md sub-item is in place, and the ignored 2x2x3 test points to it. I wrote a well-typed case (`fn k(i32[d:s] z) -> i32[d:s] { fold(z, add, [1i32,2i32,3i32]) }`) and confirmed the check is emitted with a run-time `dn` and a static `da`.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs, `fold_split_that_fails_aborts_at_run_time`, case "fold_rank": the test plan asks for "an AUD array of rank 1 with a rank-2 neutral". This case instead calls `g(i32[d:s] z, i32[k,d:t] a)` with `z : [2,2]` and `a : [3]`. That binds the shared `d` to 2 through `z` but to 0 through `a`, so the call breaks `g`'s own signature. It only gets to the fold because nothing checks patterns at function entry, so the test depends on a missing check rather than on a split that fails in a valid program. A valid case exists: `fn k(i32[d:s] z) -> i32[d:s] { fold(z, add, [1i32, 2i32, 3i32]) }` with a rank-2 `z` (I checked that it compiles and emits the check with `_7__da = 1`). Fix: use a function like `k` for this case.
2. [docs/process] /home/jordy/Documents/imp-lang/doc/design/fold-array.md, Implementation log S5: the logged deviation "no check when the neutral is surely a scalar" has no answered question behind it, and Q13 says the check is "always emitted". The deviation is sound: with `dn = 0` the split can never fail and does not depend on ATP's bindings. Fix: add a short answered Q14, or a line under Q13, so the record matches the code. The header and `split_check` docs already describe the skip correctly.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs, the `///` doc on `fn fold`: it describes the loop and the cells but does not say that a split check runs first, or that it is skipped when the neutral is surely a scalar. Readers have to find `split_check` to learn this. Fix: add one sentence to the `fold` doc.

Nothing else is wrong. The S5 changes stay within the planned files (`codegen_c.rs` and `TODO.md`), and the `//!` header bullet matches the code.

Resolution S5 (2026-12-11, with the user): 1 and 3: fix step F2. 2. Q14.

### F2 2026-12-11

Verdict: pass
Tests: scripts/test.sh reports 379 unit tests passed, 0 failed, 1 ignored (`sumlast_on_2x2x3`, ignored on purpose per Q12/Q13). The `example` package is not in the workspace. That failure was already there before this step (Q6) and is not part of it.

F2 does what its plan item asks:
- In `fold_split_that_fails_aborts_at_run_time` (/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs:1415), the "fold_rank" case now calls `k(i32[d:s] z) -> i32[d:s] { fold(z, add, [1i32, 2i32, 3i32]) }` with a rank-2 `z`. That is a valid call. The split cannot be proven statically (rank `d` is unknown), so the run-time check aborts with the exact expected stderr. The test compares stderr exactly, so it would fail if the check broke.
- The `///` doc on `fn fold` (codegen_c.rs:608-615) now says the split check runs first and is skipped when the neutral is surely a scalar (Q14). This matches the code (`if neutral_ty.rank() != Some(0)`) and the `//!` header bullet at lines 57-65.
- No other test changed, and no unplanned files changed for this step. The log lists no deviations, and the dropped unused `s3` prelude variable is just cleanup.

Findings:
1. [severity: test] codegen_c.rs:1436-1441: the S5 test plan asked for "an AUD array of rank 1 with a rank-2 neutral". The old `g` case had a statically unknown array rank (`i32[k,d:t]`), which covered the `arr.dim` (`r__da` read at run time) branch of the failing check. The new `k` case has an array of known rank 1 and an unknown-rank neutral, so no abort test reads `arr.dim` at run time any more. Suggested fix: add a valid case like `fn h(i32[d:s] z, i32[e:t] a) -> i32[d:s] { fold(z, add, a) }` with a rank-2 `z` and a rank-1 `a`. This only matters if it is a legal signature under ATP (Q12 says ATP rejects two unconstrained rank captures), so it may need a TODO instead. This is minor and does not block F2.

Resolution F2 (2026-12-11, with the user): 1. Skipped by the user (ATP rejects the suggested `h`; a valid single-capture variant exists but is not added).

### S6 2026-12-11

Verdict: pass. I found only documentation nits.
Tests: `scripts/test.sh` gives 379 unit tests passed, 0 failed. The `example` step fails with "package `example` not found in workspace". That failure is pre-existing (Q6) and has nothing to do with S6.

What I verified:
- **doc/fold.md:** the TODO is gone. The frame/cell split, the typing, the run-time check and the link to the design doc are all there. I ran `sum` and `sumlast` through `scripts/run.sh … TI` with local `add` overloads, after removing `return`. They type as the doc says: `sumlast` gives `_11: i32[n] = fold(_10, add@1(_, _), arr)`.
- **TODO.md:** Q9's regression, with-loop folding and the narrowed Infrastructure entry are all present. I built both examples with a scratch target dir. `examples/blur` builds. `examples/matmul` fails only on `ImpArray<usize>` vs `ImpArray<f64>` at `main.rs:13-14`, which is what the new entry says.
- **doc/design/ast-per-node.md:** the note matches the code and the `blocks()` sketch is updated. `doc/architecture.md` only lists `Fold` by name, so leaving it unchanged is correct.
- **No stale references:** no doc outside the historical ast-refactor.md log still describes a fold's selection or body.

Findings (most severe first):
1. [docs] `/home/jordy/Documents/imp-lang/doc/fold.md:27,34` (and the `frt`/`farthest` example below them): the rewritten examples use `return fold(...);`. That is not valid IMP: the parser stops with "expected RBrace, found Fold", and with the semicolon still there, "found Semicolon". The `return` was already there before this change, but S6 rewrote these exact lines and its "Done when" is "the docs match the code". Fix: write `fn sum(i32[d:shp] arr) -> i32 { fold(0i32, +, arr) }`, and do the same in `sumlast`, `frt` and `farthest`.
2. [docs] Implementation log, S6 "Deviations": two deviations have no matching answered question.
   - `doc/glossary.md`'s IR entry was edited, but the glossary is not in S6's file list.
   - The `farthest` example was rewritten.
   Both are harmless and follow from the design. Per the workflow they should still be recorded as a question, or folded into an existing answer such as Q9 for `farthest`.
3. [nit] `/home/jordy/Documents/imp-lang/doc/fold.md:16`: `arr :: T[e:frame,d:shp]` has two variable-rank segments. `ATP` rejects that pattern (Q12), so it reads like a valid type pattern but is only notation. Fix: say it is notation, or write `T[_:_]` with the split described in prose.
4. [nit] `/home/jordy/Documents/imp-lang/doc/fold.md`: the `sumlast` example aborts at run time today for arrays of rank above 2: this is the ATP segment-binding bug, and the ignored test `sumlast_on_2x2x3` covers it. A one-line pointer to the TODO.md item would stop readers from treating the example as working. The typo "Is some cases" (line 40) was already there.

Resolution S6 (2026-12-11, with the user): 2. Q15. 1, 3 and 4: fix step F3.

### F3 2026-12-11

Not reviewed: the checker was stopped by the user before it reported. F3's logged deviation (`frt`/`farthest` rewritten with `f64[2]` points, `if`/`else` and a `dist` helper) is not yet approved by the user.
