# atp-segments

**Stage:** done
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

Type patterns with segments (`d:shp`) are bound wrongly today. `ATP`'s shape prelude binds
every segment variable to the whole argument (`d = @dimA(a)`), reads extent variables after a
variable-rank segment at the wrong axis, declares shape variables as scalars, and defines each
pattern variable at its first occurrence instead of its defining occurrence. `CTP` is
order-dependent and counts ambiguous splits per function, not per argument. This blocks the
rank-polymorphic `sel`, `rows` and `colsum` of llvm-codegen (S18, S23, S24; see its Q37), and
the `matmul` and `sumlast` examples. This feature gives type patterns a precise matching
semantics: which argument tuples match a signature, which value each pattern variable gets,
which patterns are rejected as ambiguous, and which checks are static and which run time.

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] Scope: matching semantics for all pattern variables (binding, checking occurrences,
  ambiguous-split rejection), or only fixing segment binding? Symbolic segment bindings in `TC`
  (TODO.md) in or out? (asked in: design) → Full matching semantics: binding, checking
  occurrences, ambiguous-split rejection. Symbolic segment bindings in `TC` stay out (TODO.md).
- Q2 [answered] Define matching declaratively (a tuple matches iff a unique assignment of pattern
  variables satisfies every occurrence), with "defining occurrence" only an implementation
  strategy? (asked in: design) → Declarative.
- Q3 [answered] Do rank and extent variables share one namespace, so `o` in `usize[o] idx` and
  `i32[o:oshp,i:ishp] arr` is the same natural number? (asked in: design) → Shared namespace.
- Q4 [answered] Should IMP follow the semantics of the type-patterns paper in `resources/`, and
  should it be read and summarised here? (asked in: design) → Read it as a reference point;
  IMP may differ per rule. Summary under Design, "The type-patterns paper".
- Q5 [answered] When an argument tuple violates a checking occurrence, is that an error or a
  non-match? (asked in: design) → Non-match: the instance does not accept the tuple, and
  dispatch tries the next less precise instance. Only when none match: abort (dispatch
  wrapper) or `Err` (host interface). Differs from the paper.
- Q6 [answered] What do return-type patterns mean, given return-only variables such as
  `cat(...) -> usize[o]` and `transpose(...) -> i32[d:shp_t]`? (asked in: design) → Static
  only: they may use argument-bound and return-only variables, and no run-time post-check is
  generated in this feature.
- Q7 [answered] May argument values occur in argument patterns (`foo(usize n, i32[n] a)`,
  `take(usize[k] shp, i32[k:shp,d:rest] a)`), not only in return patterns? (asked in: design)
  → Yes, also in arguments. Matching, and so dispatch, may depend on argument values. Claude
  noted the cost: such a call dispatches statically only with AKV knowledge of the value,
  otherwise the dispatch wrapper reads it at run time.
- Q8 [answered] When is a signature rejected as an ambiguous split? (asked in: design) →
  Derivation rules: accepted iff every pattern variable can be derived by the rules below
  (subtraction only). `i32[d:s,d:t] a` is rejected although its solution is unique.
- Q9 [answered] A call to a single-instance family whose match is not proven: check always,
  or in debug builds only? (asked in: design) → Always checked, abort on failure, in debug and
  release. A pattern mismatch is never UB.
- Q10 [answered] Add anonymous segments (`_:_`, `_>0:_`, `d:_`, `_:shp`)? (asked in: design) →
  Yes: `_` may replace the rank or the shape name of a segment, with the same bound syntax.
- Q11 [answered] May a bound appear on any occurrence of a rank variable, and what does a
  bound in a return type mean? (asked in: design) → Any occurrence; every bound written
  applies to the variable. In return types it is static information only.

- Q12 [answered] How is a wrong return pattern treated, given no post-check? (asked in:
  design) → Compile error when `TC` proves the body's result contradicts the return pattern;
  otherwise callers trust it. A wrong unproven return pattern is a program bug with undefined
  behaviour until post-checks exist (TODO.md).
- Q13 [answered] What happens when static knowledge proves that no instance of a family
  matches a call? (asked in: design) → Compile error, as in the paper. Claude recommended a
  warning plus run-time abort instead, because a specialisation may contain such a call in a
  branch that never runs (for example a branch on `dim(a)`); the user chose the compile
  error. Revisit when execution-time specialisation is designed.
- Q14 [answered] Is precision between instances (`SO`) with shared variables and value
  occurrences in scope? (asked in: design) → Out of scope. `SO`'s order stays as is; its
  TODO.md item now mentions value occurrences.
- Q15 [answered] Accept the terms match conditions, derivation rules, return-only variable,
  value occurrence, and defining/checking occurrence as implementation terms? (asked in:
  design) → Accepted.
- Q16 [answered] (design review 1) Until `SO` orders instances that differ only in shared
  variables or value occurrences, what does dispatch do with them? (asked in: design) → The
  order between such instances is unspecified until `SO` is fixed (TODO.md).
- Q17 [answered] (design review 3) What type does a caller get from a return pattern?
  (asked in: design) → Substitute argument-derived variables whose values are statically known
  at the call site; everything else, including return-only variables, becomes `_` / `_:_`.
- Q18 [answered] (design review 6) Is `i32[]` legal? (asked in: design) → Yes, the same as
  `i32`.
- Q19 [answered] Placement exists four times (`CTP`, `ATP`, `dispatch_plan`, `rules::bind`).
  One shared derivation module, or fix each in place? (asked in: refine) → One shared module.
- Q20 [answered] How does `ATP`'s prelude cut a shape variable out of a shape? (asked in:
  refine) → New primitives `@takeSxV` and `@dropSxV` (the user's choice over a
  comprehension).
- Q21 [answered] How does the flat form represent a parameter used in a pattern? (asked in:
  refine) → `LOWER` registers the parameter's own `VarId` in `Fundef::pattern_vars`.
- Q22 [answered] Where do the end-to-end expected results live? (asked in: refine) →
  `examples/basics`.
- Q23 [answered] `@catVxV` is not needed by this feature (the slice is
  `take(k, drop(p, shp))`). Keep it in S1 or move it to a later `/quick`? (asked in: refine)
  → Drop it from this feature.
- Q24 [answered] `@takeSxV`/`@dropSxV` with a count above the length: reuse `OutOfBounds`
  under `--checks` (UB without, like `@selVxA`), or a new `FailKind`? (asked in: refine)
  → Reuse `OutOfBounds`.
- Q25 [answered] (S1 check) A `@takeSxV`/`@dropSxV` count of unknown rank: type error, or
  allowed? (asked in: implement) → Type error: the count must be surely a `usize` scalar.
- Q26 [answered] (S1 check) A constant count provably above a constant length: `@takeSxV`
  typed `T[n]` (unsound) and `@dropSxV` typed `T[_]`. What should both do? (asked in:
  implement) → A compile error for both, in line with Q13. When the count or the length is
  not statically known, the type uses `_` where needed and the run-time `OutOfBounds` check
  stays.
- Q27 [answered] (S1 check) `CGL` takes the length from the element count, so an operand of
  unknown rank that is not a vector at run time is not checked. Acceptable? (asked in:
  implement) → Yes, but document it in the `Prf` `///` docs and the `rules.rs` header.
- Q28 [answered] (S2 deviation) `cg.rs` re-exported the moved types, so it had to change
  although it is not in S2's file list. OK? (asked in: implement) → Yes.
- Q29 [answered] (S2 deviation) `derive` returns `Derivation<N>` without `Result`/`Underived`
  and without `occurrences`; these come with the fixpoint in S3. OK? (asked in: implement)
  → Yes.
- Q30 [answered] (S2 deviation) `occurrence` picks `EqualVec`/`EqualNum` from the kinds of
  the two measures, not from the occurrence's role, contrary to D2's reason for the split.
  OK? (asked in: implement) → Yes for S2 only. S3 passes the occurrence's role (number or
  shape) into `occurrence`, so the `unreachable!` arms in `CGL`, `CGRS` and `eval` rest on
  an enforced guarantee.
- Q31 [answered] (S3) `derive` follows Design rule 3: a position counts from the front until a
  segment is subtracted, so `fn f(i32[d:s, n:t, n] a)` is an ambiguous split (`Underived`
  names `d, n`). The Header changes say all four `CTP` Limitations are fixed, and the third
  one says this pattern should be accepted by placing `n` from the back first. Keep rule 3
  (and reword that Limitation as intended behaviour in S5), or also place from the back
  while two segments are unknown? (asked in: implement) → Keep rule 3 (fixer). Back-placement
  with two unknown segments would be a sixth derivation rule, a Design change. The Header
  changes overstated: in S5, `CTP` Limitations 1, 2 and 4 are dropped, and 3 is reworded in
  the `//!` header as intended behaviour (an ambiguous split naming `d, n`), with a `CTP`
  test for `fn f(i32[d:s, n:t, n] a)`.
- Q32 [answered] (S3 check) `Underived::vars` names only the rank variables of underived
  segments, while D10 says it names the variables that could not be derived. → Keep naming
  only the rank variables (the cause); reword D10 in F2 (user approved F2 with this scope).
- Q33 [answered] (S5 check) S5 checks number/shape clashes only across parameter types
  (`derive`'s input), so `fn f(i32[d:s] a) -> i32[d:d]` passes. → Also reject clashes in
  return types, so D10's rule holds without limits and S6 never sees such a type (F4).
- Q34 [answered] (F4 check) The return-type clash check skips parameter names, so
  `fn f(usize n) -> i32[n:n]` gets only the Q81 misuse error and no clash error. → Keep: a
  parameter is a value, not a pattern variable, and Q81 already rejects using it both ways.
- Q35 [answered] (S7 deviation 1) Rule 1 applies in the pass that emits the parameter's rank
  test, not "from the start" as D7 says. An earlier argument may then define the name first
  (`foo(i32[n:s] a, usize n)`), and the value is checked against it. OK? (asked in:
  implement) → Yes: a value is read only after its rank test by construction. It is
  equivalent to D7 while every parameter has a fixed rank, which S8's `CTP` rules require.
- Q36 [answered] (S7 deviation 2) `Value` or `Elems` is chosen by how the name is used (number
  or shape, as in Q30), not by the parameter's declared rank. OK? (asked in: implement) →
  Yes; S8 makes the two agree (`derive` and `CTP` reject a value parameter that is not a
  `usize` scalar or vector).
- Q37 [answered] (S7 deviation 5) A parameter named in a signature pattern now gets
  `LOWER`'s "pattern variable `n` in a body annotation" message instead of the "local" one.
  OK? (asked in: implement) → Yes.
- Q38 [answered] (S7 deviations 3, 4) Files outside S7's list changed so the new `Measure`
  variants compile (`tc/rules.rs` reads a value as `Unknown`, `CGL`/`CGRS` are
  `unreachable!` until S8), and F4's `ctp_param_as_rank_in_param_pattern` now expects only
  the Q79 error. OK? (asked in: implement) → Yes.
- Q39 [answered] (S8 deviation 4) A parameter used both as a number and as a shape got
  the misuse error and also the clash error. Keep both? (asked in: implement) → No. When a
  misuse error is reported for a parameter, drop its clash error (done in F7).
- Q40 [answered] (S8 deviations 1-3) `derive` returns a new `DeriveError::Value(Vec<N>)`
  that `CTP` ignores in favour of its own per-misuse messages; the planned `minus` prelude
  test is a unit test, since no signature mixes `Elems(v)` and `Extent(v, Front(0))`; the
  `CGL` header in `cg/llvm.rs` changed outside S8's file list. OK? (asked in: implement)
  → Yes, with a fallback diagnostic for the ignored error (F7).
- Q41 [answered] (F7 deviations 1-4) `CGL` and `CGRS` check every `Len` sum, not only sums
  that contain a `Value` (keeps the back ends identical; shape-only sums cannot overflow);
  the `CGL` header in `cg/llvm.rs` changed outside F7's file list; the `CTP` fallback for
  `DeriveError::Value` is unreachable today and untested; the JIT test gives `w` a second
  UDF so a non-match returns 0 instead of aborting. OK? (asked in: implement)
  → Yes, all four accepted.
- Q42 [answered] (F8 deviation 1) `q` has a single UDF in the JIT test and in `basics`,
  because a fallback `q(usize n, usize k, i32[_:_] a)` makes `SO` panic with "No clear
  ordering". This is a new crash on an ordinary program: before S8 the precise signature
  was rejected. Accept the single-UDF test, and how to handle the `SO` crash: a TODO.md
  item, or a fix in a later step? (asked in: implement)
  → Accept the single-UDF test. Record the `SO` crash in TODO.md (F9).
- Q43 [answered] (S9 deviation 2) A static value may also be one of the caller's own pattern
  variables, read with `Defs::extent`, not only a `usize` constant or an array literal of them
  (beyond D8). So `iota(m)` inside `h(usize m, i32[m] a)` is typed `usize[m]`, and a call can
  be proven through a symbolic value. Sound by D7. Accept? (asked in: implement)
  → Yes, approved.
- Q44 [answered] (S9 deviation 1) `Arg` holds `value: Extent<VarId>` and
  `elems: Option<Vec<Extent<VarId>>>` instead of D8's `def: Def`, because `bind` cannot look
  up the element `VarId`s of a `Def::Array`; `TI` resolves them in `Defs::arg`. Accept?
  (asked in: implement)
  → Accepted: an internal representation choice with the same meaning as D8.
- Q45 [answered] (S9 deviation 3) An `Elems` occurrence read as a number is now the
  argument's length from its type (as D2 says); before S9 it was `_`. Accept? (asked in:
  implement)
  → Accepted: this follows D2.
- Q46 [answered] (Feature check, finding 1) Behavioural deviations logged without a
  question: S3-3 identical tests are dropped, not only guards; S4-3 the prelude reads a count
  from an earlier variable and cancels common boundary terms; S5-2 new misuse messages for a
  parameter used as a return rank; S6-2 a `Front` boundary at the argument's own `dim` counts
  as its end, `Back(0)`. Accept? (asked in: check) → Yes, accepted (each step was approved
  when checked).
- Q47 [answered] (Feature check, finding 1) File-list and test choices logged without a
  question: S3 (1, 4), F2 (1), S4 (1, 2, 4), S5 (1), S6 (1, 3, 4), F9 (1), S10 (stale glossary
  entries corrected). Accept? (asked in: check) → Yes, accepted.

## Design

### The type-patterns paper

Summary of Aaldering, Scholz, van Gastel, *Type Patterns: Pattern Matching on Shape-Carrying
Array Types* (IFL 2023, `resources/`), so it need not be read again. SaC syntax is translated
to IMP's.

- **Syntax.** Features (axis patterns) are `.` (any extent, IMP `_`), a number, an identifier
  (extent variable), `*` / `+` (any number of axes / at least one, anonymous), `n:id` (fixed
  rank segment) and `id:id` (variable-rank segment). A shape variable is always a vector, also
  for rank 0 or 1: `int[1:n]` binds `n` to a one-element vector.
- **Repeated variables are constraints.** Every occurrence of a variable must denote the same
  value: `int[n,n]` is a square matrix; `int[5,n,n:shp]` uses `n` as an extent and as a rank.
  Variables, including argument names, may be used in the function body and in return types
  (`take(int[n] shp, float[n:outer,m:inner] arr) -> float[n:shp,m:inner]`).
