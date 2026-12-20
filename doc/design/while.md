# while

**Stage:** implement
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

`while(init, cond, update)` is a built-in construct for repeated computation: starting from
`init`, it applies `update` while `cond` holds and returns the first state for which `cond` is
false. `cond` and `update` are closures (or bare function names) as in `fold`. IMP has no loops,
and today iteration needs a recursive helper that carries the loop state as extra arguments
(see the Mandelbrot example in doc/while.md). `while` keeps the iteration in one place and
deliberately offers no other loop control. The state is one array or a flat tuple of arrays,
which needs the tuple closure parameters that closures.md (Q5) left to this design. The
user's motivating note is doc/while.md (formerly doc/foldfix.md). The feature was called foldfix; this doc
was renamed to `while.md` when the construct became `while` (Q1, Q12).

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] Name: `foldfix` (doc/while.md), `fixpoint` (closures.md), or something else? It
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
  → Yes, as in `fold`: a bare `g` means `|s| g(s)`. *Narrowed by Q17:* function names only,
  no operators.
- Q6 [answered] Is the number of `cond` and `update` calls specified? (asked in: design) →
  Exactly specified: `cond` runs k+1 times and `update` k times, alternating, starting with
  `cond`. *Narrowed by Q10:* this fixes the result, not whether an abort happens.
- Q7 [answered] What happens when the loop never terminates? (asked in: design) → It hangs.
  Documented, with no iteration limit.
- Q8 [answered] `update`'s result is less precise than `init`'s type but may match at run time
  (`init` is `f64[2]`, `update` returns `f64[n]`). (asked in: design) → Compile error:
  `update` must provably return `init`'s type.
- Q9 [answered] What may a tuple pattern contain besides plain names? (asked in: design) →
  Per-element annotations (`|(usize t, f64[2] v)|`) and `_` to ignore an element.
- Q10 [answered] (design review, finding 2) Must optimisations preserve the exact abort
  behaviour of Q6? (asked in: design) → No, as in `fold`: the result is exact when nothing
  aborts, but whether an abort in `cond` or `update` happens is unspecified. This narrows Q6.
- Q11 [answered] (design review, finding 4) May a whole-state parameter carry a tuple type
  annotation `|(usize, f64[2]) s|`? (asked in: design) → No.
- Q12 [answered] (design review, finding 9) Rename the feature doc? (asked in: design) →
  Renamed to `doc/design/while.md`. The user renamed the note to doc/while.md.
- Q13 [answered] (design review, finding 3) Does `_` in a `let` destructuring bind nothing?
  (asked in: design) → Yes. Also: "`let a, b = foo()` should not be allowed. Parentheses should
  be required: `let (a, b) = foo()`, like in Rust." So `let` uses the same tuple pattern as
  closures.
- Q14 [answered] May an element of a `let` tuple pattern carry an annotation? Closure patterns
  write `usize t`, body annotations write `let y: T = e;`. (asked in: design) → Yes, in closure
  order (`let (usize t, v) = e;`). Also: "`let y: T = e` should be changed to `let T y = e`, to
  remain consistent." Base types are keyword tokens, so a type after `let` needs one token of
  lookahead.
- Q15 [answered] (second design review, finding 1) May speculative execution of `cond` or
  `update` (allowed by Q10) fail to terminate? (asked in: design) → No: speculation may
  introduce aborts but never non-termination. Code that may diverge is not speculated.
- Q16 [answered] (second design review, finding 4) Where may `_` appear? (asked in: design) →
  Anywhere a name is bound: `|_| e`, `|(_, _)|`, `let _ = e;`, `let (_, b) = e;`.
- Q17 [answered] (second design review, finding 5) Which operators may be bare `cond` or
  `update` names? (asked in: design) → None: function names only. Write `|x| -x`.
- Q18 [answered] The Design said inferred extents are symbolic (`a ++ b` gives `i32[n+m]`), but
  an extent is only a constant, a pattern variable, or `_`, so `a ++ a` is `i32[_]` (stdlib
  `cat` returns `usize[o]`, `o` return-only). Fix the Design in place, or send it back?
  (asked in: refine) → Fix in place: `S` fixes the constants and pattern variables it shows,
  anything else is `_`. The second `a ++ a` example is now accepted.
- Q19 [answered] How does the flat form carry a tuple pattern's arity check (projections lose
  it: too few elements pass silently)? An arity annotation proven by `TI`, or a new
  `Stmt::Destructure`? (asked in: refine) → Arity annotation.
- Q20 [answered] May `DCR` remove a `while` whose result is unused, so that a dead diverging
  `while` no longer hangs (Q7)? (asked in: refine) → Yes, like any dead expression. A sentence
  is added to Semantics.
- Q21 [answered] (plan review, finding 1) Does `_` also bind nothing in fundef parameters and
  comprehension index names, and what is `_` used as a value? (asked in: refine) → It binds
  nothing there too, as Q16 says. Using `_` as a value is an error.
- Q22 [answered] (S2 check, findings 1-3) May a fundef parameter be `_`, and is the type on a
  `_` tuple pattern element (`let (u32 _, b) = e;`) checked? (asked in: implement) → `_` is
  not allowed as a fundef parameter (overrides Q21 for fundefs; closure parameters keep `_`).
  A type on `_` is still checked statically when possible, as for `let T _ = e;`.
