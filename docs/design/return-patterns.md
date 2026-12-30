# return-patterns

**Stage:** refine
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
   and a vector as a shape. Only clear misuse is an error. A variable whose rank is unknown is
   accepted, and the length of a shape vector is not compared with the segment's rank.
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
not a tail call, because `d` and `s` are computed after it.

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
  - An undefined name in `ret` is the existing `Undefined`, at `ret_span`, once per name. Errors stay in source order,
    although `ret` is resolved after the body.
- **D5. `VarKind::PatternVar`.** `lower` creates a variable for every pattern variable that is not a parameter,
  in order of occurrence, with the parameter's span, but only `typepattern::analyse` adds its `Let`. In between,
  the validator accepts it: `ValidateInv` gets `const PATTERN_VARS_DEFINED: bool`, false for `Untyped`,
  where a `PatternVar` is in scope in the whole fundef, and true for `Typed` and `Counted`, which keep
  today's strict rules. If `typepattern::analyse` forgets one, `typecheck::type_infer` panics on its unknown type.
  Alternative: a fourth invariant. Rejected, because it adds an `Inv` for two passes.
- **D6. `typepattern::analyse` emits flat `Let`s** at the start of the body: `Prelude`'s methods return a `VarId` and push
  `Let`s of fresh `Local` temporaries. A measure equal to an earlier variable's has no `Let`, because the flat form
  has no copies. In `fn u(usize[k] v, i32[d:v, m] a)`, `d` equals `k`, and today's prelude has
  `let d = k;`, which `lower` turns into one `VarId`. Now `analyse` replaces `d` by `k` in the
  parameter types, `ret`, `pattern_vars`, the annotations' variables and the body (a `VisitMut` that
  overrides only `visit_use_mut`). The unused `d` gets the type `usize`, because
  `typecheck::resolve_dispatch` needs a type for every variable.
- **D7. `typepattern::validate` checks the rest of rule 1, and all signature rules.** It reports wildcards in `ret`:
  "the return type `i32[_]` contains a wildcard: name every extent and segment", once per fundef, at
  `ret_span`. The existing checks keep their logic with `VarId` as the key, and print the variable's name. A
  copy of a parameter is that parameter, so `let o = x;` with an `i32 x` and `-> i32[o]` is "parameter
  `x` is used as an extent but is not `usize`".
- **D8. Rule 4 for body variables is checked in `typecheck::type_infer`**, after the body: for each `VarId` in `ret`
  that is not in `pattern_vars`, once per variable, `rules::body_var_misuse(ty: &ValueType, used: Use) ->
  Option<Misuse>`. A tuple never fits. An extent or a rank does not fit when
  `is_scalar() == Some(false)`, and a shape when the rank is known and not 1, or the minimum rank is above
  1. Then the base type must be `usize`. The rank test for a shape is the one in `check_bound`: extract
  it. A variable of type `TypeState::Error` is skipped. The message, at `ret_span`, is "body variable
  `o` is used as an extent but is not `usize`". `Misuse` moves from `typepattern/validate.rs` to
  `common/derivation.rs`, next to `Use`, and `pattern_uses` moves with it, generic over the name.
- **D9. `check_return` compares `ret` with body variables erased** (`filter_map_vars`, keeping only `pattern_vars`),
  because `contradicts` would report `o` against `n`. Messages show the return type with its names.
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
  segment. Everything accepted today stays accepted.