- **Analysis (paper's `ATP`).** Each argument pattern maps to the base-language type with its
  static knowledge: `kdim` (number of fixed axes) and the list of variable-rank features. The
  minimal rank is `kdim` (plus one per `+`).
- **Constraint generation (`GTC`).** Walks one pattern left to right with the current axis
  position `cdim` and the set `deps` of variable ranks seen so far. Per feature:
  `n` gives `shape(v)[cdim] == n`; an extent variable `x` gives `x ↦ shape(v)[cdim]`;
  `k:s` gives `s ↦ take(k, drop(cdim, shape(v)))`; `d:s` gives
  `d ↦ dim(v) - kdim - sum(other variable ranks of v)` and
  `s ↦ take(d, drop(cdim, shape(v)))`, and adds `d` to `deps` for everything to its right. At
  the end, `dim(v) == kdim` (no variable rank) or `dim(v) >= kdim`. Each constraint records
  which variable ranks it depends on (`deps`), and the environment is shared over all
  arguments of the signature.
- **Resolution.** A fixpoint: repeatedly pick a constraint whose dependencies are all defined;
  if its variable is not defined yet it becomes an assignment, otherwise a check. If the loop
  stops with constraints left, they depend on each other circularly: the signature is
  rejected as ambiguous. Example: `sel(int[n] idx, int[n:outer,d:shp] arr)`: alone,
  `arr` is ambiguous (`n` needs `d`, `d` needs `n`); with `idx`, `n = shape(idx)[0]`, then
  `d = dim(arr) - n`, then `outer`, `shp`.
- **Code generation.** Per function `f`, a pre-check `f_pre` (assignments then checks, each
  check aborting with a message naming the pattern), a body `f_impl` that starts with the
  assignments, and an always-inlined stub `f` that guards the arguments, calls `f_impl`, and
  post-checks the result. Inlining at statically dispatched call sites lets partial evaluation
  remove checks there. A `guard` primitive stops the optimiser from specialising on the
  checked types before the check.
- **Return types.** A return feature whose variable is defined by an argument is a check of
  the result (post-check); a variable that occurs only in return types is defined by the
  first result occurrence and checked at the others (`int[m,m]`).
- **Arbitrary constraints.** `| all(0 <= idx), all(idx < outer)` after the signature: boolean
  expressions over arguments and pattern variables, placed in the pre-check, or the post-check
  if they mention a return-only variable.
- **Failure is an error.** In the paper a failed check aborts (or is a compile error when
  partial evaluation proves it fails). SaC dispatch on types happens before and separately.

Where IMP differs is decided per rule below.

### Overview

A function signature is a **constraint system** over its pattern variables. An argument
tuple **matches** an instance when there is an assignment of naturals (rank and extent
variables) and `usize` vectors (shape variables) to the pattern variables that satisfies
every axis pattern of every argument, every bound, and every value occurrence. A signature is
only accepted when the derivation rules below compute that assignment, so it is unique.
"Defining occurrence" and "checking occurrence" describe how the compiler computes the
assignment. They are not part of the semantics: which occurrence defines a variable never
changes which tuples match or what values the body sees.

Differences from the paper (see above):

| Rule | Paper (SaC) | IMP |
|---|---|---|
| Failed check | abort | non-match: dispatch tries the next instance (Q5) |
| Return patterns | post-checked at run time | static only (Q6) |
| Proven non-match | compile error | compile error (Q13) |
| Ambiguity | circular dependencies in the resolution loop | same, stated as derivation rules (Q8) |
| Anonymous segments | `*`, `+` | `_:_`, `_>0:_`, also `d:_`, `_:shp` (Q10) |
| Arbitrary constraints `\| ...` | yes | no (not in this feature) |

### Syntax

```
type_pattern ::= base '[' (axis (',' axis)*)? ']' | base       -- `base` and `base[]` are rank 0
axis         ::= extent | segment
extent       ::= NUM | ID | '_'
segment      ::= rank ':' (ID | '_')
rank         ::= NUM | (ID | '_') ('>' NUM)?
```

`_:_` is any number of axes (SaC `*`), `_>0:_` at least one (SaC `+`). `d:_` names only the
rank and `_:shp` only the shape. A bound `>k` is strict and may be written on any occurrence
of a rank variable; every bound written for a variable applies (Q11). `_>k:s` is an
anonymous rank of at least `k+1`. A bound on a fixed rank (`3>0:s`) is a syntax error.
`i32[]` is the same type as `i32` (Q18).

### Pattern variables and their values

- Rank variables and extent variables share one namespace of naturals (Q3). `o` in
  `sel(usize[o] idx, i32[o:oshp,i:ishp] arr)` is the extent of `idx` and the rank of
  `arr`'s first segment.
- A shape variable is always a vector of `usize`, of length equal to its segment's rank, also
  when that rank is 0 or 1.
- In the body, extent and rank variables have type `usize`. A shape variable has rank 1:
  `s` in `k:s` has type `usize[k]` (AKS), and `s` in `r:s` or `_:s` has type `usize[_]`
  (AKD), unless `TC` knows the length statically. Symbolic lengths (`usize[r]`) are out of
  scope (Q1, TODO.md).
- Argument names share the namespace too (Q7). A `usize` argument may appear as an extent or
  a rank; a `usize[k]` argument may appear as a shape. Its value is the variable's value. An
  argument may not occur in its own pattern (`foo(usize[n] n)` is rejected), and an argument
  of any other base type or rank may not appear in a pattern. Only occurrences in
  *argument* patterns are value occurrences and affect matching. An argument used only in the
  return pattern (`iota(usize n) -> usize[n]`) does not.
- A variable that occurs only in return types (**return-only variable**, such as `o` in
  `cat(usize[n] a, usize[m] b) -> usize[o]`) has no value and is not in scope in the body.

### Derivation rules

The compiler derives values from what a call always knows: each argument's rank and shape,
and the values of arguments used in patterns. Derivation is a fixpoint over these rules, in
any order:

1. **Argument values.** A `usize` argument used in a pattern is derived, and so is a
   `usize[k]` argument used as a shape (its length `k` too).
2. **Rank of an axis pattern.** An extent pattern has rank 1. A segment `k:s` has rank `k`.
   A segment `r:s` has rank `r` once `r` is derived, or `len(s)` once `s` is derived. The
   one segment of an argument whose rank is not yet derived gets
   `dim(a) - (sum of the ranks of the other axis patterns of a)`. A rank found in any of
   these ways also derives the segment's rank variable, if it has one (`n` in
   `g(i32[n:shp, n] a)` is derived by the subtraction).
3. **Position.** An axis pattern's start position is the sum of the ranks to its left, once
   they are all derived.
4. **Extent variable.** `n` at a derived position `p` of `a` gets `shape(a)[p]`.
5. **Shape variable.** `s` in `r:s` at a derived position `p` with derived rank gets
   `shape(a)[p : p + rank]`.

A signature is **accepted** when, after the fixpoint, every pattern variable in argument
patterns is derived and so is the rank of every axis pattern. Otherwise it is an
**ambiguous split** and rejected with a compile error that names the variables that could not
be derived. A variable derived by several rules gets its value from one of them; every other
occurrence is checked against it. Because every rule computes a value from the arguments, an
accepted signature has at most one assignment per tuple.

The **match conditions** of an argument tuple are then:

- for each argument, `dim(a)` equals the sum of its axis pattern ranks (rule 2 subtracts, so
  this is the check that the subtraction is not negative);
- every fixed extent `5` equals `shape(a)[p]`;
- every occurrence of a variable agrees with its derived value (extents, ranks, shapes,
  argument values);
- every bound holds.

The tuple matches when all hold. Evaluation order between conditions is not observable: they
read only shapes and argument values and have no effects.

### Examples

```imp
fn sel(usize[o] idx, i32[o:oshp, i:ishp] arr) -> i32[i:ishp]
```

`o = shape(idx)[0]` (rule 4), then the rank of `o:oshp` is `o`, so `i = dim(arr) - o`
(rule 2), `oshp = shape(arr)[0:o]`, `ishp = shape(arr)[o:]`. Alone, `arr`'s pattern is an
ambiguous split (`o` and `i` each need the other). Match conditions: `dim(arr) >= o`.

| `idx` | `shape(arr)` | `o` | `oshp` | `i` | `ishp` | matches |
|---|---|---|---|---|---|---|
| `[1]` | `[2,2]` | 1 | `[2]` | 1 | `[2]` | yes |
| `[]` | `[2,3]` | 0 | `[]` | 2 | `[2,3]` | yes |
| `[0,1]` | `[2,2]` | 2 | `[2,2]` | 0 | `[]` | yes |
| `[0,1,0]` | `[2,2]` | 3 | | | | no: `dim(arr) < o` |

`sel([1], [[1,2],[3,4]]) = [3,4]` (the llvm-codegen S18 test).

```imp
fn f(i32[5, n, n:shp] v)          // n is an extent and a rank
```

| `shape(v)` | `n` | `shp` | matches |
|---|---|---|---|
| `[5,0]` | 0 | `[]` | yes |
| `[5,1,42]` | 1 | `[42]` | yes |
| `[5,4,1,2,3,4]` | 4 | `[1,2,3,4]` | yes |
| `[5,2,7]` | 2 | | no: rank 3, needs 4 |
| `[4,1,7]` | | | no: first extent is not 5 |

```imp
fn g(i32[n:shp, n] a)             // n = dim(a) - 1 (rule 2), checked against the last extent
fn h(i32[d1:s1, d2:s2] a, usize[d1] b)   // accepted: d1 from b, d2 = dim(a) - d1
fn k(i32[d1:s1, d2:s2] a)                // rejected: ambiguous split (d1, d2)
fn m(i32[d:s, d:t] a)                    // rejected: unique, but needs division (Q8)
fn t(usize[k] shp, i32[k:shp, _:_] a)    // value occurrence: a's leading extents equal shp
fn r(usize n, i32[n] a)                  // value occurrence: a has length n
fn e(i32[_:_] a)                         // any array, including a scalar
fn p(i32[_>0:_] a)                       // any array of rank at least 1
```

`t([2,3], a)` matches `a` of shape `[2,3]` or `[2,3,7]`, not `[3,2]`. `r(3, [1,2,3])`
matches, `r(2, [1,2,3])` does not.

### Rank 0, empty arrays, unknown rank

- A scalar matches `i32[d:s]` with `d = 0`, `s = []`, and does not match `i32[d>0:s]`.
- Extents may be 0: `i32[n]` matches `[]` with `n = 0`. Empty arrays are not special.
- A `usize[k]` shape argument may be empty (`k = 0`).
- Unknown rank (AKD extents, AUD): the rules are the same, but `dim(a)` and `shape(a)` are
  read at run time, so the match is decided in the dispatch wrapper unless other knowledge
  proves it. The Q13 compile error still applies when any one condition is proven false, for
  example a fixed extent on an axis whose extent is known.

### Static and run-time matching

Matching is part of dispatch. With non-match semantics (Q5), a call is dispatched statically
to instance A only when shape (and, for value occurrences, value) knowledge proves that A
matches and that every more precise instance does not. Otherwise the dispatch wrapper checks
the match conditions at run time, in debug and release builds (Q9). In particular a
single-instance family is still checked at run time when its match is not proven, and
aborts on a mismatch, so a mismatch is never undefined behaviour.

When static knowledge proves that no instance of the family matches a call, compilation
fails with an error naming the call and, per instance, the first match condition that fails
(Q13). Example: `sel([0,1,0], m)` with `m: i32[2,2]` against
`sel(usize[o] idx, i32[o:oshp,i:ishp] arr)`: `o = 3` but `dim(arr) = 2`.

At the host boundary the host interface checks the same conditions and returns `Err` when no
UDF matches.

Precision between instances (which instance is tried first) is not part of this feature
(Q14). Value occurrences and shared variables make instances overlap in new ways, but `SO`'s
order stays as it is (TODO.md). Until it is fixed, the order between instances that differ
only in shared variables or value occurrences (`foo(i32[n] a, i32[n] b)` and
`foo(i32[n] a, i32[m] b)`) is unspecified, so the more precise one may be unreachable (Q16).

### Return patterns

Return patterns are static only (Q6). They may use argument-bound variables, return-only
variables, `_`, bounds, and argument values (`iota(usize n) -> usize[n]`). No run-time
check of the result is generated. `TC` compares the body's inferred result type with the
return pattern and gives a compile error when it proves they differ (Q12); otherwise callers
trust the pattern. An unproven wrong return pattern is a program bug with undefined behaviour
until run-time post-checks exist (TODO.md).

A caller's result type is the return pattern with every argument-derived variable whose value
is statically known at the call site replaced by that value; everything else becomes `_`
(extents) or `_:_` (segments), including return-only variables (Q17). So `iota(5)` is
`usize[5]`, `iota(n)` with `n` unknown is `usize[_]`, and `-> i32[m,m]` with return-only `m`
gives `i32[_,_]`.

### Performance model

- A proven match costs nothing at run time.
- An unproven match costs a few integer comparisons per condition: ranks, extents, and for
  shape variables a comparison of `rank` extents. A value occurrence loads the argument's data
  (one scalar, or `k` elements for a shape argument).
- The common case is elementwise stdlib instances such as `add(i32[d:shp] a, i32[d:shp] b)`:
  whenever the shapes are not both AKS, every call pays a rank comparison and up to `rank`
  extent comparisons, also for a single-instance family (Q9). That is small next to the
  elementwise loop, but it is new: today such calls are not checked.
- Value occurrences make static dispatch need AKV knowledge, which is rarer than AKS, so they
  keep more calls in the dispatch wrapper.
- Computing pattern variables in the body (the shape prelude) is a few loads and
  subtractions per variable; unused ones are dead code.

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

### Expected results for the check stage

- `sel([1], [[1,2],[3,4]]) = [3,4]` with the rank-polymorphic `sel` (llvm-codegen S18).
- `examples/matmul` runs without the out-of-bounds abort (llvm-codegen Q34).
- `sumlast` on a `2x2x3` array gives the sum over the last axis (the ignored test
  `sumlast_on_2x2x3` passes).
- The tables under Examples, as host calls of `f`, `r` and `t` (`Ok` for "yes", `Err` for "no").
- `fn k(i32[d1:s1, d2:s2] a)` and `fn m(i32[d:s, d:t] a)` give an ambiguous-split error that
  names `d1, d2` and `d`.
- `same(i32[n] a, i32[n] b)` called from IMP with AKD vectors of lengths 3 and 4 aborts;
  through the host interface it returns `Err`.
- `fn bnd(i32[d>0:s] a, i32[d:t] b)` does not match a scalar `a` and scalar `b` (the bound on
  one occurrence applies to `d`).
- `sel([0,1,0], m)` with `m: i32[2,2]` known statically is a compile error.
- Rank 0 through the host interface: `e(7)` with `e(i32[_:_] a)` is `Ok`; `p(7)` with
  `p(i32[_>0:_] a)` is `Err`; `sel([], [[1,2],[3,4]]) = [[1,2],[3,4]]`.

### Alternatives considered

- **Failure is an error** (the paper). Rejected (Q5): with overloading, a cross-argument
  check must take part in choosing the instance, or `foo(i32[n],i32[n])` and
  `foo(i32[n],i32[m])` cannot be told apart.
- **Defining occurrence as semantics** (rules for which occurrence defines a variable).
  Rejected (Q2): it makes the textual order of a signature observable. The declarative
  definition leaves the compiler free to pick any defining occurrence.
- **True uniqueness** for ambiguity (solve linear rank equations). Rejected (Q8): harder to
  explain and implement, and patterns that need it (`i32[d:s,d:t]`) are rare.
- **Separate rank and extent namespaces.** Rejected (Q3): `sel` needs `o` as both.
- **Run-time post-checks of return patterns.** Deferred (Q6, TODO.md).
- **Arbitrary constraints** (`| all(0 <= idx)`, the paper's Section 6). Not in this feature.

## Plan

<!-- Stage: refine. Compiler-level: AST node and invariant changes, new or changed phases (position in
     the pipeline, input and output invariants), which visit_*/rebuild_* methods change, drafts of
     the `//!` headers, test plan, and implementation steps small enough to review one by one.
     Every step compiles and passes tests on its own. Format each step as "- " followed by:

### Steps

  [ ] S1: <title>. Files: <paths>. Done when: <observable result>.
-->

### Decisions

- **D1. One derivation module** (Q19): `imp_lang/src/common/derivation.rs`, a pure function
  of a signature, generic over the name type `N` (`Symbol` in the parse form, `VarId` in the
  flat form). `CTP` reads its errors, `ATP` turns its definitions into the prelude,
  `dispatch_plan` turns its tests into the plan, and `rules::bind` evaluates the same tests
  on argument types. Reason: the four existing copies already disagree (Q97). With one
  copy, static matching and run-time matching cannot disagree. It lives in `common/`
  because both forms use it. No AST change, and nothing is stored: each user calls
  `derive` on the declared parameter types. `TI` calls it per call, UDF and iteration;
  caching it in `Signatures` is a later optimisation.
- **D2. Vocabulary.** `Test`, `Len`, `AxisRef` and `Measure` move unchanged from
  `cg/dispatch_plan.rs` to the derivation module, with two changes:
  - `Test::Equal` splits into `EqualNum` and `EqualVec`, so a measure's reading no longer
    depends on the other operand. Under the fixpoint, a rank variable defined by a
    `Segment` measure could otherwise be compared as a shape. `EqualVec` compares the
    lengths first, and unequal lengths are false (`foo(i32[r:s] a, i32[q:s] b, usize[q] c)`).
  - `Measure` gains `Value(arg)` (a rank-0 `usize` parameter) and `Elems(arg)` (a rank-1
    `usize` parameter). As a number, `Elems` is its length (S7).
- **D3. API.**
  ```rust
  pub struct Derivation<N> {
      /// Each pattern variable's definition, in an order where each reads only earlier ones.
      pub defs: IndexMap<N, Measure>,
      /// Every occurrence in argument patterns, the definition first (for TI's substitution).
      pub occurrences: IndexMap<N, Vec<Measure>>,
      /// The match conditions in evaluation order: a guard comes before every read.
      pub tests: Vec<Test>,
  }
  pub struct Underived<N> { pub args: Vec<(usize, Vec<N>)> }
  pub fn derive<N: Clone + Eq + Hash>(params: &[(N, &Type<N>)]) -> Result<Derivation<N>, DeriveError<N>>
  pub enum DeriveError<N> { Underived(Underived<N>), Clash(Vec<N>), Value(Vec<N>) }
  ```
  `Underived::args` lists each argument that keeps an axis pattern of underived rank, with
  the rank variables of its own underived segments (Q32), so a fully anonymous
  `i32[_:_, _:_] a` can still be reported (with no variables).
- **D4. The fixpoint** (Design rules 1-5). It repeats passes over the arguments, left to
  right, until a pass changes nothing.
  - An axis pattern's rank becomes known as follows: 1 for an extent; `k` for `k:s`; the
    definition of `r` for `r:s`; the definition of `s`, read as a number, for `_:s`/`r:s`.
  - The one axis pattern of an argument whose rank is still unknown gets
    `Segment { Front(sum left), Back(sum right) }`. That is `Rank(a)` when it is the
    argument's only axis pattern. This defines its rank variable if it has one, and the
    argument then gets `RankGe(a, sum + min)`. Otherwise the argument gets `RankEq(a, sum)`.
  - Positions are `Front(sum left)` left of the subtracted pattern and `Back(sum right)`
    right of it. Without a subtracted pattern, every position is `Front`. An extent
    variable or a shape variable at a known position is defined there, or becomes
    `EqualNum`/`EqualVec` against its definition.
  - The rank of a segment is never compared on its own. The argument's rank test checks
    it, as today.
  - Bounds: a rank variable's minimum is the largest bound on any of its occurrences.
    `LenGe(def, min)` follows its definition, unless the variable is a subtracted segment.
    Then the argument's `RankGe` includes the minimum. A non-subtracted segment with a
    minimum, named or anonymous (`foo(usize[k] v, i32[_>0:v] a)`), gets `LenGe` on its
    rank.
  - Tests come in derivation order. A read (extent, segment, `ExtentEq`) of an argument
    whose rank test is not emitted yet is preceded by a `RankGe` guard on the axes it
    needs, unless an identical guard was emitted already. A `Value`/`Elems` read comes
    after that argument's rank test, because reading data of the wrong rank is UB.
  - Variables or ranks left underived are an `Underived` error. Dividing (`i32[d:s, d:t]`)
    is never attempted (Q8).
- **D5. Primitives** (Q20, Q23). `@takeSxV(n, v)` gives the first `n` elements of `v`, and
  `@dropSxV(n, v)` gives all but the first `n`. `n` is a `usize` scalar and `v` is a vector
  of any base type. No `@catVxV` (Q23).
  - Typing: `take` is `T[e]`, where `e` is `Defs::extent(n)` (a constant or a pattern
    variable, else `_`), so the prelude's `k:s` gives `usize[k]`. `drop` is `T[m - n]`
    when both lengths are constants, else `T[_]`. `prf_type` gets `Defs`.
  - An operand that provably is not a vector, or a count that is not a `usize` scalar, is
    a type error.
  - A count above the length aborts under `--checks` with `OutOfBounds` and is UB
    without it, like `@selVxA` (Q24). `imp_core` does not change.
  - `CGL` allocates the result and copies the elements. No views.
- **D6. Prelude** (`ATP`). Each definition, in `defs` order, becomes a `let` in the
  shape prelude:
  - `Rank(a)` becomes `@dimA(a)`.
  - `Extent(a, Front(l))` becomes `@selVxA([l], @shapeA(a))`.
  - `Extent(a, Back(l))` becomes `@selVxA([@subSxS(@dimA(a), l)], @shapeA(a))`.
  - A boundary becomes an absolute index: `Front(l)` is `l`, and `Back(l)` is
    `@subSxS(@dimA(a), l)`.
  - `Segment` becomes `@takeSxV(end - start, @dropSxV(start, @shapeA(a)))` on those
    indices, or `@shapeA(a)` when it spans the whole argument.
  - A `Len` is the sum of its constant and its measures read as numbers. A segment read as
    a number is `end - start` and is never sliced. From S7, `Value(p)` is the parameter
    `p`, `Elems(p)` is `p` as a vector, and `@selVxA([0], @shapeA(p))` as a number.

  A parameter defines nothing (D7). `ATP` still runs on the parse form, so it calls
  `derive` with `Symbol`s.
- **D7. Value occurrences** (Q21). `LOWER` inserts every parameter whose name occurs in a
  signature pattern (argument or return) into `pattern_vars`, mapped to the parameter's own
  `VarId`, before it resolves the signature types. `derive` treats a variable that is a
  parameter as defined by `Value(arg)`/`Elems(arg)` from the start (rule 1). Its length
  `k` in `usize[k] shp` is then defined by the usual extent rule. `iota(usize n) ->
  usize[n]` now keeps `n` in the flat return type instead of `_` (LOWER Q28 changes).
- **D8. Static matching** (`rules::bind`). It becomes an abstract evaluation of the callee's
  `Derivation<VarId>` on the argument types.
  - A measure evaluates to an `Extent<VarId>` in the caller's space (`Const`, a caller
    pattern variable, or `Any`), or to a list of them for a vector.
  - An argument's rank comes from its type (exact, or a minimum). Its extents come from
    the known front axes (before the first segment of unknown rank) and the known back
    axes (after the last one).
  - A test is `True`, `False` or `Unknown`. `EqualNum`/`EqualVec` are `True` when proven
    equal by today's `proven_equal` rules. The same axes of the same caller `VarId`
    replace `Origin`.
  - `can_match` is "no test is `False`", and `surely_matches` is "every test is `True`".
  - Substitution (Q17) gives each variable the most precise value among its occurrences.
    That is sound: the UDF runs only when they are all equal.
  - A value occurrence evaluates through the argument's `Def` (a `usize` constant, or an
    array literal of them). Before S9 it is `Unknown`. `bind`, `resolve` and
    `type_of_call` take `&[Arg]`, where `Arg { var: Option<VarId>, ty: &Type<VarId>,
    def: Def }` replaces today's pair. `TI` fills `def` from its `VarMap<Def>`
    (`Def::Other` for a fold's accumulator).
  - Return-only variables are already `_` in the flat form (LOWER Q28).
- **D9. Q13 message.** When no UDF can match, `TI`'s "no matching instance" error lists each
  UDF's signature with its first `False` test. `Test` gets a
  `display(&self, params: &[Symbol])` in source terms (`dim(arr) >= shape(idx)[0]`), plus
  the two abstract values that differ (`2 < 3`).
- **D10. CTP after this feature.**
  - Ambiguous split: one error per entry of `Underived::args`, that is per parameter that
    keeps an underived axis pattern. It names the rank variables of that parameter's
    segments whose rank could not be derived (the cause, Q32), or says "a segment of `a`"
    for anonymous ones.
  - New: a name used both as a number (extent or rank) and as a shape is an error. `derive`
    detects it (`DeriveError::Clash`), and `CTP` only reports it.
  - Return types may use return-only variables and `_:_` (Q6). The "unconstrained return
    rank" check goes, and the Q81/Q82 rules for parameters in return types stay. A
    parameter may now also be a segment's rank (Design: "a `usize` argument may appear as
    an extent or a rank").
  - Q79 (a pattern variable named like a parameter) stays until S7. Then it is replaced
    by the value-occurrence rules: a parameter may not occur in its own pattern, and it
    must be a `usize` scalar when used as an extent or rank, or a `usize` vector when used
    as a shape.
  - The Q97 middle-placement rule and the per-function capture count are removed.
- **D12. Annotations** (`satisfies`). An annotation is a `Type<Never>` with no variables,
  so it does not go through `derive`: erased types are often underivable
  (`i32[_:_,_:_]`). In S6 it gets its own small check, extracted from `match_param`. The
  check covers the base type, a rank proven to fit, and every constant extent of the
  annotation, read as a constant from the front or the back of `ty`.
- **D11. Unchanged.** `SO` (Q14), Q9 (an unproven single-UDF call already goes through the
  wrapper, see `rules::resolve`), Q12 (TI's `erase_pattern_vars` check already gives the
  compile error when it is proven), `DR`, the optimisations, and `imp_core` (Q24).

### Header changes

- **New `common/derivation.rs`:** "The derivation rules of type patterns (atp-segments
  Design): from a signature's parameter types, which measure of the arguments defines each
  pattern variable, and the match conditions a call must pass, as ordered `Test`s. Shared
  by `CTP` (errors), `ATP` (prelude), `TI` (static matching) and `dispatch_plan` (run-time
  matching), so they cannot disagree." Examples: the `sel`, `f`, `g` and `h` derivations.
  Semantics: the `AxisRef`/`Len`/`Measure` section moved from `dispatch_plan`.
