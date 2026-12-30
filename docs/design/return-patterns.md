# return-patterns

**Stage:** done
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

A return type must name every extent and segment of the result: wildcards are rejected, and every
variable in a return type must be defined by the arguments or by a `let` at the top level of the
function body. The body may not redefine such a name, so it means the same thing in the signature and
in the body. A return type then always says where the result's shape comes from. The definition must
exist, but it is not compared with the result yet. When the rank of the body's type is unknown, constants
and a known rank in the return type are now trusted instead of rejected, so a wrong one is undefined behaviour.

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] Is a body variable's definition compared with the result's shape, or must it only
  exist? (asked in: design) → "Not checked yet, that can come later."
- Q2 [answered] Which body variables may a return type name? (asked in: design) → "Only the input
  arguments and top-level lets count."
- Q3 [answered] What if a top-level `let` reuses the name of an argument or pattern variable?
  (asked in: design) → "Shadowing is only allowed in deeper scopes; the function arguments and the
  function body count as the same scope." Dropped again in Q8.
- Q4 [answered] What does a caller see for a body variable? (asked in: design) → `_`, as for
  return-only variables today (proposed; the user did not object).
- Q5 [answered] Is it a problem that a result of unknown shape has to be named first
  (`let r = g(a); let d = @dimA(r); ...`)? (asked in: design) → "Let me know if a lot of examples
  suffer", but "type patterns in let expressions (when we enable them again later) should resolve
  this." Measured: only `seed_arr` in the examples would, and Q9 solves it. The
  rest are compiler tests.
- Q6 [answered] Do results the compiler cannot prove need a stronger proof? (asked in: design) →
  "We don't need to prove anything yet, that can come later." See Q9.
- Q7 [answered] Are the planned `.` and `*` wildcards banned in return types too? (asked in:
  design) → "The planned . and * wildcards were dropped."
- Q8 [answered] Does the same-scope shadowing ban cover every top-level `let`, or only names used in
  the return type? A full ban rejects indexed `let` (`let a[0] = 1;` rebinds `a`) and functions in
  6 of the 12 examples. (asked in: design) → "Let's drop the ban for now; return types can later
  just assume the last definition and it saves us extra work now." Replaced by Q18.
- Q9 [answered] How is `seed_arr` in the xoshiro example written? `u64[d:shp,4]` is rejected as
  unproven. (asked in: design) → "Trust what isn't contradicted. This is a problem in the type
  checker and can be resolved later." Claude had recommended naming the result's shape in the body,
  because a wrong constant is now undefined behaviour in callers and no longer a compile error.
- Q10 [answered] Must a body variable have a type that fits its use (`usize`, and a scalar or a vector),
  as an argument must? (asked in: design) → Yes, reject clear misuse.
- Q11 [answered] Does Q9 also accept constants when the body's rank is known, such as an `i32[n]`
  body declared `i32[5]`? (asked in: design) → No: "we should still disallow clearly wrong cases,
  like i32[n] to i32[5], but again: we need a better type system in future to truly solve this."
- Q12 [answered] Is **body variable** the term for a top-level `let` named in a return type? (asked
  in: design) → "body variable is fine."
- Q13 [answered] (design review, finding 1) When the body's rank is unknown, is a constant trusted only
  where the body shows `_` or `_:_`, so that a named extent or segment is still an error?
  (asked in: design) → Yes, only where the body shows `_` or `_:_`.
- Q14 [answered] (design review, finding 2) May a body of unknown rank be declared a scalar? If it is
  wrong, the function itself reads out of bounds. (asked in: design) → No, scalars must be proven.
- Q15 [answered] (design review, finding 5) Is `o` in `let o = n;` a body variable, or another name for
  the argument `n`? (asked in: design) → A body variable. Replaced by Q20.
- Q16 [answered] How does the flat form record a body variable: as an annotation on the variable, with `_`
  in `Fundef::ret` (proposed), or by its `VarId` in `Fundef::ret`? (asked in: refine) → "VarId in `ret`."
- Q17 [answered] Are wildcards and undefined names rejected in `typepattern::validate` (proposed), or
  undefined names in `lower`, with the other undefined names? (asked in: refine) → In
  `typepattern::validate`. For undefined names replaced by Q24.
- Q18 [answered] `fn f(i32[d:s] a) -> i32[d:s] { let d = @dimA(a); a }` gives `s` two ranks, the argument's
  `d` and the body's `d`. Is it an error? (asked in: refine) → "I think I'll go back on a choice we made
  previously: perhaps we should disallow shadowing on arguments and return types. In the example, that means
  d, s, and a may not be shadowed in the function body (in deeper nested blocks that is okay). If a return
  type defines a new `o`, then that `o` may only be defined once in the body as well (but again potentially
  also in a nested block)." Replaces Q8, so rules 2 and 3 of the Design change.
- Q19 [answered] Does the ban of Q18 cover every argument, or only names that occur in a type pattern of the
  signature (`d`, `s`, a `usize n` used in `i32[n]`)? Measured on the examples and the golden tests: no
  function rebinds a pattern variable, or defines a return type's variable twice. 7 functions in 4 examples
  (nbody, pathfinding, potts, xoshiro) rebind an argument that no type names, such as
  `let x = x + ...;`. A ban on every argument also rejects `let a[0] = 1;` on an argument, the
  in-place update that the tutorial teaches (docs/tutorial/operators.md). Claude recommends only the
  names in type patterns. (asked in: refine) → Only the names used in type patterns, the return type's included.
- Q20 [answered] Does Q15 still hold: is `o` in `let o = n;` a body variable that a caller sees as `_`? With Q16,
  `o` and the argument `n` are the same `VarId`, so the natural result is that `o` is another name for `n`:
  a caller sees `n`'s value, and a body that contradicts `n` is an error. Keeping Q15 needs an extra marker in
  the flat form. Claude recommends treating it as another name for `n`. (asked in: refine) → Another name for `n`.
- Q21 [answered] Does an indexed `let s[0] = 1;` count as a second definition of a body variable `s`, and so
  as an error under Q18? It is `let s = set([0], s, 1);`, and rule 2 already calls it a definition. The way out is
  to build the vector under another name and end with `let s = t;`. Claude recommends yes. (asked in: design) → Yes, an error.
- Q22 [answered] (second design review, finding 1) Does rule 5 also trust a rank that is fixed by names only: may an
  `i32[_:_]` body be declared `i32[n]`, `i32[o]` or `i32[2:s]`, as it may be declared `i32[5]`? Claude
  recommends yes. (asked in: design) → Yes, trust it.
- Q23 [answered] (second design review, finding 2) Are the rules on how a signature is written, such as "a shape
  variable has one rank", applied after copies are replaced by what they copy? With `i32[d:s] a, i32[e:t] b`
  and `let p = d; let q = t;`, the return type `i32[p:q]` means `i32[d:t]`, which is an error when written
  directly. Claude recommends yes. (asked in: design) → Yes, resolve copies first.
- Q24 [answered] Where are copies resolved for the signature rules of Q23: by an extra walk in
  `typepattern::validate`, or by checking the return type after `lower`? (asked in: refine) → "Does it make
  sense to do Lower before TypePattern? That might help." Claude recommended it: names are resolved once, and later
  type patterns in `let`s need it too. Confirmed, including that `lower` then reports undefined names in return
  types and rebinding of signature names.
- Q25 [answered] May `optimise::dead_code_removal` remove the `let` of a body variable that only the return type uses?
  Claude recommended yes: keeping it means that in `let r = g(a); let d = @dimA(r); r` the call is no
  longer a tail call. (asked in: refine) → "Keep it, and keep the let alive", also after hearing that cost.
- Q26 [answered] (plan review, finding 5) Is a copy of an argument whose rank is unknown, such as `let t = x;` with
  `usize[_:_] x` and `-> i32[d:t]`, rejected like the argument itself, or accepted by rule 4? Claude recommends
  rejecting it. (asked in: refine) → "Yes, reject the copy."
- Q27 [answered] The rewriting rules of S6 and S7 do not cover a computed shape that constants or parameters can write
  (`usize[n,3]`), nor a test where naming an extent adds an allocation it counts (`arrays_are_counted`). → Allow both:
  rules 1 to 3 and S7's "Done when" are amended. In `cell_shape_aborts` the promise must be true, fixed in F2.
  Hints for S7: `one_branch` in `refcount/{insertion,consuming_uses}.imp` returns `n` or 1 elements, so use
  `-> i32[o]` with `let o = if c { n } else { 1 };`; `shape_in_cell` in `insertion.imp` becomes `i32[2,d:shp]`;
  dry-run and clone cases need `_:_` in their callers, so they use rule 2. (decided by fixer, asked in: implement)
  Approved by the user on 2026-12-30, together with the deviations logged under S7.
- Q28 [answered] (check of the whole feature, finding 3) Are the deviations logged under F2, S8, S10, F3, S11 and S12
  approved? Claude recommended yes: they are harmless. (asked in: check) → "Yes, approve the deviations."

## Design

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

### Rules

1. A return type contains no `_`: not as an extent (`i32[_]`), nor as the rank or the shape of a
   segment (`i32[_:_]`, `i32[d:_]`, `i32[_>0:s]`). This holds for every element of a tuple return
   type. Wildcards stay allowed in argument types and annotations.
2. Every variable in a return type is defined in the **function scope**, which is the arguments and the top
   level of the body together. It is an argument, a pattern variable of an argument, or a **body
   variable**: a name bound by a `let` at the top level of the body. A name bound by a tuple pattern
   counts. A name bound inside an `if` branch, a comprehension or a closure does not. One exception:
   a **copy** of an argument or a pattern variable, `let o = n;`, is not a body variable but
   another name for `n` (see Semantics).
3. A name that occurs in a type pattern of the signature, in an argument type or in a return type, has
   exactly **one definition** in the function scope (Q18, Q19). So a top-level `let` may not rebind a
   pattern variable, or an argument that a type pattern names, and a body variable is bound by one
   top-level `let` only. An indexed `let s[0] = 1;` rebinds `s`, so it is an error for such a name too (Q21).
   Deeper scopes may shadow any name, and the body may still rebind every other name, such as an
   argument that no type pattern names.
4. A body variable or a copy must fit its use, as an argument must: `usize`, a scalar as an extent or a rank,
   and a vector as a shape. For a body variable, only clear misuse is an error: one
   whose rank is unknown is accepted. A copy is checked like the argument or pattern variable it copies, so a
   copy of an argument `usize[_:_] x` is an error as a shape, as `x` itself is (Q26). The length of a shape
   vector is not compared with the segment's rank.
5. When the body's type has a **known rank**, the return type is checked as today: constants must be
   proven, and arguments and their pattern variables must not be contradicted. When its rank is
   **unknown** (it has a segment of unknown rank, such as `u64[_:_]`), a constant is also trusted
   where the body's type shows `_` or `_:_`, and so is a known rank, also when only names fix it, as in
   `i32[n]` or `i32[2:s]` (Q22). It is an error where the body's type shows another
   constant, a named extent or a named segment, or cannot have the declared rank (Q13).
   A scalar return type must always be proven (Q14), and the base type must always agree.
   This holds for each element of a tuple return type separately.
   Annotations do not change: they must be proven.

Scalars (`i32`) and constant extents (`i32[2,3]`) name nothing, so they are unaffected.
**Return-only variables** no longer exist. This replaces Q6 of
[atp-segments](atp-segments.md), which allowed them and `_:_` in return types.

### Semantics

A body variable in a return type is a promise by the author, like the rest of a return type.
Nothing compares it with the result (Q1), so this is accepted, and wrong:

```imp
fn f(usize n) -> usize[o] { let o = 3; [i : [i] < [n]] }
```

Constants are trusted too when the body's rank is unknown (rule 5): a `u64[_:_]` body may be declared
`u64[d:shp,4]`. Before this change that was a compile error. With a known rank it still is: an
`i32[n]` or `i32[_]` body cannot be declared `i32[5]`. The caller uses the declared type as shape
knowledge, so a wrong return type is undefined behaviour. Proving more return types needs a better
type system, which is future work (Q11).

Body variables are never compared with the body's type, also not when one is repeated: `i32[o,o]`
is accepted for a 2x3 result. A bound on a body variable, such as `i32[d>0:s]` with
`let d = @dimA(r);`, is a promise that callers use. It is an error only when the body's type shows a
smaller rank, as today.

A copy is another name for what it copies (Q20). A copy is a `let` whose right-hand side is only a
name. After `let o = n;`, directly or through other copies, a return type with `o` means the same as one
with `n`, where `n` is the variable that the name refers to at that `let`. If that is an argument or a
pattern variable, a caller sees its value, and a body that contradicts it is an error. If it is
another top-level `let`, `o` is a body variable. So for an argument `usize n`, `o` is the argument in
`let o = n; let n = n + 1;`, and a body variable in `let n = n + 1; let o = n;`. Any other expression, also
`n + 0`, makes a body variable.

The rules on how a signature is written, such as "a shape variable has one rank", apply after copies are
replaced by what they copy (Q23). For arguments `i32[d:s] a, i32[e:t] b` and a body with
`let p = d; let q = t;`, the return type `i32[p:q]` means `i32[d:t]` and is an error, because `t` has rank
`e`. And `i32[p:s]` means `i32[d:s]`, so it is accepted.

A caller sees a body variable as unknown (Q4). Only the variable itself is erased: ranks that come
from arguments, constant ranks and bounds stay. For an `i32[m,n]` argument, a call to `transpose`
(`-> i32[d:shp_t]`) has type `i32[_,_]`, and a call to a function returning `i32[e>0:q]` has type
`i32[_>0:_]` when `e` and `q` are body variables. Dispatch, the host interface and the
performance model do not change.

A body variable that only the return type uses is still used: it must not cause an unused-variable
complaint, and its computation is kept (Q25). This has a small cost at run time. In `wrap` below, `g(a)` is
not a tail call in the generated code, because `d` and `s` are computed after it.

Rules that compare the variables of a signature stay, such as "a variable is not both a number and a
shape" and "a shape variable has one rank". By rule 3 a name in the signature stands for one variable, so
once copies are replaced, these rules can go by name, for body variables too.

### Examples

Accepted:

```imp
fn cat(usize[n] a, usize[m] b) -> usize[o] {
    let o = n + m;
    [@selVxA([i], a)   : [0] <= [i] < [n];
     @selVxA([i-n], b) : [n] <= [i] < [o]]
}

fn transpose(i32[d:shp] arr) -> i32[d:shp_t] {
    let shp_t = reverse(shp);
    [@selVxA(reverse(iv), arr) : iv < shp_t]
}

fn seed_arr(usize[d] shp, u64[4] state) -> u64[d:shp,4] {   // trusted: the body is `u64[_:_]`
    [advance(state, to_row_major(iv, shp)) : iv < shp]
}

fn last(usize n) -> usize[o] {
    let o = n + 1;
    [i : [i] < [o]]
}

fn copy(usize n) -> usize[o] {      // `o` is another name for `n`: `copy(5)` is `usize[5]`
    let o = n;
    [i : [i] < [n]]
}

fn same(i32[d:s] a) -> i32[e:s] {   // `e` is another name for `d`: this is `i32[d:s]`
    let e = d;
    a
}

fn deeper(bool p, i32[n] a) -> i32[n] {     // a deeper scope may shadow `n`
    if p { let n = 1i32; let a[0] = n; a } else { a }
}

fn step(f64 x, f64[n] v) -> f64[n] {        // no type pattern names `x` or `v`
    let x = x + 1.0f64;
    let v[0] = x;
    v
}

fn wrap(i32[_:_] a) -> i32[d:s] {   // the shape of the result is not known up front
    let r = g(a);
    let d = @dimA(r);
    let s = @shapeA(r);
    r
}
```

Rejected:

```imp
fn a(i32[_] x) -> i32[_] { x }                            // wildcard: write `i32[n] x`, `i32[n]`
fn b(usize n) -> usize[o] { [i : [i] < [n]] }             // `o` is not defined
fn c(bool p) -> i32[k] { if p { let k = 1; [1i32] } else { [2i32] } }   // `k` is in a deeper scope
fn d(i32[n] x) -> i32[o] { let o = 1.5; x }               // `o` is not `usize`
fn e(usize[2] x) -> usize[x] { let y = x; y }             // `x` is a vector, used as an extent
fn f(i32[2] x) -> i32[3] { x }                            // `i32[3]` is not proven
fn g(i32[n] x) -> i32[5] { x }                            // the rank is known, `n` = 5 is not proven
fn h(usize n) -> usize[n] { let n = n + 1; [i : [i] < [n]] }      // `n` is rebound
fn i(i32[n] x) -> i32 { let n = 3; 1i32 }                 // `n` is rebound: argument types count too
fn j(i32[d:s] a) -> i32[d:s] { let d = @dimA(a); a }      // `d` is rebound, also to the same value
fn k(i32 x) -> i32[o] { let o = 1; let o = 2; [x, x] }    // `o` has two definitions
fn l(i32[2:t] a) -> usize[2:s] {                          // the indexed `let` defines `s` again
    let s = @shapeA(a);
    let s[0] = 1;
    [0 : iv < s]
}
fn m(usize n, i32[m] b) -> i32[o] { let o = n; b }        // `o` is `n`, and `i32[m]` contradicts it
fn o(i32 x) -> i32[o] { let o = x; [1i32] }               // `o` is `x`, which is not `usize`
fn p(i32[n] x) -> (i32[n], i32[5]) { (x, x) }             // the second element is not proven
fn q(i32[d:s] a, i32[e:t] b) -> i32[p:q] { let p = d; let q = t; b }    // `i32[d:t]`: `t` has rank `e`
```