- Q23 [answered] (S2 check, finding 6) A typed binder's span now covers the type and the name
  (it was the name only), so one `parse_binder` serves `let` and closures. (asked in: implement)
  → Accepted as a deviation of S2 (closure parameters already did this).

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
    let (g, _) = while((a, b), |(_, b)| b != 0, |(a, b)| (b, a % b));
    g
}
// gcd(12, 18) == 6: (12, 18) → (18, 12) → (12, 6) → (6, 0)
```

### Syntax

```
while   ::= 'while' '(' expr ',' fun ',' fun ')'
fun       ::= closure | name                  (a function name, no operators: Q17)
closure   ::= '|' param '|' body              (exactly one parameter)
param     ::= binder | tuple_pat
tuple_pat ::= '(' binder (',' binder)+ ')'    (two or more elements)
binder    ::= [type] (name | '_')          (Plan review, finding 1)
let       ::= 'let' (binder | tuple_pat) '=' expr ';'
```

- `while` is a keyword, like `fold`. It cannot be used as a name, and it blocks a future
  `while cond { }` statement (Q1, see Alternatives).
- `cond` and `update` take exactly one parameter (Q2). It is either a name, bound to the whole
  state, or a **tuple pattern** `(t, v)` with one element per tuple component. A tuple pattern
  is flat, because tuples are flat.
- An element may carry a type annotation, `|(usize t, f64[2] v)|` (Q9). It follows the
  closure annotation rules (closures Q3, Q9): a static assertion that the compiler proves or
  rejects, with only constants and wildcards in the type pattern. A whole-state name
  parameter may carry an array annotation (`|f64[2] v|`), but not a tuple type
  (`|(usize, f64[2]) s|` is an error, Q11): annotate the elements of a tuple pattern instead.
  So `(` after `|` always starts a tuple pattern.
- `(t)` with one element is not a tuple pattern and not a grouping: it is a parse error.
- Names in one tuple pattern must differ; `|(x, x)|` is an error at the second `x`, as for
  closure and fundef parameters (closures Q17). `_` may occur more than once.
- `_` binds nothing, and it may stand wherever a name is bound (Q9, Q16): a tuple pattern
  element, a whole closure parameter (`|_| e`), and a `let` (`let _ = e;`, which is dead
  code since IMP is pure). A name that starts with `_`, such as `_delta`, is an ordinary name.
- A bare function name `g` means `|s| g(s)` (Q5). Unlike in `fold`, operators may not be bare
  (Q17), because with one operand `-` could mean negation or subtraction. Write `|x| -x`.
  For a tuple state
  that is a call with one tuple argument, which is a type error, because arguments are never
  tuples. So bare names are only useful with an array state.
- Tuple patterns are also the only way to destructure a tuple in a `let` (Q13):
  `let (a, b) = e;` replaces today's `let a, b = e;`, which becomes a parse error.
  `let (a, _) = e;` binds only `a`, and an element may be annotated as in closures:
  `let (usize t, _) = e;` (Q14).
- Body annotations change order to match (Q14): `let T y = e;` replaces `let y: T = e;`,
  which becomes a parse error. The rules of a body annotation are unchanged. Type, then name,
  is now the order everywhere: fundef parameters, closure parameters, tuple pattern elements,
  and `let`. This reverses the annotation order of ast-refactor Q74, but keeps Q74's goal:
  no backtracking and no look-ahead scan. Today every base type is a keyword, so the token
  after `let` decides. Once generics add type names (`T`), `let T y` against `let y` needs
  two tokens (`ident ident` against `ident =`), which is still a fixed look-ahead.

#### Migration of `let`

Both `let` changes (Q13, Q14) break existing text that refine must update: the parser and
its tests (`scp/parser.rs`), the tests in `lower.rs`, `tp/`, and `ast/show.rs` (the printer
must print the new forms), TODO.md, doc/cond.md, doc/design/closures.md and
doc/design/tensor-brackets.md (finished designs: update their examples or add a note), and
the glossary. No `.imp` source in `examples/` or `stdlib/` uses either old form.
  A plain `let t = e;` still binds the whole tuple, taken apart with `t.0`.
- A `fold` closure cannot use a tuple pattern, because a fold accumulator is never a tuple.

### State and typing

- The state is one array or a flat tuple of arrays. Its static type is exactly `init`'s
  static type, written `S` below, with no widening (Q3).
- `cond`'s parameter has type `S`, and its body must have type `bool` (rank 0) (Q4). An array
  of booleans is an error. It does not mean per-element iteration.
- `update`'s parameter has type `S`, and its body must provably have type `S` (Q3, Q8): the
  same base types, and the same shapes, where every constant and every pattern variable
  (`n`, `d`, `shp`) that `S` shows is fixed (Q18). Types name no other symbolic extents: an
  extent that inference cannot express as a constant or a pattern variable is `_` (`a ++ b`
  with `i32[n] a, i32[m] b` is `i32[_]`, not `i32[n+m]`). The result may be more precise
  than `S` only where `S` has a wildcard; the next iteration then sees it as `S`. Anything else is a compile error,
  even if it would match at run time. There is no run-time shape check. With
  `fn f(i32[n] a, i32[_] b)`:

```imp
while(a, c, |x| x + x)     // ok: i32[n] + i32[n] gives i32[n]
while(a, c, |x| [1, 2])    // error: i32[2] is not provably i32[n], n may be 3
while(b, c, |x| [1, 2])    // ok: S is i32[_], and i32[2] refines the wildcard
while(a, c, |x| b)         // error: i32[_] is less precise than i32[n]
while(a ++ a, c, |x| x + x)  // ok: S is i32[_] (Q18)
while(a ++ a, c, |x| a)      // ok: S is i32[_], and i32[n] refines the wildcard
```

- `init`'s static type, literal suffixes included, fixes `S`. An unsuffixed integer literal
  is `usize`, so `(0, c)` and `(0usize, c)` give the same `S`. `(0i32, c)` in the Mandelbrot
  example is a compile error at `t < depth` (`i32` against `usize`).
- A tuple pattern must have as many elements as `S` has components. A name parameter on a
  tuple state binds the whole tuple, which the body takes apart with `s.0` or
  `let (a, b) = s;`.
- The result has type `S`. A tuple result is used like any other tuple result:
  `let (t, v) = while(...);`, a projection `.0`, or returned from the function.
- Shape knowledge: an AKS `init` gives an AKS state for the whole loop. A state whose shape
  comes from pattern variables (`i32[n]`) keeps that shape for the whole loop. A loop that
  changes the shape (halving a vector, appending) cannot be written with `while`. Write it
  with recursion.

### Semantics

- Evaluation order is fixed (Q6): `cond(s0)`, `update(s0)`, `cond(s1)`, `update(s1)`, ...,
  `cond(sk)`, which is `false`, and the result is `sk`. If `cond(init)` is `false`, `update`
  never runs and the result is `init`. This sequence defines the result.
- Aborts are unspecified, as in `fold` (Q10, closures Q12). When no abort happens, the result
  is exactly as above. Whether a run-time abort in `cond` or `update` (division by zero,
  out-of-bounds selection) happens is unspecified. It may happen although the sequence never
  reaches that expression, and it may not happen although the sequence does. This lets the
  compiler hoist work out of the loop, remove dead state components, and run the
  per-element pattern below with masked SIMD lanes.
- Speculation never introduces non-termination (Q15). An abort may appear or disappear, but
  a program whose sequence terminates always terminates. So code that may diverge (a nested
  `while`, a recursive call) is never run speculatively, such as in a masked lane or hoisted
  out of `update`.
- If `cond` never gives `false`, the program does not terminate (Q7), as with unbounded
  recursion today. There is no iteration limit, and the host call does not return. The
  compiler never evaluates a `while` at compile time (for example in constant folding), so
  a diverging `while` with constant arguments cannot hang the compiler.
- A `while` whose result is never used may be removed, like any other dead expression
  (Q20). A program whose only diverging `while` is dead may therefore terminate. Q15 forbids
  adding non-termination, not removing it.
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
the old one leaks (accepted, see TODO.md and the memory-leak note). Because aborts are
unspecified (Q10), the compiler may hoist loop-invariant work, remove dead state components,
and vectorise the per-element pattern `[while(...) : iv < shp]` with masked lanes, where an
element that has stopped keeps running `update` on a discarded value.

### Examples

These assume the usual stdlib overloads (`+`, `<`, `!=`, `%`, `norm_sq`, scalar and
element-wise arithmetic on `f64[2]`). The calls with expected results are host calls: their
arguments are host arrays of the parameter types (`[1, 2, 3]` for `i32[n]` is an `i32`
array), not IMP literals.

```imp
// 1. Mandelbrot escape time (doc/while.md), with init's type stated. `v * v` is
//    element-wise here, not complex squaring; the expected results are for element-wise.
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
// double_until([1, 2, 3], 100i32) == [32, 64, 96]    sums 6, 12, 24, 48, 96, 192
// double_until([], 100i32) diverges: sum([]) == 0 < 100 forever (Q7). Do not run it.

// 4. Convergence with extra state (the foldfix2 case from doc/while.md). The delta needs
//    an initial value that makes cond true; 0.0 would stop before the first update.
fn shrink(f64 x0) -> f64 {
    let (x, _) = while(
        (x0, 1f64),
        |(_, d)| d >= 0.01f64,
        |(x, _)| { let y = x / 10f64; (y, x - y) }
    );
    x
}
// shrink(100.) == 0.001 (approximately): deltas 90, 9, 0.9, 0.09, 0.009

// 5. Annotated tuple pattern, and a bare function name on an array state.
fn count_up(usize n) -> usize {
    let (k, _) = while((0usize, n), |(usize k, usize m)| k < m, |(k, m)| (k + 1, m));
    k
}
// count_up(5) == 5
fn too_big(f64[2] v) -> bool { norm_sq(v) > 1f64 }
fn halve(f64[2] v) -> f64[2] { v / 2f64 }
fn halve_while_big(f64[2] v) -> f64[2] {
    while(v, too_big, halve)
}
// halve_while_big([4., 0.]) == [1., 0.]     norm_sq 16, 4, 1
// halve_while_big([0.5, 0.5]) == [0.5, 0.5] zero iterations
```

### Errors

- `while` with a number of arguments other than three.
- `while` used as a bare function name (`fold(n, while, a)`), or as the name of a variable,
  parameter, or function (it is a keyword).
- A bare operator as `cond` or `update` (Q17).
- `cond` or `update` with a parameter count other than one.
- A one-element pattern `(t)`, a duplicate name in a tuple pattern (`|(x, x)|`,
  `let (x, x) = e;`), or a tuple type on a name parameter (Q11).
- `let a, b = e;` without parentheses (Q13), and `let y: T = e;` (Q14).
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
- **Exact abort behaviour** (Q6 before Q10). Rejected in review: it forbids hoisting code
  that can abort, removing dead state, and masked SIMD for the per-element pattern, which is
  where vectorisation matters.
- **Keeping `let a, b = e;`** next to `let (a, b) = e;` (Q13). Rejected: two spellings, and
  the parenthesised one is the same tuple pattern as in closures.
- **Unary operators as bare names** (Q17). Rejected: `-` with one operand is ambiguous
  between negation and subtraction, and a closure `|x| -x` is short.
- **Speculation that may diverge** (Q15). Rejected: a terminating program could hang once
  optimised.
- **Keeping `let y: T = e;`** (Q14), as ast-refactor Q74 chose. Rejected: a `let` tuple
  pattern would then use a different annotation order from a closure tuple pattern. One
  order everywhere is simpler, and Q74's no-backtracking goal still holds (see Syntax).

## Plan

<!-- Stage: refine. Compiler-level: AST node and invariant changes, new or changed phases (position in
     the pipeline, input and output invariants), which visit_*/rebuild_* methods change, drafts of
     the `//!` headers, test plan, and implementation steps small enough to review one by one.
     Every step compiles and passes tests on its own. Format each step as "- " followed by:

### Steps

  [ ] S1: <title>. Files: <paths>. Done when: <observable result>.
-->

### Decisions

- **D1. Flat form: a new `While<I>` node** `{ init: VarId, cond: Closure<I>, update: Closure<I> }`,
  in `ast/node/while_.rs` (`let_.rs` precedent for a Rust keyword), with `ParseWhile { init:
  Box<ParseExpr>, cond: ParseClosure, update: ParseClosure }` in the same file. It mirrors
  `Fold`: two child `Closure`s, no new `Inv` slot (the state type is `init`'s type, which
  `VarInfo::ty` already holds), no new associated type. Walk order: use `init`, then `cond`,
  then `update`, each through `visit_closure`. `blocks()` returns both bodies. The validator
  checks that each closure has exactly one parameter. Reason: `fold` already proves this
  shape works in every traversal, in `DR` and in `CGL`.
- **D2. Tuple patterns exist only in the parse form.** New `ast/node/pattern.rs`:
  `ParseBinder { name: Symbol, ty: Option<ParseType>, span }` (`_` stays the identifier `_`,
  see D3) and
  `enum ParsePattern { Binder(ParseBinder), Tuple { elems: Vec<ParseBinder>, span } }`.
  `ParseLet` becomes `{ pat: ParsePattern, rhs, span }` (its `ty` moves into the binder), and
  `ParseClosure::params` becomes `Vec<ParsePattern>`, replacing `ParseClosureParam`. `LOWER`
  expands a pattern. The parser no longer does this (today it expands `let a, b`, Q76), because
  the arity check needs the pattern in one piece. The flat form keeps "one `Let` defines one
  variable". Reason: no new flat-form concept, and every later phase stays unchanged.
- **D3. LOWER expands a pattern through one function**, `bind_pattern(pat, value, out)`,
  used by `let` and by closure parameters:
  - A binder with a name binds it to `value`, plus a type annotation if it has one. `_` binds
    nothing.
  - A tuple pattern of k elements records `TupleArity(k)` on `value` (D4). Each named element
    `i` becomes `x = Proj(value, i)` with the element's span and its annotation. A `_` element
    emits nothing.
  - Closure parameter: a binder with a name is the parameter itself (`ClosureParam`, as today).
    `|_|` is a fresh `ClosureParam` with no name. A tuple pattern is a fresh unnamed
    `ClosureParam` `p`, whose `Proj`s start the closure's body.
  - `let _ = e;` lowers `e` and binds nothing (`DCR` removes it). `let (a, b) = x;`, with a
    name on the right, puts the arity annotation on `x`'s variable.
  - Duplicate names in one tuple pattern are reported at the second occurrence: "duplicate
    name `x` in a tuple pattern". `_` may repeat.
  - `_` binds nothing anywhere a name is bound (Q16, Q21): one rule in `LOWER`, not in the
    parse form. `bind` ignores the name `_`, and the variable keeps no name. This covers
    `let`, closure parameters, tuple pattern elements, comprehension index
    names (`[e : _ < n]`, `[i, _] < shp`). The duplicate-parameter check
    skips `_` in closures. A use of `_` as a value (`_ + 1`, `debug_print(_)`) is an error: "`_` binds
    nothing and cannot be used". `_` in a type pattern is still the wildcard (the parser's
    `pattern_var`), so `CTP`/`ATP` are unaffected. A fundef parameter may not be `_` (Q22):
    "`_` is not allowed as a function parameter", at the parameter. A tuple element `_` with
    a type keeps its `Proj` and annotation, so `TI` checks it (`DCR` removes the `Proj`).