- **`CTP` Establishes:** "every signature's parameter patterns derive (`derive` returns
  `Ok`); no name is both a number and a shape; a parameter in a pattern is a `usize` scalar
  used as an extent or rank, or a `usize` vector used as a shape, and is not in its own
  pattern; the return type names parameters only where their value fits (Q81, Q82)." The
  Limitations items 1, 2 and 4 are dropped (fixed); item 3 is reworded as intended behaviour
  (`i32[d:s, n:t, n]` is an ambiguous split naming `d, n`, Design rule 3, Q31), with a `CTP`
  test. The `CTP` name item stays in
  TODO.md.
- **`ATP` Establishes:** "every pattern variable of the parameters that is not itself a
  parameter is assigned in `shape_prelude`, in derivation order, from its defining
  occurrence; a shape variable has rank 1." Example: `sel` gives `let o =
  @selVxA([0], @shapeA(idx)); let i = @subSxS(@dimA(arr), o); let oshp = @takeSxV(o,
  @dropSxV(0, @shapeA(arr))); ...`. All four Limitations go. A new one: checking
  occurrences are not in the prelude, because dispatch checks them.
- **`LOWER` edge case** replaced: "A parameter named in a signature type is a pattern
  variable bound to the parameter's own `VarId` (Q21); a return-only variable becomes `_`
  (or an unknown segment)."
- **`TI` / `rules` "Binding" section** replaced by D8. Limitation "An ambiguous split binds
  nothing precise" goes.
- **`dispatch_plan`** module doc: only "lists the UDFs in `SO` order with
  `derive(..).tests`". The Implementation and Semantics sections move to `derivation.rs`.
- **`CGL`/`CGRS`:** the dispatch edge case adds that a value occurrence reads the argument's
  data (a scalar, `data[0]` of a boxed scalar, or `k` elements). `CGL` lists the two new
  primitives.

### Test plan

- S1: `TI` typing of the two primitives (constant, pattern-variable and unknown lengths,
  type errors). `CGL` JIT: results, empty vectors, `OutOfBounds` under checks.
- S2: the existing `dispatch_plan` tests pass with `Equal` renamed. No behaviour change.
- S3: derivation unit tests on the Examples tables, using the moved `eval` helper on
  concrete shapes: `sel` (all four rows), `f` (five rows), `g`, `h`, `e`, `p`, `bnd`, and
  `same(i32[n] a, i32[n] b)` (3 and 4 → false). Also `EqualVec` of unequal lengths, and the
  anonymous bound in `foo(usize[k] v, i32[_>0:v] a)` with `k = 0`. `k` and `m` give
  `Underived` with `d1, d2` and `d`. Every test list passes a check that each read is
  guarded.
- S4: `ATP` prelude text for `sel`, `f`, `g` and `sumlast`. `examples/basics`: `sel([1],
  [[1,2],[3,4]]) = [3,4]`, `sel([], ...)`, `sumlast` on `2x2x3`, `f` rows, `e(7)` `Ok`,
  `p(7)` `Err`, `same` through the host with lengths 3 and 4 is `Err`. `CGL`
  `fold::sum_of_rows` uses `[2,3,4]`. `cargo run -p matmul` runs.
- S5: `CTP` unit tests: `k` and `m` errors name their variables; `h` and
  `foo(i32[d:s] a, i32[e:t] b)` are accepted; `-> usize[o]` and `-> i32[_:_]` are
  accepted; `i32[]` parses as `i32`; a number/shape name clash is rejected.
- S6: the existing `rules` tests pass, and any change is listed in the log. New: `sel([0,1,0],
  m)` with `m: i32[2,2]` is a compile error naming the failing test. `same(a, b)` with AKD
  arguments resolves to the wrapper, and the CGL JIT aborts with `NoMatchingUdf` on lengths
  3 and 4. `bnd` with scalar arguments is "no matching instance". `satisfies` accepts
  `sel`'s body against its erased return type `i32[_:_,_:_]`. `basics`: `h`.
- S7: `derive` unit tests for `r` and `t`. A value parameter is read only after its rank
  test, also when it is AUD in a wrapper. `ATP` prelude text for `t`. `iota(usize n) ->
  usize[n]` lowers with `n` in its return type.
- S8: `basics`: `r(3, [1,2,3])` `Ok`, `r(2, ...)` `Err`, `t([2,3], a)` for `[2,3]`/`[2,3,7]`
  `Ok` and `[3,2]` `Err`. `CTP`: `foo(usize[n] n)` is rejected, and so is an `f32`
  parameter as an extent.
- S9: `iota(5)` is typed `usize[5]` and `iota(n)` is typed `usize[_]`. `r(3, a)` with
  `a: i32[3]` resolves to the UDF.

### Steps

Each step updates the `//!` header of every phase or module it changes (see Header changes).

- [x] S1: Primitives `@takeSxV` and `@dropSxV` (D5). Files:
  `ast/node/prf.rs`, `scp/parser.rs`, `tc/rules.rs` (`prf_type` with `Defs`),
  `cg/llvm/fundef.rs`, `cg/llvm.rs` (header). Done when: the S1 tests pass and `-b TI`
  shows `usize[3]` for `@takeSxV(3, v)`.
- [x] F1: Fix S1 check findings (Q26, Q27). `@takeSxV` and `@dropSxV` with a constant count
  provably above a constant length are a compile error in `TI`; document the unchecked
  non-vector operand (Q27) in the `Prf` docs and the `rules.rs` header. Files:
  `tc/rules.rs`, `ast/node/prf.rs`.
  Done when: `rules` tests show the error for both primitives and the other S1 tests still
  pass.
- [x] S2: Move `Test`, `Len`, `AxisRef`, `Measure`, the placement code and the `eval` test
  helper to `common/derivation.rs`, generic over `N`, and split `Equal` into
  `EqualNum`/`EqualVec` (D2), with lengths compared first. This is a pure refactor: no
  current plan has an `Equal` between a rank and a segment, so the split changes no
  result. Files: `common.rs`, `common/derivation.rs`, `cg/dispatch_plan.rs`,
  `cg/llvm/dispatch.rs`, `cg/codegen_ffi.rs`. Done when: `scripts/test.sh` passes with
  the same tests and `dispatch_plan` is a thin wrapper over `derive`.
- [x] S3: The fixpoint (D3, D4) replaces the left-to-right placement in `derive`. Also (Q30): `occurrence` chooses `EqualVec`/`EqualNum` from the occurrence's role, and
  `Derivation<N>` derives `Debug`.
  `dispatch_plan` expects `Ok` (today's `CTP` accepts only derivable signatures). Files:
  `common/derivation.rs`, `cg/dispatch_plan.rs`. Done when: the S3 tests pass, and
  existing plan tests are updated only for order, with the `eval` results unchanged.
- [x] F2: Fix S3 check findings. (1) `derive` detects a name used both as a number and as a
  shape and returns an error (the D10 clash, an `Underived`-like variant), so `CGL`/`CGRS`
  never see `EqualVec`/`EqualNum` on mixed occurrences; S5's `CTP` only reports it. Add
  tests for both orders (`i32[n] a, i32[_:n] b` and the reverse). (2) Reword the comments at
  derivation.rs:60 and :443: the rank occurrence needs no test because the segment's length
  is the variable's definition by construction, and a shape mismatch is caught by
  `EqualVec`'s length check. (3) In `place`, emit the per-item `LenGe` only for anonymous
  ranks (D4), not for a named rank variable that already has a minimum and a definition.
  (4) Per Q32, reword D10 so `Underived` names the rank variables that could not be derived.
- [x] F3: Fix F2 check findings. (1) Reword the `expect` message at dispatch_plan.rs:28 so it
  is true before S5 (e.g. "CTP rejects underivable signatures (clashes from S5)"). (2) Make
  `Underived` per parameter, as D10 asks: each failing argument with its own underived rank
  variables (e.g. `Vec<(usize, Vec<N>)>`), and update tests and D3/D10 text to match. (3) Add
  a one-line edge case to derivation.rs's `//!` header: `c(i32[n] a, i32[_:n] b)` is `Clash`.
- [x] S4: `ATP` builds the prelude from `derive` (D6). Add the S4 calls to
  `examples/basics` and update `expected_debug.stdout`. `fold::sum_of_rows` uses
  `[2,3,4]`. In TODO.md, remove the three `ATP` items and the matmul item, but keep the
  fold split sub-item (fold-array Q13) as an item of its own. Files: `tp/analyse_tp.rs`,
  `cg/llvm/fold.rs`, `examples/basics/src/*`, `examples/basics/expected_debug.stdout`,
  `TODO.md`. Done when: `scripts/test.sh` passes and `cargo run -p matmul` runs without
  the abort.
- [x] S5: `CTP` on `derive` (D10, without the value-occurrence rules), and `i32[]` in
  `SCP`. Files: `tp/validate_tp.rs`, `scp/parser.rs`. Done when: the S5 tests pass and
  the stdlib still compiles.
- [x] F4: Fix S5 check findings. (1) Per Q33, run the number/shape clash check over return
  types too (`fn f(i32[d:s] a) -> i32[d:d]` and `fn h(i32[n] a) -> i32[d:d]` are rejected),
  and make the `//!` header of `validate_tp.rs` match. (2) Drop "(clashes from S5)" from the
  `expect` messages at `analyse_tp.rs:76` and `dispatch_plan.rs:28`. (3) Add a test pinning
  the errors for `fn f(usize d, i32[d:s, e:t] a)` (Q79 plus the ambiguous split). Files:
  `tp/validate_tp.rs`, `tp.rs`, `tp/analyse_tp.rs`, `cg/dispatch_plan.rs`. Done when:
  `scripts/test.sh` passes.
- [x] S6: `rules::bind` as abstract evaluation of `derive` (D8), `satisfies` on its own
  check (D12), and the Q13 message (D9). Add `h` to `basics`. Files: `tc/rules.rs`,
  `common/derivation.rs` (`Test::display`), `tc/type_infer.rs`, `examples/basics/src/*`.
  Done when: the S6 tests pass. If the diff grows past about 250 lines, split the message
  into its own step.
- [x] F5: `resolve` unit test in `tc/rules.rs` that depends on `Num::min` (lower bound of an
  unknown rank): `p(i32[_>0:_])` called with `i32[_>1:_]` resolves to the UDF (S6 check,
  finding 3). Files: `tc/rules.rs`. Done when: `scripts/test.sh` passes.
- [x] S7: Value occurrences in the front end. Rule 1 in `derive` (`Value`/`Elems`, read
  after the rank test), `pattern_vars` in `LOWER` (D7), and no prelude for parameters in
  `ATP`. `CTP` still rejects parameters in argument patterns (Q79), so only return types
  change for source programs. Files: `common/derivation.rs`, `lower.rs`,
  `tp/analyse_tp.rs`. Done when: the S7 tests pass.
- [x] F6: S7 check findings 1, 3, 4. Record S7's deviations as answered Q35–Q37 (rule 1
  applies in the pass that emits the rank test, valid while every parameter has a fixed
  rank; `Value`/`Elems` chosen by use, not declared rank; a parameter in a body annotation
  gets the "pattern variable" message), with deviations 3 and 4 on one line. In `ATP`,
  treat `Elems(p)` read as a number like `Extent(p, Front(0))`, so the prelude reuses `k`
  (test `u`). Drop the stale "Inherits ATP's prelude" Limitations line in `lower.rs`.
  Files: `doc/design/atp-segments.md`, `tp/analyse_tp.rs`, `tp.rs`, `lower.rs`. Done when:
  `scripts/test.sh` passes and test `u`'s prelude has no repeated `@selVxA`.
- [x] S8: Value occurrences in dispatch, and `CTP` accepts them (D10). `CGL` and `CGRS`
  read `Value`/`Elems`, and `CTP` replaces Q79 with the value-occurrence rules. These go
  together because the reads cannot be reached from source until `CTP` accepts them.
  `derive` itself returns an error when a value parameter is not a `usize` scalar or vector,
  or appears in its own pattern, so it does not rely on `CTP` alone (S7 check, finding 2);
  test `foo(usize[n] n)`, `foo(usize[3] v, i32[v] a)` and `foo(usize[_:_] v, i32[_:v] a)`.
  In `ATP`, `minus` (used by `Prelude::length`) normalises with `as_number`, so `Elems(v)`
  and `Extent(v, Front(0))` cancel (F6 check, finding 1); add a prelude test for it.
  Files: `cg/llvm/dispatch.rs`, `cg/codegen_ffi.rs`, `tp/validate_tp.rs`,
  `common/derivation.rs`, `tp/analyse_tp.rs`, `tp.rs`, `examples/basics/src/*`. Done when: the S8 tests pass. `TI` still treats values as
  `Unknown`, so these calls go through the wrapper.
