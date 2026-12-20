# foldfix

**Stage:** design
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

`foldfix(init, cond, update)` is a built-in construct for repeated computation: starting from
`init`, it applies `update` while `cond` holds and returns the first state for which `cond` is
false. `cond` and `update` are closures (or bare function names) as in `fold`. IMP has no loops,
and today iteration needs a recursive helper that carries the loop state as extra arguments
(see the Mandelbrot example in doc/foldfix.md). `foldfix` keeps the iteration in one place and
deliberately offers no other loop control. The state is one array or a flat tuple of arrays,
which needs the tuple closure parameters that closures.md (Q5) left to this design. The
user's motivating note is doc/foldfix.md.

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] Name: `foldfix` (doc/foldfix.md), `fixpoint` (closures.md), or something else? It
  is not a fold (no array is reduced, no associativity) and not a fixpoint in general.
  (asked in: design) → `while`. Claude's objection, noted: readers expect a `while cond { }`
  statement, and the name blocks such a statement later.
- Q2 [answered] How do `cond` and `update` receive a tuple state: one destructuring parameter
  `|(t, v)|`, one parameter per tuple element `|t, v|`, or one parameter `|s|` with
  projections `s.0`? (asked in: design) → Exactly one parameter: a name, or a flat tuple
  pattern `|(t, v)|`.
- Q3 [answered] Static type of the state when `update` changes the shape (for example halving a
  vector): require that `update` returns `init`'s type, or widen to the least general type
  that covers both (AKS → AKD → AUD, as SaC loops do)? (asked in: design) → `update` must
  return `init`'s type. No widening.
- Q4 [answered] Is `foldfix` always on the whole state (one scalar `bool` condition), with
  per-element iteration written as a tensor comprehension around it, or should an array
  condition mean per-element iteration? (asked in: design) → Whole state only; `cond` returns
  a scalar `bool`.
- Q5 [answered] May `cond` and `update` be bare function names, as in `fold`? (asked in: design)
  → Yes, as in `fold`: a bare `g` means `|s| g(s)`.
- Q6 [answered] Is the number of `cond` and `update` calls specified? (asked in: design) →
  Exactly specified: `cond` runs k+1 times and `update` k times, alternating, starting with
  `cond`.
- Q7 [answered] What happens when the loop never terminates? (asked in: design) → It hangs.
  Documented, with no iteration limit.
- Q8 [answered] `update`'s result is less precise than `init`'s type but may match at run time
  (`init` is `f64[2]`, `update` returns `f64[n]`). (asked in: design) → Compile error:
  `update` must provably return `init`'s type.
- Q9 [answered] What may a tuple pattern contain besides plain names? (asked in: design) →
  Per-element annotations (`|(usize t, f64[2] v)|`) and `_` to ignore an element.

## Design

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

### Overview

`while(init, cond, update)` is a built-in construct for repeated computation (Q1). Starting
from the **state** `init`, it evaluates `cond` on the state. If that gives `true`, it replaces
the state by `update(state)` and repeats. It returns the first state for which `cond` gives
`false`. As pseudocode (IMP has no mutable variables or loop statements):

```
state = init
while cond(state) { state = update(state) }
result = state
```

`while` keeps the iteration in one place. Today the same loop needs a recursive helper that
carries the state as extra arguments. Values that do not change between iterations are
captured by the closures and do not belong in the state. `while` has no `break`, no
`continue`, no mutable variables, and no other way to stop.

```imp
fn gcd(usize a, usize b) -> usize {
    let g, _ = while((a, b), |(_, b)| b != 0, |(a, b)| (b, a % b));
    g
}
// gcd(12, 18) == 6: (12, 18) → (18, 12) → (12, 6) → (6, 0)
```

### Syntax

```
while   ::= 'while' '(' expr ',' fun ',' fun ')'
fun     ::= closure | name | operator          (as for fold)
closure ::= '|' param '|' body                 (exactly one parameter)
param   ::= [type] name | '(' elem (',' elem)+ ')'
elem    ::= [type] name | '_'
```

- `while` is a built-in name, like `fold`. It cannot be redefined, and it blocks a future
  `while cond { }` statement (Q1, see Alternatives).
- `cond` and `update` take exactly one parameter (Q2). It is either a name, bound to the whole
  state, or a **tuple pattern** `(t, v)` with one element per tuple component. A tuple pattern
  is flat, because tuples are flat.