By the type of the body, when its rank is unknown (`n`, `d` and `shp` come from the arguments):

| Body's type | Return type | Result |
|---|---|---|
| `i32[_:_]` | `i32[d:shp,4]`, `i32[5]` | accepted, trusted |
| `i32[_:_]` | `i32[n]`, `i32[2:s]`, `i32[o]` with a body variable `o` | accepted, the rank is trusted |
| `i32[_>1:_]` | `i32[5]` | error: the rank is at least 2 |
| `i32[2,d:shp]` | `i32[3,d:shp]` | error: another constant |
| `i32[n,d:shp]` | `i32[5,d:shp]` | error: a named extent |
| `i32[d:shp]` | `i32[5]`, `i32[n]` | error: a named segment |
| `i32[_>0:_]` | `i32` | error: the rank is at least 1 |
| `i32[_:_]` | `i32` | error: a scalar must be proven |

### Effect on existing code

- Wildcards in the examples: `path` becomes `usize[n]` and `init_cells` becomes `usize[n,n]`, both
  with an existing `let`. `draw_cells` becomes `u32[h,w]` with two new `let`s. These rewrites
  compile today. `seed_arr` becomes
  `u64[d:shp,4]`, which needs rule 5.
- The stdlib's `cat` needs `let o = n + m;`. The examples' copies already have it.
- About 80 functions in the compiler tests use a wildcard or an undefined name in the return type.
  Most only need the argument's wildcard to be named. Tests that need a result type unknown to the
  caller keep that by using body variables.
- Tests that expect "cannot prove the return type" change: those programs are now accepted when
  the body's rank is unknown and its type does not contradict the return type.
- Rule 3 rejects accepted code, such as `fn f(usize n) -> usize[n] { let n = n + 1; ... }`. No example or
  golden test rebinds a pattern variable or defines a return type's variable twice. The 7 example
  functions that rebind an argument, and the tutorial's `let a[0] = ...;` on an argument, stay legal,
  because no type pattern names those arguments.
- The tutorial's "Function bodies" says that a later `let` shadows an earlier one. It gets the exception of
  rule 3.
- Two TODO.md items change: the repeated return-only variable, and the comprehension result of
  unknown rank, which rule 5 solves in part.
- TODO.md gets an item for proving constants in return types again. The tutorial's "Return types"
  section and the glossary's "return-only variable" are rewritten.

### Alternatives

- **Compare body variables with the result now.** Deferred by the user (Q1).
- **Ban all shadowing in the function scope.** Rejected (Q8, Q19): it rejects indexed `let` on an
  argument and functions in several examples.
- **The last definition counts.** Chosen in Q8, replaced in Q18: one name then stands for two variables
  in one signature, and `i32[d:s] a -> i32[d:s]` with a body `let d` gives `s` two ranks.
- **A copy is a separate body variable.** Chosen in Q15, replaced in Q20: a caller learns less, and the
  flat form needs an extra marker.
- **Compare only names in the signature rules, not what they copy.** Rejected (Q23): a copy would not
  always mean what it copies.
- **Trust constants for a body of known rank too.** Rejected (Q11): it accepts clearly wrong types.
- **Trust unproven scalars.** Rejected (Q14): the generated code would read out of bounds when the
  result is empty.
- **Keep the proof of constants everywhere, and name the result's shape in `seed_arr`.** Rejected by the user
  (Q9).
- **Keep return-only variables, ban only `_`.** Rejected: `o` without a definition says no more
  than `_`.

## Plan

<!-- Stage: refine. Compiler-level: AST node and invariant changes, new or changed phases (position in
     the pipeline, input and output invariants), which visit_*/rebuild_* methods change, drafts of
     the `//!` headers, test plan, and implementation steps small enough to review one by one.
     Every step compiles and passes tests on its own. Format each step as "- " followed by:

### Steps

  [ ] S1: <title>. Files: <paths>. Done when: <observable result>.
-->

### Decisions

- **D1. `lower` runs before `typepattern`** (Q24). The pipeline becomes `parse`, `lower`,
  `typepattern::validate`, `typepattern::analyse`, `typecheck::...`, and both `typepattern` passes work on
  `Program<Untyped>`. Names, copies and shadowing are then resolved once, in `lower`, and the signature
  rules compare `VarId`s. So `i32[p:q]` with `let p = d; let q = t;` is `i32[d:t]` without extra code
  (Q23). `ParseFundef::shape_prelude` disappears, and the parse form lives only between `parse` and
  `lower`.
- **D2. `Fundef::ret` holds the `VarId` of a body variable** (Q16). `lower` resolves `ret` after the body, in
  the outermost scope (`self.env[0]`), which the arguments, the pattern variables and the body's top level
  share. By rule 3 a name there has one definition, so no order matters. A copy resolves to what it
  copies, because a `let` of a name binds the `VarId`. Body variables are **not** in `pattern_vars`, so
  the types of the body never name them, and nothing compares them (Q1).
  A parameter that `ret` reaches only through a copy (`fn copy(usize n) -> usize[o] { let o = n; .. }`) is
  added to `pattern_vars` under its own name after the body, so that `[i : [i] < [n]]` has type `usize[n]`.
- **D3. Callers need no change.** `rules::substitute_type` gives a `VarId` without a parameter occurrence
  `_`, an unknown rank (its bound kept) or an unknown shape. That is what Q4 asks for.
- **D4. Rule 3 and undefined names are errors of `lower`** (Q24). After SSA a rebinding is no longer
  visible, and `lower` already reports undefined names. `Lower` gets
  `signature: HashSet<Ustr>`, the names written in the parameter types and the return type (today's local
  `named`). `bind_pattern` reports a name when the scope is the outermost one, the name is in `signature`
  and it is already bound there. New errors:
  - `Redefined(Ustr)`, at the binder (`ParseBinder::span`): "`n` has two definitions: a name in a type
    pattern of the signature can only be redefined in a nested block". A name that is already reported as
    `DuplicatePatternName` does not get this error too.
  - An undefined name in `ret` is the existing `Undefined`, at `ret_span`, once per name. To keep errors
    in source order, `lower` remembers `errors.len()` before the body and inserts these there.
- **D5. `VarKind::PatternVar` means "not defined yet".** `lower` creates such a variable for every pattern variable
  that is not a parameter, in order of occurrence, with the parameter's span. In
  `pattern_vars` they come first, then the named parameters, then parameters reached only through a copy (today they
  are in derivation order). It has no `Let`, and the
  validator accepts that: a `PatternVar` is in scope in the whole fundef, and a `Let` that defines one breaks
  `defined at most once`. `typepattern::analyse` makes each one a `Local` when it defines or replaces it (D6), and
  asserts at its end that no `PatternVar` is left. So from its output on, today's strict rules hold for every
  variable, in every invariant, and a use of a replaced variable that was missed breaks `use in scope`
  right after `typepattern::analyse`. Alternative: a fourth invariant. Rejected, because the kind says the same.
  Merging the two `typepattern` passes does not close the gap, because the output of `lower` is validated too.
- **D6. `typepattern::analyse` emits flat `Let`s** at the start of the body: `Prelude`'s methods return a `VarId` and push
  `Let`s of fresh `Local` temporaries. A measure equal to an earlier variable's has no `Let`, because the flat form
  has no copies. In `fn u(usize[k] v, i32[d:v, m] a)`, `d` equals `k`, and today's prelude has
  `let d = k;`, which `lower` turns into one `VarId`. Now `analyse` replaces `d` by `k`. In the body this is a
  `VisitMut` that overrides only `visit_use_mut`. The parameter types, `ret`, `pattern_vars` and the
  annotations' variables are rewritten by hand, and since `each_fundef_mut` lends those as `&`,
  `analyse` loops over `p.fundefs` itself. The unused `d` becomes a `Local` of type `usize`, because
  `typecheck::resolve_dispatch` needs a type for every variable. Alternative: compute `d` in its own `Let`.
  Rejected, because the compiler then no longer knows that `d` is `k`, and rejects
  `fn f(usize[k] v, i32[d:v, m] a) -> usize[d] { v }`, which it accepts today.
- **D7. `typepattern::validate` checks the rest of rule 1, and all signature rules.** It reports wildcards in `ret`:
  "the return type `i32[_]` contains a wildcard: name every extent and segment", once per fundef, at
  `ret_span`. The existing checks keep their logic with `VarId` as the key, and print the variable's name. A
  copy of a parameter is that parameter, so `let o = x;` with an `i32 x` and `-> i32[o]` is "parameter
  `x` is used as an extent but is not `usize`". This also
  holds for a parameter of unknown rank: a copy of `usize[_:_] x` used as a shape is an error (Q26).
- **D8. Rule 4 for body variables is checked in `typecheck::type_infer`**, after the body: for each `VarId` in `ret`
  that is not in `pattern_vars`, once per variable, `rules::body_var_misuse(ty: &ValueType, used: Use) ->
  Option<Misuse>`. A tuple never fits. An extent or a rank does not fit when
  `is_scalar() == Some(false)`, and a shape when the rank is known and not 1, or the minimum rank is above
  1. Then the base type must be `usize`. The rank test for a shape is the one in `check_bound`: extract
  it. A variable of type `TypeState::Error` is skipped. The message, at `ret_span`, is "body variable
  `o` is used as an extent but is not `usize`". `Misuse` moves from `typepattern/validate.rs` to
  `common/derivation.rs`, next to `Use`, and `pattern_uses` moves with it, generic over the name.
- **D9. `check_return` compares `ret` with body variables erased** (`filter_map_vars`, keeping only `pattern_vars`),
  because `contradicts` would report `o` against `n`. Messages show body variables by name. A copy is shown
  as what it copies, because a variable keeps its first name: for `let o = n;` and `-> i32[o]` the message says
  `i32[n]`, at source that says `i32[o]`. This is a limitation, also of the messages in D7 and D8.
- **D10. Rule 5 lives in `rules.rs`.** `check_return` proves a pair `(b, r)` in one of two ways:
  - `b` has a known rank, or `r` has rank 0: `satisfies(b, erased r)`, as today. A scalar is thus still
    proven, which `codegen::llvm` needs to unbox the result.
  - otherwise: equal base types and `rules::may_have_rank(b, r)`.

  A failure gives "cannot prove the return type". Then `contradicts(b, r)` runs in both cases and gives
  "contradicts the return type".

  `may_have_rank(ty, ret)`, for a `ty` of unknown rank. A segment of variable rank is *named* when its
  rank or its shape has a name (`d:s`, `d:_`, `_:s`), and anonymous otherwise (`_:_`, `_>0:_`):
  - `ret` has a known rank `k`: true when `ty` has no named segment and its minimum rank is at most `k`.
  - `ret` has an unknown rank: true when `ty` has an anonymous segment, or its minimum rank is at least
    that of `ret` without its bounds (what `satisfies` checks today).

  `contradicts` also compares constants. In `compare`, an axis of `ret` that is a constant differs
  from another constant, a named extent, an axis of a named segment `2:s`, and a named segment of
  variable rank. It is the same as `_` and as an equal constant, and unknown against an anonymous
  segment. When the comparison from both ends has stopped and a constant of `ret` is left over, the unmatched
  part of `ty` must contain an anonymous segment, a `_` or that constant, else `contradicts` is true: a body
  `i32[d:s,n,e:t]` cannot be declared `i32[p:q,4,r:u]`. Everything accepted today stays accepted.