- [x] F7: S8 check findings 1, 3, 5, and Q39. (1) A `Len` sum that includes a `Value` can
  overflow: evaluate `Len` with checked addition in both back ends, where overflow means
  no match (`CGL`: `llvm.uadd.with.overflow` or equivalent, branching to the no-match
  path; `CGRS`: `checked_add`, `None` is no match), so a mismatch stays an `Err`, never UB
  or a panic (Q9). (3) In `CTP`, the `Err(DeriveError::Value(_))` arm emits a fallback
  diagnostic when no misuse was reported for that function. (Q39) When a misuse error is
  reported for a parameter, suppress its clash error. (5) Tests: JIT and `CGRS` tests with
  `usize::MAX` for `fn w(usize n, i32[_:_, n:s, m] a)`, plus an end-to-end value
  occurrence feeding a `Len` sum or `Back` boundary; a `CTP` test that
  `fn f(usize n, i32[n] a, i32[_:n] b)` gives only the misuse error. Files:
  `cg/llvm/dispatch.rs`, `cg/codegen_ffi.rs`, `tp/validate_tp.rs`, `tp.rs`,
  `examples/basics/src/*` if the end-to-end test lives there. Done when: `scripts/test.sh`
  passes with the new tests.
- [x] F8: F7 check findings 2-4. (2) In `CGRS`, decide whether a condition needs the
  `(|| Some(..))()` wrapper from the tests' `Len`s (or a flag returned by `test`), not by
  searching the generated text for `.checked_add(`. (3) Rewrap the `//!` headers of
  `tp/validate_tp.rs` (line over 100 chars) and `cg/codegen_ffi.rs` (stray short line).
  (4) Add a test where an unchecked sum of two values would wrap to a matching rank:
  `fn q(usize n, usize k, i32[n:s, k:t] a)` with `n = usize::MAX`, `k = 2` and `a` of
  rank 1 must not match (JIT test, and an end-to-end call in `examples/basics`). Files:
  `cg/codegen_ffi.rs`, `cg/llvm/dispatch.rs`, `tp/validate_tp.rs`, `examples/basics/src/*`,
  `examples/basics/expected_debug.stdout`. Done when: `scripts/test.sh` passes with the new
  tests.
- [x] F9: F8 check findings 2-3. (2) Add a TODO.md item: `SO` panics with "No clear
  ordering" on a value-occurrence instance next to an `_:_` fallback, e.g.
  `fn q(usize n, usize k, i32[n:s, k:t] a)` with `fn q(usize n, usize k, i32[_:_] a)`;
  new since S8, belongs with precision of value occurrences. (3) In `cg/codegen_ffi.rs`,
  drop the duplicate `test_reads` pass: decide the closure per UDF with an `is_sum` scan
  only (or drop the unused family-wide `sums`). Files: `TODO.md`, `cg/codegen_ffi.rs`.
  Done when: `scripts/test.sh` passes and generated `basics.rs` is unchanged.
- [x] S9: Static values (D8, `Arg`) and Q17 for parameters in return types. Files:
  `tc/rules.rs`, `tc/type_infer.rs`. Done when: the S9 tests pass.
- [x] F10: S9 check findings 1 and 3. (1) In `Match::len` (`tc/rules.rs`), and anywhere
  else a `Value` constant is summed, use checked addition; on overflow the test is False (no
  real rank equals the sum). Add a `TI` test: `fn q(usize n, usize k, i32[n:s, k:t] a)` called
  as `q(18446744073709551615, 2, a)` with `a: i32[1]` is "no matching instance", not a panic.
  (3) Extend `value_occurrence_of_a_constant_resolves_statically` (`tc/type_infer.rs`) for Q43:
  `r(m, z)` with `z: i32[m]` resolves to `r@0`, and `r(m, y)` with `y: i32[_:_]` stays on the
  wrapper. Files: `tc/rules.rs`, `tc/type_infer.rs`. Done when: `scripts/test.sh` passes with
  the new tests.
- [x] S10: Docs. Add the Q15 terms to `doc/glossary.md` (no longer "proposed") and the
  matching rules to `doc/overloading.md`. Files: `doc/glossary.md`, `doc/overloading.md`.
  Done when: both describe the Design's matching semantics. Don't run the checker after.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-15

Verdict: revise
Findings (most important first):
1. [risk] Static and run-time matching / Q14 / Alternatives: the stated reason for non-match semantics is telling `foo(i32[n],i32[n])` apart from `foo(i32[n],i32[m])`. But per TODO.md (lines 48-55), `SO` treats these two as "equal" and disjoint, so their order is arbitrary. Once shared variables become real match conditions, the `[n],[n]` instance can be silently unreachable. The same goes for value-occurrence pairs such as `r(usize n, i32[n])` and `r(usize n, i32[m])`. "Every more precise instance does not match" also rests on that order. Suggested change: state what this feature does for instances that differ only in shared variables or value occurrences. Either reject them with a compile error until `SO` is fixed, or say that the order is unspecified. Do not leave it implicit.
2. [ambiguity] Derivation rules 2 and 5: rule 2 gives a segment's rank but never says it defines the segment's rank variable, or the length of an `_`-ranked shape. Example: in `g(i32[n:shp, n] a)`, `n` is derived only because the subtracted rank is assigned back to `n`. Suggested change: add "when a segment `r:s` gets its rank from the subtraction, `r` is derived as that value (if `r` is a name)".
3. [ambiguity] Return patterns (Q6, Q12): it does not say what knowledge `TC` uses to "prove they differ", or what a caller infers from a return pattern. Symbolic bindings are out of scope, so is the result `usize[n]` AKS when `n` is statically known at the call site? Is a return-only variable `_`? What does `-> i32[m,m]` give the caller? Suggested change: one paragraph on how the caller's result type is formed: substitute argument-derived values known statically, and treat everything else as unknown.
4. [gap] "Rank 0, empty arrays, unknown rank": the heading promises unknown rank, but the section never covers it. Suggested change: say that an AUD/AKD argument leaves the dispatch to run time, and that rule 2's `dim(a)` is read at run time. Also say whether a call whose ranks are unknown can still get the Q13 compile error, for example from a fixed-extent mismatch.
5. [ambiguity] Pattern variables and their values: "shape variable `s` of `r:s` has type `usize[r]`" leaves out `_:shp` (anonymous rank) and `3:shp`. It also does not say whether the body sees `usize[r]` symbolically or only as AKD, given Q1. Suggested change: give the body types for `_:shp` and `k:shp`, and say they are AKD unless known.
6. [gap] Syntax: it does not say whether `i32[]` is legal, or whether it is the same as `i32`. It also does not say whether a bound is allowed on a fixed-rank or `_` segment besides `_>0:_`. The grammar allows `_>k:s`, so state what that means.
7. [gap] Value occurrences: it does not cover a `usize` argument used as an extent or rank in a return pattern while unused in the argument patterns (`iota(usize n) -> usize[n]`). Is rule 1 needed there, and does such an argument count as a value occurrence for dispatch? Clarify that only argument-pattern occurrences affect matching.
8. [usability] Static and run-time matching: elementwise stdlib instances such as `+` on `i32[d:shp] a, i32[d:shp] b` now pay a run-time shape comparison whenever shapes are not AKS. This applies even to single-instance families (Q9). The performance model should name this common case, so the cost of Q9 is visible.
9. [nit] Expected results: add one host-call row for a scalar argument against `i32[d:s]` (d = 0, s = []) and one for `sel` with `idx = []`. These are the rank-0 edges the tables already list.
Questions for the user:
- Until `SO` handles shared variables and value occurrences, should families whose instances differ only in these be rejected at compile time?
- Does a caller of `iota(usize n) -> usize[n]` with `n` known statically get an AKS result, or does that need the symbolic bindings left out by Q1?

Reviewed: /home/jordy/Documents/imp-lang/doc/design/atp-segments.md (Design section), checked against /home/jordy/Documents/imp-lang/doc/glossary.md, /home/jordy/Documents/imp-lang/doc/overloading.md and /home/jordy/Documents/imp-lang/TODO.md.

Resolution:
1. Order unspecified until `SO` is fixed (Q16), stated under Static and run-time matching.
2. Rule 2 now derives the segment's rank variable.
3. Caller result type defined (Q17), under Return patterns.
4. Unknown rank covered under "Rank 0, empty arrays, unknown rank".
5. Body types for `k:s`, `r:s`, `_:s` given; AKD unless known.
6. `i32[]` equals `i32` (Q18); `_>k:s` explained; a bound on a fixed rank is a syntax error.
7. Only argument-pattern occurrences are value occurrences.
8. Performance model names the elementwise case.
9. Rank-0 host-call examples added.

### Plan review 2026-12-15

Verdict: revise

Findings (most important first):
1. [gap] D8/S6: `rules::satisfies` also uses `Match::match_param`, on annotations and on `erase_pattern_vars(ret)`. That call is the Q12 check, which D11 lists as unchanged. The plan replaces `bind` with an abstract evaluation of `derive`, but an erased type often has two anonymous segments (`-> i32[o:oshp,i:ishp]` erases to `i32[_:_,_:_]`), so `derive` would return `Underived`. State whether `satisfies` keeps `match_param` (which then must stay in S6) or gets its own path, and add a test for `sel`'s erased return type.
2. [gap] D4 guard rule: it covers only extent, segment and `ExtentEq` reads. `Value(arg)` and `Elems(arg)` read argument data, and with a boxed AUD argument in the dispatch wrapper that is UB when the rank is wrong (`data[0]` of an empty array). Add: every `Value`/`Elems` read comes after that argument's `RankEq`. Add an S3/S7 test where the value parameter is AUD.
3. [ambiguity] D2/D4 `EqualVec`: the lengths can differ. In `foo(i32[r:s] a, i32[q:s] b, usize[q] c)`, `b`'s segment rank comes from `q` while `s` was cut from `a` with length `r`, and D4 says a segment rank is "never compared on its own". Say that `EqualVec` of unequal lengths is false (comparing lengths first) in `eval`, `CGL` and `CGRS`, and test it.
4. [gap] D4 bounds: only a rank variable's minimum is handled. `foo(usize[k] v, i32[_>0:v] a)` has an anonymous bounded rank whose segment is not the subtracted one, so its minimum becomes no test. Emit `LenGe` for the segment's rank whenever it is not subtracted, and test it.
5. [risk] Step order S5 before S6: S5 makes `CTP` accept `h` and adds it to `basics`, but until S6 the old left-to-right `bind` still types and resolves `h`. Either swap S5 and S6, or add `h` to `basics` in S6 and say so.
6. [inconsistency] S4/Design expected results: no ignored test `sumlast_on_2x2x3` exists. `cg/llvm/fold.rs` `sum_of_rows` uses `ones([2,3,3])`, and TODO.md's sub-item asks for `i32[2,3,4]`. S4 removes "the three ATP items", but that TODO sub-item (skipping the fold split check, fold-array Q13) is follow-up work and must not be lost. S4 should update `sum_of_rows` to `[2,3,4]`, keep or move the Q13 sub-item, and name the command that runs `examples/matmul`, since `scripts/test.sh` does not run it.
7. [risk] S2 is called "a pure refactor", yet D2 says the `EqualNum`/`EqualVec` split fixes a rank variable defined by a `Segment` measure. Either move the split to S3 with a test, or state that S2 changes no current plan result.
8. [ambiguity] D6: `Segment` with mixed `Front`/`Back` bounds needs both turned into absolute indices (`Back(l)` becomes `dim - l`) before `end - start`. Write that out. Also say how `Value`/`Elems` measures inside a `Len` are rendered in the prelude after S7 (the parameter name, `@selVxA([0], @shapeA(p))`).
9. [ambiguity] D4: when an argument has no subtracted pattern, are all positions `Front`? "Left of the subtracted pattern" does not cover that case. Say so explicitly.
10. [gap] S8: `resolve` and `type_of_call` take no `Defs` today. Name the signature change and how `TI` passes `Defs` at the call site.
11. [usability] S7 touches `derive`, `LOWER`, `ATP`, `CTP`, `CGL` and `CGRS` in one step. Split it, for example into (a) `derive` rule 1 + `LOWER` + `ATP`, (b) dispatch value reads in `CGL`/`CGRS`, (c) `CTP` replacing Q79.
12. [nit] S9 "update the headers where earlier steps did not already" is vague. Per doc/conventions.md, each step should update the header of the phase it changes. List the header edits per step.
13. [nit] D1: `derive` runs for every call x UDF x `TI` iteration. That is fine now, but note that the result could be cached in `Signatures` later.

Questions for the user:
- Should `satisfies` (annotations, Q12) stay on its own matcher, or should annotations also go through `derive`, given erased types are often underivable?
- Is it acceptable that `EqualVec` checks lengths at run time, or should `CTP` instead reject signatures where a shape variable's segment rank can come from two different sources?

Files reviewed: /home/jordy/Documents/imp-lang/doc/design/atp-segments.md, /home/jordy/Documents/imp-lang/imp_lang/src/cg/dispatch_plan.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs, /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs, /home/jordy/Documents/imp-lang/TODO.md

