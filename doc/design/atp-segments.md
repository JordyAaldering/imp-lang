# atp-segments

**Stage:** design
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
type_pattern ::= base '[' axis (',' axis)* ']' | base           -- `base` alone is rank 0
axis         ::= extent | segment
extent       ::= NUM | ID | '_'
segment      ::= rank ':' (ID | '_')
rank         ::= NUM | (ID | '_') ('>' NUM)?
```

`_:_` is any number of axes (SaC `*`), `_>0:_` at least one (SaC `+`). `d:_` names only the
rank and `_:shp` only the shape. A bound `>k` is strict and may be written on any occurrence
of a rank variable; every bound written for a variable applies (Q11).

### Pattern variables and their values

- Rank variables and extent variables share one namespace of naturals (Q3). `o` in
  `sel(usize[o] idx, i32[o:oshp,i:ishp] arr)` is the extent of `idx` and the rank of
  `arr`'s first segment.
- A shape variable is always a vector of `usize`, of length equal to its segment's rank, also
  when that rank is 0 or 1.
- In the body, extent and rank variables have type `usize`, and a shape variable `s` of a
  segment `r:s` has type `usize[r]`.
- Argument names share the namespace too (Q7). A `usize` argument may appear as an extent or
  a rank; a `usize[k]` argument may appear as a shape. Its value is the variable's value. An
  argument may not occur in its own pattern (`foo(usize[n] n)` is rejected), and an argument
  of any other base type or rank may not appear in a pattern.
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
   `dim(a) - (sum of the ranks of the other axis patterns of a)`.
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
order stays as it is (TODO.md).

### Return patterns

Return patterns are static only (Q6). They may use argument-bound variables, return-only
variables, `_`, bounds, and argument values (`iota(usize n) -> usize[n]`). No run-time
check of the result is generated. `TC` compares the body's inferred result type with the
return pattern and gives a compile error when it proves they differ (Q12); otherwise callers
trust the pattern. An unproven wrong return pattern is a program bug with undefined behaviour
until run-time post-checks exist (TODO.md).

### Performance model

- A proven match costs nothing at run time.
- An unproven match costs a few integer comparisons per condition: ranks, extents, and for
  shape variables a comparison of `rank` extents. A value occurrence loads the argument's data
  (one scalar, or `k` elements for a shape argument).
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

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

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