- **D11. A body variable stays defined to the end** (Q25). `FundefMut::signature_vars(&self) -> VarMap<bool>` gives the
  variables of `pattern_vars` and `ret`, whose `Let`s no pass may delete. `optimise::dead_code_removal` keeps
  them, and so does `optimise::constant_fold`, which today deletes the `Let` of a projection of a known tuple: with
  `let (d, s) = (@dimA(r), @shapeA(r));` both would go. It keeps such a `Let` and does not substitute its
  variable. So in every invariant the validator can require that a `VarId` in `ret` is in `pattern_vars`, or is
  a `VarKind::Local` in scope at the end of the body's top level. Cost: in `let r = g(a);
  let d = @dimA(r); let s = @shapeA(r); r`, the call to `g` is no longer a tail call in the generated code, and the shape vector is built.
- **D12. Order of the steps.** Accept more first (S1 to S4, of which S3 is a refactor), then rewrite existing code while undefined names and
  wildcards are still legal (S5 to S7), then move `lower` (S8 to S10), and reject last (S11). The move comes
  after S7 because `lower` erases undefined names in `ret`, so the golden cases of `typepattern::validate` that use
  them must have body variables first. Until S10 the signature rules go by name and do not see through copies.

No change to the traversal traits, the runtime, the FFI wrapper or the `Inv` slots.

### Header changes

`lower`: **Runs** "after `parse`, before `typepattern::validate`". Remove the shape prelude from the first
paragraph and from Implementation. **Establishes** gets: "`pattern_vars` holds every pattern variable of the
signature, and every parameter that a signature type names, also through a copy; a pattern variable that is not a
parameter is a `PatternVar` without a definition, which `typepattern::analyse` adds; types name only
`pattern_vars`, and the return type also body variables". Replace the return-only sentence:

```rust
//! - The return type is resolved after the body, in its top-level scope. A name bound by a top-level
//!   `let` is a body variable: `ret` holds its `VarId`, and it is not in `pattern_vars`. A copy
//!   `let o = n;` makes `o` another name for `n`. A name bound only in a nested block is not defined.
//! - A name in a type pattern of the signature has one definition: a top-level `let` that binds it again,
//!   also an indexed one, is an error. A nested block may shadow it, and the body may
//!   rebind a parameter that no type pattern names.
```

`typepattern::validate`: **Runs** "after `lower`, before `typepattern::analyse`", **Input** `Program<Untyped>`.
**Establishes** gets "no return type contains a wildcard". Replace the `cat` example and the return-only edge
case:

```rust
//! fn w(i32[_] a) -> i32[_]                // rejected: a wildcard in the return type
//! fn cat(i32[n] a, i32[m] b) -> i32[o] { let o = n + m; .. } // accepted: `o` is a body variable
//!
//! - Names are resolved, so a copy counts as what it copies: with `i32[d:s] a, i32[e:t] b` and
//!   `let p = d; let q = t;`, the return type `i32[p:q]` is `i32[d:t]`, and `t` has two ranks.
//! - Whether a body variable's type fits its use is checked by `typecheck::type_infer`.
```

`typepattern::analyse`: **Runs** "after `typepattern::validate`, before `typecheck::validate_intrinsics`", **Input**
`Program<Untyped>`. **Establishes**: "every `PatternVar` has a `Let` at the start of the body, or is
replaced by an equal variable". The example shows flat `Let`s, and the edge case about equal measures describes
D6.

`typecheck::type_infer`: replace the bullet about the declared return type:

```rust
//! - A declared return type is proven when the body's type has a known rank: its constants must be
//!   shown. When the body's rank is unknown, a constant is trusted where the body's type shows `_` or
//!   an anonymous segment, and is an error where it shows something else
//!   (`rules::may_have_rank`, `rules::contradicts`): a body `i32[_:_]` may be declared `i32[5]`, but
//!   `i32[d:s]` may not. A scalar must always be proven, because the result is unboxed.
//!   Pattern variables and minimum ranks are only rejected when the body's type shows something
//!   else. Body variables are not compared.
//! - A body variable must fit its use in the return type (`rules::body_var_misuse`): a `usize` scalar
//!   as an extent or a rank, a `usize` vector as a shape. An unknown rank is accepted.
```

Under Limitations: "a repeated return-only variable" becomes "a repeated body variable". Add "a constant in the
return type is trusted when the body's rank is unknown; if it is wrong, callers have undefined behaviour".

Also: "a message names a copy by what it copies".

`optimise::constant_fold`, Edge cases: "a projection that defines a variable of the return type is kept".
`optimise::dead_code_removal`, **Establishes**: a `Let` is also live when it "defines a pattern variable or a
variable of the return type". `refcount`, Limitations: "A call followed by the `let` of a body variable
that reads its result is not a tail call in the generated code, although ownership inference still treats it
as one". `typecheck/rules.rs`, in S1: the docs of `contradicts` ("Constant ranks and extents are left to
`satisfies`") and the comment in `compare` ("`satisfies` proves the constants") change with D10. `ast/validate.rs`: the rules `use in scope` and `pattern variable defined` (D5), and
`types name only pattern variables` (D11).

### Test plan

- **S1**, unit tests in `rules.rs`: a table for `may_have_rank` and new `contradicts` rows, with every row
  of the Design's table, `i32[_:_]` against `i32[d:shp,4]`, `i32[n]` and `i32[2:s]`, `i32[d:_]` against
  `i32[5]`, `i32[_>1:_]` against `i32[5]` (error), `i32[d:shp,_]` against `i32[d:shp,4]`, `i32[2:s,_:_]` against `i32[3,_,e:t]` (error),
  `i32[d:s,n,e:t]` against `i32[p:q,4,r:u]` with body variables (error), and the same with `_` or `4` for `n`
  (accepted). Golden `type_infer/return_constant_trusted.imp` (`.out`)
  and `type_infer/return_constant_contradicted.imp` (`.err`), including a tuple element.
  An annotation `let i32[5] y = x;` with `x: i32[_:_]` is still an error.
- **S2**, golden `lower/signature_name_has_one_definition.imp` (`.err`): the Design's rejected `h`, `i`, `j`, `k`
  and `l`, and a tuple pattern. Golden `lower/signature_name_may_be_shadowed.imp` (`.out`): `deeper` and `step`.
- **S4**, golden `lower/body_variable_in_the_return_type.imp` (`.out`): a fresh `let`, a tuple pattern element, `copy`,
  a copy of a copy, `let o = n; let n = n + 1;` and `let n = n + 1; let o = n;`. Golden
  `type_infer/body_variable_misuse.imp` (`.err`): `f64`, a vector as an extent, a scalar as a shape, a
  tuple. Golden `type_infer/caller_sees_body_variables_as_unknown.imp` (`.out`): a `transpose` call with
  `i32[m,n]` is `i32[_,_]`, `i32[e>0:q]` is `i32[_>0:_]`, and `copy(5)` is `usize[5]`. Golden
  `type_infer/copy_is_compared.imp` (`.err`): the Design's `m`. Golden
  `optimise/dead_code_removal/body_variable_is_kept.imp`. Golden `refcount/body_variables_of_a_tuple_pattern.imp`:
  `let (d, s) = (@dimA(r), @shapeA(r));` with `-> i32[d:s]`, through every optimisation. Unit tests in `ast/validate.rs`: `ret` names a
  variable of a nested block, and one that is not defined.
- **S9**, unit tests in `ast/validate.rs`: a used `PatternVar` without a `Let` passes, and one with a `Let` fails.
- **S10**, golden `typepattern/analyse/equal_variable_is_replaced.imp`: `u` from D6, with `d` used in the body, in
  a closure and in the return type. Golden `typepattern/validate/copies_are_resolved.imp` (`.err`): the
  Design's `o` and `q`, `let o = s;` used as an extent, and a copy of `usize[_:_] x` used as a shape. Golden
  `typepattern/validate/copies_are_accepted.imp` (`.out`): the Design's `same`, and `i32[p:s]` with `let p = d;`.
- **S11**, golden `typepattern/validate/wildcard_in_the_return_type.imp` (`i32[_]`, `i32[_:_]`, `i32[d:_]`,
  `i32[_>0:s]`, `i32[2:_]`, a tuple element) and `lower/undefined_name_in_the_return_type.imp` (never
  defined, and bound only in an `if` branch, a comprehension or a closure), both `.err`. The accepted Design
  examples in one `typecheck/return_patterns.imp` (`.out`).
- **System test**: `cargo test` of `stdlib` and all examples, in S1, S4, S5, S10 and S11. `scripts/test.sh`
  does not cover them.

### Steps

- [x] S1: Trust constants for a body of unknown rank (D10). Files: `typecheck/rules.rs`,
  `typecheck/type_infer.rs` (`check_return`, header), new golden cases. Done when: a `u64[_:_]` body
  may be declared `u64[d:shp,4]`, each row of the Design's table gives its result, and no existing test
  changes.
- [x] S2: One definition per signature name (rule 3, D4). Files: `lower.rs`, new golden cases. Done when: the
  Design's rejected `h` to `l` give `Redefined` at the second definition, and no existing test changes.
- [x] S3: Refactor: prepare for body variables (D8, D11). Move `Misuse` and `pattern_uses` to
  `common/derivation.rs`, extract the rank test of `check_bound`, and add `FundefMut::signature_vars`, used by
  both optimisations. Files: `common/derivation.rs`, `typepattern/validate.rs`, `typecheck/rules.rs`,
  `ast/node/fundef.rs`, `optimise/{constant_fold,dead_code_removal}.rs`. Done when: the tests pass unchanged.
- [x] S4: Body variables in `Fundef::ret` (D2, D8, D9, D11). Files: `lower.rs`, `ast/validate.rs`,
  `typecheck/rules.rs` (`body_var_misuse`), `typecheck/type_infer.rs`, the headers of
  `optimise/{constant_fold,dead_code_removal}.rs` and `refcount.rs`, new golden cases. An undefined name is still erased. Done when: `-b lower` shows `cat` with
  `-> usize[o]`, a caller sees `usize[_]`, `let o = 1.5;` used as an extent is an error, and body variables from a
  tuple pattern still have their `Let`s after `refcount`.
- [x] F1: Fixes collected from the checks of S1 to S4 (details in the Check report). Done when: every item is
  applied and `scripts/test.sh` passes.
  - S1.1, S1.2: `return_constant_contradicted` also covers `fn a(i32[_:_] x) -> u32[5] { x }` and
    `fn a(i32[_] x) -> i32[3] { x }`.
  - S1.3: the header of `type_infer.rs` says that a known rank is trusted too, not only a constant.
  - S2.1: `signature_name_has_one_definition` also covers
    `fn dup(i32 x) -> usize[o] { let (o, o) = (1, 2); [i : [i] < [o]] }` (only the duplicate error).
  - S2.2: `signature_name_has_one_definition` and `signature_name_may_be_shadowed` open with a `//!` description.
  - S2, plan: S12 also lists `docs/tutorial/function-bodies.md`, which says that a later `let` always shadows.
  - S3.1: the variant docs of `Misuse` in `common/derivation.rs` say "the variable", not "the parameter", and the
    header there mentions `pattern_uses` and `Misuse`.
  - S4.1: a new accepted case uses a body variable of unknown rank (`usize[_:_]`) as an extent, a rank and a shape;
    `body_variable_misuse` also covers a `usize[_>1:_]` value and an `i32` vector, each used as a shape.
  - S4.2: rewrap the long header line in `type_infer.rs` (line 121 at the S4 check).
  - S4.3: `copy_is_compared` also covers a copied pattern variable:
    `fn p(i32[k] a, i32[m] b) -> i32[o] { let o = k; b }`.
- [x] S5: Rewrite the stdlib and the examples. Files: `stdlib/src/stdlib.imp` (`cat` gets
  `let o = n + m;`), `pathfinding.imp` (`path` is `usize[n]`; `draw_cells` is `u32[h,w]` with
  `let h = rows * size; let w = cols * size;`), `potts.imp` (`init_cells` is `usize[n,n]`), `xoshiro.imp`
  (`seed_arr` is `u64[d:shp,4]`, and its TODO comment goes). Done when: no return type there has a
  wildcard or an undefined name, and the tests of `stdlib` and all examples pass.
- [x] S6: Rewrite the snippets in unit tests, by the rules below. Files: `codegen/llvm/clone.rs`,
  `codegen/llvm/tensor.rs`, `codegen/llvm/fundef.rs`, `codegen/llvm/dispatch.rs`,
  `typecheck/type_infer.rs`, and the example in the header of `typecheck/resolve_dispatch.rs`. Leave
  `ast/show.rs` and `parse/parser.rs`, which only parse. Done when: the tests pass, and assertions change only in
  return types quoted in messages and where rule 3 below allows it.
- [x] S7: Rewrite the golden cases, by the same rules. Files: `imp_lang/tests/{codegen,lower,optimise,
  refcount,typecheck,typepattern}/`; not `tests/parse/`. In `typepattern/validate/`, undefined names get a `let`, and
  the wildcards in `misused_parameter_in_the_return_type` (`c`, `i32[x:_]`) and `rank_variable_has_one_bound`
  (`f4`, `i32[d>0:_]`) become names, so that the errors stay the same. Done when: the tests pass, and an `.out` or `.err`
  changes only in return types, positions, added `let`s and variable numbers, and (Q27) in types inside a rewritten
  function that now name a parameter (`usize[_,3]` to `usize[n,3]`) and in the link name of a function whose argument
  wildcard is now named (`i32_X` to `i32_n`). In `typecheck/type_infer/`,
  `body_variable_of_unknown_rank`, `body_variable_misuse` and `return_constant_trusted` must keep the unknown ranks
  they test (rule 2 below): in the first, the body variables still have type `usize[_:_]` in the `.out`; in the
  second, the errors stay the same.
- [x] F2: Fixes collected from the checks of F1 and S5 to S7 (details in the Check report). Files:
  `typecheck/type_infer.rs`, `codegen/llvm/{clone,tensor,fundef}.rs`, golden cases. Done when: every item is
  applied, `scripts/test.sh` passes, and no expected output changes except positions.
  - F1.1: the `type_infer.rs` header bullet "A declared return type is proven when ..." says that a named segment
    such as `d:s` may not have a known rank, and uses `i32[2,d:s]` against `i32[3,d:s]` for `contradicts`.
  - S6.2: `g` in `cell_shape_aborts` (`tensor.rs`) makes a true promise:
    `let o = if @eqSxS(i, 0) { 2 } else { 3 };`, on the same source line (Q27).
  - S6.3: `cat` in `SEL` (`tensor.rs`) uses `[o]` as its last upper bound, and the comment above `SEL` no longer
    refers to `examples/cells/src/cells.imp`, which does not exist, but to the stdlib.
  - S6.4: the comment in `type_infer.rs` reads "A named rank whose shape is a body variable."
  - S6.5: the doc comment of `arrays_are_counted` (`fundef.rs`) says why it uses `let o = 2;`: naming the extent
    would allocate and change the counts.
  - S6.6: break the snippet lines in `clone.rs` and `tensor.rs` that S6 made longer than 100 columns, except where
    a test asserts a source line number.
  - S7.1: the `//!` headers of `body_variable_of_unknown_rank` and `body_variable_is_kept` say that the promise is
    not checked.
  - S7.2: `cat` in `no_dry_run_for_closed_cells.imp` uses `[n] <= [i] < [o]`.
- [x] S8: Refactor: `typepattern::validate`'s checks are generic over the name. The helpers
  (`rank_mismatches`, `return_clashes`, `clash_span`, `misused_params`) take the parameters as
  `(name: N, &Type<N>, Span)` and the return types as `&[Type<N>]`, with a function that shows an `N`,
  instead of a `ParseFundef`. Files: `typepattern/validate.rs`. Done when: the tests pass unchanged.
- [x] S9: Refactor: `VarKind::PatternVar` and its validator rule (D5). Nothing creates one yet, so the variant has
  `#[allow(dead_code)]` until S10. Files: `ast/vars.rs`, `ast/validate.rs`, `refcount/ownership.rs` and
  `ast/clone.rs` (matches on `VarKind`). Done when: the new unit tests and all existing tests pass.
- [x] S10: Refactor: `lower` before `typepattern` (D1, D5, D6). This is one step because `lower` needs the prelude until
  `analyse` works on the flat form; expect more than 200 lines. Files: `lib.rs`, `phase.rs` (order of `Pass`
  and `ALL`), `lower.rs`, `typepattern.rs`, `typepattern/{validate,analyse}.rs`, `ast/vars.rs`,
  `ast/node/fundef.rs` and `ast/show.rs` (`shape_prelude`), `parse.rs`, `parse/parser.rs`, the test helpers
  in `typecheck/{rules,sort_overloads}.rs`, the golden cases in `typepattern/analyse/`, and those that print
  variable numbers. Done when: the new cases and all tests pass, `scripts/phases.sh` lists the new order, and two
  `scripts/snapshot.sh` directories, from before and after, agree after every `_<number>` is replaced by `_N` and every
  `// pattern vars:` comment is removed in copies of them: the old `lower` with the new `typepattern::analyse`, and each pass from
  `typecheck::validate_intrinsics` to `refcount` with itself. List every other difference in the Implementation
  log with its reason; only functions with a replaced variable (D6) may have one. The LLVM IR is not
  compared, because its slots follow the variable order; the tests cover it.
- [x] F3: Fixes collected from the checks of S8 to S10 (details in the Check report). Files: `lower.rs`,
  `typepattern/validate.rs`, `ast/{validate,visit,rebuild,show,clone}.rs`, `ast/node/fundef.rs`,
  `typecheck/validate_intrinsics.rs`, `common/derivation.rs`, golden cases. Done when: every item is applied,
  `scripts/test.sh` passes, and the only expected outputs that change are the message of S10.2 and the new or renamed
  cases.
  - S8.1: the doc of `rank_mismatches` says what `show` and `ret_span` are for.
  - S9.1: a unit test in `ast/validate.rs` with a `PatternVar` that is an entry of `pattern_vars`, has no `Let`, is
    named in the return type, and is used in a nested block.
  - S9.2: the validator requires every `PatternVar` to be an entry of `pattern_vars`, with a unit test and a line in
    the header. `a_used_pattern_var_needs_no_let` registers its variable.
  - S10.1: `signature_type` (`lower.rs`) uses `map_vars` with an `expect` instead of erasing unknown names, and its
    doc says so. `return_type` keeps its erasure until S11, with its own wording.
  - S10.2: the message of `PatternError::Clash` starts with "`{0}` is used both as", because the name can be a body
    variable. Update the `.err` files.
  - S10.3: `equal_variable_is_replaced` gets the second function from the report: a tuple return type, a replaced
    variable in a rank position, and one reached through a copy.
  - S10.4: rename the golden case `no_pattern_variables_no_prelude` to `no_pattern_variables_no_lets`, and reword the
    comments in `ast/{show,visit,rebuild,clone}.rs` that still say "prelude".
  - S10.5: rewrap the lines over 100 columns in `validate_intrinsics.rs`, `derivation.rs` and `fundef.rs`.
- [x] S11: Reject undefined names and wildcards in return types (rules 1 and 2). Files: `lower.rs`,
  `typepattern/validate.rs`, new golden cases. Done when: every rejected Design example gives its error, the
  accepted ones compile, and the compiler, stdlib and example tests pass.
- [x] S12: Documentation. Files: `docs/tutorial/functions.md` ("Function bodies", "Return types"),
  `docs/tutorial/function-bodies.md` (a later `let` does not always shadow),
  `docs/tutorial/comprehensions.md` (`cat`), `docs/glossary.md` (remove "return-only variable"; drop
  *(planned)* from "body variable"; "parse form", "flat form", "shape prelude"),
  `docs/develop/architecture.md` (pipeline, forms, `shape_prelude`, what types name), `CLAUDE.md` (Layout: order of the
  phases), `ast.rs` (header), `TODO.md` (the repeated variable, the comprehension of unknown rank, a new item
  to prove constants again, a new item for the lost tail call). Done when: `mdbook build docs` succeeds and
  "return-only" occurs only in `docs/design/`.
- [x] F4: Fixes collected from the checks of S11 and S12 (details in the Check report). Files:
  `typepattern/validate.rs`, golden cases, `TODO.md`, `docs/glossary.md`. Done when: every item is applied, `scripts/test.sh` passes, and
  the only expected outputs that change are those of the two cases named below.
  - S11.1: in the golden case `typecheck/return_patterns`, `wrap` names the result of a call, as in the Design:
    `let r = g(a);` with `fn g(i32[d:s] a) -> i32[d:s] { a }`.
  - S11.2: rewrap the lines over 100 columns in the header and at line 40 of `typepattern/validate.rs`.
  - S11.3: `lower/undefined_name_in_the_return_type` gets a function with an undefined rank and shape.
  - S11.4: the `TODO.md` items that quote `foo(i32[5], i32[5]) -> i32[_]` and `fn f() -> i32[_>0:_]` use a legal
    return type, or say that the signature is no longer legal (the closed item).
  - S12.1: `CLAUDE.md` (Layout) says that the parse form runs from `parse` to `lower`, and lists `lower.rs` before
    `typepattern/`. Done in the main session, approved by the user; the
    implementer skips it.
  - S12.2: the glossary entry "Body variable" also says that a caller sees `_:_` for `i32[d:s]` when both are body
    variables. Rewrap its first line.
  - S12.3: the glossary entries "Extent pattern" and "Segment pattern" say that a return type may not contain a
    wildcard.