- An element may carry a type annotation, `|(usize t, f64[2] v)|` (Q9). It follows the
  closure annotation rules (closures Q3, Q9): a static assertion that the compiler proves or
  rejects, with only constants and wildcards in the type pattern. A whole-state parameter may
  be annotated as well (`|f64[2] v|`).
- An element `_` binds nothing (Q9). A name that starts with `_`, such as `_delta`, is an
  ordinary name.
- A bare function name or operator `g` means `|s| g(s)` (Q5), as in `fold`. For a tuple state
  that is a call with one tuple argument, which is a type error, because arguments are never
  tuples. So bare names are only useful with an array state.
- Tuple patterns exist only in `while` closures. A `fold` closure cannot use one, because a
  fold accumulator is never a tuple.

### State and typing

- The state is one array or a flat tuple of arrays. Its static type is exactly `init`'s
  static type, written `S` below, with no widening (Q3).
- `cond`'s parameter has type `S`, and its body must have type `bool` (rank 0) (Q4). An array
  of booleans is an error. It does not mean per-element iteration.
- `update`'s parameter has type `S`, and its body must provably have type `S` (Q3, Q8): the
  same base types, and shapes at least as precise as `S`'s. A result that is less precise
  (`f64[n]` where `S` is `f64[2]`) is a compile error, even if it would match at run time.
  There is no run-time shape check. A result that is more precise than `S` is accepted, and
  the next iteration sees it as `S`.
- A tuple pattern must have as many elements as `S` has components. A name parameter on a
  tuple state binds the whole tuple, which the body takes apart with `s.0` or
  `let a, b = s;`.
- The result has type `S`. A tuple result is used like any other tuple result:
  `let t, v = while(...);`, a projection `.0`, or returned from the function.
- Shape knowledge: an AKS `init` gives an AKS state for the whole loop. A state whose shape
  comes from pattern variables (`i32[n]`) keeps that shape for the whole loop. A loop that
  changes the shape (halving a vector, appending) cannot be written with `while`. Write it
  with recursion.

### Semantics

- Evaluation order is fixed (Q6): `cond(s0)`, `update(s0)`, `cond(s1)`, `update(s1)`, ...,
  `cond(sk)`, which is `false`, and the result is `sk`. `cond` runs exactly k+1 times and
  `update` exactly k times. If `cond(init)` is `false`, `update` never runs and the result
  is `init`. So a run-time abort in `cond` or `update` (division by zero, out-of-bounds
  selection) happens exactly when this sequence reaches it. This is unlike `fold`, where the
  number of calls is unspecified (closures Q12).
- `init` and every captured variable are evaluated once, before the first `cond`.
- If `cond` never gives `false`, the program does not terminate (Q7), as with unbounded
  recursion today. There is no iteration limit, and the host call does not return.
- `while` is an expression. It may appear in function bodies, `if` branches, tensor
  comprehension bodies, and closure bodies, including the closures of another `while`.
- Iterating per element is written as a tensor comprehension around a `while` on one element
  (Q4). The comprehension supplies the parallelism, and each element stops after its own
  number of iterations:

```imp
fn escape_times(f64[n,2] cs, usize depth) -> usize[n] {
    [escape_time_and_value(cs[iv], depth).0 : iv < [n]]
}
```

### Edge cases

- Rank-0 state: the common case (a counter, a scalar `f64`).
- Empty arrays in the state (`i32[0]`): nothing special. `cond` and `update` see them like any
  other value.
- A state with an unknown rank (`i32[*]` / AUD) is allowed. `update` must return a type that
  is at least as precise as that.
- Zero iterations: the result is `init` (see Semantics).

### Host interface

Unchanged. `while` is internal to a function body. A function that returns a `while` with a
tuple state returns a tuple, which the host already sees as a Rust tuple of `ImpArray`s.
Divergence shows up as a host call that never returns. No new `imp_core` support is needed.

### Performance model

`while` compiles to a loop, not to recursion, so the iteration count is not limited by stack
depth. Each iteration costs `cond` plus `update`. Closures are inlined, as for `fold`, with
no indirect calls. Captured values are computed once, outside the loop. Each iteration's
state is a fresh value. Whether `update` may reuse the old state's memory in place is left to
the planned reference counting. Until then an array state allocates once per iteration, and
the old one leaks (accepted, see TODO.md and the memory-leak note). The fixed call order (Q6)
rules out speculation, such as running `update` before `cond` is known. A loop is sequential
anyway, so we expect this to cost little.

### Examples