Resolution (all accepted; 1 and 3 await the user's confirmation):
1. D12: `satisfies` gets its own small check. An annotation has no variables, so the check
   compares only the rank and the constant extents read from both ends. It is extracted
   in S6, with a test on `sel`'s erased return type.
2. D4: a `Value`/`Elems` read comes after that argument's rank test. Tests in S7.
3. D2: `EqualVec` compares lengths first, in `eval`, `CGL` and `CGRS`. The lengths are
   checked at run time and `CTP` gets no new restriction, which would be a language rule
   the Design does not have.
4. D4: every non-subtracted segment with a minimum, named or anonymous, gets `LenGe`.
   Tested in S3.
5. `h` goes into `basics` in S6, not in S5.
6. S4 changes `sum_of_rows` to `[2,3,4]` and keeps the fold split sub-item in TODO.md as its
   own item. It runs `cargo run -p matmul`.
7. S2 states that no current plan has an `Equal` between a rank and a segment.
8. D6 written out: absolute indices, and how values are rendered.
9. D4: without a subtracted pattern, every position is `Front`.
10. D8/S9: `bind`, `resolve` and `type_of_call` take `&[Arg]` with a `def: Def`, which `TI`
    fills from its `VarMap<Def>`.
11. S7 is split into S7 (`derive` rule 1, `LOWER`, `ATP`) and S8 (`CGL`/`CGRS` reads plus
    `CTP`). (b) and (c) stay together, because the reads cannot be reached from source
    until `CTP` accepts them. Docs move to S10.
12. Each step updates the headers of the phases it changes, as stated above the Steps. S10
    covers only `doc/`.
13. Noted under D1.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: `imp_lang/src/ast/node/prf.rs`, `imp_lang/src/parse/parser.rs`, `imp_lang/src/tc/rules.rs`
(`prf_type` takes `Option<&Defs>`, header Limitations), `imp_lang/src/cg/llvm/fundef.rs`
(`take_drop`), `imp_lang/src/cg/llvm.rs` (header). Tests: 473 unit tests passed, basics ok,
cells ok. `-b TI` gives `usize[3]` for `@takeSxV(3, v)` and `usize[2]` for `@dropSxV(3, v)`
with `v: usize[5]`.
Deviations: three small choices the plan left open. (1) The count must be surely a `usize`
scalar (`is_definitely_scalar`), so a count of unknown rank is a type error. (2) `@dropSxV`
with constants `n > m` is typed `T[_]`, not an error, and fails at run time like any other
count above the length. (3) `CGL` reads `v`'s length from its element count (`len`), which is
the vector's length when `v` is one. A `v` of unknown rank that is not a vector at run time is
not checked, as the plan asks.

### F1
Files: `imp_lang/src/tc/rules.rs` (`prf_type`: a constant count above a constant length is
an error for both primitives, see Q26; header item notes Q27; `type_of_take_and_drop` test),
`imp_lang/src/ast/node/prf.rs` (`TakeSxV`/`DropSxV` docs: the compile-time error and the
unchecked non-vector operand, Q27). Tests: 473 unit tests passed, basics ok, cells ok.
Deviations: none. This replaces S1 deviation (2).

### S2
Files: `imp_lang/src/common/derivation.rs` (new: the vocabulary, `Derivation`, `derive`, the
placement code, `eval` test helper in `#[cfg(test)] mod eval`, two unit tests), `imp_lang/src/common.rs`,
`imp_lang/src/cg/dispatch_plan.rs` (thin wrapper over `derive`, header trimmed, tests renamed),
`imp_lang/src/cg/llvm/dispatch.rs`, `imp_lang/src/cg/codegen_ffi.rs` (imports, `EqualNum`/`EqualVec`),
`imp_lang/src/cg.rs` (re-export of the moved names dropped). Tests: 475 unit tests passed,
basics ok, cells ok.
Deviations: (1) `cg.rs` is not in the step's file list but re-exported the moved types; it now
re-exports only `DispatchPlan` and `dispatch_plan`. (2) `derive` returns `Derivation<N>`
without `Result`/`Underived` and without `occurrences`; S3 adds them with the fixpoint. It
already takes `&[(N, &Type<N>)]` as in D3. (3) A repeated occurrence gives `EqualVec` when its
definition and it are both segments, else `EqualNum`, exactly the old `Equal` reading, so
the split changes no result (also for a name used as both a number and a shape, which `CTP`
only rejects from S5). `EqualVec` of a non-segment is `unreachable!` in `CGL`/`CGRS`.

### S3
Files: `imp_lang/src/common/derivation.rs` (the fixpoint in a private `State`, `Underived`,
`occurrences`, `Debug` on `Derivation`, `occurrence` chooses `EqualNum`/`EqualVec` from the
occurrence's use (Q30), header Examples/Implementation/Edge cases rewritten, `eval` gains
`number` and `shape`, unit tests for the S3 rows with an exhaustive guard check),
`imp_lang/src/cg/dispatch_plan.rs` (`expect`s `Ok`; `repeated_segment_...` test reordered:
`LenGe` now follows `RankEq(1, ..)`). Tests: 485 unit tests passed, basics ok, cells ok.
Deviations: (1) The anonymous-bound test uses `foo(i32[_:v] b, i32[_>0:v] a)`: in
`foo(usize[k] v, ..)` the `v` is a value occurrence, which comes in S7. (2) `Underived::vars`
lists only the rank variables of the segments left with unknown rank (`d1, d2`; `d`), not
the shape and extent variables that depend on them. (3) A test identical to an earlier one is
dropped, not only a guard, so a variable's `LenGe` and a placed segment's own `LenGe` on the
same length appear once. (4) The "guarded" check is dynamic: `eval` on every shape tuple of
rank at most 3, extents below 3, where an unguarded read panics. (5) Until `CTP` rejects a
name used as both a number and a shape (S5), such a signature gives `EqualVec` against a
non-segment definition, which is `unreachable!` in `CGL`/`CGRS`. (6) See Q31.

### F2
Files: `imp_lang/src/common/derivation.rs` (`DeriveError { Underived, Clash }`; `clashes`
runs before the fixpoint; `place` emits a per-item `LenGe` only for an anonymous rank; the
header and the `occurrence` comment on rank occurrences reworded; the old clash edge case
dropped; tests `number_and_shape_clash` and `named_bound_is_tested_once`),
`imp_lang/src/cg/dispatch_plan.rs` (`repeated_segment_...` expects no `LenGe`: the subtracted
`d`'s `RankGe` holds the bound), `doc/design/atp-segments.md` (D10 reworded per Q32).
Tests: 487 unit tests passed, basics ok, cells ok.
Deviations: (1) The error is an enum `DeriveError<N>` wrapping `Underived<N>`, and `Clash`
lists every clashing name in source order; D3's signature is updated to match. (2) Until S5,
a clashing signature panics in `dispatch_plan`'s `expect` instead of reaching `CGL`/`CGRS`.
This replaces S3 deviation (5).

### F3
Files: `imp_lang/src/common/derivation.rs` (`Underived { args: Vec<(usize, Vec<N>)> }`, built
per argument in `State::finish`; the `k` example and a `Clash` edge case in the header; the
`underived` helper and test updated, with a two-argument case), `imp_lang/src/cg/dispatch_plan.rs`
(`expect` message), `doc/design/atp-segments.md` (D3 and D10 text).
Tests: 487 unit tests passed, basics ok, cells ok.
Deviations: none.

### S4
Files: `imp_lang/src/tp/analyse_tp.rs` (prelude from `derive(..).defs` via a `Prelude`
builder; header rewritten), `imp_lang/src/tp.rs` (ATP tests: updated `c`'s slice, new prelude
texts for `sel`, `f`, `g`, `sumlast`), `imp_lang/src/tc/type_infer.rs` (one temporary renumbered
in `fold_splits_its_array_by_the_neutral_rank`), `imp_lang/src/cg/llvm/fold.rs`
(`sum_of_rows` on `[2,3,4]`), `examples/basics/src/{basics.imp,main.rs}` (`f`, `e`, `p`,
`same`; `sel` planar and `[]`, `sumlast` on `2x2x3`, `f` rows), `examples/basics/expected_debug.stdout`,
`TODO.md`. Tests: 491 unit tests passed, basics ok, cells ok; `cargo run -p matmul` runs.
Deviations: (1) `tp.rs` and `type_infer.rs` are not in the file list: they hold the ATP tests
and a TI test whose temporary numbers shift with the longer prelude. (2) Prelude order is
`defs` order, so `sel` gives `o, oshp, i, ishp` (the Header changes example lists `i` before
`oshp`). (3) A measure equal to an earlier number variable's definition is read from that
variable, and the length of two boundaries on the same side drops their common part, so a
slice's count is `o`/`n`/`i` (typed `usize[o]`) rather than its computation; `drop(0, ..)` is
kept as D6 writes it. (4) TODO.md: besides the two `ATP` items and matmul, the sentence about
rank-3 `sumlast` in the end-to-end item goes (the ignored test it names does not exist); the
fold split sub-item is kept as its own item without its test part, which this step does.

### S5
Files: `imp_lang/src/tp/validate_tp.rs` (rewritten on `derive`: one ambiguous-split error per
`Underived` argument, one clash error per name at the parameter where both uses have occurred
(`clash_span`); capture count, Q97 middle rule and return-rank check removed; a `usize`
scalar parameter may be a return rank; header rewritten), `imp_lang/src/parse/parser.rs`
(`i32[]`), `imp_lang/src/parse.rs` (edge case and test), `imp_lang/src/tp.rs` (CTP tests).
Tests: 504 unit tests passed, basics ok, cells ok (stdlib compiles).
Deviations: (1) `parse.rs` and `tp.rs` are not in the file list: they hold the SCP header and
the SCP and CTP tests. (2) A parameter as a return rank gets the extent rules with its own
messages ("is used as a rank but is not a scalar"/"`usize`"), replacing "cannot be a
segment's rank". (3) Clashes are only found among parameter types (`derive`'s input): a
return type using a parameter's number as a shape is not checked.

### F4
Files: `imp_lang/src/tp/validate_tp.rs` (`return_clashes`: a name that clashes only once the
return types are counted is reported once at the return type, Q33; header Establishes, edge
case and Implementation updated), `imp_lang/src/tp.rs` (tests: return-type clashes incl. a
tuple, a parameter-only clash still reported only at the parameter, and the pinned Q79 plus
ambiguous-split output for `fn f(usize d, i32[d:s, e:t] a)`), `imp_lang/src/tp/analyse_tp.rs`
and `imp_lang/src/cg/dispatch_plan.rs` (`expect` messages).
Tests: 508 unit tests passed, basics ok, cells ok.
Deviations: (1) Parameter names in the return type are skipped by the clash check, because
they are values, not pattern variables, and `misused_params` already reports a misuse
(`fn f(usize n) -> i32[n:n]` gets only "is used as a shape but is not a vector"), Q34.

### S6
Files: `imp_lang/src/tc/rules.rs` (`bind` evaluates `derive`'s tests on the argument types as
true/false/unknown, D8; `Binding`, `Occurrence` and the left/right/middle matching removed;
`Match::failure`; `satisfies` on its own check, D12; header "Binding" rewritten, the
ambiguous-split limitation dropped; tests: `bind_derives_from_a_later_argument`,
`same_argument_proves_shared_segments`, `satisfies_two_segments_and_back_extents`),
`imp_lang/src/common/derivation.rs` (`Test::display`, header line), `imp_lang/src/tc/type_infer.rs`
(Q13 message listing each UDF with its first false test, D9; tests for `sel([0,1,0], m)`,
`bnd` on scalars, and `same` through the wrapper aborting in the CGL JIT on lengths 3 and 4),
`examples/basics/src/{basics.imp,main.rs}` and `expected_debug.stdout` (`h`).
Tests: 515 unit tests passed, basics ok, cells ok.
Changed existing tests: `bind_splits_segments_once_the_rank_is_bound` and
`rank_variable_used_as_an_extent` read `extent`/`rank`/`shape` instead of the removed
`binding`, with the same values; the two "no matching instance" messages in `type_infer.rs`
gain the D9 reasons. No resolution changed.
Deviations: (1) `bind` keeps `(Option<VarId>, &Type)` arguments; `Arg` comes with S9 (D8
says "before S9 it is `Unknown`"). (2) A front boundary at the argument's own `dim` counts as
its end (`Back(0)`), so `foo(i32[d:s] a, i32[d:s] b)` on `(x, x)` with `x` of unknown rank
stays proven, as the old binding did. (3) `lib.rs`: the `#[allow(dead_code)]` on `tc` named
`Match::binding`, which is gone, and nothing is dead without it, so it is removed. (4) The diff
is above 250 lines, but the message was not split off: the `bind` rewrite alone is above it,
and the message is confined to `Test::display`, `Match::failure` and `TypeInfer::call`.

### F5
Files: `imp_lang/src/tc/rules.rs` (test `rank_bound_is_proven_by_a_lower_bound`:
`p(i32[_>0:_])` called with `i32[_>1:_]` resolves to the UDF, with `i32[_:_]` to the wrapper,
and with a scalar to no UDF).
Tests: 516 unit tests passed, basics ok, cells ok.
Deviations: none.

### S7
Files: `imp_lang/src/common/derivation.rs` (`Measure::Value`/`Elems`; rule 1 in `State::value`;
`uses` replaces `clashes` and also gives each parameter's use; `Test::display` of values;
`eval::Args`/`eval_args` for argument data; header examples `r`, `t`, rule 1; tests
`r_value_occurrence`, `t_value_occurrence`, `value_occurrence_after_the_definition`,
`bound_on_a_value_occurrence`, each checking that values are read after their rank test),
`imp_lang/src/lower.rs` (parameters named in signature types go into `pattern_vars`, D7;
header; test `parameter_in_return_type_is_a_pattern_variable`, and
`signature_types_name_only_pattern_variables` now keeps `usize[n]`),
`imp_lang/src/tp/analyse_tp.rs` (no prelude for parameters; `Value`/`Elems` read as numbers;
header), `imp_lang/src/tp.rs` (test `atp_parameter_defines_nothing` for `t`, `r` and a
vector length, run on the parsed program because `CTP` still rejects them).
Tests: 524 unit tests passed, basics ok, cells ok.
Deviations: (1) Rule 1 applies in the pass that emits the parameter's rank test, not "from
the start" (D7). So a value is read only after its rank test by construction, with no new
guard kind. When an earlier argument defines the name first (`foo(i32[n:s] a, usize n)`), the
value occurrence is checked against it (`EqualNum(Rank(a), Value(n))`); derivability is the
same, because a parameter of a valid `usize`/`usize[k]` type is ranked in the first pass.
(2) `Value` or `Elems` is chosen by how the name is used (number or shape, as in Q30), not by
the parameter's declared rank; S8's `CTP` rules make the two agree. (3) Outside the file list,
so that the new `Measure` variants compile: `tc/rules.rs` (a value is `Unknown`, D8 "before
S9"), `cg/llvm/dispatch.rs` and `cg/codegen_ffi.rs` (`unreachable!` until S8, since `CTP`
rejects value occurrences). (4) `tp.rs`: F4's `ctp_param_as_rank_in_param_pattern` now
expects only the Q79 error, because `d`'s value derives the split. (5) A parameter named in a
pattern now counts as a pattern variable in `LOWER`'s body-annotation message ("pattern
variable `n` in a body annotation") instead of the "local" one.

### F6
Files: `doc/design/atp-segments.md` (Q35-Q38 record S7's deviations), `imp_lang/src/tp/analyse_tp.rs`
(`as_number`: `Elems(p)` read as a number looks up the same variable as `Extent(p, Front(0))`;
header edge case), `imp_lang/src/tp.rs` (test `u` expects `let m = @selVxA([k], @shapeA(a));`),
`imp_lang/src/lower.rs` (stale Limitations section dropped).
Tests: 524 unit tests passed, basics ok, cells ok.
Deviations: S7 deviations 3 and 4 share one line as Q38, since F6 names only Q35-Q37 for
deviations 1, 2 and 5.

### S8
Files: `imp_lang/src/common/derivation.rs` (`DeriveError::Value` and `misfits`: a parameter
used in a pattern must be a `usize` scalar as a number, a `usize` vector as a shape, and not
in its own pattern; header; test `misfit_value_parameters`), `imp_lang/src/tp/validate_tp.rs`
(Q79 replaced: "occurs in its own pattern", and the Q81/Q82 misuse messages also for
parameter types, at the parameter; header), `imp_lang/src/tp/analyse_tp.rs` (`minus` compares
with `as_number`; header; test `minus_reads_measures_as_numbers`), `imp_lang/src/tp.rs` (Q79
tests replaced by own-pattern, misuse-in-parameter and accepted value-occurrence tests;
`atp_parameter_defines_nothing` runs through `CTP`), `imp_lang/src/cg/llvm/dispatch.rs`
(`Value`/`Elems` read the scalar or the data, `EqualVec` on `Elems`; JIT tests at scalar and
array positions), `imp_lang/src/cg/codegen_ffi.rs` (`data<i>` bindings, `Reads`; test
`value_occurrences_read_data`), `examples/basics/src/*` and `expected_debug.stdout` (`r`, `t`).
Tests: 538 unit tests passed, basics ok, cells ok.
Deviations: (1) `derive` reports misfits as a new `DeriveError::Value(Vec<N>)`; `CTP` ignores
it and reports its own per-misuse messages for the same signatures (D3 updated). (2) No
signature derives boundaries that mix `Elems(v)` and `Extent(v, Front(0))` (a segment's two
boundaries come from the same running sum), so the `minus` test is a unit test of `minus`,
not a prelude text test. (3) `cg/llvm.rs` (outside the file list): the `CGL` header's dispatch
edge case mentions value reads, per the Header changes. (4) A parameter name used both as a
number and as a shape in parameter types gets the clash error and also a misuse error.

### F7
Files: `imp_lang/src/cg/llvm/dispatch.rs` (`len` adds with `llvm.uadd.with.overflow` and
jumps to the next UDF on overflow, so `next` is passed through `compare`, `pos`, `num`,
`vector` and `extent`; header; JIT test `value_sum_overflow_does_not_match`),
`imp_lang/src/cg/codegen_ffi.rs` (`len` renders a sum as `checked_add(..)?`, and a condition
with one runs as `(|| Some(..))() == Some(true)`; header; test `value_sum_is_checked`),
`imp_lang/src/tp/validate_tp.rs` (no clash error for a misused parameter, Q39; fallback error
for `DeriveError::Value` when no misuse was reported; header), `imp_lang/src/tp.rs` (test
`ctp_misused_param_has_no_clash_error`), `examples/basics/src/*` and `expected_debug.stdout`
(`w(usize n, i32[_:_, n:s, m] a)`: `n = 1` is `Ok(4)`, `usize::MAX` with `[]` and `[5]` is
`Err`, a value in a `Back` boundary and a `Len` sum).
Tests: 541 unit tests passed, basics ok, cells ok.
Deviations: (1) Every `Len` sum is checked in both back ends, not only one with a `Value`,
so the two back ends stay uniform; a sum of shape measures cannot overflow, so this changes
no result. (2) `cg/llvm.rs` (outside the file list): the `CGL` header's dispatch edge case
says an overflowing sum fails its test. (3) The `CTP` fallback has no test: today
`misused_params` and the own-pattern check flag every signature `misfits` does, so no source
reaches it. (4) The JIT test gives `w` a second UDF (`i32[_:_] a`, result 0) so that no match
is observed as a value instead of an abort.

### F8
Files: `imp_lang/src/cg/codegen_ffi.rs` (`Reads::sums`, set by `len_reads` through `is_sum`,
decides the closure per UDF instead of searching the text for `.checked_add(`; Implementation
header rewrapped), `imp_lang/src/tp/validate_tp.rs` (Implementation header rewrapped),
`imp_lang/src/cg/llvm/dispatch.rs` (JIT test `wrapping_value_sum_does_not_match`),
`examples/basics/src/*` and `expected_debug.stdout` (`q(usize n, usize k, i32[n:s, k:t] a)`:
`n = 1` is `Ok(2)`, `n = usize::MAX` with `[5]` is `Err`).
Tests: 542 unit tests passed, basics ok, cells ok.
Deviations: (1) `q` has a single UDF in the JIT test and in `examples/basics`: `SO` panics
with "No clear ordering" between `i32[n:s, k:t]` and a fallback `i32[_:_]` (the Q16 /
TODO.md `SO` limitation), so the JIT test observes the non-match as an abort
(`assert_aborts`) instead of a fallback result.

### F9
Files: `TODO.md` (item under "Overloading and dispatch": `SO` panics with "No clear
ordering" for `q(usize n, usize k, i32[n:s, k:t] a)` next to `q(usize n, usize k, i32[_:_] a)`),
`imp_lang/src/cg/codegen_ffi.rs` (`test_reads` runs once per UDF while building the plan; the
family-wide `read` is the union of the UDFs' shapes and data, and each UDF keeps its `sums`
for the closure).
Tests: 542 unit tests passed, basics ok, cells ok; generated `basics.rs` is unchanged.
Deviations: (1) Took the "drop the duplicate pass" route without a separate `is_sum` scan:
a scan would need a second traversal of `Test`/`Len`/`AxisRef`/`Measure` parallel to
`test_reads`; one pass per UDF, unioned for the bindings, avoids both duplications.

### S9
Files: `imp_lang/src/tc/rules.rs` (`Arg`, `Arg::unknown`, `Defs::arg`; `bind`, `resolve`,
`type_of_call` take `&[Arg]`; `Match` evaluates `Value`/`Elems` from the argument's known value
and keeps the callee's `param_vars`, so `extent`/`shape` include a parameter's own value (Q17);
header "Binding" section), `imp_lang/src/tc/type_infer.rs` (builds each `Arg` with `Defs::arg`,
fold placeholders are `Arg::unknown`; header edge case; tests
`return_type_parameter_takes_a_known_value`, `value_occurrence_of_a_constant_resolves_statically`).
Tests: 544 unit tests passed, basics ok, cells ok.
Deviations: (1) `Arg` holds `value: Extent<VarId>` and `elems: Option<Vec<Extent<VarId>>>`
instead of `def: Def`: a `Def::Array` holds the elements' `VarId`s, whose values `bind`
cannot look up, so `TI` resolves them with `Defs::arg`. (2) A value is read with
`Defs::extent`, so besides a `usize` constant it may be the caller's own pattern variable:
`iota(m)` in `h(usize m, i32[m] a)` is `usize[m]` (sound by D7, since that pattern variable is
the parameter's `VarId`). (3) `Elems` read as a number is now the argument's length from its
type (D2), where it was `_` before.

### F10
Files: `imp_lang/src/tc/rules.rs` (`Match::len` returns `Option<Num>`, `None` when the sum's
lower bound overflows; `test` makes `RankEq`/`RankGe`/`LenGe` on it false ("the sum
overflows"); `pos` gives an unknown boundary; header "Binding" sentence),
`imp_lang/src/tc/type_infer.rs` (Q43 cases in `value_occurrence_of_a_constant_resolves_statically`;
new `value_sum_that_overflows_does_not_match`). Tests: 545 unit tests passed, basics ok, cells ok.
Deviations: none. `pos` is the only other sum of a value; an overflowing boundary is unknown,
not false, since the argument's rank test sums at least as much and is already false.

### S10
Files: `doc/glossary.md` (match conditions, derivation rules, defining/checking occurrence,
value occurrence and return-only variable lose *(proposed)* and gain their code names;
ambiguous split's code note), `doc/overloading.md` (new "Matching" section; a closing note on
the unspecified order of Q16). Tests: 545 unit tests passed, basics ok, cells ok.
Deviations: three stale glossary entries outside the Q15 terms are corrected to the new
semantics: the shape prelude (no longer "first occurrence"), the host interface (no longer
"the only place" that checks at run time) and dispatch (match conditions, value knowledge,
the Q13 compile error). Ambiguous split and anonymous segments keep *(proposed)*: they are
not in Q15.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-15

Verdict: pass. Only small follow-ups, none blocking.
Tests: `scripts/test.sh` gives 473 unit tests passed, 0 failed; basics ok; cells ok. No failures, so nothing pre-existing to note.

The "Done when" criteria are met. `-b TI` shows `usize[3]` for `@takeSxV(3, v)` and `usize[3]` for `@dropSxV(2, v)` with `v: usize[5]`. A pattern-variable count types as `usize[n]` (`@takeSxV(n, @shapeA(a))`). `@takeSxV(1, a)` with `a: i32[_:_]` types as `i32[1]`. A scalar operand gives "`@takeSxV` expects a vector". The planned tests are present: in `rules` they cover constant, pattern-variable and unknown counts, `defs = None`, and the three wrong count kinds; the CGL JIT tests cover results, empty vectors and `OutOfBounds` for both take and drop under `--checks`.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/atp-segments.md, Implementation log S1: the log lists three deviations, but none has an answered Q entry, and the log itself says "the user must approve them before check".
   - (1) A count of unknown rank is a type error. This is stricter than D5's "a count that is not a `usize` scalar".
   - (2) `@dropSxV` with constant `n > m` is typed `T[_]`, not an error.
   - (3) CGL reads the length from the element count, so a non-vector of unknown rank is not checked at run time.
   Fix: record each as a Q and get the user's answer. For (2), ask whether a proven-too-large count should be a compile error, in line with Q13.
2. [design/nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:316: take and drop are not treated the same. `@takeSxV(5, v)` with `v: i32[3]` is typed `i32[5]`, a static type that cannot be true, while `@dropSxV(5, v)` is typed `i32[_]`. Without `--checks`, later phases trust `i32[5]`. Suggest giving both the same treatment: either both `_`, or both a compile error when the count provably exceeds the length. Same question as finding 1 (2).
3. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/prf.rs:87-98: the `///` docs say "the vector `v`" but do not mention the case from deviation (3). An operand of unknown rank that is not a vector at run time is cut along its flattened elements, with no check, even under `--checks`. Only the private `take_drop` doc says this. Add one sentence to the prf docs and to the `rules.rs` header line.
4. [nit] Plan conformance: /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm.rs (header only) is not in S1's file list. It is justified, because the Header changes section asks `CGL` to list the two primitives, so just add it to the step's Files for traceability.

I found no semantic bug. The `Prf` plumbing is complete: `nameof`, `map`, both `operands`, the parser, and the `array_prf` dispatch with its `unreachable!` arm. Opt passes need no change (they only match scalar arithmetic). The checked abort message uses the vector's shape as the design intends. Empty results allocate a valid buffer, because `alloc` never asks for 0 bytes.

I wrote test programs only under /tmp/claude-1000/s/539205226512/scratchpad (a.imp, b.imp); the repository is unchanged.

### F1 2026-12-15

Verdict: pass
Tests: scripts/test.sh passes: 473 unit tests, basics ok, cells ok. No failures.

F1 does what Q26 and Q27 ask. In `prf_type`, a constant count above a constant length is now a compile error for both `@takeSxV` and `@dropSxV`. I checked this end to end with `scripts/run.sh … TI`:
- `@takeSxV(7, v)` and `@dropSxV(6, v)` with `v: usize[5]` each give an error with the right span.
- `@dropSxV(5, v)` and `@takeSxV(5, v)` are accepted.
- A count that `TI` cannot see as a constant (`@addSxS(3,4)`) types as `usize[_]` and is left to the run-time check.

The Q27 caveat is documented in both places: the `Prf` `///` docs and the `rules.rs` header. The implementation log says "Deviations: none", which fits, because Q26 and Q27 are answered.

Findings:
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:1677 (`type_of_take_and_drop`): the comment says "equal is not [an error]", but no assertion covers a count equal to a constant length. The nearby cases `TakeSxV(9, 4)` and `DropSxV(9, 4)` use an operand of unknown length, so changing `*n > m` to `*n >= m` would still pass every test. Fix: add `TakeSxV(v_const5, 3)` giving `f64[5]` and `DropSxV(v_const5, 3)` giving `f64[0]`, with a new `Def::Usize(5)` entry.
2. [docs/nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/prf.rs:87-102: "otherwise a count above the length aborts in debug builds (`--checks`) and is undefined behaviour" leaves out the second "otherwise". It reads as if the program both aborts and has undefined behaviour. `ReshapeVxA` just above ends with "… and is undefined behaviour otherwise". Fix: "aborts under `--checks` and is undefined behaviour without it."
3. [nit] /home/jordy/Documents/imp-lang/b.imp: a scratch file sits untracked in the repository root. It is not in any step's file list, so it should not be part of the change.

### S2 2026-12-15

Verdict: pass

Tests: `scripts/test.sh` gives 475 unit tests passed, basics ok, cells ok. No failures, so none are pre-existing.

S2 is the pure refactor the Plan describes. `Test`, `Len`, `AxisRef`, `Measure`, the placement code and `eval` moved unchanged into `/home/jordy/Documents/imp-lang/imp_lang/src/common/derivation.rs`, made generic over `N`. `dispatch_plan` now just calls `derive(..).tests` on `(param.var, &param.ty)`.

The split into `EqualNum`/`EqualVec` divides the cases exactly as the old `Equal` did: two segments are compared as shapes, anything else as numbers. That holds in `eval`, `CGL` and `CGRS`, so no plan can produce a different result. The length check `EqualVec` needs is there in both backends: `CGL` compares the lengths before its loop, and `CGRS` uses Rust slice `==`.

Findings (most severe first):
1. [docs] `/home/jordy/Documents/imp-lang/doc/design/atp-segments.md`, Implementation log S2: the log lists three deviations, but none has an answered question in Questions:
   - (1) `cg.rs` was edited but is not in the step's file list.
   - (2) `derive` has no `Result`, no `Underived` and no `occurrences` yet, unlike D3.
   - (3) The `Equal` split is chosen by what is compared, not by how the variable is used.

   The rules require the user to approve deviations, so each needs a Q entry. All three look reasonable to me.
2. [design] `/home/jordy/Documents/imp-lang/imp_lang/src/common/derivation.rs:288-297`: `occurrence` picks `EqualVec` vs `EqualNum` from the kinds of the two measures. D2's stated reason for the split was to stop exactly that: under the fixpoint, a rank variable defined by a `Segment` measure could be compared as a shape. With the current left-to-right placement I found no reachable case, so S2 is correct. But S3 should pass the occurrence's role (number or shape) into `occurrence`, so the S3 fixpoint can't bring the bug back. Then the `unreachable!("EqualVec compares two segments")` arms in `cg/llvm/dispatch.rs:294`, `cg/codegen_ffi.rs:363` and `eval` would rest on a guarantee the code actually enforces, not on an assumption.
3. [nit] `derivation.rs:1-4` header: it says the module is shared by `CTP`, `ATP` and `TI`, but at S2 only `dispatch_plan` uses it. The Implementation section still describes left-to-right placement and "`CTP` rejects ... (Q97)". Both are fine as a waypoint, but S3/S5/S6 must rewrite them. The Plan's header examples (`f`, `g`, `h`) are also still missing; the header still has the old `dispatch_plan` examples.
4. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:459-466`: an unrelated rustfmt reflow in the `one_udf_family` test made it into the diff.
5. [nit] `Derivation<N>` derives neither `Debug` nor `Clone`. S3's unit tests will probably want `Debug`, for example to print a failing derivation.

### S3 2026-12-15

Verdict: changes needed
Tests: scripts/test.sh: 485 unit tests passed, basics ok, cells ok. No failures.

Findings (most severe first):
1. [bug] imp_lang/src/common/derivation.rs:436-453 (`occurrence`): S3 brings back a compiler crash that S2 had avoided. A name used as an extent and then as a shape is still accepted by today's `CTP`, which gets the number/shape check only in S5. Such a name now produces `EqualVec(Extent.., Segment..)`, and `CGL` panics on it.
   Repro: `fn f(i32[n] a, i32[_:n] b) -> usize { 1 }` plus `fn main(i32[_:_] x) -> usize { f(x, x) }`. `scripts/run.sh ... CGL` panics at cg/llvm/dispatch.rs:294 with "EqualVec compares two segments". The reverse order (`i32[_:n] b, i32[n] a`) gives a silent `EqualNum(Segment, Extent)`, which compares the segment's length against the extent.
   Q30 says the `unreachable!` arms "rest on an enforced guarantee". They do not until S5, and the header's Edge case "CTP rejects such signatures (D10)" is false today. Log deviation (5) admits this, but no question answers it.
   Fix, either one: (a) move D10's number/shape clash check into `derive`, as an error or an extra `Underived`-like variant, or into `CTP` now; or (b) keep the S2 kind-based fallback until S5.
2. [design] doc/design/atp-segments.md Q31 is still open. The code follows Design rule 3: `i32[d:s, n:t, n]` is Underived, and positions count from the back only to the right of the subtracted segment. This contradicts the Plan's Header changes, which say "all four CTP Limitations fixed" (validate_tp.rs:72-74 says this pattern should be accepted). Today's CTP rejects it anyway (two rank captures), so `dispatch_plan`'s `expect` does not fire. Still, the user must answer Q31 before S5 rewrites CTP on `derive`.
3. [docs] Log deviations (1)-(4) have no matching answered question. (1) The bound test uses `foo(i32[_:v] b, i32[_>0:v] a)` in place of the planned `usize[k] v` form; this is reasonable because value occurrences come in S7. (2) `Underived::vars` lists only rank variables. The Design says the error "names the variables that could not be derived", so `s1, s2` and dependent extents are left out. (3) All duplicate tests are deduplicated, not only guards. Add questions, or confirm (2) against D3/D10's wording.
4. [nit] derivation.rs:60 and :443 justify skipping the rank-occurrence test with "the argument's rank test checks it". The real reason is that the segment's length is the variable's definition by construction (`rank()` prefers the name's def), and that a shape mismatch is caught by `EqualVec`'s length check. Reword so S6's abstract evaluation does not rely on a rank test that does not exist.
5. [nit] derivation.rs:388-393 (`place`): a named rank variable that already has a minimum and a definition gets a second `LenGe` on a different `Len`. This happens when the segment's rank was taken from its shape's definition, so dedup does not catch it. It is harmless but redundant. Consider limiting the per-item `LenGe` to anonymous ranks, which D4 needs.

Checked and OK:
- The fixpoint terminates, and every argument is ranked or reported.
- The guards come before Front reads. Back boundaries exist only after the subtracting `RankGe`.
- `defs` order is valid.
- The dispatch_plan tests changed only in order and names, and no assertions were dropped.
- The S3 rows (sel, f, g, h, e, p, bnd, same, EqualVec of unequal lengths, and k/m Underived) are covered, with an exhaustive guard check.

### F2 2026-12-15

Verdict: pass

Tests: scripts/test.sh: 487 unit tests passed, basics ok, cells ok. All 14 `derivation` unit tests pass. There are no failures, pre-existing or new.

All four F2 items are done. (1) `DeriveError::Clash` comes from `clashes()`, which runs before the fixpoint, and there are tests for both orders, for a rank used as a shape, and for `i32[n:n]`. With clashes rejected, every shape-variable definition is a `Segment`, so the `unreachable!` arms for `EqualVec` in CGL and CGRS now rest on a guarantee. (2) The comments are reworded at derivation.rs:64-66 and :486-487, and they match the code: `State::rank` prefers the rank variable's definition, so a later rank occurrence's segment length is that definition. (3) `place` emits `LenGe` only for an anonymous rank (:436). `named_bound_is_tested_once` shows that a named bound gives no `LenGe` when the subtracted segment's `RankGe` holds it, and exactly one when the variable is defined by an extent (`usize[d] v, i32[d>0:s] a`). (4) D10 is reworded per Q32.

Findings (most severe first):
1. [nit] imp_lang/src/cg/dispatch_plan.rs:28: until S5, a clashing signature crashes the compiler with a panic whose message is false. I confirmed it with `fn c(i32[n] a, i32[_:n] b)` called with AKD arguments: `-b CGL` panics with "CTP accepts only derivable signatures: Clash([VarId ...])". The log states this (F2 deviation 2), and the F2 plan text implies it ("S5's CTP only reports it"). But no question answers it, and the message is untrue today. Suggested fix: change the message to something like "CTP rejects underivable signatures (clashes from S5)", or add a one-line question so the user can accept the interim panic.
2. [design] imp_lang/src/common/derivation.rs:150-155 and D10: `Underived::vars` is one flat, de-duplicated list across all failing arguments. D10 asks for one error per parameter, naming that parameter's own underived rank variables. For `foo(i32[d1:s1,d2:s2] a, i32[e1:t1,e2:t2] b)` the result is `vars [d1,d2,e1,e2], args [0,1]`, so S5's CTP cannot tell which variables belong to which parameter without scanning the patterns again. Suggested fix: make it `Vec<(usize, Vec<N>)>` (each argument with its variables) before S5 uses it, or note in D10 that CTP regroups the variables itself.
3. [nit] imp_lang/src/common/derivation.rs:59-60: the Clash rule sits under "Implementation", but the old clash entry was dropped from "Edge cases". A one-line edge case such as `c(i32[n] a, i32[_:n] b)` is `Clash` would help, although the Examples block already shows it at :31.

Both log deviations are covered. (1) The `DeriveError` enum matches F2's "an `Underived`-like variant", and D3 was updated to match. (2) The interim panic is finding 1.

### F3 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 487 unit tests passed, basics ok, cells ok. No failures, pre-existing or new.
Findings: none that need changes. All three F3 items are done:
1. /home/jordy/Documents/imp-lang/imp_lang/src/cg/dispatch_plan.rs:28: the `expect` now says "CTP rejects underivable signatures (clashes from S5)". That is true today. I ran CTP on four signatures through scripts/run.sh, and it rejected `i32[_:_, 3, _:_]`, `i32[d:s, n:t, n]` and `i32[d:s, d:t]`. It also rejected `h` (`i32[d1:s1, d2:s2] a, usize[d1] b`), which today's CTP refuses and S5 is planned to accept. So the `expect` cannot fire on an Underived signature. The only remaining panic path is a Clash, and the parenthetical covers it.
2. /home/jordy/Documents/imp-lang/imp_lang/src/common/derivation.rs:150-155 and 287-308: `Underived { args: Vec<(usize, Vec<N>)> }` is built per argument in `State::finish`. Each argument without a rank test lists its own unknown-rank variables, de-duplicated and in source order. A fully anonymous `i32[_:_, _:_]` gives an empty list, which matches D3 and D10. The tests cover `k`, `m`, the anonymous case, `i32[d:s, n:t, n]` (Q31) and a two-argument case (:826-836). D3 and D10 in /home/jordy/Documents/imp-lang/doc/design/atp-segments.md now describe this shape.
3. derivation.rs:31 and :81: the `c(i32[n] a, i32[_:n] b)` Clash appears both in the Examples block and as an edge case in the `//!` header.
Implementation log: F3 lists no deviations, and none are needed. No unplanned files changed: only derivation.rs, dispatch_plan.rs and the design doc.

### S4 2026-12-15
Verdict: pass

Tests: scripts/test.sh gives 491 unit tests passed, basics ok, cells ok. `cargo run -p matmul` runs without the abort (result sum Ok(4381126000.0)). No failures, pre-existing or new.

What I checked beyond the tests (scratch files under /tmp/claude-1000/s/859342382140/scratchpad):
- The prelude at ATP/TI is correct for `y(i32[d:s,3,n])` (n read through `Back(1)`), `z(i32[2:s,d:t])`, `w(i32[n,d:s,m])` and `q(i32[d:s])` (whole shape as `@dimA`/`@shapeA`). It also matches the S4 texts for `sel`, `f`, `g` and `sumlast`.
- At TI, the shape variables come out with rank 1 (`usize[d]`, `usize[2]`).
- A statically known mismatch is still rejected (`same` with `i32[3]`/`i32[4]`, `g` with `i32[2,3]`).
- `sumlast` on `i32[2,3,4]` is typed `i32[4]` at the call site.
- The new `fold::sum_of_rows` input `[2,3,4]` really separates the last extent from axis 1, so the test would fail on the old binding.
- `examples/basics` covers every S4 item in the test plan: `sel([1])`, `sel([])` (checks the shape is [2,2]), `sumlast` 2x2x3, the five `f` rows, `e(7)` Ok, `p(7)` Err, `same` 3/4 Err.

Findings (most severe first):
1. [severity: bug, temporary until S5] /home/jordy/Documents/imp-lang/imp_lang/src/tp/analyse_tp.rs:76: the old `CTP` lets name clashes through, so `ATP` now panics on user input. `fn c(i32[n] a, i32[_:n] b)` and `fn c(i32[n:s] a, i32[s] b)` crash the compiler at `expect(...)`: `Clash(["n"])` / `Clash(["s"])`. Before S4 these compiled, though wrongly. The expect message admits it ("clashes from S5"), so this is acceptable only if S5 lands next. Otherwise, turn the `Err` into a diagnostic instead of a panic.
2. [severity: docs/process] The S4 Implementation log lists four deviations, and none of them has a matching answered question.
   - (1) Files outside the step's list: `tp.rs` (the ATP tests) and `type_infer.rs` (renumbered temporaries). For the same situation in S2, Q28 was asked.
   - (2) Prelude order differs from the Header changes example.
   - (3) A measure equal to an earlier number variable's definition is read from that variable, and common parts of two same-side boundaries are dropped. This is a code-generation choice beyond D6.
   - (4) TODO.md edits beyond the plan.
   All four look harmless and are correct. Record them as answered questions, or have the user confirm them.
3. [severity: nit] analyse_tp.rs, `//!` header:
   - The Header changes asked for a new Limitations entry ("checking occurrences are not in the prelude, because dispatch checks them"). It appears under Edge cases instead, and the Limitations section is gone. That is acceptable, but it differs from the plan.
   - The header's Requires says "every signature derives (CTP)". That is not true of `CTP` until S5 (see finding 1).
4. [severity: nit] analyse_tp.rs `length()`: when the two boundaries are on opposite sides (Front/Back), the length is computed as `index(end) - index(start)`. For `i32[n,d:s,m]` this gives `d = @subSxS(@subSxS(@dimA(a), 1), 1)` instead of `dim - 2`. The result is correct, and the optimiser will probably fold it; noted only for prelude readability.

Nothing else: the plan's files and "Done when" criteria are met, the TODO.md edits match the step, and the fold sub-item is kept as its own item.

### S5 2026-12-15

Verdict: pass (two small findings worth fixing, neither blocks S6)
Tests: `scripts/test.sh`: 504 unit tests passed, basics ok, cells ok. The stdlib compiles. Nothing failed.

S5 meets its Plan. Every listed test exists in `imp_lang/src/tp.rs` and `imp_lang/src/parse.rs`:
- `k` and `m` errors name `d1, d2` and `d`.
- `h`, `foo(i32[d:s] a, i32[e:t] b)`, `-> usize[o]` and `-> i32[_:_]` are accepted.
- `i32[]` is `i32`.
- Number/shape clashes are rejected in both orders and in `n:n`.
- There is a Q31 test for `i32[d:s, n:t, n]`.

`CTP` Limitations 1, 2 and 4 are dropped, and 3 is now an edge case. I checked these end to end through CGL and CGRS:
- Return-only variables (`-> i32[d:shp]`, `-> i32[o]`) and `-> i32[_:_]` lower to `_` / `_:_` and run through CGL and CGRS without errors.
- `fn f(usize n, i32[d:s] a) -> i32[n:s]` becomes `i32[_:s]`.

Findings (most severe first):
1. [design] `imp_lang/src/tp/validate_tp.rs:7-8` (Establishes) vs the edge case at :31: the header claims "no name is both a number and a shape" without limits, but clashes are only checked in parameter types (`derive`'s input). D10 also states the rule without limits. As a result `fn f(i32[d:s] a) -> i32[d:d] { a }` passes `TI` with the flat return type `i32[d:d]`: the `VarId` `d` is a `usize` scalar but is named as a shape. A caller `f(a)` with `a: i32[2,3]` gets `i32[_,_]`. The return-only form `fn h(i32[n] a) -> i32[d:d]` is accepted too. Old `CTP` also accepted the parameter-defined form, so this is not new, but S6's abstract evaluation and `satisfies` will see such a type. Fix: also run the clash check over the return types in `CTP`, which is cheap. If you keep it as is, narrow the Establishes wording and record the choice as a Question (see 2).
2. [docs] Implementation log S5, deviations (1)-(3): none of them has a matching answered question. The last question is Q32. Deviation (3), clashes only among parameters, narrows D10 and needs a question with the user's answer. Deviation (2) is covered by D10 ("a parameter may now also be a segment's rank"), so it is not really a deviation. Deviation (1), the extra files `parse.rs` and `tp.rs`, follows the S4 precedent and only needs a one-line note.
3. [nit] `imp_lang/src/tp/validate_tp.rs:93-115`: before S7, a parameter name used in a pattern (`fn f(usize d, i32[d:s, e:t] a)`) gets both the Q79 error and an ambiguous-split error naming `d`. That is acceptable until S8 replaces Q79. A test that pins the combined output would catch S7/S8 changes to it.

### F4 2026-12-15

Verdict: pass
Tests: scripts/test.sh: 508 unit tests passed, basics ok, cells ok. No failures.

F4 does what the Plan asks:
- **Item 1 (Q33):** `return_clashes` rejects both Q33 examples at the return type, and the tuple case is reported once. A clash that exists among the parameters alone is reported only at the parameter.
- **Header:** the `//!` Establishes and edge-case text in `validate_tp.rs` match the code.
- **Item 2:** both `expect` messages now read "CTP rejects underivable signatures".
- **Item 3:** the test for `fn f(usize d, i32[d:s, e:t] a)` pins both errors (the Q79 one and the ambiguous split).

I also ran some extra programs to CTP. `-> (i32[d], i32[_:d], i32[s:s])`, an underived parameter combined with a return-type clash, and `-> i32[_:n]` with `n` an extent are all rejected correctly.

Findings (most severe first):
1. [nit] doc/design/atp-segments.md, Implementation log F4: Deviation (1) has no matching answered question. The clash check skips parameter names in the return type. The behaviour is sound: a parameter cannot be both a scalar and a vector, so using it both ways always triggers a Q81 misuse error, and the signature is still rejected. Suggested fix: record it as an answered Q34, or note in the log that it is covered by Q81.
2. [nit] imp_lang/src/tp/validate_tp.rs:61: a `//!` header line is 118 characters, over the 100 limit. rustfmt does not wrap comments, so it has to be wrapped by hand. It is the sentence "counted, reported at the return type. The Q79 and Q81/Q82 checks walk the types by name. Errors are diagnostics: a".
3. [nit] imp_lang/src/tp.rs, `ctp_rejects_number_shape_clash_in_return_type`: the extra `fn c(i32[n:n] a) -> i32[n:n]` assertion runs again in each of the three parameterized cases. Also, `error_at` checks only the first diagnostic, so the test would not notice a second error that should not be there, such as a return-type report on top of the parameter one. Suggested fix: move that case into its own test and assert the whole `errors(..)` list.
4. [nit] Not new in F4, it comes from `derive` (F2): when one signature has both an underived parameter and a clash among the parameters, only the clash is reported. For example, `fn f(i32[d1:s1, d2:s2] a, i32[n] b, i32[_:n] c)` gives just the `n` error. A clash that only the return type completes is reported together with the ambiguous split, so the diagnostics are inconsistent. The signature is still rejected either way, so this is low priority. Either document it in the CTP edge cases or have `derive` return both errors.

The test programs are under /tmp/claude-1000/s/280899345032/scratchpad/ (a.imp to g.imp).

### S6 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 515 unit tests passed, 0 failed; basics ok; cells ok. `cargo build -p imp_lang` gives no warnings. No pre-existing failures.

I checked the Design examples by hand with `scripts/run.sh ... TI`. Each call below was resolved as it should be:
- `g(i32[n:shp,n])`: `i32[2,1]` goes to the UDF and `i32[_:_,2]` to the wrapper.
- `last(i32[_:_,n])` with `i32[_:_,4]`: a back extent on an argument of unknown rank is proven and goes to the UDF.
- `f(i32[5,n,n:shp])`: `[5,1,42]` goes to the UDF, `[5,_,42]` to the wrapper, and `[5,2,42]` and `i32[4,_:_]` give the compile error with the right failing test.
- `q(usize[k] v, i32[_:_,k:s,9] a)` with an AKS argument, and with a leading `_:_`: goes to the UDF, typed `usize[2]`.
- `sh(i32[d:s] a, i32[d:s] b)`: `(x,x)` with `x` AUD goes to the UDF, `(i32[m,_], i32[m,_])` to the wrapper, and `(i32[m,3], i32[m,3])` to the UDF.
- Rank 0: `e(scalar)` goes to the UDF, `p(i32[_:_])` to the wrapper, `p(i32[_>1:_])` to the UDF, and `p(scalar)` gives the compile error `dim(a) >= 1 (0 < 1)`.
- An anonymous bound with `k = 0` gives a correct false `RankGe`.

I found no semantic bugs. Each kind of false result is sound (constant mismatch, lower bounds, `EqualVec` lengths checked before axes). Equality through the origin of a read is only used for reads of the same caller `VarId`. `zip` in `equal_vec` cannot truncate, because known axes imply known lengths. The `failure().expect(..)` in `TypeInfer::call` holds, because `resolve` returns `None` only when every UDF has a test that is false.

Findings (most severe first):
1. [nit] doc/design/atp-segments.md (S6 log, deviation 4): the Plan says to split the D9 message into its own step if the diff grows past about 250 lines. The rules.rs diff alone is 814 lines and it was not split. The log gives a reason, but there is no answered question for this deviation. Deviation 2 (a front boundary at the argument's own `dim` is `Back(0)`) also has no question; it is an implementation detail and is documented in the rules.rs header. Deviation 1 (`Arg` deferred) agrees with Plan S9, so it needs no question. Suggested fix: record the decision not to split as a question, or accept it at the check stage.
2. [nit] The working tree also changes files outside S6 that are not in the S6 log: imp_lang/src/tp.rs (a test split in two), imp_lang/src/tp/validate_tp.rs (header reflowed), TODO.md (new item about clash plus ambiguous split). They look like follow-ups to the F4 check (Q34), but no log entry covers them. Suggested fix: add a one-line log note under F4 or a fix step.
3. [test] imp_lang/src/tc/rules.rs: no unit test pins a result that depends on `Num::min` (the lower bound of an unknown rank). One example: `p(i32[_>0:_])` called with `i32[_>1:_]` should go to the UDF, and that is proven only through the bound. I checked this by hand and it works, but a regression would only show up as a call going to the wrapper. Suggested fix: add a `resolve` test for it.
4. [nit] imp_lang/src/tc/rules.rs:1016-1023: `bind` calls `derive` on every call. Each call site does this once per UDF in `selectable`, again in `type_of_call`, and a third time on the error path. The Plan (D1) already defers caching. Listing it only so it gets a TODO.md entry if one is wanted.
5. [nit] imp_lang/src/tc/rules.rs:1017: the base-type check that `match_param` used to make is now only a `debug_assert`. That is fine because the family key includes the base signature, and the doc comment on `bind` says so. In a release build, though, a caller that broke this would match without any error.

During testing I ran `touch` on imp_lang/src/lib.rs (mtime only; content unchanged). Scratch programs are in /tmp/claude-1000/s/232448957511/scratchpad/{a,b,c,d}.imp.

### F5 2026-12-16

Verdict: pass
Tests: scripts/test.sh ran 516 unit tests with 0 failures, and basics and cells both pass. No failures, so none are pre-existing. `tc::rules::tests::rank_bound_is_proven_by_a_lower_bound` runs and passes.

F5 adds one test, `rank_bound_is_proven_by_a_lower_bound`, in /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs (about lines 2451-2470), and changes no production code. It meets "Done when". It does depend on `Num::min`:
- `derive` gives `p(i32[_>0:_] a)` the test `RankGe(a, 1)`. `Rules::number(Measure::Rank)` gives an argument of unknown rank `min = arg.min_rank()`.
- `at_least` proves the test only through `x.min >= q`.
- If `min_rank` were dropped, `call(0)` would resolve to the wrapper instead of the UDF, so the test would fail.
- The `i32[_:_]` call goes to the wrapper (Unknown) and the scalar call gets `None` (False), so the test covers all three truth values.

The implementation log entry for F5 matches the diff and lists no deviations, so no matching question was needed.

Findings:
1. [test, nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:2458: the caller's bound `_>1` (minimum rank 2) is strictly above the needed 1. If `at_least` had an off-by-one (`x.min > q` instead of `>=`), this test would still pass. Add a fourth parameter `i32[_>0:_] w` (minimum rank exactly 1) and assert that it also resolves to the UDF. Then the boundary is pinned too.

### S7 2026-12-16

Verdict: pass (with doc fixes)
Tests: scripts/test.sh gives 524 unit tests passed, basics ok, cells ok. No failures.

The S7 "Done when" criteria are met:
- `derive` has unit tests for `r` and `t`, which evaluate them on data. Every value test also checks that `Value`/`Elems` is read only after the argument's `RankEq`, including the case where the parameter comes last.
- The `ATP` prelude text for `t`, `r` and a vector length is covered.
- `iota(usize n) -> usize[n]` lowers with `n` in its return type.

I also checked by hand with scratch programs (not in the repo):
- `iota` goes through TI, CGL and CGRS. Its body is typed `usize[n]`, and a caller gets `usize[_]` (Q17 is deferred to S9 as planned).
- A wrong `-> usize[n]` that cannot be proven wrong is accepted, as Q12 says.
- Q81/Q82 misuse errors still fire.
- The AST validator already lets a parameter be a `pattern_vars` entry.
- The header derivations for `r` and `t` match what the fixpoint produces, by hand trace.

Findings (most severe first):
1. [docs] doc/design/atp-segments.md:984-996 (S7 log): none of the five deviations has a matching answered question; the last one is Q34. Two of them matter beyond bookkeeping:
   - (1) Rule 1 applies "in the pass that emits the rank test", not "from the start" as D7 says. It is equivalent only while every parameter has a fixed rank.
   - (5) A parameter in a body annotation now gets the "pattern variable in a body annotation" message instead of the "local" one. Users can see this change.
   Suggested fix: record Q35 to Q37 (rule-1 timing, Value/Elems chosen by use and not by declared rank, the annotation message) and mark them answered. Deviations (3) and (4) can share one line.
2. [design] imp_lang/src/common/derivation.rs:625-635 (`State::value`): `Value`/`Elems` follow the name's use, not the parameter's declared type. The "read after its rank test" guarantee also counts a `RankGe` as the rank test. So `foo(usize[n] n)`, `foo(usize[3] v, i32[v] a)` or `foo(usize[_:_] v, i32[_:v] a)` would read data that may be missing (for example `data[0]` of an empty vector, or data of the wrong rank).
   - This is safe today only because `CTP` rejects these signatures (Q79), and the S8 rules must keep exactly that set out.
   - Suggested fix: in S8, either have `derive` return an error when a value parameter is not a `usize` scalar or vector or is in its own pattern, or add a `CTP` test for each of the three shapes above. Also say in the derivation.rs header that `derive` relies on `CTP` for this.
3. [nit] imp_lang/src/tp/analyse_tp.rs (test `u` in tp.rs): the prelude computes `k = @selVxA([0], @shapeA(v))`, then rebuilds the same expression inside `m`'s index instead of reading `k`. The cause: `Elems(v)` as a number and `Extent(v, Front(0))` are different measures, so the "read an earlier number variable" rule misses it. This is harmless (the result is correct), but the prelude is redundant. Suggested fix: when looking up `numbers`, treat `Elems(p)` read as a number the same as `Extent(p, Front(0))`.
4. [nit] imp_lang/src/lower.rs:48-50: the Limitations line "Inherits ATP's prelude, including its known bugs (TODO.md)" is out of date. S4 removed those TODO items, and S7 edited this header. Drop the line.
5. [nit] imp_lang/src/ast/node/fundef.rs:102: the `pattern_vars` doc says "the variable defining each". That can now be the parameter itself (D7). Add "(a parameter, for a parameter named in the signature)". This file is outside S7's list, so it can wait for S10.

Pre-existing, not caused by S7: CGL panics on nested array literals ("non-scalar literal elements in CGL (S22)").

### F6 2026-12-16

Verdict: pass
Tests: scripts/test.sh: 524 unit tests passed, basics ok, cells ok. No failures, so nothing pre-existing to flag.

F6 meets its plan:
- **Design doc:** Q35, Q36 and Q37 are recorded as answered and match S7 deviations 1, 2 and 5. Deviations 3 and 4 share one line as Q38, which is what the plan asked for. The log's F6 "deviation" just says this, and it matches the plan rather than departing from it.
- **`analyse_tp.rs`:** `as_number` maps `Elems(p)` to `Extent(p, Front(0))`, on both sides of the lookup in `Prelude::num`. So in test `u`, `m`'s index reads `k` and there is no second `@selVxA`. Elems definitions are never pushed into `numbers`, because a shape parameter is skipped, so the normalisation cannot produce a false match. Rewriting the length as the first extent is sound only when `p` really is a vector. That is guaranteed today because `CTP` rejects all value occurrences (Q79), and from S8 because `CTP` and `derive` require a vector parameter (Q36).
- **Header:** the `//!` edge case about `u` matches the code.
- **`tp.rs`:** the `u` case pins both `let`s in full, so it would fail if `as_number` were removed (the index would become `@selVxA([0], @shapeA(v))`).
- **`lower.rs`:** the stale Limitations section is gone. The rest of the header still follows doc/conventions.md, since Limitations is an optional section there.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tp/analyse_tp.rs (`minus`, used by `Prelude::length`): it compares `Len.plus` structurally without `as_number`. So if one boundary holds `Elems(v)` and the other `Extent(v, Front(0))`, the lengths do not cancel, and the prelude computes a run-time subtraction instead of a constant. The result is still correct, only less tidy. I did not find a signature that produces this mix, and I could not try one because `CTP` rejects value occurrences until S8. Optional fix: normalise with `as_number` in `minus` too, or note it for S8.

### S8 2026-12-16

Verdict: changes needed
Tests: scripts/test.sh: 538 unit tests passed, basics ok, cells ok. No failures.

Findings (most severe first):
1. [bug] imp_lang/src/cg/llvm/dispatch.rs (`Shapes::compare`/`num` on a `Len`) and imp_lang/src/cg/codegen_ffi.rs (`len()`): a `Len` that sums a `Value` with axes or other measures wraps on overflow. Until now every term was a shape quantity, which memory bounds. A value occurrence puts arbitrary caller data into the sum. Reproducer:
   `fn w(usize n, i32[_:_, n:s, m] a) -> usize { m }`, called through the wrapper from `fn g(usize j, i32[_:_] x)`.
   - CGL emits `%7 = add i64 1, %0` followed by `icmp eq/uge dim, %7`. With `n = usize::MAX`, a scalar `x` passes the match.
   - The prelude then runs `@selVxA([n], @shapeA(a))`, an out-of-bounds read. That is UB without `--checks`, and `OutOfBounds` instead of `NoMatchingUdf` with checks.
   - CGRS emits `shp1.len() >= (1 + data0[0])`. A debug host panics on the overflow instead of returning `Err`; a release host wraps and calls the UDF.
   This breaks Q9 ("a mismatch is never undefined behaviour") and the Design's host `Err` promise. Fix: make `Len` evaluation saturating or checked in both back ends (LLVM `uadd.with.overflow` or `umin`; Rust `checked_add`, `None` meaning no match). Add JIT and CGRS tests with `usize::MAX`.
2. [docs] doc/design/atp-segments.md, S8 log, Deviations (1)-(4): none has an answered question (the Questions list ends at Q38).
   - (1) is the new `DeriveError::Value` API variant (D3 was edited to match).
   - (4) is a user-visible change: a parameter used as both number and shape now gets two errors, the misuse and the clash. Checked: `fn f(usize n, i32[n] a, i32[_:n] b)`.
   Fix: record them as answered questions, or have the user confirm them.
3. [design] imp_lang/src/tp/validate_tp.rs (`Err(DeriveError::Value(_)) => {}`): CTP stays silent on `derive`'s `Value` error and relies on `misused_params` plus the own-pattern walk flagging the same signatures. I checked the two rule sets by hand and they agree today (scalar `[]`, vector = one extent or one rank-1 segment, base `usize`, own pattern). Nothing enforces this, though. If they drift, CTP accepts the signature and ATP or `dispatch_plan` hits its `expect` panic. Fix: emit a fallback diagnostic in that arm when no misuse was reported for the function, or derive the CTP messages from `misfits`.
4. [nit] derivation.rs `misfits` / validate_tp.rs `misused_params`: `usize[0:_] n` (provably rank 0) and `usize[1:_] n` are rejected as "not a scalar". This is conservative and consistent with Q81. Mention it in the CTP `//!` edge cases or leave it as is.
5. [test] There is no end-to-end test of a value occurrence feeding a `Len` sum or a `Back` boundary, such as `i32[_:_, n:s, m]`. Such a test would have caught finding 1.

Everything else is in place:
- Every "Done when" item for S8 is met: the `basics` r/t rows, the CTP `foo(usize[n] n)` and f32-extent rejections, the three `derive` misfit tests, and `minus` with `as_number`, which is unit-tested and the log explains why it is not a prelude text test.
- The checks that each value is read after its rank test hold in `derive` and in both back ends.
- `Elems` is handled correctly at array positions, including empty vectors.
- The headers match the code.

Scratch files are in /tmp/claude-1000/s/829303330740/scratchpad/rv/: w.imp and k.imp (the overflow reproducers) and c.imp (CTP cases).

### F7 2026-12-16

Verdict: changes needed (one process/docs gap; the code itself looks correct)
Tests: scripts/test.sh: 541 unit tests passed, basics ok, cells ok. No failures.

The F7 code does what the plan asks:
- `CGL` `len` adds with `llvm.uadd.with.overflow` and on overflow jumps to `next`. `next` is passed through `compare`, `pos`, `num`, `vector` and `extent`.
- `CGRS` writes a sum as `checked_add(..)?` and wraps that condition in `(|| Some(..))() == Some(true)`. Operator precedence in `shp1.len() - 1usize.checked_add(data0[0])?` is right.
- `CTP` drops the clash error for a misused parameter (Q39) and has a fallback for `DeriveError::Value`.
- Treating overflow as "no match" is sound. Every `Len` holding a `Value` counts axes, so a sum above `usize::MAX` could never equal or be at most a real rank, and the plan puts the rank test before any read that depends on it.
- I checked by hand in `CTP`: `fn f(usize n, i32[n] a, i32[_:n] b) -> i32[_:n]` gives only misuse errors, `usize[n] n` gives only the own-pattern error, and `usize[d:q] v` / `usize[_>0:_] v` used as a shape give the "not a vector" misuse.

Findings (most severe first):
1. [docs] doc/design/atp-segments.md, Implementation log "F7": the log lists 4 deviations, but Questions stops at Q40, so none has an answered question. Earlier steps recorded the same kinds of deviation as questions (Q28/Q38 for files outside the list, Q40 for an untested path). The four are:
   - every `Len` sum is checked, not only those with a `Value`;
   - `cg/llvm.rs` changed outside the file list;
   - the `CTP` fallback is unreachable and untested;
   - the JIT test adds a second UDF to `w`.
   Fix: record them as Q41 or more (they can share one line) and get them answered.
2. [nit] imp_lang/src/cg/codegen_ffi.rs:~293: whether a condition needs the closure is decided by `cond.contains(".checked_add(")`, a search in the generated text. It works today, but breaks silently if `len`'s output changes. Fix: decide it from the tests' `Len`s (any `plus.len() + (axes>0) >= 2`), or have `test` return a flag.
3. [nit] imp_lang/src/tp/validate_tp.rs:65: a `//!` Implementation line is 113 characters after the edit; it was not rewrapped. imp_lang/src/cg/codegen_ffi.rs:66: the Implementation paragraph now has a stray short line ("variable. The tests become a short-circuit `&&`"). Fix: rewrap both.
4. [test] The plan asks for "JIT and `CGRS` tests with `usize::MAX`". `CGRS` is only checked as a string in `value_sum_is_checked`; `examples/basics` (`w(usize::MAX, [])` / `[5]` → `Err`) is what actually runs it. That is acceptable. A sum of two values (`fn q(usize n, usize k, i32[n:s, k:t] a)` with `n = usize::MAX`, `k = 2`, `a` of rank 1) would also cover the case where an unchecked sum wraps to a rank that *does* match. That is the bug the fix targets, and `w` with `1 + n` cannot hit it. Fix: add one `basics` call or JIT assertion of this form.

### F8 2026-12-16

Verdict: pass (one process gap to close)
Tests: scripts/test.sh: 542 unit tests passed, basics ok, cells ok. No failures.

The three F8 items are done. (2) `CGRS` now picks the closure from `Reads::sums`, which `len_reads` sets through `is_sum`, instead of searching the generated text. Every call path of `len` (rank, `LenGe`, extent axis, both segment boundaries, `vector`) goes through `len_reads`/`axis_reads`, and `is_sum` gives the same answer as `len`'s `checked_add` rendering in every case, so no `?` can appear outside a closure. (3) The `//!` headers of `tp/validate_tp.rs` and `cg/codegen_ffi.rs` are rewrapped and stay within 100 columns. The only longer lines are test assertion strings, and the ones in dispatch.rs were already there before this work. (4) The `q` JIT test and the `examples/basics` call would both fail if the sum were unchecked. I checked the generated `basics.rs`: the only test before the call is `shp2.len() == data0[0].checked_add(data1[0])?`. Unchecked, `usize::MAX + 2` wraps to 1, which passes, and the UDF would run and return 2, so `assert_aborts` and the `Err` assertion would fail. A debug host would panic instead.

Findings:
1. [docs] /home/jordy/Documents/imp-lang/doc/design/atp-segments.md (F8 log, deviation 1): the log has one deviation, that `q` has a single UDF because `SO` panics when it cannot order the two UDFs. No answered question covers it; the last one is Q41, for F7. Fix: add Q42 and get the user's answer.
2. [design] /home/jordy/Documents/imp-lang/imp_lang/src/tc/sort_overloads.rs:75: the deviation shows that value occurrences (S8) make a new, ordinary program crash the compiler. I reproduced it with `scripts/run.sh <file> SO`:
   `fn q(usize n, usize k, i32[n:s, k:t] a)` next to `fn q(usize n, usize k, i32[_:_] a)` panics with "No clear ordering ...". The fallback is plainly less precise; the two UDFs are not ambiguous. Before S8 the first signature was rejected as an ambiguous split, so this pair could not be written, and adding a fallback is how Q5 non-match semantics are meant to be used. The TODO.md items on `SO` (the panic on ambiguous instances, and value occurrences in precision) do not mention this case. Fix: add it to TODO.md as its own item (an `_:_` fallback against a value-occurrence instance panics), or have S9/S10 make `SO` treat `_:_` as less precise than any pattern.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:265-270, 294-298: `test_reads` now runs twice. The first pass over the whole family plan fills `read` and also sets `read.sums`, which is never used. The second pass per UDF recomputes all the reads but only uses `sums`. Simpler: keep only an `is_sum` scan per UDF, or note that the family-wide `sums` is unused.

### F9 2026-12-16

Verdict: pass
Tests: scripts/test.sh passes: 542 unit tests, basics ok, cells ok. No failures.

Both F9 items are done. I found no bugs.
- The new TODO.md item (Overloading and dispatch) is accurate. I reproduced the crash with the two `q` UDFs at phase SO: it panics at `tc/sort_overloads.rs:75` with "No clear ordering". The item points to Q42 and to the value-occurrence precision item above it.
- In `/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs`, `test_reads` now runs once per UDF. The family-wide `read` is the union of the shapes and data of all UDFs, and each UDF keeps its own `sums`, which decides whether its condition gets the closure. The generated `basics.rs` is unchanged. I compared byte for byte the build from before the last `codegen_ffi.rs` edit (11:42:48) with the one after it (11:43:34), and they match. A UDF without a sum in a family that has sums still gets no closure, which is correct.

Findings:
1. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:257-269, 385-393`: the family-wide `read` is a `Reads`, but its `sums` field is never set or read there; only the per-UDF `reads.sums` is used. This is the "unused family-wide sums" the Plan's second option said to drop. It's harmless, but the `Reads` doc ("and whether it has a `checked_add` sum") only holds for the per-UDF use. Suggested fix: say in the `read` comment that its `sums` is ignored, or keep only `shapes`/`data` for the family-wide union.
2. [nit] `codegen_ffi.rs:395` (`test_reads` `///` doc) mentions only shapes and data. It doesn't say that it also sets `read.sums`. Add "and sets `sums` when a `Len` is a sum".
3. [docs] Implementation log F9, deviation (1): the Plan offered two routes, an `is_sum` scan or dropping the family-wide `sums`. The implementer took a third, per-UDF `test_reads` unioned for the bindings, and there is no matching answered question. The change is within the step's intent and simpler than either option, so I'd accept it, but record it as a question or approve it explicitly so the log and Questions stay consistent.

### S9 2026-12-16

Verdict: changes needed
Tests: scripts/test.sh: 544 unit tests passed, basics ok, cells ok. No failures, including none from before this step.

Findings (most severe first):
1. [bug] imp_lang/src/tc/rules.rs:1204 (`Match::len`, the plain `l.axes + ...sum()`): S9 lets user constants reach `Len` sums. A large `usize` literal now overflows inside the compiler. Repro:
   `fn q(usize n, usize k, i32[n:s, k:t] a) -> usize { 1 }`
   `fn g(i32[1] a) -> usize { q(18446744073709551615, 2, a) }`
   `scripts/run.sh <file> TI` panics with "attempt to add with overflow" (backtrace goes through `Match::len`). In a build without overflow checks the sum wraps to 1. Then `RankEq(a, 1)` counts as proven, the call is dispatched straight to the UDF, and the prelude slices `usize::MAX` axes. That is the static version of the wrap F7/F8 fixed in the back ends, and Q9 says a mismatch is never UB.
   Fix: use checked addition in `len` (and anywhere else a `Value` constant is summed). On overflow, either treat the test as False, because no real rank can equal the sum, or give `Num { val: Any }`. Add a `TI` test for this `q` call that expects "no matching instance".
2. [design] doc/design/atp-segments.md (Questions): none of the three S9 deviations in the log has an answered question. The question list ends at Q42.
   - (1) `Arg` holds `value`/`elems` instead of D8's `def: Def`.
   - (2) A value may be the caller's own pattern variable, not only a constant or a literal. This goes beyond D8 ("a `usize` constant, or an array literal of them"). It does make `iota(m)` give `usize[m]` and lets a call be proven through a symbolic value.
   - (3) `Elems` read as a number now comes from the argument's type.
   Deviation 2 is a semantic extension and needs the user's approval. Add Q43 to Q45 (or one combined question).
3. [test] imp_lang/src/tc/type_infer.rs:942-955: deviation 2 is only tested for the result type (`iota(m)` gives `usize[m]`). Nothing tests that a call through a caller pattern variable resolves statically, e.g. `r(m, z)` with `z: i32[m]` going to `r@0`. Nothing tests that it stays on the wrapper when the extent is unrelated: I checked by hand that `r(m, y)` with `y: i32[_:_]` goes to the wrapper. Add both to `value_occurrence_of_a_constant_resolves_statically`.
4. [nit] The D9 message for an `Elems` length shows `shape(shp)[0]` (`shp == shape(a)[0..shape(shp)[0]]`), which is correct but hard to read. `len(shp)` or `k` would be clearer. This is in `Test::display` in common/derivation.rs, which predates S9.

Checked and fine:
- Rank 0 and empty arguments: `t([], x)` with `x: i32` gives `i32`, and `iota(0)` gives `usize[0]`.
- `t([m], z)` gives `i32[m]`. `t([m,2], y)` goes through the wrapper and is typed `i32[m,2]`, which is sound since the UDF runs only when it matches.
- `TI` is the only user of `resolve`/`type_of_call`, so no later phase re-resolves with less knowledge.
- `defs` is reset per fundef.
- The `//!` headers in rules.rs and type_infer.rs match the code.
- The plan's S9 tests are present and would fail if the feature broke.

### F10 2026-12-16

Verdict: pass
Tests: scripts/test.sh passes: 545 unit tests, basics ok, cells ok. No failures, pre-existing or new.

What I checked for F10:
- Finding 1 (overflow) is fixed. `Match::len` (/home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:1209) adds up the lower bounds with `checked_add` and returns `None` on overflow. `test` then makes `RankEq`, `RankGe` and `LenGe` False with the message "the sum overflows". This is sound: the real sum is at least its lower bound, so if the bound overflows, the sum does too. It also matches the F7 back-end rule that an overflowing sum never matches.
- `pos` turns an overflowing boundary into an unknown one rather than a false test. The log's argument for this holds: the argument's own rank test sums the same terms or more, so it is already False. `can_match` and `failure` therefore still report the rank test.
- No other value sums go unchecked. `Back` uses `checked_sub` and segment lengths are guarded with `i <= j`.
- Example programs I ran to TI:
  - `q(usize n, usize k, i32[n:s,k:t] a)` with an AUD `a: i32[_:_]` and `n = usize::MAX`: compile error with the "overflows" message. That fits Q13, since it is proven false.
  - `q(usize n, i32[n:s,_>0:t] a)` with `a: i32[1]`: the `LenGe` test is False, so a compile error.
  - `q(usize n, i32[_:_,n:s,m] a)` with an `_:_` fallback: dispatches statically to the fallback `q@1`. The overflowing Back boundary does not panic.
- Finding 3 (Q43) is covered. The extended `value_occurrence_of_a_constant_resolves_statically` (/home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:978-991) checks that `r(m, z)` with `z: i32[m]` resolves to `r@0`, and that `r(m, y)` with `y: i32[_:_]` goes to `r@wrapper` (two `r` instances, so the wrapper case really is tested). Both asserts would fail if symbolic values stopped being read.
- The new test `value_sum_that_overflows_does_not_match` covers the exact call the Plan names.
- Only `tc/rules.rs` and `tc/type_infer.rs` changed for F10, as planned. The log says "Deviations: none", which is consistent with the diff, so no new question was needed.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:37: when the new sentence was added to the `//!` header, the paragraph was not rewrapped, so line 37 ("in the back ends. `can_match` is ...") is clearly shorter than the lines around it. This is the same kind of stray short line that F8 fixed elsewhere. Rewrap the paragraph to 100 columns.

### Feature 2026-12-16

Verdict: pass. The code does what the Design promises; the findings below are about the docs, plus one minor design point.

Note: while I was reviewing, the working tree was committed as 206939e ("atp fix"). Earlier steps are in 4f7173c. I reviewed both, together with the current files.

Tests: `scripts/test.sh` gives 545 unit tests passed and 0 failed; basics ok, cells ok. `cargo run -p matmul` runs without the abort. I found no pre-existing failures.

I checked every "Expected results for the check stage" item. Each is covered by a test or by `examples/basics`:
- `sel([1], m)` and `sel([], m)`.
- `sumlast` on 2x2x3 (`fold::sum_of_rows`, and basics).
- The `f`, `r` and `t` tables as host calls.
- The `k` and `m` ambiguous-split messages (I also ran them through CTP).
- `same` aborting in the JIT and returning `Err` through the host.
- `bnd` with scalars.
- The `sel([0,1,0], m)` compile error naming `dim(arr) >= shape(idx)[0] (2 < 3)`.
- `e(7)` is `Ok` and `p(7)` is `Err`.

I also ran my own programs through ATP, TI, CGL and CGRS:
- A value occurrence that checks a rank defined earlier: `foo(i32[n:s] a, usize n)`.
- A value in a `Back` boundary: `baz(usize n, i32[_>0:_, n:s] a)`.
- An anonymous bound on an `Elems` shape: `qux(usize[k] v, i32[_>0:v] a)`.
- An AUD caller passing into a value position.
- `t([], y)`, which gives a scalar result.
- Q43 calls through a caller's pattern variable.

All of these give correct preludes and correct test order: every rank test comes before a data or extent read, and sums are checked for overflow in both back ends. None panicked.

Findings (most severe first):
1. [docs] doc/design/atp-segments.md, Implementation log: several deviations have no matching answered question. Ones that change behaviour:
   - S4 (3): the prelude reads a count from an earlier variable and cancels common boundary terms.
   - S6 (2): a `Front` boundary at the argument's own `dim` counts as its end, `Back(0)`.
   - S5 (2): new misuse messages for a parameter used as a return rank.
   - S3 (3): identical tests are dropped, not only guards.
   - Smaller ones: S3 (1, 4), F2 (1), S4 (1, 2, 4), S5 (1), S6 (1, 3, 4), F9 (1), and S10 (stale glossary entries corrected).
   Most are file-list or test choices. Fix: add one answered "accepted" question for the behavioural ones (S3-3, S4-3, S5-2, S6-2), and one batched question for the file-list and test choices.
2. [design] imp_lang/src/tc/rules.rs:1186 (`equal_vec`), :1288 (`axes`): static matching cannot prove `Elems` equal to a segment that is the same caller shape variable. So `g(usize[j] s, i32[j:s] b) { t(s, b) }` and `h(i32[2:q] b) { t(q, b) }` always go through the wrapper and pay the run-time check, and the result type is `usize[_:_]` or `usize[_,_]`. This is sound and follows from Q52 (no symbolic segments). But the Design's performance model says value occurrences only need AKV knowledge, and here knowing the shape symbolically is not enough. Fix: mention it under the TODO.md item on symbolic segment bindings.
3. [nit] imp_lang/src/common/derivation.rs:46,53: the header cites Q95 and Q96, which are ast-refactor questions, next to Q21 from atp-segments, without naming the doc. Write them as "ast-refactor Q95" and "ast-refactor Q96".
4. [nit] Files outside every step's file list have formatting-only (rustfmt) edits: stdlib/build.rs, imp_lang/src/cg/llvm/fundef.rs:318 and :1796ff, imp_lang/src/cg/llvm/test_jit.rs, and examples/basics/src/main.rs:49ff. They are harmless, but the log does not mention them.

Nothing else: the derivation, ATP, CTP, TI, CGL and CGRS changes add up to the Design and fit together.