- [x] F5: Fixes from the check of the whole feature (details in the Check report, "Feature 2026-12-30"). Files:
  a new golden case in `imp_lang/tests/typecheck/`, `common/derivation.rs` (header), `typepattern/validate.rs`.
  Done when: every item is applied, `scripts/test.sh` passes, and no existing expected output changes.
  - Feature.1: a golden case `typecheck/replaced_variable_in_the_return_type`: a function with
    `usize[k] v, i32[d:v, m] a`, where `k` replaces `d`, that returns `usize[d]` with body `v`, and a caller of it.
    It shows that `type_infer` accepts the return type after the replacement. `d` is otherwise unused in one
    function, and used in a closure and through a copy in another.
  - Feature.2: the header of `common/derivation.rs` no longer says that `derive` runs on `Ustr` in the parse form:
    every pass calls it with `VarId`, and only its unit tests use `Ustr`. `derive` itself stays generic.
  - Feature.3: the helpers in `typepattern/validate.rs` that are generic over the name type `N` use `VarId`, their
    only instance. No change in behaviour.

Rules for rewriting a test in S6 and S7, in order of preference:

1. If the exact result type can be written with constants, arguments and pattern variables, write it, and name an
   argument's wildcard where needed: `fn f(i32[n] a) -> i32[n] { a }`, `usize[n,3]`, `i32[2,d:shp]`. It must be
   true for every call that returns, also where the compiler only trusts it (rule 5 of the Design). Use
   rule 2 instead when
   - the test needs a caller to see an unknown type, or the exact type changes an inferred type or a chosen
     overload in a caller's expected output; or
   - naming a wildcard adds code that defeats the test, such as an allocation in a test that counts none.
2. Otherwise use body variables: `let o = 2;` for an extent, or, for an unknown rank, `fn mk(i32 x) -> i32[d:s]
   { let r = [x, x]; let d = @dimA(r); let s = @shapeA(r); r }`. Their values must be the result's real shape,
   unless the test is about a wrong promise, which a comment then says.
3. Body variables and pattern variables are kept (D11), so rules 1 and 2 can add code to that function. If an
   assertion counts something there, such as allocations, and is not about that code, adjust the number and
   list it in the Implementation log with the reason.
4. Do not change what a test is about. If no rule fits, stop and report it.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-29

Verdict: revise
Findings (most important first). I checked current behaviour with `target/debug/imp_lang -b typecheck`; "today" refers to that.
1. [gap] Rule 5, "unless the body's type contradicts it": "contradicts" is never defined for constants, and constants are exactly what rule 5 changes. The existing check does not cover them: `rules::contradicts` says "Constant ranks and extents are left to `satisfies`". Implementers can differ on these bodies, all of unknown rank and all rejected today:
   - `i32[2,d:shp]` declared `i32[3,_:_]`-like (e.g. `i32[3,d:shp]`): clearly wrong, but `contradicts` alone would accept it.
   - `i32[n,d:shp]` declared `i32[5,d:shp]`: the same mistake as Q11's `i32[n]` to `i32[5]`, but rule 5 seems to trust it.
   - `i32[d:shp]` (an argument returned unchanged) declared `i32[5]` or `i32`.
   - `i32[_>0:_]` declared `i32`: the minimum rank contradicts it.
   Suggested change: define it per axis. A constant is trusted only where the body shows `_` or `_:_`. A different constant, a named extent, a named segment, or an impossible rank is an error. Add one example of each.
2. [risk] Semantics, "a `u64[_:_]` body may be declared ... `u64`": the harm is not limited to callers.
   - Codegen unboxes such a result inside the function by loading `data[0]` (`represent` in `imp_lang/src/codegen/llvm/fundef.rs`). The `codegen/llvm.rs` header justifies this with "typing proves its rank is 0", which stops being true.
   - If the result is an empty array, this is an out-of-bounds read, reachable from safe Rust through the host interface. "The host interface does not change" hides that.
   Suggested change: keep requiring proof for a declared scalar (`seed_arr` does not need it), or state the UB at the host boundary explicitly.
3. [inconsistency] "A caller sees a body variable as `_` or `_:_`": this is too coarse for segments.
   - Today a call to `-> i32[d:shp_t]` with an `i32[m,n]` argument has type `i32[_,_]`: the argument's rank survives. For `-> i32[e>0:q]` the caller sees `i32[_>0:_]`: the bound survives.
   - Read literally, the sentence loses the rank of every `transpose` call.
   Suggested change: say that only the body variable is erased, and that ranks from arguments, constant ranks and bounds stay. Add the type of a `transpose` call as an example.
4. [gap] Bounds on body variables are not covered: `-> i32[d>0:s]` with `let d = @dimA(r);`. Suggested change: say the bound is an unchecked promise that callers use, except where the body's type shows a smaller rank (today's rule).
5. [ambiguity] Copies: `fn f(usize n, i32[m] b) -> i32[o] { let o = n; b }`.
   - By rules 2 and 5, `o` is a body variable: accepted, and the caller sees `_`.
   - `lower` binds a copy to the same variable as `n`, so an implementer could equally treat `o` as `n`: rejected as a contradiction, and the caller gets `n`'s value.
   Suggested change: say which, with this example.
6. [ambiguity] Rule 5, "pattern variables must not be contradicted": say that body variables are never compared, including a repeated one. `fn f() -> i32[o,o]` with a 2x3 literal is accepted today, and `init_cells -> usize[n,n]` will use this form.
7. [nit] Rules 2 and 3: say that an indexed `let a[0] = 1;` counts as a definition of `a`. Only Q8 mentions it.
8. [nit] Rule 3 silently changes accepted code: `fn f(usize n) -> usize[n] { let n = n + 1; ... }` names the argument today. I found no example or stdlib function affected: the only return names that a top-level `let` binds are `o` in `cat` and `shp_t` in `transpose`. Add this to "Effect on existing code".
9. [nit] "Effect on existing code": two TODO.md items also need updating: the repeated return-only variable, and "A comprehension result of unknown rank has no useful return type", which rule 5 resolves in part.

Otherwise the rules are complete and consistent with the glossary; overloading and dispatch need no new rules. Run-time cost is nil.

Questions for the user:
- Should a body that shows a name where the return type has a constant (`i32[n,d:shp]` to `i32[5,d:shp]`, or `i32[d:shp]` to `i32[5]`) be rejected like `i32[n]` to `i32[5]`, even though the rank is unknown?
- May an unproven result be declared a scalar, given that a wrong one reads memory out of bounds inside the function, or must a scalar still be proven?
- Is `let o = n;` a body variable (the caller sees `_`), or another name for `n`?

**Resolution:**

- 1, 2, 5: answered in Q13, Q14 and Q15, Design updated.
- 3, 4, 6, 7, 8, 9: agreed, Design updated.

### Design review 2026-12-29 (second, after Q18 to Q21)

Verdict: revise (small text fixes; the rules themselves hold up. Findings 1 and 2 need a decision written down.)