These assume the usual stdlib overloads (`+`, `<`, `!=`, `%`, `norm_sq`, scalar and
element-wise arithmetic on `f64[2]`).

```imp
// 1. Mandelbrot escape time (doc/foldfix.md), with init's type stated.
fn escape_time_and_value(f64[2] c, usize depth) -> (usize, f64[2]) {
    while(
        (0usize, c),
        |(t, v)| (t < depth) && (norm_sq(v) <= 4f64),
        |(t, v)| {
            let t = t + 1;
            let v = v * v + c;
            (t, v)
        }
    )
}
// escape_time_and_value([0., 0.], 10) == (10, [0., 0.])   cond holds until t == depth
// escape_time_and_value([2., 2.], 10) == (0, [2., 2.])    zero iterations: norm_sq = 8 > 4
// escape_time_and_value([1., 0.], 10) == (2, [5., 0.])    [1,0] → [2,0] → [5,0]

// 2. gcd, tuple state with an ignored element (from the Overview).
// gcd(12, 18) == 6, gcd(7, 0) == 7 (zero iterations)

// 3. Array state, shape preserved (i32[n] throughout).
fn double_until(i32[n] v, i32 limit) -> i32[n] {
    while(v, |v| sum(v) < limit, |v| v + v)
}
// double_until([1, 2, 3], 100) == [32, 64, 96]    sums 6, 12, 24, 48, 96, 192
// double_until([], 100) diverges: sum([]) == 0 < 100 forever (documented, Q7)

// 4. Convergence with extra state (the foldfix2 case from doc/foldfix.md). The delta needs
//    an initial value that makes cond true; 0.0 would stop before the first update.
fn shrink(f64 x0) -> f64 {
    let x, _ = while(
        (x0, 1f64),
        |(_, d)| d >= 0.01f64,
        |(x, _)| { let y = x / 10f64; (y, x - y) }
    );
    x
}
// shrink(100.) == 0.001 (approximately): deltas 90, 9, 0.9, 0.09, 0.009

// 5. Annotated tuple pattern, and a bare function name on an array state.
fn count_up(usize n) -> usize {
    let k, _ = while((0usize, n), |(usize k, usize m)| k < m, |(k, m)| (k + 1, m));
    k
}
// count_up(5) == 5
fn halve_while_big(f64[2] v) -> f64[2] {
    while(v, too_big, halve)       // too_big(f64[2]) -> bool, halve(f64[2]) -> f64[2]
}
```

### Errors

- `cond` or `update` with a parameter count other than one.
- A tuple pattern whose arity differs from the number of tuple components of `init`, or a
  tuple pattern on an array state.
- `cond`'s body is not provably `bool` (an array of booleans included).
- `update`'s body is not provably of `init`'s type: a different base type, a different or
  less precise shape (Q8), an array where a tuple is expected, or the reverse.
- An annotation that cannot be proved (closures Q9 rules).
- A bare name whose call `g(s)` has no matching instance, including any bare name on a tuple
  state.

### Alternatives considered

- **Recursion only** (status quo). It works, but the state becomes extra arguments of a helper
  function and the loop is hidden in a recursive call. It also depends on stack depth or tail
  calls for long iterations.
- **General loops with mutable variables**. Rejected: IMP has no mutable state, and the
  restricted form covers the motivating examples.
- **`foldfix2`** (`cond` compares the previous and the current state). Rejected: extra state in
  a tuple expresses it (example 4). The first-iteration problem does not go away, it moves into
  `init`: the extra component needs a starting value that makes `cond` true.
- **Widening the state type** (AKS → AKD → AUD, as SaC loops do) (Q3). Rejected for now. It
  would allow shape-changing loops but loses shape knowledge silently.
- **A run-time shape check on `update`'s result** (as `fold` does for cells) (Q8). Rejected:
  a less precise loop body is usually a missing stdlib overload, and a compile error points at
  it.
- **An array condition meaning per-element iteration** (Q4). Rejected: it is an implicit map
  that nothing else in IMP has, and it is unclear for tuple states. A tensor comprehension
  says the same thing explicitly.
- **Names** (Q1): `foldfix` suggests a fold, `fixpoint` fits only convergence loops, and
  `iterate` was Claude's suggestion. The user chose `while`. Claude's objection: readers expect a
  `while cond { body }` statement, and the name blocks one later.
- **Unspecified call count, as in `fold`** (Q6). Rejected: a loop is sequential, so fixing the
  order costs little, and it makes aborts predictable.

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
