# closures

**Stage:** refine
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

Closures (`|a, b| expr`) give higher-order constructs a function argument that can use
variables from the surrounding scope. Today only `fold` takes a function, written as a name
(`+`) or with the ad-hoc hole syntax `frt(p, q, _, _)` (doc/fold.md). The planned `fixpoint`
(doc/fixpoint.md) needs a condition and an update function that capture variables too, and
the hole syntax cannot express either. Closures replace the hole syntax with one general
notation. Background notes: doc/closure.md.

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] Are closures first-class values (let-bound, passed to UDFs, returned), or only
  allowed directly as the function argument of a built-in construct (`fold`, `fixpoint`)?
  (asked in: design) → Second-class: only directly as the function argument of a built-in
  construct. Always inlined; first-class (by lambda lifting) stays possible later.
- Q2 [answered] Does this design also cover `fixpoint`, or only closures plus `fold`, with
  `fixpoint` as its own design doc on top? (asked in: design) → Closures plus `fold` only.
  `fixpoint` gets its own design doc next.
- Q3 [answered] Closure parameter syntax: types inferred from the construct, optional
  annotations, and how tuple-valued parameters are written (`|(t, v)|`). (asked in: design)
  → Types inferred from the construct; an optional annotation `|i32 a, i32 b|` is a static
  assertion, like a body annotation. Tuple parameters: see Q5.
- Q4 [answered] What happens to the hole syntax `f(x, _, y, _)` and to bare names (`+`) as fold
  functions? (asked in: design) → Keep bare names as shorthand, drop the hole syntax.
- Q5 [answered] Tuple parameters (`|(t, v)|`): design them now, or leave them to the `fixpoint`
  design? Today tuples are not arguments and a fold cannot have a tuple accumulator.
  (asked in: design) → Defer to the `fixpoint` design. The syntax `|(a, b)|` is reserved.
- Q6 [answered] May a closure body be a block `{ let ...; e }`? A `{` after `|...|` clashes with
  a tensor comprehension `{ e | iv < n }`. (asked in: design) → Yes, a closure body may be a
  block. The tensor comprehension notation is being changed to `[a[iv] | iv < shp]`, which
  removes the clash. *Update (tensor-brackets):* the notation became `[a[iv] : iv < shp]`, so
  the clash is gone. That feature also removed the `|` token (`Bar`), so closures must add it
  back to the lexer.
- Q7 [answered] May a closure parameter, or a `let` inside a closure block, shadow an outer
  variable (`|(t, v)| { let t = t + 1; ... }` in the mandelbrot example)? doc/cond.md
  requires unique names inside branches. (asked in: design) → Allow shadowing.
- Q8 [answered] A closure invites left-fold thinking (`|acc, x| acc + x * x`), which `fold`'s
  semantics break. Is documenting it enough, or do we want a sequential left fold as a
  separate construct later? (asked in: design) → Document the pitfall now. A sequential left
  fold may come later as a separate construct.
- Q9 [answered] (design review, findings 2–3) May a parameter annotation use extent names
  (`|i32[n] a, i32[n] b|`), and is an annotation that cannot be proved (the accumulator type is
  generic, e.g. `|i32[_] a, ...|` with an `i32[d:shp]` neutral) an error or accepted?
  (asked in: design) → "Let's only allow wildcards for the type patterns for now." So no
  extent names (and no new pattern variables). An annotation follows the body annotation
  rule: what the compiler cannot prove is a compile error. Note from the user: the `_`
  wildcard will be removed later: an extent wildcard `i32[_]` becomes `i32[.]`, and a segment
  wildcard `i32[_:_]` becomes `i32[*]`.
- Q10 [answered] (design review, finding 6) Which operators may be used bare as a fold
  function, and can `||` be one? (asked in: design) → Any operator or function name is
  allowed bare. "`|` does not exist as a function, so we can distinguish `||` from `|`."
- Q11 [answered] (design review, finding 4) Wait for tensor-brackets, or use an interim parse
  rule for `{ ...; e | iv < n }` vs `{ ...; e }`? (asked in: design) → The tensor-brackets
  rewrite is done (`[a[iv] : iv < shp]`), so no interim rule is needed.
- Q12 [answered] (design review, finding 5) How often does a fold run its function, and is a
  run-time abort in a closure body (division by zero, out-of-bounds selection on a captured
  array) part of the semantics? Today's codegen runs a sequential loop `acc = f(acc, cell)`,
  once per cell (so never for an empty `arr`), but doc/fold.md leaves the order, and a future
  parallel fold would also call `f` on two partial results or on the neutral. Options:
  (a) the number of calls is unspecified, so whether such an abort happens is unspecified;
  (b) fix "exactly once per cell" now, which rules out some parallel schemes. (asked in:
  design) → (a).