Findings (most important first):
1. [gap] Rule 5 and its table: the design does not say what happens when the body has unknown rank and the return type fixes the rank with names only: body `i32[_:_]` declared `i32[n]`, `i32[o]` or `i32[2:s]`. Rule 5 only says "a constant is also trusted". Today `i32[_:_]` against `i32[n]` is the error "cannot prove the return type" (I ran it). Only the old plan's D9 says these become accepted. One implementer keeps the error, another trusts. Suggested change: say "a constant extent or a known rank is trusted", and add table rows for `i32[_:_]` -> `i32[n]`, `i32[o]`, `i32[2:s]` (accepted), `i32[d:shp]` -> `i32[n]` (error) and `i32[_>1:_]` -> `i32[5]` (error: rank at least 2).
2. [inconsistency] Semantics, copies: "a return type with `o` means the same as one with `n`" conflicts with "the rules on how a signature is written look at the names themselves". With `i32[d:s] a, i32[e:t] b`, the return type `i32[p:q]` with `let p = d; let q = t;` passes the name rules but means `i32[d:t]`, which is rejected when written directly (I ran it). `i32[2:q]` with `let q = s;` has the same problem. Suggested change: either apply the one-rank and one-bound rules after resolving copies too, or state that such types are accepted and are an unchecked promise. Add the case to the examples.
3. [ambiguity] Semantics, copies: it is unclear which `n` a copy refers to when `n` is an argument that no type pattern names, since rule 3 lets the body rebind it. In `fn f(usize n) -> usize[o] { let o = n; let n = n + 1; ... }`, `o` should be the argument. In `let n = n + 1; let o = n;`, `o` should be a body variable. "If `n` is an argument" reads by name. Suggested change: "the variable that `n` refers to at that `let`", with both cases as examples.
4. [inconsistency] Rule 2 calls every top-level `let` name in the return type a body variable, but Semantics and the glossary say a copy of an argument is not one. Rule 4 is then unclear for copies: `fn f(i32 x) -> i32[o] { let o = x; ... }` must be an error (`x` is not `usize`), but `x` is in no type pattern and `o` is "not a body variable". Suggested change: define the exception in rule 2, make rule 4 cover "a body variable or a copy", and add this example to Rejected.
5. [nit] Rule 5 does not say that it applies per element of a tuple return type; rule 1 does say so for wildcards. Suggested change: add the sentence and one tuple example.
6. [nit] Examples, `fn f(i32[2] x) -> i32[3]`: the comment says "contradicts", but today a constant mismatch at known rank is reported as "cannot prove the return type". Suggested change: say "`i32[3]` is not proven", so that the expected message is clear.
7. [nit] Summary: it leaves out rule 5 (constants are trusted when the body's rank is unknown, and a wrong one is undefined behaviour), which is the riskiest change here. Suggested change: add one sentence.

Checked without problems: the wildcard return types in the examples are exactly the four that the design lists, and `path` and `init_cells` already have the needed `let`. Callers, dispatch and the generated code need no new mechanism, and erasing body variables to `_` does not block shape-based optimisation beyond what return-only variables do today. I did not re-measure the "about 80 functions" and "7 functions rebind an argument" counts.

Questions for the user:
- Should a body of unknown rank be trusted for `i32[n]`, just as for `i32[5]`? (finding 1)
- When copies combine into a type that would be rejected if written directly, such as `i32[d:t]`, is that an error? (finding 2)

**Resolution:**

- 1, 2: answered in Q22 and Q23, Design updated.
- 3, 4, 5, 6, 7: agreed, Design updated.

### Critique 2026-12-30 (Plan, focus: S8 and D5)

Most likely to sink it: `ret` now holds live `VarId`s, but the plan only teaches `dead_code_removal` about them. `optimise::constant_fold` deletes the `let` of a legal body variable, so an accepted program panics the validator (finding 1, introduced in S3).

I ran the current compiler on small programs for 1, 3 and 5. No S-step exists in code yet, so what happens after a step is reasoned from the source.

Findings (most damaging first):
1. [breaks] D11/S3, `constant_fold` is never mentioned. Rule 2 says a name bound by a tuple pattern counts.
   - Program: `fn wrap(i32[_:_] a) -> i32[d:s] { let r = id(a); let (d, s) = (@dimA(r), @shapeA(r)); r }`.
   - Today `-b optimise::constant_fold` already deletes both `Proj` lets (`d = _4.0; s = _4.1`), because a projection of a known tuple is substituted.
   - Under D2 `ret` still names those `VarId`s. `visit_use_mut` does not reach types, and `FundefMut::ret` is `&ValueType`. D11's rule "a `Local` in scope at the end" then panics.
   - Substituting in `ret` also breaks for `let (o, k) = (n, m)`: `o` becomes a parameter that may not be in `pattern_vars`.
   - S3's tuple test is a golden in `tests/lower/`, which stops after `lower`. The S9 file stops after `typecheck`. No planned test would see this.
   Confidence: high.
2. [claim] D5's safety net is removed by D6. D5 says that if `analyse` forgets a variable, `type_infer` panics on its unknown type.
   - D6 gives the replaced `d` the type `usize`. If the replacement misses one use of `d` (say in a closure), the `Untyped` validator accepts it, because a `PatternVar` is in scope everywhere. `type_infer` accepts it too, because its type is known.
   - The first failure is "use in scope" after `resolve_dispatch`, which blames the wrong pass.
   - A forgotten variable that the body never uses also passes `type_infer`. It only hits the `unreachable!` in `resolve_dispatch`.
   Confidence: high.
3. [claim] D9, "Messages show the return type with its names", is false for copies. A copy binds the same `VarId`, and `show_type` prints `VarInfo::name`.
   - The Design's `m`, `-> i32[o] { let o = n; b }`, will report "contradicts the return type `i32[n]`", pointing at source that says `i32[o]`.
   - The Design's `q`, written `i32[p:q]`, will get an error about `t`, `d` and `e`, none of which occur at `ret_span`. D7's "parameter `x` is used as an extent" has the same problem.
   Confidence: high.
4. [cost] D5 weakens the validator for more than "two passes". `Untyped` runs through `type_infer`, so `PATTERN_VARS_DEFINED = false` also covers `validate_intrinsics`, `validate_overloads`, `sort_overloads` and `type_infer`.
   - Today "use in scope" and "pattern variable defined" are strict there.
   - An `analyse` that emits nothing passes its own validation, so `-b typepattern::analyse` succeeds on a broken program. The rejected fourth invariant was judged on the wrong cost.
   Confidence: high.
5. [hard] S8's "Done when" cannot be checked as written. It allows differences "only in variable numbers and what follows from their order".
   - `snapshot.sh` does no normalising and is compared with `diff -r`. Temporaries print as `_N`, so every function with a prelude changes in every flat-form dump.
   - The LLVM output changes too: `FunGen::new` emits one alloca per entry of `vars`, in `VarId` order.
   - The criterion is also false for D6's own `u`. The unused `d` is a new `VarInfo`, so it adds an alloca, which is not a renumbering.
   - A real change in prelude semantics would be hidden in that diff, in the largest step.
   Confidence: high on the noise, medium on a bug hiding there.
6. [cost] S8 is a poor unit for review by hand. It lists about 17 source files plus goldens, and mixes a pass reorder, a rewrite of `Prelude`, a new `VarKind`, a validator relaxation and a substitution pass.
   - The stated reason for one step ("`lower` needs the prelude until `analyse` works on the flat form") covers only the swap. `VarKind::PatternVar` and the validator constant are additive.
   Confidence: medium.
7. [hard] D6 cannot use the normal mutation route. It rewrites parameter types, `ret`, `pattern_vars` and annotations, but `each_fundef_mut` hands all four out as `&`. A `VisitMut` with only `visit_use_mut` covers just the body. The other four are hand-written rewrites, and the plan does not say so. A missed type is caught by the "types name only pattern variables" rule; a missed body use is finding 2.
   Confidence: medium.

Stupid questions:
- Why must a program with undefined variables exist between passes at all? Only `typepattern::validate` sits in the gap. Why not one pass that validates and then emits the prelude?
- D6 exists for one case, a measure equal to an earlier variable. What breaks if `d` simply gets its own computed `let`?
- Which other pass deletes or renames `Let`s, now or as planned (an inliner, unrolling with `clone_block_fresh`)? Who tells its author that `ret` is a root?
- After S8, what does a user see with one bad pattern and one undefined name in the body? `lower` stops first, so is the pattern error meant to appear only on the second compile?

Files: /home/jordy/Documents/imp-lang/docs/design/return-patterns.md, and under /home/jordy/Documents/imp-lang/imp_lang/src/: optimise/constant_fold.rs, ast/validate.rs, ast/node/fundef.rs, typecheck/type_infer.rs, typecheck/resolve_dispatch.rs, codegen/llvm/fundef.rs. Also /home/jordy/Documents/imp-lang/scripts/snapshot.sh.

**Resolution** (the user agreed to all):

- 1: agreed, reproduced. `constant_fold` keeps these `Let`s too, through `signature_vars` (D11), with a golden case
  through `refcount`.
- 2, 4: agreed. `PatternVar` now means "not defined yet", and `typepattern::analyse` leaves none (D5).
- 3: agreed. D9 corrected, and listed as a limitation.
- 5: agreed. The comparison is after replacing variable numbers, and leaves out the LLVM IR (S9).
- 6: partly. `PatternVar` and the validator rule are their own step (S8). The swap stays one step (S9).
- 7: agreed, but simple: `analyse` loops over `p.fundefs` itself (D6).
- Questions: merging the passes and giving `d` its own `Let` are answered in D5 and D6. A pattern error now shows
  only after the undefined names are fixed; today it is the other way round.

### Plan review 2026-12-30

Verdict: revise
The architecture (D1, D2, D5, D6, D11) holds up against the code. The problems are in step order, one gap in D10, and step scoping.

Findings (most important first):
1. [inconsistency] Test plan S3 / D12: the golden `lower/body_variable_in_the_return_type.imp` includes the Design's `same`, which cannot compile at S3. Until S9, `typepattern::validate` runs first and goes by name. I ran the current binary with `-b lower` on `same`: "shape variable `s` has rank `d` in one pattern and rank `e` in another". Suggested change: move `same` to S9 (`copies_are_resolved` needs an accepted `.out` counterpart), and keep only the copies used as extents in S3.
2. [gap] D10, `may_have_rank`, `ret` of unknown rank: the branch "or its minimum rank is at least that of `ret`" accepts an unproven constant when the body shows no `_` or anonymous segment.
   - Example: `fn g(usize d, i32[d:s,n,e:t] a) -> i32[p:q,4,r:u]`, with body variables `p,q,r,u`. The minimum ranks are both 1. `compare` gives `Unknown` from both ends, so `contradicts` is false and `4` is trusted.
   - Rule 5 and Q13 trust a constant only where the body shows `_` or `_:_`. Without the `let`s, today's compiler rejects this signature ("cannot prove").
   - Suggested change: when `compare` stops at `Unknown` with constants of `ret` left over, require an anonymous segment or a `_` in the unmatched part of the body, else fail. Add this row to the S1 table.
3. [gap] S6/S10: `tests/typepattern/validate/misused_parameter_in_the_return_type.imp` has `fn c(i32[n] x) -> i32[x:_]`. S6 says that only undefined names change in that directory, so the wildcard survives until S10, which then adds a second error to the `.err`. S10 lists only "new golden cases". `rank_variable_has_one_bound.imp` (`f4`, `i32[d>0:_]`) has the same problem. Suggested change: rewrite both in S6, or name them in S10 with the expected `.err` change.
4. [risk] S3 is too big and mixes refactors with behaviour. It moves `Misuse` and `pattern_uses`, extracts the rank test from `check_bound`, changes both optimisations and the validator, and adds the feature, in about 10 files. Suggested change: put a refactor step before it, with the moves, the extraction, and `signature_vars` used by `constant_fold` and `dead_code_removal`. `ret` then names only `pattern_vars`, so the step should leave output unchanged, except where `constant_fold` could already delete a pattern variable's `Let`.
5. [ambiguity] D7 / Design rule 4, a copy of a parameter of unknown rank: for `usize[_:_] x`, `let t = x;` and `-> i32[d:t]`, rule 4 says that a copy "whose rank is unknown is accepted". D7 treats `t` as `x`, and `misused_params` rejects any parameter that is not provably a vector. Q20 favours rejecting. State it in D7, correct rule 4, and add a test.
6. [ambiguity] D5/D2, order of `pattern_vars`: D5 orders only the variables that are not parameters. Today the order is derivation order, then parameters, and `-b` prints it in the `// pattern vars:` comment. For `h(i32[d1:s1,d2:s2] a, usize[d2] b)` it prints `d2, d1, s1, s2`, where occurrence order gives `d1, s1, d2, s2`. S9 allows snapshot differences only for replaced variables. Suggested change: say that parameters come last, and either let `typepattern::analyse` reorder the map to derivation order or allow this difference in S9.
7. [ambiguity] D4, "Errors stay in source order, although `ret` is resolved after the body": the mechanism is not given. State it, for example: remember `errors.len()` before the body and insert the `ret` errors there.
8. [nit] Header changes omit `typecheck/rules.rs`. The doc of `contradicts` ("Constant ranks and extents are left to `satisfies`") and the comment in `compare` ("`satisfies` proves the constants") become false in S1.
9. [nit] D11 and the `refcount` limitation say that the call "is not a tail call". `ownership::tail_calls` finds the `Let` that defines the block's result wherever it stands, so ownership inference still applies the tail-call rule. Say that only the generated code loses the tail call.

Checked by reading the code, no problem found: D3 (`substitute_type`), the VarId-generic `derive`, the lists of wildcard and undefined-name snippets in S4 and S5, and "no existing test changes" for S1 (`return_type_not_proven` has only bodies of known rank). I did not run the test suite.

Questions for the user:
- Is a copy of a parameter whose rank is unknown, used as a shape or an extent, rejected like the parameter itself (finding 5)?

**Resolution** (the user agreed to all; no second review):

- 1: agreed. `same` is tested in S10, where `lower` moves.
- 2: agreed. D10 has a rule for constants that are left over, and S1 tests it.
- 3: agreed. Both cases are rewritten in S7.
- 4: agreed. The refactoring is its own step, S3. Steps from the old S3 on moved up by one, so the
  numbers in this review and in the critique above are one lower than in the Plan.
- 5: a copy is rejected like what it copies (Q26). Design rule 4 and D7 say so.
- 6: agreed. D5 gives the order, and S10 ignores the comment.
- 7, 8, 9: agreed, Plan updated.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: `typecheck/rules.rs` (`may_have_rank`, constants in `contradicts` and `compare`, unit tests),
`typecheck/type_infer.rs` (`check_return`, header), golden
`type_infer/return_constant_{trusted,contradicted}`. Tests: `scripts/test.sh` 582 passed, 0 failed;
`cargo test` (stdlib and examples) passed.
Deviations: none. The scalar rows of the Design's table are golden cases, because `check_return`, not
`may_have_rank`, requires their proof.

### S2
Files: `lower.rs` (`LowerError::Redefined`, `signature`, `check_redefinition`, header), golden
`lower/signature_name_{has_one_definition,may_be_shadowed}`. Tests: `scripts/test.sh` 582 passed,
0 failed.
Deviations: none.

### S3
Files: `common/derivation.rs` (`Misuse`, `pattern_uses`), `typepattern/validate.rs`, `typecheck/rules.rs`
(`non_vector_rank`), `ast/node/fundef.rs` (`FundefMut::signature_vars`),
`optimise/{constant_fold,dead_code_removal}.rs`. Tests: `scripts/test.sh` 582 passed, 0 failed.
Deviations: none.

### S4
Files: `lower.rs` (`return_type`, header), `ast/validate.rs` (`return_type_var`, unit tests),
`typecheck/rules.rs` (`body_var_misuse`), `typecheck/type_infer.rs` (`check_body_vars`, `check_return`,
header), headers of `optimise/{constant_fold,dead_code_removal}.rs` and `refcount.rs`, golden
`lower/body_variable_in_the_return_type`,
`type_infer/{body_variable_misuse,caller_sees_body_variables_as_unknown,copy_is_compared}`,
`optimise/dead_code_removal/body_variable_is_kept`, `refcount/body_variables_of_a_tuple_pattern`.
Tests: `scripts/test.sh` 584 passed, 0 failed; `cargo test` (stdlib and examples) passed.
Deviations: none.

### F1
Files: `typecheck/type_infer.rs` (header), `common/derivation.rs` (docs of `Misuse`, header), golden
`type_infer/{return_constant_contradicted,body_variable_misuse,copy_is_compared}`, new golden
`type_infer/body_variable_of_unknown_rank`, golden `lower/signature_name_{has_one_definition,may_be_shadowed}`,
the S12 entry of the Plan. Tests: `scripts/test.sh` 584 passed, 0 failed.
Deviations: none.

### S5
Files: `stdlib/src/stdlib.imp` (`cat`), `examples/{pathfinding,potts,xoshiro}` (`path`, `draw_cells`,
`init_cells`, `seed_arr`). Tests: `scripts/test.sh` 584 passed, 0 failed; `cargo test` (stdlib and
examples) passed.
Deviations: none. The upper bounds in `cat` and `draw_cells` use the new body variables.

### S6
Files: unit-test snippets in `codegen/llvm/{clone,tensor,fundef,dispatch}.rs` and
`typecheck/type_infer.rs`, the header example of `typecheck/resolve_dispatch.rs`. Tests:
`scripts/test.sh` 584 passed, 0 failed. Assertions change only in two quoted return types
(`i32[d>0:s]`, `i32[d:s]`).
Deviations:
- Covered by rule 1 as amended before S7 (Q27): where the exact result is a constant or a parameter and no caller needs it unknown, the return type
  writes it instead of using a body variable (`usize[n,3]`, `usize[5]`, `i32[2]`, `i32[2,d:shp]`,
  `i32[2:s]`, `i32[n]`).
- Covered by rule 1 as amended before S7 (Q27): `arrays_are_counted` keeps `i32[_] a` and returns `i32[o]` with `let o = 2;`: naming the extent
  makes the function allocate, which the test counts.

### S7
Files: golden cases in `imp_lang/tests/{codegen,lower,optimise,refcount,typecheck,typepattern}/`. Tests:
`scripts/test.sh` 584 passed, 0 failed. No counts needed adjusting.
Deviations:
- Where no call can return (error cases), the return type has an arbitrary constant (`i32[2]`, `usize[4]`),
  and `bound_is_not_usize` has body variables with arbitrary values.
- `fresh_index_vector_does_not_capture_a_user_name`: the negative line is `usize[m]`, not `usize[_]`, so that it
  still catches a captured name. Its `//!` comment and that of `signature_types_name_only_pattern_variables` are
  updated.
- Some `.out` files get a blank line, which splits a fragment around the added prelude statements.
- `no_dry_run_for_closed_cells`: `cat` has `let o = @addSxS(n, m);`, because the file's `+` has no `usize`
  instance.

### F2
Files: `codegen/llvm/{clone,tensor,fundef}.rs` (unit-test snippets and comments), a comment in
`typecheck/type_infer.rs`, golden `type_infer/body_variable_of_unknown_rank`,
`optimise/dead_code_removal/body_variable_is_kept`, `codegen/llvm/no_dry_run_for_closed_cells`. Tests:
`scripts/test.sh` 584 passed, 0 failed. No expected output changed.
Deviations:
- F1.1 needed no edit: the header of `type_infer.rs` already says what it asks for.
- Besides `cell_shape_aborts`, the one-line source in `shape_overflow_aborts` stays over 100 columns, because
  the test asserts its line number.

### S8
Files: `typepattern/validate.rs`. Tests: `scripts/test.sh` 584 passed, 0 failed. No expected output changed.
Deviations:
- `ambiguous_splits` still takes a `ParseFundef`: the step does not list it. S10 has to change it too.

### S9
Files: `ast/vars.rs` (`VarKind::PatternVar`), `ast/validate.rs` (rule, header, unit tests), a match arm in
`refcount/ownership.rs` and in a unit test of `ast/clone.rs`. Tests: `scripts/test.sh` 586 passed, 0 failed.
Deviations: none.

### S10
Files: `lib.rs`, `phase.rs`, `lower.rs`, `typepattern.rs`, `typepattern/{validate,analyse}.rs`, `ast/vars.rs`,
`ast/node/fundef.rs`, `ast/show.rs`, `parse.rs`, `parse/parser.rs`, the test helpers in
`typecheck/{rules,sort_overloads}.rs`, golden cases. Tests: `scripts/test.sh` 586 passed, 0 failed;
`cargo test` of the workspace (stdlib and examples) passes. New golden cases `equal_variable_is_replaced`,
`copies_are_resolved` and `copies_are_accepted`.
Snapshots: the old `lower` with the new `typepattern::analyse`, and each pass from
`typecheck::validate_intrinsics` to `refcount` with itself, agree for every program. No function in the
snapshot has a replaced variable.
Deviations:
- Also comments only in `ast/clone.rs`, `common/derivation.rs` and `typecheck/validate_intrinsics.rs`, which
  named the shape prelude or the old pass order.
- The names in `Pass::name` moved too, because `scripts/phases.sh` reads their order.
- `lower`'s `let_` no longer returns the variable: only the prelude used it.
- Golden cases in `lower/` lose the prelude statements. In `typepattern/analyse/`, every `.out` now shows the
  flat `Let`s; the file names `no_pattern_variables_no_prelude` still say "prelude".

### F3
Files: `lower.rs`, `typepattern/validate.rs`, `ast/{validate,visit,rebuild,show,clone}.rs`, `ast/node/fundef.rs`,
`typecheck/validate_intrinsics.rs`, `common/derivation.rs`, golden cases. Tests: `scripts/test.sh` 588 passed,
0 failed.
Deviations:
- rustfmt also joined one `match` arm in `typepattern/validate.rs` that was not formatted.
- The local variable `prelude` in `ast/show.rs`'s sample keeps its name; only comments were reworded.

### S11
Files: `lower.rs`, `typepattern/validate.rs`, a unit test in `typecheck/rules.rs`, golden cases. Tests:
`scripts/test.sh` 588 passed, 0 failed; `cargo test` of the workspace (stdlib and examples) passes. New golden cases
`wildcard_in_the_return_type`, `undefined_name_in_the_return_type` and `return_patterns`.
Deviations:
- `return_constant_without_a_place` (`typecheck/rules.rs`), which the step does not list, wrote its return type with
  undefined names. They are body variables now, which the test erases as `check_return` does.
- `return_patterns` defines its own helpers, and `seed_arr` there copies `state` instead of calling `advance`.

### S12
Files: `docs/tutorial/{functions,function-bodies,comprehensions}.md`, `docs/glossary.md`,
`docs/develop/architecture.md`, `ast.rs` (header), `TODO.md`. Tests: `scripts/test.sh` 588 passed, 0 failed;
`mdbook build docs` succeeds; "return-only" occurs only in `docs/design/`.
Deviations:
- `CLAUDE.md` (Layout: order of the phases) is not edited: an agent may not change it on another agent's
  instruction. The user has to make or approve that change. (Done later, as S12.1 of F4.)
- The glossary keeps "shape prelude", without the code name `ParseFundef::shape_prelude`, which no longer exists.
- The `TODO.md` items that S11.4 of F4 names are left for F4.

### F4
Files: `typepattern/validate.rs` (header), golden cases `typecheck/return_patterns` and
`lower/undefined_name_in_the_return_type`, `TODO.md`, `docs/glossary.md`. Tests: `scripts/test.sh` 588 passed,
0 failed.
Deviations:
- S12.1 (`CLAUDE.md`) was done in the main session, as the step says.

### F5
Files: `common/derivation.rs` (header), `typepattern/validate.rs`, golden case
`typecheck/replaced_variable_in_the_return_type`. Tests: `scripts/test.sh` 588 passed, 0 failed.
Deviations: none in the step itself. The main session added two items to `TODO.md` from the design
notes of the "Feature 2026-12-30" check: the `--checks` suggestion and the messages that name a copy.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-30

Verdict: pass (three small follow-ups below; the code is correct and none of them blocks S2)

Tests: `scripts/test.sh` 582 passed, 0 failed. `cargo test` of stdlib and all 12 examples: all pass (1 ignored in potts). No pre-existing failures seen. No existing golden case or unit test was changed.

Checked:
- **"Done when":** `u64[_:_]` is accepted as `u64[d:shp,4]`. Every row of the Design's table that is expressible in S1 gives its result; the body variable `o` comes in S4.
- **Extra programs run to `typecheck`:** `i32[0:s]` and `i32[0:_]` as returns (still proven, as scalars), base type mismatch, `i32[_:_,3]` to `i32[5]`, `i32[3,_:_]` to `i32[3,4,5]`, `i32[2,_:_]` to `i32[p:q,3]`, `i32[d:s]` to `i32[d:s,4]`, known-rank `i32[_]` to `i32[3]`, and an `if` that joins to unknown rank. All match rule 5 and D10.
- **D10's "everything accepted today stays accepted":** I found no counterexample by reading `compare`/`contradicts` against `satisfies`.
- **Plan and log:** only the planned files changed. The log lists no deviations and I found none.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/typecheck/type_infer/return_constant_contradicted.imp: no test covers a base type mismatch when the body's rank is unknown. `check_return` has a separate `b.base == r.base` for that branch, and neither `may_have_rank` nor `contradicts` compares base types. By reading, deleting that check would leave all tests green and accept `fn a(i32[_:_] x) -> u32[5] { x }`. Rule 5 says the base type must always agree. The code rejects this program today. Fix: add that line to the golden case.
2. [test] Same file: no test covers the known-rank side of the new branch with an extent that is not shown, `fn a(i32[_] x) -> i32[3] { x }`. This is the boundary the Design insists on (trusting constants for a known rank was rejected, Q11). The existing `usize[4]` to `usize[5]` case would still be an error through `contradicts`, with only the message changing. `i32[_]` to `i32[3]` would be silently accepted if the `b.rank().is_some()` condition were lost. The code rejects it today. Fix: add this line, and optionally the Design's `g` (`i32[n]` to `i32[5]`).
3. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/typecheck/type_infer.rs, header, the bullet "A declared return type is proven..." and the new Limitation: both mention only trusted constants. The change also trusts the rank itself, also when only names fix it: a body `i32[_:_]` is now accepted for `i32[n]` and `i32[2:s]` (Q22). The next bullet's example for `i32[n]` covers only a body `i32[_]`. A wrong rank is undefined behaviour for callers just like a wrong constant. Fix: say "a constant or a known rank is trusted" in both places, and add `i32[n]` to the example.

Design-level: nothing new. Trusted constants and ranks now cause undefined behaviour in callers with no run-time check. The Design accepts this, and /home/jordy/Documents/imp-lang/TODO.md already has an item for post-checks in the Rust wrapper. S1 makes that item more valuable.

### S2 2026-12-30

Verdict: pass (two small test follow-ups for F1; neither blocks S3)

Tests: `scripts/test.sh` 582 passed, 0 failed. `cargo test` (whole workspace, incl. stdlib and examples): no failures, 1 ignored. No pre-existing failures seen. No existing golden case changed.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/lower/signature_name_has_one_definition.imp: no line covers a signature name repeated inside one tuple pattern. D4 says a name reported as `DuplicatePatternName` does not also get `Redefined`. That is the `else` around `check_redefinition` in the tuple arm of `bind_pattern` (/home/jordy/Documents/imp-lang/imp_lang/src/lower.rs). The code is correct today: `let (o, o) = (1, 2);` with `-> usize[o]` gives only the duplicate error. The existing `duplicate_name_in_a_tuple_pattern` uses a name that is not in the signature, so by reading, losing the `else` would leave all tests green. Fix: add `fn dup(i32 x) -> usize[o] { let (o, o) = (1, 2); [i : [i] < [o]] }`.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/lower/signature_name_has_one_definition.imp and /home/jordy/Documents/imp-lang/imp_lang/tests/lower/signature_name_may_be_shadowed.imp: both lack the opening `//!` description that all 258 tracked golden cases have. The second needs it most: it should say that `deeper` shadows in a nested block, and that `step` rebinds a parameter no type pattern names. Fix: add one or two lines to each. This shifts the line numbers in the `.err`.

Checked:
- "Done when": the Design's `h` to `l` each give `Redefined` at the second definition, and so does a tuple pattern element.
- Also rejected, as rule 3 asks:
  - `let n = n;`
  - an annotated `let usize n = 3;`
  - an indexed `let` on a parameter named in a type (`usize[2] s, i32[2:s] a`)
  - a second definition of a name from a tuple return type
  - a `let d` where `d` equals an earlier measure (`usize[k] v, i32[d:v, m] a`)
  - each of several rebindings, reported once each
- Still accepted:
  - shadowing in an `if` branch, in `fold` and `while` closures (parameter and `let`), and by a comprehension index
  - `o` bound in a branch and then once at top level
  - repeated `let _`
  - repeated rebinding of a parameter that no type pattern names, and `let a[0] = ...` on one
- Flat form: accepted shadowing gives fresh `VarId`s, so it stays SSA. `env` and `signature` are created per fundef.
- Docs: the new header bullet and `///` docs match the code and stand alone. The tutorial (/home/jordy/Documents/imp-lang/docs/tutorial/function-bodies.md:15) still says a later `let` always shadows. The Plan leaves that to S12, but its S12 entry names the file `docs/tutorial/functions.md` for "Function bodies"; S12 should also list `function-bodies.md`.
- Plan and log: for S2 only `lower.rs` and the two golden cases changed; the `typecheck/` changes in the tree are S1's. The log lists no deviations and I found none.

Design-level: nothing new.

### S3 2026-12-30

Verdict: pass (one docs nit for F1; it does not block S4)

Tests: `scripts/test.sh` 582 passed, 0 failed. `cargo test --workspace` (incl. stdlib and examples): 0 failed, 1 ignored. `cargo fmt --check` is clean. No pre-existing failures seen. No tracked golden case changed.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/common/derivation.rs:334-355: the docs of the moved `Misuse` are half generalised. The enum doc now says "How a type misuses a name", but every variant still says "but the parameter is not ...". From S4 on, `body_var_misuse` returns it for body variables too. The `//!` header also describes only the derivation, not this second role (`pattern_uses`, `Misuse`). Fix: say "the variable" in the variants, and add one sentence to the header.

Checked:
- **Moves:** `Misuse` keeps its variants and messages. `pattern_uses` has the same body, now generic over `N: Copy`. No copy is left in `typepattern/validate.rs`.
- **`non_vector_rank`:** same conditions and texts as the old test in `check_bound`, so the bound errors are unchanged.
- **`FundefMut::signature_vars`:** covers `pattern_vars` plus every extent, rank and shape variable of `ret`, for array and tuple return types. It is computed per fundef.
- **`dead_code_removal`:** no change in behaviour. Until S4 every variable in `ret` is also in `pattern_vars`.
- **`constant_fold`:** no change in behaviour, from reading. A signature variable cannot yet be defined by a projection: the prelude emits none, and S2 rejects a top-level `let` that rebinds a signature name. A kept projection is not put in `subst`, so its uses still have a definition and the form stays SSA.
- **Extra program run to `constant_fold`, `dead_code_removal` and `refcount`:** tuple patterns with a tuple return type `(usize[n], i32[d:s])`. Ordinary projections are still substituted, and the `Let`s of `d`, `s` and `n` survive.
- **Plan and log:** all planned files changed, and I found nothing unplanned for S3. The other changes in the tree are those the log lists for S1 and S2. The log lists no deviations and I found none.

Note for S4 (not an S3 defect): two new pieces have no effect on any program yet, so no test would fail if they broke. They are the `ret` half of `signature_vars` and the `!self.signature[*lhs]` guard in `constant_fold`. The Plan's S4 cases `refcount/body_variables_of_a_tuple_pattern` and `optimise/dead_code_removal/body_variable_is_kept` are the first to exercise them. The S4 check should confirm that the tuple case fails without the guard. The headers of both optimisations do not mention the return type yet; the Plan assigns that to S4.

Design-level: nothing new.

### S4 2026-12-30

Verdict: pass (three small follow-ups for F1; none blocks S5)

Tests: `scripts/test.sh` 584 passed, 0 failed. `cargo test --workspace` (incl. stdlib and examples): 0 failed, 1 ignored. `cargo fmt --check` is clean. No pre-existing failures seen. No tracked golden case changed.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/typecheck/type_infer/body_variable_misuse.imp and caller_sees_body_variables_as_unknown.imp: nothing covers the edges of `body_var_misuse` (/home/jordy/Documents/imp-lang/imp_lang/src/typecheck/rules.rs).
   - Rule 4 says a body variable of unknown rank is accepted. No golden case or unit test has one. By reading, changing `is_scalar() != Some(false)` to `== Some(true)` would leave the tests green.
   - The minimum-rank error and `Misuse::ShapeNotUsize` for a body variable are not covered either.
   - The code is right for the first two today. With `fn g(i32[_:_] a) -> usize[_:_]`, `let o = g(a);` is accepted as an extent, a rank and a shape. With `-> usize[_>1:_]`, it is rejected as an extent and as a shape.
   Fix: add an accepted case (`.out`), and two lines to the `.err` case: a `usize[_>1:_]` value and an `i32` vector, each used as a shape.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/typecheck/type_infer.rs:121: this header line is about 140 characters, while the text around it wraps at 100. rustfmt does not catch it. Fix: rewrap the paragraph.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/typecheck/type_infer/copy_is_compared.imp: the description says "a pattern variable or a parameter", but only a copied parameter is tested. Fix: add `fn p(i32[k] a, i32[m] b) -> i32[o] { let o = k; b }`, or shorten the description.

Checked:
- **"Done when":** all four points hold.
  - `lower` shows `cat` with `-> usize[o]`.
  - A caller sees `usize[_]` (from `h` in my own program and the golden `transpose`/`bounded` calls).
  - `let o = 1.5;` used as an extent is an error.
  - The tuple-pattern `Let`s of `d` and `s` survive `refcount`.
- **The guard in `constant_fold` (open from the S3 check):** `body_variable_is_kept` does exercise it. By reading, without the guard `o` and `p` lose their `Let`s, and the validator's new return-type rule panics.
- **Copies:** a direct copy, a copy of a copy, and copies before and after a rebinding resolve as the Design says. A parameter reached only through a copy enters `pattern_vars` under its own name, and callers get its value (`copy(5)` is `usize[5]`; a copied `[1,2,3]` as a shape gives `i32[1,2,3]`).
- **Extra programs, run to `typecheck` and `codegen::llvm`, no panic or validator failure:**
  - body variables defined by `if`, by `while` and by a call of unknown rank
  - a recursive function returning `i32[d:s]`
  - a scalar body declared `i32[d:s]`
  - an overload family whose members copy different parameters
  - tuple return types, and a repeated `usize[o,o]`
- **Errors:** a body variable whose own typing failed gives only the original error.
- **Flat form:** still SSA. `return_type` creates no variables. Lowering state and `signature_vars` are per fundef.
- **Docs:** the headers of `lower`, `type_infer`, `ast/validate.rs`, both optimisations and `refcount` match the code and stand alone.
- **Plan and log:** only planned files changed for S4. The log lists no deviations and I found none.

Not findings, planned for later steps:
- A misused copy is still accepted when the body's type does not contradict it: `fn f(f64 x, i32[_] a) -> i32[o] { let o = x; a }` compiles, and so does a `usize[2] x` copied as an extent. The signature rules go by name until S10 (D12). Before S4 the same programs were accepted with `o` erased. In my runs the caller saw `_`, with no crash.
- For the same reason the Design's `same` (`let e = d;` with `-> i32[e:s]`) is still rejected until S10.
- Undefined names in a return type are still erased, until S11.

Design-level: nothing new.

I wrote test programs only under /tmp/claude-1000/s/505321257542/scratchpad and changed nothing in the repository. One of my commands contained an `rm` of my own scratch files and was blocked. I reran the programs from a new directory without it, so those files are still there.

### F1 2026-12-30

Verdict: pass (one optional docs nit)
Tests: `scripts/test.sh` 584 passed, 0 failed; no pre-existing failures seen. `cargo fmt --check` is clean. I did not run the stdlib and example tests: by file times, F1 touched only docs in `src/`, plus golden cases.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/typecheck/type_infer.rs, header, bullet "A declared return type is proven when ...": it gives `rules::contradicts` as the reason that an `i32[d:s]` body may not be declared `i32[5]`. In fact `may_have_rank` rejects it first, because a named segment never proves a known rank, and the message is "cannot prove the return type". The bullet never states that rule, so it does not explain why `fn f(i32[d:s] x, usize n) -> i32[n] { x }` is also rejected (I ran it: "cannot prove"). Suggested fix: after "a rank that the body's type may have is trusted (`rules::may_have_rank`)", add "a named segment such as `d:s` may not have a known rank", and use an example like `i32[2,d:s]` against `i32[3,d:s]` for `contradicts`.

F1 items, all applied:
- S1.1, S1.2: `return_constant_contradicted` has `j` (`u32[5]`) and `k` (`i32[_]` to `i32[3]`), both with "cannot prove".
- S1.3: the header bullet and the Limitations both say that a known rank is trusted too, with `i32[n]` as an example.
- S2.1: `dup` gives only the duplicate error.
- S2.2: both `signature_name_*` cases open with a `//!` description that matches their content.
- S2, plan: the S12 entry lists `docs/tutorial/function-bodies.md`.
- S3.1: the `Misuse` variants say "the variable", and the `derivation.rs` header mentions `pattern_uses` and `Misuse`.
- S4.1: the new `body_variable_of_unknown_rank` uses a `usize[_:_]` value as an extent, a rank and a shape. Its `.out` shows the three variables really have type `usize[_:_]`. `body_variable_misuse` has the `usize[_>1:_]` and `i32` vector cases, both used as a shape.
- S4.2: the long header line is rewrapped, and no added comment line is over 100 characters.
- S4.3: `copy_is_compared` has `p`, a copied pattern variable, reported as `i32[k]`.

Plan and log: by file times, the only source files changed after S4 are `typecheck/type_infer.rs` and `common/derivation.rs`, as the log says. The log lists no deviations and I found none.

Note for S7 and S11, not a finding: `body_variable_of_unknown_rank` and `body_variable_misuse` have wildcards in return types (`usize[_:_]`, `usize[_>1:_]`, `i32[d:_]`), as `return_constant_trusted` already does. S7 has to rewrite them so that the callers still see an unknown rank (its rewriting rule 2). Otherwise they stop testing the S4.1 edges.

Design-level: nothing new.

My test programs are only under /tmp/claude-1000/s/505321257542/scratchpad. I changed nothing in the repository.

### S5 2026-12-30

Verdict: pass (no findings)
Tests: `scripts/test.sh` 584 passed, 0 failed. `cargo test` for `stdlib` and all 12 examples: every one passes, with 1 ignored test in potts. No pre-existing failures seen.

Findings: none.

What I checked:
- **Plan:** the diff in `stdlib/` and `examples/` is exactly the five planned functions: `cat`, `path`, `draw_cells`, `init_cells` and `seed_arr`. Nothing unplanned changed there.
- **Done when:** I listed every bracketed return type in the 13 `.imp` files, including tuples and multi-line signatures. None contains a wildcard. Every name comes from an argument or a top-level `let`. The five copies of `cat` in the examples and all `transpose` functions already had their `let`.
- **Semantics:** the new `let`s hold the same values as the expressions they replace, so shapes are unchanged:
  - `h` and `w` replace the inline products in `draw_cells`.
  - `o` replaces `n+m` in `cat`.
  - `n` was already defined in `path` and `init_cells`.
- **Rule 3:** none of these functions defines a signature name twice.
- **Flat form:** `scripts/run.sh ... refcount` shows `-> u32[h,w]`, `-> usize[n]`, `-> usize[n,n]` and `-> u64[d:shp,4]`. The `seed_arr` body is `u64[_:_]`, so its return type is accepted through the trust rule (rule 5), as intended.
- **Tests:** `test_seed_arr` compares shape and data for a rank-0 frame, an empty one, and ranks 1 to 3. This matters because the trailing `4` is now trusted, not proven. `path` is tested empty and non-empty, and `draw_cells` and `init_cells` have tests too.
- **Comments:** the outdated TODO in `xoshiro.imp` is gone, and no comment refers to design questions.
- **Implementation log:** it lists no deviations and I found none. Its one remark, that the upper bounds in `cat` and `draw_cells` use the new variables, matches the code and the Design's `cat` example.

Design-level: nothing new.

I changed no tracked or untracked source file. `git status` was the same before and after the example tests. The only file I wrote is `/tmp/claude-1000/s/120098555189/scratchpad/before`.

### S6 2026-12-30

Verdict: pass (nits only; one logged deviation needs the user's approval)
Tests: `scripts/test.sh`: 584 passed, 0 failed. No pre-existing failures seen.

What I checked:
- I scanned every `fn ... -> T[...] {` snippet in `imp_lang/src/**/*.rs` with a script. The only wildcards or undefined names left in return types are in `ast/show.rs` and `parse/parser.rs`, which the plan excludes.
- I ran 11 functions, taken from or modelled on the rewritten snippets, to `typecheck`. The types that the tests rely on are unchanged: callers of `three()` and `g` in the cell-shape tests still see `i32[_]`, and `bar` in the `resolve_dispatch` header still infers `y: i32[3] = id@1(a)`.
- In the diff, assertions change only in the two quoted return types `i32[d>0:s]` and `i32[d:s]`. No counts changed.
- S6's changes stay within its listed files.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/docs/design/return-patterns.md, Implementation log S6, "Deviations": three deviations are listed, and none has a matching answered question.
   - The first departs from the plan's rewriting rules. A computed shape is written as a constant or a parameter (`usize[n,3]`, `usize[5]`, `i32[2,d:shp]`), where rule 2 asks for body variables. Rule 4 says to stop and report when no rule fits.
   - I think the choice is right: these types are more precise, and either proven or true. It also matters for S7, which uses the same rules.
   - Fix: have the user approve it, and add it to the rules before S7 starts.
2. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs:1123 (`cell_shape_aborts`): `g` now promises `i32[o]` with `let o = 2;`, but returns an `i32[3]` when `i != 0`.
   - The original `i32[_]` made no false promise. The test still works, because callers see `_`. It would break once body variables are compared with the result (deferred in Q1), and the wrong promise is not mentioned.
   - Fix: `let r = if ...; let o = @selVxA([0], @shapeA(r)); r`. Keep it on the same source line, because the expected message names line 3. Otherwise, say in the comment that the promise is deliberately wrong.
3. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs:844-848 (`SEL`): `cat` defines `let o = @addSxS(n, m);`, but its last upper bound still repeats `@addSxS(n, m)`. The stdlib's `cat` now uses `[o]`, and the comment calls this a copy of it.
   - Fix: use `[o]`.
   - Pre-existing: the comment tells readers to keep it in sync with `examples/cells/src/cells.imp`, which does not exist. This could go to TODO.md, or point to the stdlib.
4. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/typecheck/type_infer.rs:769: the comment "A named rank without a shape variable" no longer matches the return type `i32[d:s]`. The case still tests the same thing, because `s` is erased before the comparison.
   - Fix: "A named rank whose shape is a body variable."
5. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs:2732 (`arrays_are_counted`): `let o = 2;` looks like an oversight next to `i32[_] a`. The reason, that naming the extent would allocate and change the counts, is only in the design doc.
   - Fix: add half a sentence to the test's doc comment.
6. [severity: nit] `codegen/llvm/clone.rs` and `codegen/llvm/tensor.rs`: about 25 snippet lines are now 102 to 149 columns wide, for example tensor.rs:1005 and tensor.rs:734. They repeat `let e = @dimA(x); let t = @shapeA(x); x`, which hides what each test is about.
   - Fix: break them as `dry_run_that_aborts` does, except where a test asserts a source line number.

### S7 2026-12-30

Verdict: pass
Tests: `scripts/test.sh`: 584 passed, 0 failed. No pre-existing failures seen. I did not run the stdlib/examples `cargo test`, because S7 does not touch them.

What I checked for S7:
- **Coverage:** a throwaway script went over the signatures of all 540 functions in the golden cases outside `tests/parse/`. No return type has a `_`, and none names something that is neither in the arguments nor in a `let`. Its only hit was a false match on an intrinsic declaration. The script does not tell a top-level `let` from a nested one. I saw no nested-only case in the diff, and S11 will catch any that remain.
- **`tests/parse/` and `typepattern/analyse/`:** unchanged.
- **Promises are true:** I read every rewritten return type. Each one holds for every call that returns, including the subtle ones: `while_update_must_refine_the_state_type::ok` (a constant condition, so it returns only when the loop runs zero times), `one_branch`, `tuple_conditional_is_one_tuple`, `[x, a] -> i32[2]`, and the `i32[0,2,d:s]` dry-run cases.
- **Tests keep their subject:** the dry-run and clone cases still have open `_:_` cells where they need them. `wrapper_call_typed_as_the_join`, `less_precise_fold_result_widens_the_accumulator` and `while_state_of_a_computed_init_is_all_wildcard` still show `i32[_]` for the inner value. The negative line in `fresh_index_vector_does_not_capture_a_user_name` was correctly moved to `usize[m]`; with `usize[_]` it could no longer fail.
- **`.out`/`.err` changes:** only the kinds "Done when" allows, plus blank lines that split fragments around the added prelude statements. `body_variable_of_unknown_rank` still shows `usize[_:_]` for its body variables.
- **Implementation log:** the S7 deviations are accurate. None needs a new question: they are covered by rule 1 as amended in Q27, or are mechanical.

Findings (both optional, suitable for F2):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/typecheck/type_infer/body_variable_of_unknown_rank.imp:8: `main` promises `i32[o, d:s]` for `a`, with `o`, `d` and `s` computed from the unrelated `x`. Rewriting rule 2 wants a comment when a promise is not the real shape. The file comes from F1, not from the S7 rewrite, but S7 names it. The same holds for `i32[o, p]` = 2, 3 in /home/jordy/Documents/imp-lang/imp_lang/tests/optimise/dead_code_removal/body_variable_is_kept.imp:3. Fix: add "The promise is not checked" to each `//!` header.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/codegen/llvm/no_dry_run_for_closed_cells.imp:4: `cat` defines `o` but still repeats `@addSxS(n, m)` in the upper bound. The stdlib's `cat` uses its body variable there. Fix: write `[n] <= [i] < [o]`.

### F2 2026-12-30

Verdict: pass (one optional docs nit)
Tests: `scripts/test.sh`: 584 passed, 0 failed. No pre-existing failures seen. `cargo fmt --check` is clean. I did not run the stdlib and example tests, because F2 touches only test snippets, comments and golden inputs.

Findings (most severe first):
1. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs:2725: the new doc comment says "`id` returns a body variable, `let o = 2;`". `id` returns `a`; only the extent in its return type is a body variable. Suggested fix: "The return type of `id` names a body variable, `let o = 2;`, because naming the extent of `a` would allocate and change the counts."

F2 items, all met:
- **F1.1:** the `type_infer.rs` header bullet says that a named segment never proves a known rank, and uses `i32[2,d:s]` against `i32[3,d:s]` for `contradicts`. I ran its examples:
  - `i32[2,d:s]` declared `i32[3,d:s]` gives "contradicts the return type".
  - `i32[d:s]` declared `i32[5]` or `i32[n]` gives "cannot prove the return type".
  - `i32[_:_]` declared `i32[n]` is accepted.
- **S6.2:** `g` in `cell_shape_aborts` now makes a true promise, on the same source line, so the asserted `<input>:3` still holds. In my run its caller still sees `i32[_]`, which the test relies on.
- **S6.3:** `cat` in `SEL` uses `[o]`. The comment points to `stdlib/src/stdlib.imp`, whose `cat` and two `sel` functions have the same structure. No reference to `examples/cells` is left in `imp_lang/`, `stdlib/`, `docs/develop/` or `TODO.md`.
- **S6.4:** the comment reads as the plan asks.
- **S6.5:** the reason is there; see finding 1 for its wording.
- **S6.6:** no line over 100 columns is left in `clone.rs`. Two are left in `tensor.rs` (839 and 1140), both in tests that assert a source line number, which the item allows.
- **S7.1, S7.2:** both `//!` headers say that the promise is not checked, and `cat` in `no_dry_run_for_closed_cells.imp` uses `[n] <= [i] < [o]`.

Expected outputs: by file times, no tracked `.out` or `.err` file changed after S7.

Plan and log: by file times, F2 changed only its planned files and the design doc. The log lists two deviations, and neither needs an answered question:
- F1.1 needed no edit. The header does contain what the item asks for. I cannot tell from the working tree when that text was written.
- The `shape_overflow_aborts` line stays long. This falls under the exception in S6.6.

Design-level: nothing new.

My test programs are only under /tmp/claude-1000/s/120098555189/scratchpad/f2. I changed nothing in the repository.

Finding 1 is fixed with the suggested wording (main session, after the check).

### S8 2026-12-30

Verdict: pass
Tests: scripts/test.sh: 584 passed, 0 failed. No pre-existing failures.

Scope checked:
- S8 is a pure refactor, and I found no behaviour change in the diff. The `Misuse` and `pattern_uses` moves in the same diff belong to S3.
- `rank_mismatches`, `return_clashes`, `clash_span` and `misused_params` take `&[Param<N>]`, i.e. `(N, &Type<N>, Span)`. The first two also take `&[Type<N>]`. Only `rank_mismatches` (with `show_rank`) needs the show function. This matches the plan.
- By modification time, `validate.rs` is the only source file changed after F2.
- I ran a 7-function program to `typepattern::validate`. It covered rank and bound mismatches, clashes in the parameters and completed by the return type, misuse in a parameter and in the return type, and a tuple return type. Every message and span was correct.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/typepattern/validate.rs:245 (doc of `rank_mismatches`): it does not mention the new `show` and `ret_span` parameters. Suggested fix: add "`show` gives a variable's name for the messages; mismatches in `ret_types` are reported at `ret_span`."

Notes for S10 (not defects of S8):
- The log says `ambiguous_splits` still takes a `ParseFundef`. That is within the plan, which does not list it, so it needs no question.
- `validate_fundef` also still pushes raw names into `PatternError` (`OwnPattern`, `Misused`, `Clash`, `Misfit`, `AmbiguousSplit.vars`). With `VarId` keys, S10 must pass each of these through `show`.
- The module header names `ParseFundef::ret_span` and `ast::ParseProgram`. Both become stale in S10.

### S9 2026-12-30

Verdict: pass
Tests: `scripts/test.sh`: 586 passed, 0 failed. `cargo build -p imp_lang` gives no warnings. No pre-existing failures.

S9 meets its plan entry and D5:
- Only the four planned source files change, and every `match` on `VarKind` is handled.
- Nothing outside the unit tests creates a `PatternVar`.
- `Validator::fundef` defines each `PatternVar` before the body's scope opens. It is therefore in scope everywhere, and a `Let`, `iv`, closure parameter or `Param` that also defines it breaks `defined at most once`.
- By reading, both new tests would fail without the rule. I did not run a mutation, since that means editing the repo.
- The `//!` header of `validate.rs` matches the code. The log lists no deviations, and I found none.

Findings (all optional, none blocks S10):
1. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs:630: `a_used_pattern_var_needs_no_let` only uses an unnamed `PatternVar` as the body's result.
   - It does not cover the case S10 relies on: an entry of `pattern_vars` that has no `Let`, is named in a parameter type or the return type, and is used in a nested block or closure. The updated `pattern variable defined` rule has no direct test for a `PatternVar`.
   - Fix: insert the variable in `pattern_vars` and name it in `f.ret`, for example with the existing `return_extent` helper. S10's golden cases will also exercise this.
2. [severity: design, minor] /home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs:316: the validator does not require a `PatternVar` to be an entry of `pattern_vars`, although its doc calls it "a pattern variable". The test in finding 1 relies on that gap.
   - If S10's `lower` creates one and forgets to register it, only a type that names it would be caught. A plain use would pass.
   - Fix: check membership in the same loop, or accept it, because `analyse` asserts at its end that no `PatternVar` is left.
3. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/vars.rs:19: `#[allow(dead_code)]` gives no reason, while the other uses in `ast/` do (`vars.rs` `fresh_typed`, `ast.rs:25`, `fundef.rs:265`). Add one, such as `// no pass creates one yet; the validator's tests do`. S10 must remove the attribute anyway.

Reminder for S10, not a defect here: the validator accepts a `PatternVar` in every invariant, including `Typed` and `Counted`. Only the assertion at the end of `typepattern::analyse` (D5) keeps one from reaching codegen without a value, so S10 must include it.

### S10 2026-12-30

Verdict: pass (one doc fix and a few nits, all suitable for F3)
Tests: `scripts/test.sh`: 586 passed, 0 failed. `cargo test` passes in `stdlib` and all 12 examples (1 ignored in potts). No pre-existing failures.

What I checked:
- **Plan and D1, D5, D6:** the pipeline, `Pass::ALL` and `scripts/phases.sh` show the new order. `shape_prelude` and the `allow(dead_code)` on `PatternVar` are gone. `analyse` asserts that no `PatternVar` is left. `Substitute` overrides only `visit_use_mut`, and handles parameter types, `ret`, `pattern_vars` and annotations by hand. State is per fundef, and the output is still SSA.
- **Snapshots:** no pre-S10 tree exists, so I could not repeat the log's before/after comparison. Instead I built HEAD (before S1) in my scratchpad and compared 1323 outputs on the current programs: old `lower` against new `typepattern::analyse`, and each pass from `typecheck::validate_intrinsics` to `refcount` with itself.
  - I masked variable numbers, `// pattern vars:` comments and declared return types.
  - 18 programs still differ. From the first lines of each diff, they look like S1/S4 effects (body variables kept, programs HEAD rejects) or `copies_are_accepted`, which needs S10. I did not read every diff in full.
- **Own programs:** a replaced variable used in a conditional, `while` closures, a comprehension bound and body, `debug_print`, and tuple return types; replacement of `d>0`; a closure parameter shadowing a replaced variable; copies of copies; a parameter rebound after being copied; clashes, ambiguous splits and own-pattern errors. The accepted programs gave correct output (most run through `codegen::llvm`), and the rejected ones gave the expected message and span.
- **Log deviations:** all are comment-only or mechanical. None needs a question.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:235 (`signature_type`): the doc says "any other name becomes `_`, an unknown rank, or an unknown shape". Since S10 that cannot happen: every name in a parameter type is either a named parameter or a new `PatternVar`, and both are in `pattern_vars`. The silent erasure would also hide a future bug. Fix: use `map_vars` with an `expect`, and reword the doc. `return_type`'s doc says "erased as in `signature_type`", so it needs its own wording until S11 removes the erasure.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/typepattern/validate.rs (`PatternError::Clash`): the message calls a body variable a "pattern variable". `fn g(i32[n] x) -> i32[o:o] { let o = 1; x }` gives "pattern variable `o` is used both as a number ... and as a shape", but the Design and glossary say `o` is a body variable. This predates S10, but the `VarId` keys now make it easy to tell them apart. Fix: say "`o` is used both as ...".
3. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/typepattern/analyse/equal_variable_is_replaced.imp: it covers the planned uses, but not a replaced variable in a tuple return type, a rank position of the return type (`i32[d:v,m]`), or reached through a copy (`let o = d;` with `-> usize[o]`). `ret` is rewritten by hand, so a second function is worthwhile: `fn g(usize[k] v, i32[d:v, e:t] a) -> (usize[o], i32[d:v,p:t]) { let o = d; let p = e; (v, a) }`. It works today and gives `(usize[k], i32[k:v,e:t])`.
4. [nit] Golden case `typepattern/analyse/no_pattern_variables_no_prelude`: its name still says "prelude", as the log admits. Rename it, for example to `no_pattern_variables_no_lets`.
5. [nit] Lines over 100 columns from this step: the **Runs** line in /home/jordy/Documents/imp-lang/imp_lang/src/typecheck/validate_intrinsics.rs:7, the header of `common/derivation.rs` (line 4), and the doc of `ParseFundef::show` in `ast/node/fundef.rs`. Rewrap them.

For S11 and S12, not defects of S10:
- The header of /home/jordy/Documents/imp-lang/imp_lang/src/ast.rs (lines 3-4) still says `typepattern` extends the parse form. S12 lists that file.
- `lower` errors now hide `typepattern::validate` errors in the same file; before, it was the other way round. This follows from D1. Once S11 adds errors to `lower`, golden cases that mix both kinds will show only the `lower` ones.

### F3 2026-12-30

Verdict: pass (one optional test nit)
Tests: `scripts/test.sh`: 588 passed, 0 failed. No pre-existing failures. `cargo fmt --check` is clean. I did not run the stdlib and example tests, because F3 changes only one message, a validator rule, an `expect`, comments and golden cases.

Findings (most severe first):
1. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs, `a_pattern_var_in_the_return_type_and_a_nested_block`: the loop sets the nested block's result with `if let ... Expr::Tensor(t)`. If `sample()` ever loses its top-level comprehension, the test still passes without testing the nested use. By reading, it does match today (`w` in `f@0`). Suggested fix: use `find_map(..).expect("f@0 has a comprehension")`.

F3 items, all met:
- **S8.1:** the doc of `rank_mismatches` explains `show` and `ret_span`.
- **S9.1:** the new test has a `PatternVar` that is in `pattern_vars`, has no `Let`, and is used in the return type and a comprehension body.
- **S9.2:** `Validator::fundef` rejects a `PatternVar` that is not in `pattern_vars`. The header says so and `pattern_var_outside_pattern_vars` tests it. `a_used_pattern_var_needs_no_let` now registers its variable.
- **S10.1:** `signature_type` uses `map_vars` with an `expect`. By reading, the `expect` cannot fail: every name in a parameter type is either a parameter or gets a `PatternVar`, and both are put in `pattern_vars` first. Erroneous signatures also gave normal errors, not a panic: a duplicate parameter used in its own pattern, a `_` parameter, and a parameter in its own pattern. `return_type` keeps its erasure and has its own wording.
- **S10.2:** the message reads "`o` is used both as ...", also for a body variable (`fn g(i32[n] x) -> i32[o:o] { let o = 1; x }`). No old wording is left in the `.err` files.
- **S10.3:** the new function `g` in `equal_variable_is_replaced` covers a tuple return type, a replaced variable as a rank, and one reached through a copy. The output is correct: `(usize[k], i32[k:v,e:t])`. A variant of mine with a copy of a copy, a conditional and a comprehension bound was also correct through `typecheck::type_infer`.
- **S10.4:** the case is renamed, and no comment in `ast/{show,visit,rebuild,clone}.rs` says "prelude" any more.
- **S10.5:** the named lines are rewrapped. The long lines left in the F3 files are outside this item.

Scope and log:
- There is no pre-F3 tree, so I judged scope by file times. They fit the plan: only the planned source files, `equal_variable_is_replaced`, and `.err` files under `typepattern/validate/` changed after S10. The runner appears to have rewritten all of those `.err` files, so the times cannot show which ones changed in content.
- The log lists two deviations (a rustfmt join, and the local `prelude` in `show.rs` keeping its name). Both are mechanical, and neither needs a question.

Design-level: nothing new.

My test programs are only in /tmp/claude-1000/s/746630005764/scratchpad/f3. I changed nothing in the repository.

Finding 1 is fixed as suggested (main session, after the check): 588 tests pass.

### S11 2026-12-30

Verdict: pass (one test gap and nits, all suitable for F4)
Tests: `scripts/test.sh`: 588 passed, 0 failed. `cargo test` passes in `stdlib` and all 12 examples (1 test ignored in potts). `cargo fmt --check` is clean. There are no pre-existing failures.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/typecheck/return_patterns.imp, `wrap`: it uses `let r = a;`, but the Design's example is `let r = g(a);`. `let r = a;` is a copy, so `r` is the parameter itself. The case therefore does not cover the point of the example, a call result whose shape is unknown up front and is named afterwards. The log lists the `seed_arr` simplification but not this one. The Design's version does compile through `codegen::llvm`. Fix: add `fn g(i32[d:s] a) -> i32[d:s] { a }`, use `let r = g(a);`, and update the `.out`.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/typepattern/validate.rs:8: "no return type contains a wildcard" was inserted without rewrapping, so the header line is 132 columns. Line 40 is also too long (107), but it was in HEAD already. Fix: rewrap both.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/lower/undefined_name_in_the_return_type.imp: every undefined name is an extent. An undefined rank and shape (`-> i32[d:s]`) are not covered. By hand they work: one error each for `d` and `s`. Fix: add one such function.
4. [docs] /home/jordy/Documents/imp-lang/TODO.md, for S12: two items quote signatures that are now illegal and are not in S12's TODO list. They are line 30, `fn f() -> i32[_>0:_] { 5i32 }`, and line 89, `foo(i32[5], i32[5]) -> i32[_]`. Line 30 is a closed item, so rewording line 89 matters more. Fix: use a body variable there.

What I checked:
- **Rejected Design examples:** `a` to `m` and `o` to `q` each give the intended error at the expected place. In `h`, I replaced `+` with `@addSxS`.
- **Accepted Design examples:** all compile through `codegen::llvm` in one file, with small local definitions of `+`, `-`, `set`, `reverse`, `advance` and `g`. I compiled them but did not execute them.
- **The Design's table for bodies of unknown rank:** every row gives its result.
- **Undefined names:** reported once per name, before the body's errors. Also rejected: a name bound only in a comprehension body, an index variable, and the function's own name. A body variable from a tuple pattern is accepted.
- **Wildcards:** `has_wildcard` covers the extent, rank and shape positions, including `_>0:s`, `2:_` and tuple elements, with one error per fundef. A wildcard together with a misused parameter (`i32[x:_]`) gives both errors.
- **Error order across passes:** `usize[o,_]` with an undefined `o` shows only the `lower` error until that is fixed. This follows from D1 and is not a defect.
- **Remaining wildcards in return types:** in the `.imp` and `.rs` sources I found them only in the new rejection case, one rejected example in a header, and parse-only tests.

Scope and log: the edit to a unit test in `typecheck/rules.rs` is outside the step's file list, but it is logged and necessary, because that test used undefined names. No deviation needs a question. The `lower` and `validate` headers match the code.

Design-level: nothing new. A wrong promise is still undefined behaviour in callers, as the Design accepts.

I changed nothing in the repository. My test programs are in /tmp/claude-1000/s/751924731862/scratchpad/t and /tmp/claude-1000/s/751924731862/scratchpad/r.

### S12 2026-12-30

Verdict: pass for every edited file. One planned item, `CLAUDE.md`, is still open and needs the user.
Tests: `scripts/test.sh` 588 passed, 0 failed; no pre-existing failures seen. `mdbook build docs` succeeds (built into the scratchpad). "return-only" occurs only in `docs/design/`. I did not run the stdlib and example tests, because S12 changes only docs and one `//!` header.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/CLAUDE.md:31 and :40: a planned S12 file is not updated, and is now wrong. It says the parse form runs "parse up to `typepattern::analyse`", and lists `typepattern/` before `lower.rs`. Every agent reads this file first. The log records the omission as a deviation, but no question covers it and F4 does not list it, so it will get lost while S12 is ticked. Fix: ask the user to make or approve this edit, and track it (a question or an F4 item):
   - line 31: "(`ParseExpr`, ..., `parse` to `lower`) is not generic"
   - line 40: "`parse/` scan-parse, `lower.rs` parse form to flat form, `typepattern/` type patterns, `typecheck/` ..."
2. [nit] /home/jordy/Documents/imp-lang/docs/glossary.md:87-91: the "Body variable" entry says a caller sees it "as `_` in `usize[o]`". The old text also gave `_:_` for a segment, and that is lost. Suggested: "as `_` in `usize[o]`, and as `_:_` in `i32[d:s]` when both are body variables". The first line of the entry is also broken early ("a name bound by a"); rewrap it.
3. [nit] /home/jordy/Documents/imp-lang/docs/glossary.md:50-58: the "Extent pattern" and "Segment pattern" entries allow `_` without saying that a return type may not contain it. The tutorial says so, but the glossary does not. Suggested: add "Wildcards are not allowed in return types."

Checked against the compiler, with programs in the scratchpad:
- **Body variables:** the new `cat` compiles, and a call to it has type `usize[_]`. A copy `let o = n;` gives `usize[n]`, and `copy(5)` can be returned as `usize[5]`.
- **One definition:** rebinding a pattern variable, defining a body variable twice, and an indexed `let` on one are all errors. A name bound only in an `if` branch is "not defined".
- **Trust and proof:** a known-rank `i32[n]` body declared `i32[5]`, a named extent against a constant, and an unproven scalar are all errors. The `i32[m]` against `i32[n]` example gives the documented error.
- **TODO.md:** the repeated body variable (`i32[o,o]` for a 2x3 literal) and the comprehension of unknown rank declared `i32[n]` are both accepted, as the items say. In the generated IR for `wrap`, the call is followed by the `dim` and `shape` computations, so the lost tail call is real. The item agrees with the header of `refcount.rs`.
- **architecture.md and the `ast.rs` header:** the pipeline order matches `lib.rs`, and `shape_prelude` is gone from both the code and the docs.
- **Other tutorial chapters:** no bracketed return type in them has a wildcard or an undefined name.

Plan and log: apart from `CLAUDE.md`, all S12 files are done and I saw nothing unplanned. Dropping the code name `ParseFundef::shape_prelude` from the glossary is right, since the field no longer exists. The TODO.md items that quote illegal return types are already in F4 (S11.4).

Design-level: nothing new.

My mistake, already cleaned up: `$TMPDIR` is unset here, so a failed `cd` made me write four test programs, `a.imp` to `d.imp`, into the repository root. I confirmed that they were untracked and mine, and moved them to /tmp/claude-1000/s/751924731862/scratchpad/s12. `git status` shows no leftovers, and no existing file was touched. The same unset variable made one `mdbook` call target `/book`, which failed on permissions. The checker prompt tells agents to use `$TMPDIR`, so other checkers can hit this too.

### F4 2026-12-30

Verdict: pass (two wrapping nits, neither blocks)
Tests: `scripts/test.sh`: 588 passed, 0 failed; no pre-existing failures seen. `cargo fmt --check` is clean. `mdbook build docs` succeeds (built into the scratchpad). I did not run the stdlib and example tests, since the only source edit I found in F4 is a `//!` header.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/TODO.md:93: the edit for S11.4 left this line at 122 columns. HEAD's `TODO.md` has no line over 100. Lines 30-31 (the closed item) are also broken early. Fix: rewrap both items.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/typepattern/validate.rs, header, "Implementation": the paragraph still breaks early after "adds the names that clash". No line in the file is over 100 columns any more, so S11.2 is met as written. Fix: rewrap the paragraph if the header is edited again.

Checked per item:
- S11.1: `wrap` in `typecheck/return_patterns` now uses `let r = g(a);`. The `.out` shows a real call with result `i32[_:_]`, with `d` and `s` computed from `r`, so it covers the Design's example.
- S11.2: done, apart from the nit above.
- S11.3: `rank_and_shape(i32[n] a) -> i32[d:s]` gives one error each for `d` and `s`, at the return type. My own variants also behave: a tuple return type with a repeated undefined shape, and a bounded undefined rank `q>0:t`, report each name once.
- S11.4: both `TODO.md` items are correct. `foo(i32[5], i32[5]) -> i32[k]` with a body variable `k` compiles through `typecheck`. The closed item says that a return type may no longer contain `_`, and `i32[_>0:_]` is indeed rejected.
- S12.1: `CLAUDE.md` has the right range for the parse form and the right phase order, matching D1. The step records that this was done in the main session with the user's approval.
- S12.2: the glossary claim is right. A call to a function returning `i32[d:s]`, with both as body variables, has type `i32[_:_]`.
- S12.3: both entries say that return types may not contain a wildcard, which matches the compiler.

Scope and log: by modification time, the only expected outputs changed in F4 are the two named cases (`return_patterns.out` and `undefined_name_in_the_return_type.err`). I saw nothing unplanned. F4 has no separate diff against S12, so this rests on file times and on reading the files. The one logged deviation (S12.1) is what the step itself prescribes, so it needs no question.

Design-level: nothing new.

I changed nothing in the repository. My test programs are in /tmp/claude-1000/s/751924731862/scratchpad/f4.

Finding 1 is fixed as suggested (main session, after the check).

### Feature 2026-12-30

Verdict: pass (three small follow-ups, none blocking)

Scope: the working tree has no uncommitted feature code. The whole feature is commit 5780138, so I reviewed `git diff dd966e1 HEAD`. The only uncommitted changes are three files in `.claude/agents/`, which I did not review.

Tests: `scripts/test.sh`: 588 passed, 0 failed. `cargo test --workspace` (stdlib and all examples): 0 failed, 1 ignored. `mdbook build docs` succeeds (built into the scratchpad). No pre-existing failures seen.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/typepattern/analyse/equal_variable_is_replaced.imp: this is the only test I found where `analyse` replaces a pattern variable by an equal one (`d` by `k` in `usize[k] v, i32[d:v, m] a`), and it stops after `typepattern::analyse`. The S10 log also says that no snapshot program has a replaced variable. The point of the replacement, that `type_infer` accepts `-> usize[d] { v }`, is therefore untested, as are the hand-set `usize` type of the unused `d` and later passes. It works today: my variants, with a closure, an `if`, a copy and a caller, pass `refcount` or `codegen::llvm`. Fix: add a golden case for `u` plus a caller, up to `typecheck` or later.
2. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/common/derivation.rs:8: "`Ustr` in the parse form, `VarId` in the flat form" is stale. Since `lower` moved, every compiler pass calls `derive` with `VarId`; I found `Ustr` only in this file's unit tests. The type parameter `N` in the helpers of `typepattern/validate.rs` (added in S8 for the move) likewise has only one instance now. Fix: correct the sentence, and optionally make those helpers use `VarId`.
3. [nit] /home/jordy/Documents/imp-lang/docs/design/return-patterns.md, Implementation log: the deviations under F2, S8, S10, F3, S11 and S12 have no matching answered question or recorded approval, except the `CLAUDE.md` one. Q27 covers only S6 and S7. All are harmless (extra comment edits, a helper left for a later step, test helpers), but the log template asks for the user's approval before check. Fix: have the user approve them in one line.

Checked:
- All 16 rejected Design examples (`a` to `q`) give the intended error at the right place. The accepted examples are in the golden case `typecheck/return_patterns`, some with small substitutes for helpers.
- Rule 5: my variants of the table rows give the Design's results, including scalars, `i32[0:s]`, a base type mismatch and a tuple element.
- Rule 3 and copies: rebinding before and after a copy, copies of copies, and a copy of a `usize[_:_]` argument used as a shape (rejected, Q26). `copy(5)` is `usize[5]`, and a vector copied into a shape gives the caller `i32[3,4]`.
- Undefined names are reported once each, before the errors of the body.
- Body variables from tuple patterns keep their `Let`s through `constant_fold`, `dead_code_removal` and `refcount`. Overloads, recursion and `while` with body variables compile to LLVM IR or an object. I did not execute my own programs; running code is covered only by the existing tests.
- State is per fundef, `Substitute` overrides only `visit_use_mut`, and the validator covers `PatternVar` and body variables in `ret`.
- `//!` headers otherwise match the code. The new comments cite no question or decision numbers. "return-only" occurs only in `docs/design/`.

Design-level (accepted in the Design, no action needed now):
- Return types are weaker as evidence than they look. `let o = 3;` with a body of another length is accepted, and so is `i32[5]` for an `i32[_:_]` body; a wrong one is undefined behaviour in callers with no run-time check. An optional check of the declared return type under the existing `--checks` flag would catch both without a better type system. Consider adding that to the TODO.md item on proving constants.
- Messages name a copy by what it copies: `fn m(usize n, i32[m] b) -> i32[o] { let o = n; b }` reports "return type `i32[n]`" while underlining `i32[o]`. This is documented, but will confuse users. A note such as "`o` is a copy of `n`" would help.

I changed nothing in the repository. My test programs are in /tmp/claude-1000/s/617401205432/scratchpad.

### F5 2026-12-30

Verdict: pass

Tests: `scripts/test.sh`: 588 passed, 0 failed. `scripts/check.sh`: ok. No pre-existing failures seen. I did not run the stdlib or example tests.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/TODO.md:28 and :31: two TODO edits (the `--checks` suggestion, and the messages that name a copy) are in the working tree. F5 lists neither the file nor these items, and its log says "Deviations: none". Both follow from the design-level notes of the "Feature 2026-12-30" check, and the message quoted in the second one is accurate (I ran `fn m`). Suggested fix: add a line to the F5 log saying who made these edits, for example the main session.

Checked:
- **Feature.1 (golden case):** it covers everything the plan asks for.
  - `plain` leaves `d` otherwise unused. `captured` uses `d` in a closure and through the copy `c`. `caller` gets `(usize[1], usize[1])`.
  - The program also compiles through `codegen::llvm`; I did not execute it.
  - The test fails when the feature breaks. In a scratch copy of the repository I made three separate breaks in `typepattern/analyse.rs`: no substitution in `ret`, no substitution in the body, and no `usize` type for the replaced variable. The case failed each time.
- **Feature.2 (`derivation.rs` header):** the new sentence is correct. All four callers outside the file's unit tests (`validate`, `analyse`, `typecheck/rules.rs`, `dispatch_plan`) use `VarId`, and `Ustr` is the name type only in the unit tests. `derive` is still generic.
- **Feature.3 (`validate.rs`):** the diff only changes types: `N` becomes `VarId`, and the unused `Hash` import and bounds are gone. No logic or message changed. The bound mismatch, rank mismatch and misused parameter errors still appear at the right places in my own programs. rustfmt reports nothing for either changed source file.
- **"Done when":** all items are applied, the tests pass, and no existing expected output changed.
- **Q28** records the approval of the earlier deviations. The new comments cite no questions, decisions or design docs.

Not reviewed: the edits in `.claude/agents/`, which are not part of F5.

Design-level: nothing new.

I changed nothing in the repository. My test programs and the mutated copy are in /tmp/claude-1000/s/815872197027/scratchpad.

### Feature 2026-12-30 (after F5)

Verdict: pass (two nits and one design note, none blocking)

Scope: commit 5780138 plus the working tree, reviewed together as `git diff dd966e1`. I only skimmed the edits in `.claude/agents/`, which are not part of the feature.

Tests: `scripts/test.sh`: 588 passed, 0 failed. `cargo test --workspace` (stdlib and all examples, with a separate target directory): 0 failed, 1 ignored (potts). `mdbook build` succeeds (built from a copy). No pre-existing failures seen.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/TODO.md:31: the new item is 104 columns wide; every other line in the file is at most 100. Fix: rewrap.
2. [nit] /home/jordy/Documents/imp-lang/docs/design/return-patterns.md, Implementation log, F5: it still says "Deviations: none" and does not mention the two new TODO.md edits. The F5 check already reported this. Fix: add one line saying who made them.

Design note (no change needed for this feature):
- Q25 keeps the `let` of a body variable, so it now also runs in a dry run, on placeholder values. In my program, `g(usize x) -> usize[o] { let r = mk(x); let o = @divSxS(12, x); r }` is called from a comprehension over `a`. The IR of `g.dry` contains the `udiv`, and for an empty `a` the placeholder `x` is 0.
- `codegen::llvm` defines integer division by zero as undefined. `dead_code_removal` would delete this `let` if only pattern variables were kept.
- I read the IR but did not run it, and LLVM's optimiser probably drops an unused division. A body variable computed by a call that aborts or recurses on such values might not be dropped. The same hazard already exists for any value used in a dry run.
- Suggested: one TODO.md item under "Code generation". The Design names only the tail-call and run-time cost of Q25.

Checked:
- **Rejected examples:** all 16 (`a` to `q`) give the intended error at the right place.
- **Rule 5:** scalars, `i32[0:s]`, a wrong base type, tuple elements, leading and trailing constants, and `i32[_>1:_]` declared `i32[5]` all behave as designed.
- **Rule 3:** errors for `let n = n;`, an indexed `let`, a redefinition through a tuple pattern, and a parameter named only in the return type. Shadowing by closure parameters is accepted.
- **Copies:** a copy taken before a rebinding stays the argument (`copy(4)` is `usize[4]`), and one taken after it is a body variable. Signature rules see through copies (`let t = s;` with `i32[2:t]` is an error).
- **Body variables:** misuse is reported once per variable, and callers see `_` or `_>0:_`. `let`s from tuple patterns are still there after `typecheck`; the golden case covers `refcount`.
- **Replaced variables (D6):** a replaced `d>0` still gives a static mismatch for an empty `v`. The new golden case checks the typed signature and both callees.
- **Traversals:** `Substitute` overrides only `visit_use_mut`, and state is per fundef. The validator covers `PatternVar` and body variables in `ret`.
- **Docs:** the headers I read match the code. New comments cite no questions, decisions or design docs. "return-only" occurs only in `docs/design/`.
- **Deviations:** those logged for S6 and S7 are covered by Q27, and those for F2, S8, S10, F3, S11 and S12 by Q28. F4's only entry is what its step prescribes.

I did not execute my own programs, only compiled them; run-time behaviour is covered by the existing unit, stdlib and example tests. I changed nothing in the repository. My programs are in /tmp/claude-1000/s/348150072195/scratchpad/t (the dry-run case is /tmp/claude-1000/s/348150072195/scratchpad/t/dry.imp).