- **D11. A body variable stays defined to the end** (Q25). `optimise::dead_code_removal` treats the variables in `ret` like
  `pattern_vars`. So in every invariant the validator can require that a `VarId` in `ret` is in `pattern_vars`, or is
  a `VarKind::Local` in scope at the end of the body's top level. Cost: in `let r = g(a);
  let d = @dimA(r); let s = @shapeA(r); r`, the call to `g` is no longer a tail call, and the shape vector is built.
- **D12. Order of the steps.** Accept more first (S1 to S3), then rewrite existing code while undefined names and
  wildcards are still legal (S4 to S6), then move `lower` (S7, S8), and reject last (S9). The move comes
  after S6 because `lower` erases undefined names in `ret`, so the golden cases of `typepattern::validate` that use
  them must have body variables first. Until S8 the signature rules go by name and do not see through copies.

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

`optimise::dead_code_removal`, **Establishes**: a `Let` is also live when it "defines a pattern variable or a
variable of the return type". `refcount`, Limitations: "A call followed by the `let` of a body variable
that reads its result is not a tail call". `ast/validate.rs`: the rules `pattern variable defined` (D5) and
`types name only pattern variables` (D11).

### Test plan

- **S1**, unit tests in `rules.rs`: a table for `may_have_rank` and new `contradicts` rows, with every row
  of the Design's table, `i32[_:_]` against `i32[d:shp,4]`, `i32[n]` and `i32[2:s]`, `i32[d:_]` against
  `i32[5]`, `i32[_>1:_]` against `i32[5]` (error), `i32[d:shp,_]` against `i32[d:shp,4]`, and
  `i32[2:s,_:_]` against `i32[3,_,e:t]` (error). Golden `type_infer/return_constant_trusted.imp` (`.out`)
  and `type_infer/return_constant_contradicted.imp` (`.err`), including a tuple element.
  An annotation `let i32[5] y = x;` with `x: i32[_:_]` is still an error.
- **S2**, golden `lower/signature_name_has_one_definition.imp` (`.err`): the Design's rejected `h`, `i`, `j`, `k`
  and `l`, and a tuple pattern. Golden `lower/signature_name_may_be_shadowed.imp` (`.out`): `deeper` and `step`.
- **S3**, golden `lower/body_variable_in_the_return_type.imp` (`.out`): a fresh `let`, a tuple pattern element, `copy`,
  `same`, a copy of a copy, `let o = n; let n = n + 1;` and `let n = n + 1; let o = n;`. Golden
  `type_infer/body_variable_misuse.imp` (`.err`): `f64`, a vector as an extent, a scalar as a shape, a
  tuple. Golden `type_infer/caller_sees_body_variables_as_unknown.imp` (`.out`): a `transpose` call with
  `i32[m,n]` is `i32[_,_]`, `i32[e>0:q]` is `i32[_>0:_]`, and `copy(5)` is `usize[5]`. Golden
  `type_infer/copy_is_compared.imp` (`.err`): the Design's `m`. Golden
  `optimise/dead_code_removal/body_variable_is_kept.imp`. Unit tests in `ast/validate.rs`: `ret` names a
  variable of a nested block, and one that is not defined.
- **S8**, unit tests in `ast/validate.rs`: a `PatternVar` without a `Let` passes in `Untyped` and fails in `Typed`. Golden
  `typepattern/analyse/equal_variable_is_replaced.imp`: `u` from D6, with `d` used in the body, in a
  closure and in the return type. Golden `typepattern/validate/copies_are_resolved.imp` (`.err`): the
  Design's `o` and `q`, and `let o = s;` used as an extent.
- **S9**, golden `typepattern/validate/wildcard_in_the_return_type.imp` (`i32[_]`, `i32[_:_]`, `i32[d:_]`,
  `i32[_>0:s]`, `i32[2:_]`, a tuple element) and `lower/undefined_name_in_the_return_type.imp` (never
  defined, and bound only in an `if` branch, a comprehension or a closure), both `.err`. The accepted Design
  examples in one `typecheck/return_patterns.imp` (`.out`).
- **System test**: `cargo test` of `stdlib` and all examples, in S1, S3, S4, S8 and S9. `scripts/test.sh`
  does not cover them.

### Steps

- [ ] S1: Trust constants for a body of unknown rank (D10). Files: `typecheck/rules.rs`,
  `typecheck/type_infer.rs` (`check_return`, header), new golden cases. Done when: a `u64[_:_]` body
  may be declared `u64[d:shp,4]`, each row of the Design's table gives its result, and no existing test
  changes.
- [ ] S2: One definition per signature name (rule 3, D4). Files: `lower.rs`, new golden cases. Done when: the
  Design's rejected `h` to `l` give `Redefined` at the second definition, and no existing test changes.
- [ ] S3: Body variables in `Fundef::ret` (D2, D8, D9, D11). Files: `lower.rs`, `ast/validate.rs`,
  `common/derivation.rs` and `typepattern/validate.rs` (move `Misuse` and `pattern_uses`),
  `typecheck/rules.rs`, `typecheck/type_infer.rs`, `optimise/dead_code_removal.rs`, `refcount.rs` (header),
  new golden cases. An undefined name is still erased. Done when: `-b lower` shows `cat` with
  `-> usize[o]`, a caller sees `usize[_]`, and `let o = 1.5;` used as an extent is an error.
- [ ] S4: Rewrite the stdlib and the examples. Files: `stdlib/src/stdlib.imp` (`cat` gets
  `let o = n + m;`), `pathfinding.imp` (`path` is `usize[n]`; `draw_cells` is `u32[h,w]` with
  `let h = rows * size; let w = cols * size;`), `potts.imp` (`init_cells` is `usize[n,n]`), `xoshiro.imp`
  (`seed_arr` is `u64[d:shp,4]`, and its TODO comment goes). Done when: no return type there has a
  wildcard or an undefined name, and the tests of `stdlib` and all examples pass.
- [ ] S5: Rewrite the snippets in unit tests, by the rules below. Files: `codegen/llvm/clone.rs`,
  `codegen/llvm/tensor.rs`, `codegen/llvm/fundef.rs`, `codegen/llvm/dispatch.rs`,
  `typecheck/type_infer.rs`, and the example in the header of `typecheck/resolve_dispatch.rs`. Leave
  `ast/show.rs` and `parse/parser.rs`, which only parse. Done when: the tests pass, and assertions change only in
  return types quoted in messages and where rule 3 below allows it.
- [ ] S6: Rewrite the golden cases, by the same rules. Files: `imp_lang/tests/{codegen,lower,optimise,
  refcount,typecheck,typepattern}/`; not `tests/parse/`. In `typepattern/validate/`, only the undefined
  names get a `let`, so that the errors stay the same. Done when: the tests pass, and an `.out` or `.err`
  changes only in return types, positions, added `let`s and variable numbers.
- [ ] S7: Refactor: `typepattern::validate`'s checks are generic over the name. The helpers
  (`rank_mismatches`, `return_clashes`, `clash_span`, `misused_params`) take the parameters as
  `(name: N, &Type<N>, Span)` and the return types as `&[Type<N>]`, with a function that shows an `N`,
  instead of a `ParseFundef`. Files: `typepattern/validate.rs`. Done when: the tests pass unchanged.
- [ ] S8: Refactor: `lower` before `typepattern` (D1, D5, D6). This is one step because `lower` needs the prelude until
  `analyse` works on the flat form; expect more than 200 lines. Files: `lib.rs`, `phase.rs` (order of `Pass`
  and `ALL`), `lower.rs`, `typepattern.rs`, `typepattern/{validate,analyse}.rs`, `ast/vars.rs`,
  `ast/validate.rs`, `ast/node/fundef.rs` and `ast/show.rs` (`shape_prelude`), `parse.rs`,
  `parse/parser.rs`, `refcount/ownership.rs` and `ast/clone.rs` (`VarKind`), the test helpers in
  `typecheck/{rules,sort_overloads}.rs`, the golden cases in `typepattern/analyse/`, and those that print
  variable numbers. Done when: `scripts/snapshot.sh` before and after differs, from `typepattern::analyse`
  on, only in variable numbers and what follows from their order, the new cases pass, and
  `scripts/phases.sh` lists the new order.
- [ ] S9: Reject undefined names and wildcards in return types (rules 1 and 2). Files: `lower.rs`,
  `typepattern/validate.rs`, new golden cases. Done when: every rejected Design example gives its error, the
  accepted ones compile, and the compiler, stdlib and example tests pass.
- [ ] S10: Documentation. Files: `docs/tutorial/functions.md` ("Function bodies", "Return types"),
  `docs/tutorial/comprehensions.md` (`cat`), `docs/glossary.md` (remove "return-only variable"; drop
  *(planned)* from "body variable"; "parse form", "flat form", "shape prelude"),
  `docs/develop/architecture.md` (pipeline, forms, `shape_prelude`, what types name), `CLAUDE.md` (Layout: order of the
  phases), `ast.rs` (header), `TODO.md` (the repeated variable, the comprehension of unknown rank, a new item
  to prove constants again, a new item for the lost tail call). Done when: `mdbook build docs` succeeds and
  "return-only" occurs only in `docs/design/`.

Rules for rewriting a test in S5 and S6, in order of preference:

1. If the result has the shape of an argument and no caller depends on the type being unknown, name the
   argument's wildcard: `fn f(i32[n] a) -> i32[n] { a }`.
2. If the test needs the caller to see an unknown type, or the shape is computed, use body variables:
   `let o = 2;` for an extent, or, for an unknown rank, `fn mk(i32 x) -> i32[d:s] { let r = [x, x];
   let d = @dimA(r); let s = @shapeA(r); r }`.
3. Body variables are kept (D11), so rule 2 adds code to that function. If an assertion counts something
   there, such as allocations, adjust the number and list it in the Implementation log with the reason.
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