## Design

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

### Overview

A **closure** is an anonymous function written at the place where a built-in construct
needs a function:

```imp
fold(neutral, |a, b| frt(p, q, a, b), ps)
```

Closures are **second-class** (Q1). A closure may appear only directly as the function
argument of a built-in construct: `fold` now, and `fixpoint` once it is designed. It cannot be
bound with `let`, passed to a UDF, returned, or stored in an array. Anywhere else it is a
compile error. So no closure value ever exists at run time: the compiler places the body
wherever the construct calls its function (inlining). This is the answer to the
"trampolines?" question in doc/closure.md: none are needed, because there is no function
pointer and no environment.

### Syntax

```
closure ::= '|' param (',' param)* '|' body
param   ::= [type] name
body    ::= expr | block
block   ::= '{' stmt* expr '}'
```

An expression body extends as far as an expression can; it ends at the `,` or `)` that ends
the construct's argument, because `,` is not an operator. `|a, b| a + b, x` is the closure
`|a, b| a + b` followed by the next argument `x`.

A block body works like an `if` branch: statements, then the result expression. The tensor
comprehension notation is now `[e : iv < n]` (Q6), so `{` after `|...|` always opens a
block. The lexer has no `|` token since that change, so closures add one back (`||` stays
`Or`).

- Parameter types are optional (Q3). Without one, the parameter's type comes from the
  construct. With one, as in `|i32 a, i32 b| a + b`, the annotation is a static assertion with
  the same rules as a body annotation (`let y: T = e;`): the compiler proves it or reports a
  compile error, and it never adds a run-time check. An annotation the compiler cannot prove
  (for example `|i32[_] a, i32[_] b|` when the accumulator is `i32[d:shp]`) is an error too.
  The parameter keeps the type that the construct gives it. The order is type then name, as in
  function signatures.
- For now an annotation's type pattern may only contain constants and wildcards (`i32`,
  `i32[_]`, `i32[_:_]`), with no extent names and no new pattern variables (Q9), as for body
  annotations. *Planned (user):* the `_` wildcard will be removed: an extent wildcard `i32[_]`
  becomes `i32[.]`, and a segment wildcard `i32[_:_]` becomes `i32[*]`.
- `||` stays the logical-or operator. A closure has at least one parameter, so `||` never
  starts a closure.
- `|` inside a closure that sits in a tensor comprehension body is not ambiguous: a
  comprehension no longer uses `|`, and the closure is always inside the parentheses of
  `fold(...)`.

### Captures

The body may use every variable in scope at the construct: function arguments, pattern
variables (`n`, `shp`), `let`-bound variables, the index vector of an enclosing partition, and
the parameters of an enclosing closure. Variables are immutable, so capturing a value and
capturing a reference to it cannot be told apart. The language does not say which one
happens, and the performance model (below) says that nothing is copied.

Shadowing is allowed (Q7). A parameter may have the name of an outer variable, and a `let` in
a closure block may rebind a parameter, an outer name, or a name bound earlier in the same
block (`let x = ..; let x = ..;`), as in function bodies. The new binding is visible only in
the rest of the closure body, and the outer variable is unchanged after the construct:

```imp
fn f(i32[n] a, i32 x) -> i32 {
    let s = fold(0i32, |x, y| {
        let x = x % 7;   // shadows parameter x, which shadows argument x
        (x + y % 7) % 7
    }, a);
    s + x                // the argument x
}
// f([3, 5], 100) == 101
```

A closure body may itself contain a construct with a closure. The inner closure captures the
outer closure's parameters like any other variable.

Tuple parameters `|(t, v)|` are reserved syntax, designed together with `fixpoint` (Q5).

### Fold

`fold(neutral, f, arr)` keeps its semantics (doc/fold.md, design/fold-array.md). `f` is now
either a closure with exactly two parameters or a bare function name (Q4):