- **D4. Arity check: an annotation (Q19).** `ast/inv.rs`: `Annotation { var, kind:
  AnnotationKind, span }` with `enum AnnotationKind { Type(Type<Never>), TupleArity(usize) }`.
  `TI` proves `TupleArity(k)` together with the type annotations, after the body: "the tuple
  pattern has k elements, but the value has m components", or "...but the value is not a
  tuple". To keep one diagnostic per mistake, `TI` builds a `VarMap<Option<usize>>` of arity
  annotations at the start of each fundef. A `Proj` whose tuple variable has an arity
  annotation that its type does not satisfy is `Err(FromErrorOperand)` (silent). `TI`'s
  debug assertion ("`Error` without a diagnostic") moves after the annotation check, since
  that check now produces the diagnostic for such `Error`s. If a variable has several arity
  annotations (`let (a, b) = x; let (c, d, e) = x;`), the map keeps the first one that fails,
  or else any one. `Typed::Annotations` stays `()`. `Fundef::show` prints the annotation as
  `// annotation: t: tuple of 2`. `ast/validate.rs` reads only `var` and is unchanged apart
  from the field rename.
- **D5. Parser (`SCP`).**
  - `Token::While` keyword. `parse_while` follows `parse_fold`: exactly three arguments.
    A missing or extra argument gives "`while` takes three arguments: `while(init, cond,
    update)`".
  - `parse_while_fun`: a closure with exactly one parameter, or an identifier `g`, which
    becomes `|__scpN| g(__scpN)`. An operator or a primitive gives "a `while` function must
    be a closure or a function name: write `|x| -x`" (Q17).
  - `parse_closure` accepts `|(`: a tuple pattern of two or more binders. `(t)` gives "a tuple
    pattern needs at least two elements". `parse_fold_fun` rejects a tuple pattern: "a fold
    closure parameter cannot be a tuple pattern".
  - A binder is `[type] name`, where the name may be `_`. `i32 _` is allowed, because a
    fundef parameter always has a type (Plan review, finding 1; the Design's grammar is
    updated).
  - `let` is followed by `(` (a tuple pattern) or a binder, then `=`. Migration errors:
    `let a, b = e;` gives "write `let (a, b) = e;`: a tuple pattern needs parentheses", and
    `let y: T = e;` gives "write `let T y = e;`: the type comes before the name".
  - `ParsePrinter` prints the new forms: `let (a, _) = e;`, `let usize t = e;`,
    `|(t, v)| e`.
- **D6. `TI` types `While` itself, like `Fold`** (`visit_closure_mut` already does nothing).
  `S` = `ty(init)`. If `init` failed, both parameters are `Error`, both bodies are walked once,
  and the result is `FromErrorOperand`. Otherwise:
  - Both parameters get `S`.
  - `cond`'s body is walked, and its result must satisfy `bool` with rank 0 (`satisfies`).
  - `update`'s body is walked, and its result must satisfy the new rule `rules::refines(r, S)`.
  - Each body is walked once: there is no widening. The `while` has type `S`.
  - Errors are reported at the `while`'s `Let` span, as for `fold`, with exactly these
    messages: "the `while` condition has type `T`, expected `bool`", and "the `while` update
    returns `T`, which is not provably the state type `S`" (types printed with
    `show_type`; a tuple as `(usize, f64[2])`). A tuple against an array, or a different
    arity, gets the same message.
  - One mistake, one diagnostic (Plan review, finding 2): when `init` has a type, the
    `while` always has type `S`. `while_` pushes its own diagnostics and returns `Ok(S)`, so
    later uses of the result report nothing more. A `cond` or `update` result typed `Error`
    makes its check silent: the body already reported.
- **D7. `rules::refines(r: &ValueType, s: &ValueType) -> bool`.** Tuples are checked
  component-wise with equal arity. Arrays (both in `normal_form`): `r == s`, or
  `satisfies(r, erase_pattern_vars(s))` plus this: every `Extent::Var(n)` of `s` is
  `Extent::Var(n)` in `r`, located the way `satisfies` locates constants (from the front
  while the ranks before it are constant, else from the back). A segment of `s` that names a
  rank or shape variable (`d:shp`, `3:shp`) is proven only by `r == s`. Reason: it fixes
  exactly the constants and pattern variables `S` shows (Q18) and reuses `satisfies`. The
  segment rule is conservative, and is listed under Limitations in `TI`.
- **D8. `CGL`: `cg/llvm/while_.rs`**, a loop over slots, no phi (as `count_loop`):
  - Store `init` into the lhs slot with `represent_as(ty(init) → ty(lhs))`.
  - `head`: assign the state to `cond`'s parameter, emit `cond.body`, load its result as an
    `i1` scalar, and branch to `body` or `exit`.
  - `body`: assign the state to `update`'s parameter, emit `update.body`, store its result
    into the lhs slot with `represent_as(ty(update.body.ret) → ty(lhs))`, and branch to
    `head`. The result may be more precise than `S`, for example a scalar where `S` is
    `i32[*]`.
  - Nothing is hoisted or speculated (Q10 and Q15 allow it later). The old state leaks, as
    accepted.
  - Ownership is the same as for `Cond`: the result may be `init` itself or a captured array.
- **D9. Unchanged:** `CF` never evaluates a `While` (it folds only primitives). `DCR` removes
  a dead `While` like any `Let` (Q20) and enters its closures generically. `CGRS`, `imp_core`
  and the host interface are unchanged. `rules::type_of` adds `Expr::While` to its "typed by
  TI" panic arm.
- **D10. Temporary arms.** From S5 until the end, `TI` and `CGL` must match `Expr::While`.
  Before S7, `TI` reports "`while` is not supported yet". Before S8, `CGL` has
  `unreachable!("TI rejects while")`. Both are removed in their own steps.

Not decided here: `doc/while.md` is your motivating note. S9 adds a language-note section
(as in `doc/fold.md`) above the motivation and keeps your text. Say so if you want it
elsewhere.

### Header drafts

New, `imp_lang/src/cg/llvm/while_.rs`:

```rust
//! `while` loops in `CGL`.
//!
//! The state lives in the `while`'s lhs slot, which starts as `init`. The head block assigns
//! the state to `cond`'s parameter, emits `cond`'s body inline and branches on its `bool`. The
//! loop body assigns the state to `update`'s parameter, emits `update`'s body inline, stores
//! its result as the new state and jumps back: no call, no recursion, no iteration limit
//! (Q7). The result goes through `represent_as`, because it may be more precise than the
//! state type (a scalar where the state is `i32[*]`).
//!
//! Nothing is hoisted or run speculatively yet, although aborts are unspecified (Q10). Each
//! iteration's old state is not freed (memory-leak note, TODO.md).
//!
//! Q7 (a `while` that never stops hangs) relies on UDFs having no `mustprogress` or
//! `willreturn` attribute: with either, LLVM may delete or assume away a side-effect-free
//! infinite loop. Adding one needs a design decision first.
```

`TI` (`tc/type_infer.rs`), new edge cases:

```rust
//! - A `while`'s state type `S` is its `init`'s type, and both closures' parameters get `S`.
//!   `cond`'s result must be a `bool` scalar. `update`'s result must provably be `S`
//!   (`rules::refines`): same base types and arity, every constant and pattern variable of
//!   `S` kept, only `_` refined (Q3, Q8, Q18). There is no widening, so each body is walked
//!   once. An `init` that failed types the parameters `Error` and walks both bodies.
//!   Otherwise the `while` has type `S` even when a check fails, and a body result that is
//!   `Error` is not checked, so one mistake gives one diagnostic.
//! - A tuple pattern's `TupleArity(k)` annotation is proven with the other annotations. A
//!   `Proj` of a variable whose arity annotation fails is `Error` without a diagnostic, so the
//!   annotation's message is the only one.
```

Implementation paragraph: "A `Fold` or a `While` is typed by its own method..."; Limitations:
"`refines` proves a named segment of `S` only by an identical type."

`LOWER` (`lower.rs`): the example becomes `let (a, b) = f(v);  // t = f(v); a = Proj(t, 0); b
= Proj(t, 1); TupleArity(2) on t`. New edge cases: `_` binds nothing anywhere a name is bound, including fundef
parameters and comprehension indices (`let _ = e;` still lowers `e`), and using `_` as a value
is an error; a closure's tuple-pattern parameter is a fresh unnamed `ClosureParam` whose `Proj`s
start the body; duplicate names in one tuple pattern.

`SCP` (`scp.rs`): the grammar gains `while`, tuple patterns and binders. The `let` lines change
to `let (a, b) = e;` and `let T y = e;`. New lines: `|(` is a tuple pattern; a binder's
name may be `_` (which `LOWER` treats as binding nothing); bare `while` functions are names
only; the two migration errors.

`DCR`: "fold closure bodies" becomes "closure bodies (`fold`, `while`)". New edge case: an
unused `while` is removed like any dead `Let` (Q20).

### Test plan

- S1: the existing tests pass. The parse-print tests of `let a, b` now show the pattern
  instead of the expansion. `LOWER`'s output is unchanged.
- S2: parse-print tests of every new form. Parser errors for both migration cases and `(t)`.
  `LOWER` tests: `let _ = e;`, `let (a, _) = e;`, `|_, b|` in a fold, `fn f(i32 _)` (an error),
  `[0i32 : _ < [n]]`, `_ + 1` and `debug_print(_)` (errors), duplicates. All IMP text in tests
  migrated.
- S3: `TI` tests: `let (a, b) = triple();`, `let (a, b, c) = pair();`, `let (a, b) = 5i32;`,
  `let (_, _) = triple();`. Each gives exactly one diagnostic.
- S5: node unit tests as in `closure.rs`: walk order, `clone_fresh`, both printers, and the
  validator's closure arity.
- S6: parse-print tests of the Design's examples 1 to 5. Parser errors: argument count,
  `while` as a name, a bare operator, `(t)`, a fold tuple pattern. `LOWER` test: `|(t, v)|`
  expands to `p`, `Proj`s and `TupleArity(2)`.
- S7: `TI` tests (exact messages from D6): the six typing examples from State and typing, with `(a, b)` taken from
  Q18's correction. Also: `cond` returns `bool[n]`, a tuple update on an array state, a
  pattern arity mismatch, `count_up`'s annotated pattern, a bare name on a tuple state ("no
  matching instance"), `(0i32, c)` against `usize` depth, and an `update` that calls an
  unknown function, which gives exactly one diagnostic. A test that prints `TI`'s output for
  example 1 with local helpers shows the `while` typed `(usize, f64[2])`. `rules::refines` unit tests,
  including `i32[d:shp]` and `i32[*]`.
- S8: JIT tests of the Design's examples 1 to 5 with the expected results listed there (local
  helpers, since tests have no stdlib), plus zero iterations and a `while` inside a
  comprehension (`escape_times`). `examples/basics`: `gcd` and one array-state example with
  asserts in `main.rs`. `examples/mandelbrot` builds with `while`.

### Steps

- [x] S1: Refactor: parse-form patterns. Add `ParseBinder` (with `name: Symbol` for now) and
  `ParsePattern` in `ast/node/pattern.rs`. Use them in `ParseLet` and `ParseClosure`, drop
  `ParseClosureParam`, and move the `let a, b` expansion from the parser to `LOWER`'s
  `bind_pattern` (D2, D3, without `_` or the arity check). The old syntax is unchanged, and
  closures still reject `|(`. Update architecture.md's parse-form listing. Files:
  `ast/node/pattern.rs`, `ast/node.rs`, `ast/node/let_.rs`, `ast/node/closure.rs`,
  `ast/show.rs`, `scp/parser.rs`, `scp.rs` (tests), `lower.rs`, `doc/architecture.md`.
  Done when: `scripts/test.sh` passes, and `LOWER` output for `let a, b = f(x);` is
  unchanged.
- [x] S2: New `let` syntax and `_` (Q13, Q14, Q16). The parser accepts `let (a, _) = e;`,
  `let T y = e;` and `let _ = e;`, and gives the two migration errors and the `(t)` error
  (D5). The printer prints the new forms. `LOWER` makes `_` bind nothing everywhere, rejects
  `_` as a value, and reports duplicate names (D3). Migrate all IMP text in
  tests. Files: `ast/node/pattern.rs`, `ast/node/let_.rs`, `scp/parser.rs`, `scp.rs`,
  `lower.rs`, `tc/type_infer.rs` (tests, header example), `tc/resolve_dispatch.rs` (header,
  test), `tc/rules.rs`, `ast/show.rs`, `opt/dead_code_removal.rs`, `cg/llvm/*` (tests, if
  they use the old forms). Done when: `scripts/test.sh` passes, and
  `grep -rnE '(//!.*|"[^"]*)let [a-z_0-9]+(: [a-z]|, [a-z_0-9]+ =)' imp_lang/src` finds nothing
  (IMP text sits in strings and `//!` headers, not in Rust code).
- [x] F1: Fix S2 check findings (Q22). (1, 2) `LOWER` rejects `_` as a fundef parameter:
  "`_` is not allowed as a function parameter", at the parameter. Closure parameters and
  comprehension index names keep `_`. Update D3 in the Plan Decisions (drop `fn f(i32 _)`,
  mention the error), the `LOWER` header and the S2 tests (`fn f(i32 _, i32 _)` now expects the
  error). (3) A `_` tuple pattern element with a type emits its `Proj` and annotation, so
  `let (u32 _, b) = p(x);` with `p: (i32, i32)` is rejected like `let u32 _ = c;`; `DCR`
  removes the unused `Proj`. An untyped `_` element still emits nothing. (4) Add tests that
  run past `LOWER` (to `TI`, and a JIT test if one fits): a fold closure with a `_`
  parameter, `[0i32 : _ < [n]]`, and the rejected `let (u32 _, b)`. (5) `bind_pattern` doc:
  `_` emits nothing unless typed, duplicate names are reported; re-wrap the long `//!` line in
  `ast/show.rs`. (6) Add the binder span change (a typed binder's span covers type and name)
  as an answered Q line. Files: `lower.rs`, `ast/show.rs`, `doc/design/while.md`, tests in
  `tc/type_infer.rs` or `cg/llvm/*` as needed. Done when: `scripts/test.sh` passes and the
  new tests cover each finding.
- [ ] S3: Tuple arity annotation (D4) for `let` patterns. Files: `ast/inv.rs`, `lower.rs`,
  `tc/type_infer.rs`, `ast/node/fundef.rs` (printing), `ast/validate.rs` (field rename),
  `ast/show.rs` (test that builds an `Annotation`). Done when: the S3 tests give one diagnostic each, and `scripts/test.sh` passes.
- [ ] S4: Migrate docs to the new `let` (Design "Migration of `let`"): `TODO.md`,
  `doc/cond.md`, `doc/design/closures.md`, `doc/design/tensor-brackets.md`,
  `doc/design/llvm-codegen.md` and `doc/design/ast-refactor.md` (a note on the finished
  designs where their examples are historical), and `doc/glossary.md` (Tuple pattern now in
  `let`). Done when: no doc outside the finished designs' notes uses `let x: T` or
  `let a, b =`.
- [ ] S5: The `While` node (D1) in both forms: `ast/node/while_.rs`, the `Expr` and
  `ParseExprKind` arms in `ast/node/expr.rs`, hooks in `visit.rs`, `visit_mut.rs` and
  `rebuild.rs`, `node.rs` re-exports, `lower.rs` arm, `ast/clone.rs` if it needs one,
  `rules::type_of` panic arm, and the temporary `TI`/`CGL` arms (D10). The closure-arity
  check lives in `While::validate` ("while closure arity", as in `fold.rs`), and is added to
  `ast/validate.rs`'s `//!` rule list. Update architecture.md's `Expr` list. No parser yet. Done when: the S5 node unit tests pass, and
  `scripts/test.sh` passes.
- [ ] S6: Parse `while` (D5): `Token::While`, `parse_while`, `parse_while_fun`, closure tuple
  patterns, and fold's rejection of tuple patterns. `LOWER`'s closure tuple-pattern parameter
  (D3). Update the `SCP` and `LOWER` headers. Files: `scp/lexer.rs`, `scp/parser.rs`,
  `scp.rs`, `lower.rs`. Done when: the S6 tests pass, and the Design's examples reach `TI`,
  which reports "`while` is not supported yet".
- [ ] S7: Type `while` (D6, D7). Files: `tc/type_infer.rs` (`while_`, the `TI` header),
  `tc/rules.rs` (`refines`). Done when: the S7 tests pass, including the printed `TI`
  output of example 1 (`scripts/run.sh` has no stdlib, so it is not used here).
- [ ] S8: Generate code (D8): `cg/llvm/while_.rs`, its `mod` line, and the `Expr::While` arm
  in `cg/llvm/fundef.rs`. Remove D10's `CGL` arm. Re-enable the `while` in
  `examples/mandelbrot/src/mandelbrot.imp` (this file has your uncommitted edits: only the
  commented-out block changes). Add basics examples. Update the `DCR` header. Done when: the
  S8 JIT tests give the Design's expected results, `scripts/test.sh` passes, and
  `cargo build -p mandelbrot` succeeds.
- [ ] S9: Docs: `doc/glossary.md` (While, State and Tuple pattern no longer "proposed"),
  `doc/while.md` (a language-note section above your motivation), `doc/closure.md` (tuple
  parameters, `_`). Done when: the glossary has no "proposed" entry for this feature, and
  `doc/while.md` describes the construct as implemented.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-20

Verdict: revise (small fixes; the design is sound and nearly complete)
Findings (most important first):
1. [ambiguity] State and typing, "A result that is more precise than S is accepted": this is unclear when S has symbolic extents. If S is `i32[n]` (n from the signature), an update result of `i32[5]` is more precise in the wildcard sense, but it is not provably `i32[n]`, because n may be 3. Suggested change: a result is accepted only if it is provably an instance of S with S's own extent and rank variables fixed. Constants or wildcards may refine only what S leaves unknown (`.`/`*`). Add one example of each case.
2. [risk] Semantics/Q6 vs. Performance model, "Captured values are computed once, outside the loop": the exact call count rules out several transformations. The design does not say so, and it does not say whether the optimiser must respect the rule:
   (a) hoisting an expression that can abort (a selection on captured arrays) out of `update`, which aborts even when `cond(init)` is false;
   (b) removing a dead state component, which drops its aborts;
   (c) masked SIMD/parallel execution of the recommended `[while(...) : iv < shp]` pattern, which runs `update` on lanes that have already stopped.
   Suggested change: state that only expressions that cannot abort may be hoisted or speculated, or that the abort rule is weaker than "exactly". Drop or rephrase "A loop is sequential anyway, so we expect this to cost little": the per-element pattern from Q4 is where vectorisation matters.
3. [inconsistency] Overview/examples 2, 4, 5, `let g, _ = while(...)`: the `let` parser (parse_lhs) treats `_` as an ordinary identifier. Nothing in the design or glossary says that `_` in a `let` destructuring binds nothing, while the design says `_` binds nothing in a tuple pattern. Suggested change: either extend `_` to `let a, _ = e;` explicitly (and add it to the glossary's Tuple entry), or use real names in the examples.
4. [ambiguity] Syntax, "A whole-state parameter may be annotated as well": tuple types exist (`(usize, f64[2])`), so it is unclear whether `|(usize, f64[2]) s|` is allowed. If it is, `|(usize t, ...)|` and `|(usize, ...) s|` share a prefix and need two tokens of lookahead. Suggested change: say yes or no, and if yes give the disambiguation rule.
5. [gap] Errors: several cases are missing.
   - A wrong number of arguments to `while`.
   - Duplicate names in a tuple pattern `|(x, x)|` (closures Q17 should apply).
   - A tuple pattern with one element `|(t)|`: the grammar needs two or more elements, but the doc should say whether this is a parse error or a grouping.
   - `while` used as a bare name (`fold(n, while, a)`) or as a variable or function name.
6. [risk] Q7, divergence: say that the compiler never evaluates a `while` at compile time without a bound, for example in constant folding. Otherwise `double_until([], 100)` with constant arguments could hang the compiler, not only the host call.
7. [gap] Examples: example 5 (`halve_while_big`) has no definitions for `too_big`/`halve` and no expected result. Example 3's `double_until([], 100)` passes a usize literal for `i32 limit`. Mark it as a host call, or write `100i32`.
8. [nit] Example 1 uses `0usize`, but examples/mandelbrot/src/mandelbrot.imp:139 (already edited) uses `(0, c)`. Both work, because an unsuffixed literal is usize. Mention that init's literal types fix S, so `(0i32, c)` would be a compile error at `t < depth`.
9. [nit] The feature, doc file, and glossary link are still named foldfix while the construct is `while`. Note the planned rename, or say that the name stays deliberately.
Questions for the user:
- Must optimisations preserve the exact abort behaviour of Q6 (no hoisting or speculation of code that can abort, no dead-state removal), or is "exactly specified" only the meaning of an unoptimised program?
- Does `_` in `let a, _ = e;` bind nothing, as it does in a tuple pattern?
- May a whole-state parameter carry a tuple type annotation?

Files: /home/jordy/Documents/imp-lang/doc/design/while.md, /home/jordy/Documents/imp-lang/imp_lang/src/scp/parser.rs (parse_lhs, around line 474), /home/jordy/Documents/imp-lang/examples/mandelbrot/src/mandelbrot.imp

Resolution:
1. Fixed: `S`'s extent and rank variables are fixed, and a result may refine only wildcards. Four examples added (State and typing).
2. Q10: aborts are unspecified, as in `fold`. Semantics and Performance model updated.
3. Q13: `_` binds nothing in `let` too, and `let` destructuring now requires parentheses, `let (a, b) = e;`, with the same tuple pattern as closures. Q14: `let` pattern elements may be annotated in closure order, and body annotations become `let T y = e;`.
4. Q11: no tuple type on a name parameter.
5. Errors added: argument count, `while` as a name, one-element pattern (parse error), duplicate names, unparenthesised `let`.
6. Added: the compiler never evaluates a `while` at compile time without a bound.
7. Example 5 now defines `too_big`/`halve` and gives results; example 3 uses `100i32`.
8. Added a note that `init`'s literals fix `S`.
9. Q12: doc renamed to `doc/design/while.md`.

### Design review 2026-12-20 (second)

Verdict: revise. The `while` construct itself is close to ready. Most findings are about the `let` syntax change and doc consistency.

Findings (most important first):
1. [gap/risk] Semantics, "Aborts are unspecified" and Performance model: Q10 lets the compiler hoist code and run `update` in masked lanes on discarded values. It does not say whether that speculative work may also fail to terminate. An `update` that contains a nested `while` or a recursive call could hang on a value the sequence never reaches, so a program that terminates would hang. Suggested change: say whether non-termination is unspecified in the same way as aborts. Otherwise, forbid speculating code that may diverge, meaning any nested `while` or recursive call.
2. [inconsistency] doc/glossary.md "Tuple pattern" still says "Only in `while` closures", which contradicts Q13 (let). /home/jordy/Documents/imp-lang/doc/design/closures.md still uses `let y: T = e;` (line 136 and the closures Design) and says tuple parameters are "designed together with `fixpoint`". /home/jordy/Documents/imp-lang/doc/cond.md uses `let x, y = ...`. Suggested change: fix the glossary entry, and list the docs, tests and examples the `let` change must migrate.
3. [inconsistency] Q14 reverses doc/design/ast-refactor.md Q74. Q74 chose `let a: T` on purpose so the parser needs no look-ahead, and the design doesn't say so. Also, the claim "one token of lookahead" holds only while every type starts with a keyword. Generic type names (doc/generics.md, `T`) would make `let T y` versus `let y =` an identifier-identifier case. Suggested change: cite Q74 under Alternatives, and state what lookahead is needed now and after generics.
4. [ambiguity] Syntax: `_` is allowed as a tuple-pattern element but not as a whole parameter or `let` target. The doc doesn't say whether `|_| flag` or `let _ = e;` is valid. It also doesn't say whether `|(_, _)|` is allowed.
5. [ambiguity] Syntax: "A bare function name or operator `g` means `|s| g(s)`". For an operator used with one argument it's unclear which function it means: `-` could be negation or subtraction, and `!` could also be meant. Fold always maps operators to binary overloads. Suggested change: say which unary operators are allowed and which function each one maps to, or forbid operators here.
6. [ambiguity] Semantics: "never evaluates a `while` at compile time without a bound" can be read two ways: never evaluate it at compile time, or evaluate it with some iteration cap and give up silently. Suggested change: pick one.
7. [ambiguity] State and typing: "S's own extent and rank variables (`n`, `d`, `shp` from the signature) are fixed" doesn't cover an `init` whose inferred extents are not signature variables (for example `a ++ b` with `i32[n] a`). Suggested change: say what `S` is then, presumably a wildcard, and add an example.
8. [inconsistency] Examples: the doc says an unsuffixed integer literal is `usize`. By that rule `double_until([1, 2, 3], 100i32)` has no matching instance, since `[1, 2, 3]` would be `usize[3]` and the function takes `i32[n]`. Examples 1 and 4 also use `[0., 0.]` and `100.`. Suggested change: say these are host calls, or add literal suffixes.
9. [nit] Semantics: "`init` and every captured variable are evaluated once". A captured variable is already a value, and with aborts unspecified "once" can't be observed. Suggested change: reword it as "loop-invariant", or drop it.
10. [nit] Example 1: `v * v` is element-wise, not complex squaring. The expected results are correct for element-wise multiplication. Suggested change: add a comment saying so, so an implementer doesn't "fix" the example or its results.

I checked the arithmetic in examples 1 to 5 by hand, and every expected result is correct.

Questions for the user:
- May a speculatively run `update` fail to terminate (finding 1), or only abort?
- Are `|_|` and `let _ = e;` valid?
- Which unary operators may be bare `cond` or `update` names, and which function does each one mean?
- Is `while` a lexer keyword, or an identifier that is reserved?

Files: /home/jordy/Documents/imp-lang/doc/design/while.md, /home/jordy/Documents/imp-lang/doc/glossary.md, /home/jordy/Documents/imp-lang/doc/design/closures.md, /home/jordy/Documents/imp-lang/doc/cond.md, /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md

Resolution:
1. Q15: speculation never introduces non-termination; code that may diverge is not speculated.
2. Glossary "Tuple pattern" fixed. A "Migration of `let`" subsection lists the code and docs to update.
3. Q74 cited in Syntax and Alternatives, with the look-ahead now (one token) and after generics (two, fixed).
4. Q16: `_` anywhere a name is bound.
5. Q17: function names only; operators may not be bare in `while`.
6. "Never evaluates a `while` at compile time."
7. Every symbolic extent of `S`, from the signature or from inference, is fixed. Two `a ++ a` examples added.
8. Example calls are stated to be host calls.
9. Sentence dropped.
10. Comment added to example 1.
Also: `while` is a keyword, as `fold` is.

### Plan review 2026-12-20

Verdict: revise (small edits. The decisions D1 to D10 and the step order are sound.)
Findings (most important first):
1. [gap] D3/D5 vs Design Q16 ("`_` anywhere a name is bound"): the lexer reads `_` as an ordinary identifier (scp/lexer.rs:297). The plan maps it to "binds nothing" only in `let` and closure binders. It does not decide three things: fundef parameters (`fn f(i32 _)`), comprehension index names (`[e : _ < n]`), and `_` used as an expression (`_ + 1`). Today `_` may be an ordinary name in all three places. Decide each one (bind nothing, or an error with its message), add the matching tests to S2, and mention them in the `SCP`/`LOWER` header drafts.
2. [gap] D6 does not say what happens when the `cond` or `update` body is typed `Error`. Is the check silent, and does the `while` get type `S` or `FromErrorOperand`? This decides whether one mistake in `update` cascades into later diagnostics. Write the rule into D6 and the `TI` header draft, and add a test like S3's "exactly one diagnostic".
3. [gap] S7 "Done when": `scripts/run.sh <example 1> DR` compiles without the stdlib (scripts/run.sh passes only the file). So example 1 fails on `norm_sq`, `+` and `*` before it reaches a typed `while`. Name a self-contained file with local helpers, as S8's JIT tests do.
4. [ambiguity] S3 files say "`ast/show.rs` (if it prints annotations), `ast/validate.rs` (if it reads them)". Annotations are printed in `ast/node/fundef.rs` (`// annotation: x: T`, around line 213), and validate.rs reads `a.var`. Both depend on the `ty` field, which D4 replaces with `kind`. Add fundef.rs to S3 and choose the printed form of `TupleArity(k)` now, because LOWER tests in S3/S6 will assert on it.
5. [risk] D8: Q7 ("it hangs") holds only while UDFs carry no `mustprogress`/`willreturn`. If they did, LLVM could delete or exploit a side-effect-free infinite loop. Today no UDF has them (cg/ has no such attributes outside intrinsics). Add a sentence to the `while_.rs` header so that a later attribute change does not silently break Q7.
6. [nit] D4: a `VarMap<Option<usize>>` keeps one arity per variable. `let (a, b) = x; let (c, d, e) = x;` annotates `x` twice. Say which arity is kept, for example any failing one. A diagnostic is still guaranteed either way.
7. [nit] S2 files omit `tc/resolve_dispatch.rs`, whose header (line 19) and a test (line 97) use `let y: T`. Also make S2's "Done when" grep concrete: a plain `let x:` pattern also matches Rust code (`let r: ArrArr`).
8. [nit] S5: the closure-arity check belongs in the node file, as `fold.rs`'s "fold closure arity" does. Also list the new rule in `ast/validate.rs`'s `//!` rule list.
9. [nit] D6: give the error-message tests in S7 exact expected strings, as S3's tests imply, so the implementer does not reword them.
Questions for the user:
- Does `_` bind nothing in fundef parameters and comprehension index names, or is it an error there? (finding 1)
- Is "Done when: `cargo build -p mandelbrot` succeeds" in S8 acceptable, given that S8 edits the commented-out block of your uncommitted examples/mandelbrot/src/mandelbrot.imp?

Files: /home/jordy/Documents/imp-lang/doc/design/while.md, /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs, /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/fundef.rs, /home/jordy/Documents/imp-lang/imp_lang/src/scp/lexer.rs, /home/jordy/Documents/imp-lang/scripts/run.sh

Resolution:
1. `_` binds nothing anywhere a name is bound, including fundef parameters and comprehension
   indices (user). Done as one rule in `LOWER` (D3): `bind` ignores `_`, and a use of `_` is
   an error. `ParseBinder::name` stays a `Symbol`. `i32 _` is allowed, because fundef
   parameters always have a type. The Design's binder grammar is updated to match.
2. D6: when `init` has a type, the `while` always has type `S`. A body result typed `Error`
   is not checked. Added to the `TI` header draft, with a test.
3. S7's "Done when" uses a `TI` test with local helpers instead of `scripts/run.sh`.
4. S3 lists `ast/node/fundef.rs`. `TupleArity(k)` prints as `// annotation: t: tuple of k`.
5. Added to the `while_.rs` header draft.
6. D4: the first failing arity annotation is kept, or else any one.
7. `tc/resolve_dispatch.rs` added to S2, with a concrete grep.
8. S5: `While::validate` holds the check, and the `ast/validate.rs` rule list is updated.
9. D6 states the exact messages, and the S7 tests assert them.
Mandelbrot question: the user agreed that S8 edits the example.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: `ast/node/pattern.rs` (new), `ast/node.rs`, `ast/node/let_.rs`, `ast/node/closure.rs`, `ast/show.rs` (tests), `scp/parser.rs`, `scp.rs`, `lower.rs`, `tp/analyse_tp.rs` (builds a `ParseLet`), `tc/type_infer.rs` (one test), `doc/architecture.md`. Tests: 705 passed, 0 failed; basics ok, cells ok.
Deviations: the tuple variable of `let a, b = f(x);` is now an unnamed temporary, where the parser used to name it `__scp1`, so printed `LOWER` output shows `_2` instead of `__scp1` (two tests updated). Its names, structure and order are unchanged. The `ParseLet` printer still prints the old syntax (`let a, b: T = e;`).

### S2
Files: `common/symbol.rs` (`is_wildcard`), `ast/node/pattern.rs` (`Display`), `ast/node/let_.rs`, `ast/node/closure.rs` (printing, `ParseLet::validate`), `scp/parser.rs` (`parse_pattern`, `parse_binder`), `scp.rs` (header, tests), `lower.rs` (`_` handling, tuple duplicates, tests, header), `ast/show.rs` (header, sample), `tc/type_infer.rs`, `tc/resolve_dispatch.rs`, `opt/dead_code_removal.rs`, `cg/llvm/dispatch.rs`, `cg/llvm/fundef.rs` (migrated IMP text). Tests: 711 passed, 0 failed; basics ok, cells ok.
Deviations: the Done-when grep still matches 3 lines in `scp.rs` (the migration-error tests and their header line), which must contain the old syntax. A typed binder's span now covers the type and the name (it was the name only), so the shared `parse_binder` serves `let` and closures. `lookup` reports `_` as a value, so `_` in `debug_print(_)` is covered too. `tc/rules.rs` needed no change. Also did S1 check finding 5 (`ParseLet::validate` checks tuple pattern size; SCP header).

### F1
Files: `lower.rs` (fundef `_` error, typed `_` element, doc, header, tests), `ast/show.rs` (re-wrapped long lines), `doc/design/while.md`. Tests: 714 passed, 0 failed; basics ok, cells ok.
Deviations: no JIT test (the new tests run to `TI`). The S2 test `wildcards_bind_nothing` no longer has a `_` fundef parameter. Q23 records the binder span change.

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-20
Verdict: changes needed (small: one deviation needs the user's sign-off, plus a lost test)
Tests: scripts/test.sh: 705 unit tests passed, 0 failed. basics ok, cells ok. No build warnings. `cargo fmt --check` fails on two touched files (finding 4).

Findings (most severe first):
1. [design] imp_lang/src/lower.rs:279 (`bind_pattern`), and Questions in doc/design/while.md: S1 does not fully meet its Done-when criterion "LOWER output for `let a, b = f(x);` is unchanged". The tuple temporary used to be named `__scp1` and is now an unnamed `_N`, so two expected outputs were edited (lower.rs:751, tc/type_infer.rs:644). The log lists this deviation, but no answered question covers it, and the log template says the user must approve deviations. The change itself is an improvement: a user variable named `__scp1` no longer clashes with it. I checked that var numbering, statement order and spans are otherwise unchanged. Fix: add a Q entry and get the user's answer. If approved, add a line to LOWER's Edge cases ("a tuple pattern's value is an unnamed temporary").
2. [test] imp_lang/src/scp.rs:272 and lower.rs tests: the old parser test checked that each element's annotation goes on its own projection. That logic now lives in `bind_pattern`, and no LOWER or TI test covers it. No test covers `let a, b = t;` with a variable on the right (`is_fresh == false`, no new Let for the tuple) either. Both behave correctly when run by hand: `let a: i32, b: i32[2] = g(x);` gives `// annotation: b: i32[2]` on the projection, and `let c, d = t;` gives `c = t.0`. Fix: add a LOWER test that prints both cases, annotations included.
3. [docs] imp_lang/src/scp/parser.rs:22: the doc on the `fresh` field now says "Names for the parameters of bare `fold` functions". The partition index-vector expansion also uses it (parser.rs:604, the `__scpN` index variable). Fix: name both uses.
4. [nit] imp_lang/src/tp/analyse_tp.rs:54 and imp_lang/src/ast/show.rs:1012: the `use` lists are not rustfmt-formatted. analyse_tp.rs was rustfmt-clean in HEAD, so the format hook should have handled it, but it did not. analyse_tp.rs is also not in S1's planned file list. The log does explain why it changed (it builds a `ParseLet`), and that change is fine. Fix: run rustfmt on both files.
5. [nit] imp_lang/src/scp.rs:9 and imp_lang/src/ast/node/let_.rs:50: SCP's "Establishes" now says only "every `ParseLet` has a pattern", which is always true. The parse validator checks "a tuple has at least two elements" for `Tuple`, but `ParseLet::validate` and the closure parameters check nothing about a tuple pattern's size. Fix: state "every tuple pattern has at least two elements" and check it in `ParseLet::validate`. S2 adds the `(t)` error, so that step is also a good place for this.
6. [nit] imp_lang/src/ast/node/closure.rs:17: the new `///` line is about 150 characters and says "a binder", though the field type is `ParsePattern`. Fix: wrap the line, and note that tuple patterns are rejected until S6.

Everything else matches D2/D3 as scoped for S1:
- Lowering of a tuple pattern: one `Let` per name, each with its name's span. The annotation keeps the span of the whole `let`, as before.
- The prelude's `unreachable!` is safe, because ATP builds every prelude `let` as a binder.
- The old syntax still prints and parses.
- architecture.md is updated.

The deviation the log lists for the printer (it still prints the old syntax) is what S1 planned, so it needs no question.

### S2 2026-12-20
Verdict: changes needed
Tests: scripts/test.sh: 711 unit tests passed, 0 failed. basics ok, cells ok. No failures, pre-existing or new. The Done-when grep matches only the 3 lines in /home/jordy/Documents/imp-lang/imp_lang/src/scp.rs (the migration-error tests and the header line that names the old forms). The log lists these, and they are expected.

Findings (most severe first):

1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:235: any fundef with a `_` parameter panics in TI with "a parameter has a name". `fn g(i32 _, i32 y) -> i32 { y }` crashes the compiler at `scripts/run.sh ... TI`. D3 and Q21 promise that `fn f(i32 _)` works. They checked CGRS for named parameters but missed `UdfText::of`, which calls `.expect` on the parameter's name. The test `wildcards_bind_nothing` only lowers, so it does not catch this. Fix: print a nameless parameter as `_` in `UdfText`. Also extend a test to run TI (better, JIT) on a fundef with a `_` parameter.

2. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs (shape prelude, about lines 139-150) together with the CTP/ATP prelude. `fn f(i32[n] _) -> usize { n }` and `fn g(i32[n] _, i32[n] y) -> i32[n] { y }` both fail with "`_` binds nothing and cannot be used", reported on the parameter. The cause is that the generated prelude `let n = @selVxA([0], @shapeA(_))` refers to the parameter by the name `_`. So a `_` parameter with a pattern variable in its type is rejected, even when the pattern variable is never used. That contradicts D3 ("`CTP`/`ATP` are unaffected"). Fix: lower the prelude against the parameter's VarId, not a name lookup, or give a `_` parameter a hidden name. Add a test.

3. [bug/design] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:279: in a tuple pattern, a `_` element hits `continue` before its annotation is handled, so the annotation is silently dropped. `let (u32 _, b) = p(x);` with `p: (i32, i32)` is accepted. But `let usize _ = c;` (a binder) still checks its annotation, and the Design says an annotation is a static assertion that is either proved or rejected. Either emit the `Proj` plus the annotation for an annotated `_` element and let DCR remove it, or reject `T _` inside tuple patterns. Record the choice as a question.

4. [test] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs `wildcards_bind_nothing`: it uses substring checks on the printed text and stops at LOWER. It would not catch findings 1 or 2. The S2 test plan asked for `fn f(i32 _, i32 _)` and `[0i32 : _ < [n]]`. These exist, but no test runs them past LOWER.

5. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs `bind_pattern` doc: it does not mention that `_` emits nothing or that duplicate names are reported, although both are now in this method. In /home/jordy/Documents/imp-lang/imp_lang/src/ast/show.rs, the edited `//!` line (the tuple pattern line) runs past 100 columns and was not re-wrapped.

6. [nit] Implementation log deviation: the binder span change (a typed binder's span now covers the type and the name) has no matching answered question. It is harmless, and the closure parameters already did this, but add a Q line per the workflow.

Checked and fine: both migration errors and the `(a)` error. `let (a, b): T` gets the type-order message. A duplicate `_` is skipped in index vectors and in fundef/closure parameter checks. `_` used as a value is reported once. `_` in a comprehension index and in fold closure parameters goes through CGL. A duplicate tuple name is reported at each extra occurrence. The printer shows the new forms, and the parse-print round-trip tests are updated.

### F1 2026-12-20

Verdict: pass
Tests: scripts/test.sh: 714 unit tests passed, 0 failed. basics ok, cells ok. No failures, pre-existing or new.

I checked by hand in $TMPDIR with scripts/run.sh:
- `let (u32 _, b) = p(x);` and `let u32 _ = x;` give the same message, "cannot prove the annotation `u32`: the value has type `i32`", each exactly once.
- `let (i32 _, b) = p(x);` keeps `_2 = _1.0` and its annotation after LOWER, and DCR removes that `Proj`.
- `fn f(i32 _, i32 _)` reports one error at each parameter.
- `fn k(i32 _) -> i32 { _ }` reports the parameter error and the "`_` binds nothing" error.
- Duplicate fundef parameters are still reported.

All six findings are addressed. D3, the S2 test plan line and the LOWER `//!` header agree with the code. Q22 and Q23 are recorded. The log's deviations are covered: dropping the JIT test is allowed by the Plan ("if one fits"), and the change to `wildcards_bind_nothing` is what the Plan asked for.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs (`typed_wildcard_element_is_checked`): the test only checks that `TI` gives one diagnostic, not which one. Any unrelated `TI` error would also pass, so it does not show the case is "rejected like `let u32 _ = c;`". Fix: assert the message "cannot prove the annotation `u32`: the value has type `i32`".
2. [test] Same area: no test checks that `DCR` removes the unused typed `_` `Proj`, which the Plan's F1 item (3) states. It does work (checked by hand). Fix: add a short run to `Phase::DCR` that asserts no `.0;` remains for `let (i32 _, b) = p(x); b`.
3. [docs/nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/show.rs:28: the re-wrap of the `//!` header (finding 5) is incomplete. Line 28 is still 110 characters ("...which lexes `0.1` as a real). A block without"). Fix: re-wrap lines 28-29 to 100 columns.
4. [nit] lower.rs `wildcard_fundef_parameter_is_an_error` covers only one `_` parameter. The Plan said `fn f(i32 _, i32 _)` should now expect the error. A two-parameter case would also show there is one diagnostic per parameter and no spurious "duplicate parameter".

No design-level problems in this step.