- `fold(n, |a, b| e, arr)`: `e` combines two values `a` and `b`, each of the accumulator type
  `T[d:shp]` (the neutral's type). The body must have that type as well. A cell whose static
  type is less precise than the accumulator's is accepted (ast-refactor Q94); the shape check
  before the loop (fold-array Q4) guarantees at run time that it has the accumulator's shape.
- `fold(n, g, arr)`, where `g` is any function name or operator (Q10), is shorthand for
  `fold(n, |a, b| g(a, b), arr)`. An operator stands for its overload function
  (doc/overloading_expressions.md), so `+` means `add`. Overloads are resolved as for any
  call `g(a, b)`. This includes `||` and `&&`: `fold(false, ||, a)`. `||` is one token, and
  there is no `|` operator, so a bare `|` cannot occur and `|` always starts a closure.
- If `arr` has no cells (an empty frame), the result is the neutral.
- How often, and on which values, the fold calls `f` is unspecified (Q12). So whether a
  run-time abort in a closure body (division by zero, out-of-bounds selection on a captured
  array) happens is unspecified too, also for an empty frame.
- The hole syntax `g(x, _, y, _)` is removed. It is written `|a, b| g(x, a, y, b)`.

`f` must still be associative and commutative, with `neutral` as its identity, and the order of
calls is unspecified. A closure makes it easy to break this by accident, so the fold
documentation must show this pitfall (Q8). A sequential left fold may be added later as a
separate construct.

```imp
// Wrong: this is a left fold. fold may combine two partial sums with it. The compiler
// cannot detect this; the result is unspecified.
fold(0i32, |acc, x| acc + x * x, a)
// Right: square first, then sum.
fold(0i32, +, [a[iv] * a[iv] : iv < [n]])
```

### Examples

```imp
// Captures m. Associative and commutative with identity 0 for values in [0, m).
fn sum_mod(i32[n] a, i32 m) -> i32 {
    fold(0i32, |x, y| (x + y) % m, a)
}
// sum_mod([5, 7, 9], 10) == 1

// fold.md's convex hull helper, without the hole syntax.
fn farthest(f64[2] p, f64[2] q, f64[n,2] ps) -> f64[2] {
    fold(p, |u, v| frt(p, q, u, v), ps)
}
// With dist(p, q, u) the distance from u to the line through p and q:
// farthest([0., 0.], [1., 0.], [[0., 1.], [2., 3.], [5., -1.]]) == [2., 3.]

// Empty frame: the closure is never needed, the result is the neutral.
// sum_mod([], 10) == 0

// Equivalent spellings.
fn sum(i32[n] a) -> i32 { fold(0i32, +, a) }
fn sum2(i32[n] a) -> i32 { fold(0i32, |x, y| x + y, a) }
fn sum3(i32[n] a) -> i32 { fold(0i32, |i32 x, i32 y| x + y, a) }
// sum([1, 2, 3]) == sum2([1, 2, 3]) == sum3([1, 2, 3]) == 6
```

### Errors

- A closure anywhere other than the function argument of a built-in construct.
- A fold closure with a parameter count other than two.
- A parameter annotation that the compiler cannot prove (provably different, or not known
  to hold), or that contains an extent name (Q9).
- A bare name that is not a function or operator, such as a local variable
  (`fold(0, x, a)`).
- A body whose type is provably different from the accumulator type (as for named
  functions today).

### Host interface

Unchanged. Closures never cross the host boundary, because UDFs cannot take or return them.

### Performance model

A closure costs nothing beyond its body: no allocation, no indirect call, no copy of a
captured array. A captured array is one more use of a variable that already exists.

### Alternatives considered

- **First-class closures** (Q1). They need function types in type patterns, overloading,
  dispatch (which instance does a closure argument match?) and the host interface, plus a
  run-time closure representation (a function pointer and an environment, or trampolines).
  Rejected for now. If needed later, lambda lifting (each closure becomes a generated function
  that takes its captures as extra arguments, specialised per call site) still needs no
  trampolines, so this design does not block it.
- **Keeping the hole syntax** (Q4). Two notations for the same thing, and holes cannot
  express a body that is more than one call, or a tuple-valued state for `fixpoint`.
- **Closures only, no bare names** (Q4). `fold(0, |a, b| a + b, x)` is noisier than
  `fold(0, +, x)` for the most common case.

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

### Design review 2026-12-17

Verdict: revise. Findings: (1) comprehension syntax `|` vs `:`; (2) annotation rule differs
between Syntax and Errors; (3) extent names in annotations; (4) interim parse rule; (5) edge
cases: empty `arr`, number of calls and run-time aborts, less precise cells; (6) bare names:
which operators, `||`, a bare local variable; (7) end of an expression body, rebinding twice
in a block; (8) `farthest` expected result, "Wrong" example wording; (9) nested-closure capture
example.

Resolution: (1) already done by tensor-brackets. (2), (3) Q9. (4) Q11. (5) empty frame and
less precise cells added to Fold; number of calls and aborts decided in Q12 (unspecified). (6) Q10, plus an
Errors entry. (7) added to Syntax and Captures. (8) done. (9) skipped by the user.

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
