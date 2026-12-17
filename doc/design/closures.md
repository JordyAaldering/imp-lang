# closures

**Stage:** implement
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
- Q13 [answered] Where does the bare name `fold(n, g, arr)` become `|a, b| g(a, b)`: in `SCP`
  (fresh names `__scpN`, so the parse form only has closures), or in `LOWER` (the parse form
  keeps a name variant)? (asked in: refine) → `SCP`.
- Q14 [answered] May a primitive be the bare fold function (`fold(0i32, @addSxS, a)`, meaning
  `|a, b| @addSxS(a, b)`)? `SCP` rejects it today ("not supported yet"). (asked in: refine)
  → Allow it.
- Q15 [answered] The second closure parameter (the cell) has the cell type from `fold_cells`,
  which may be less precise than the neutral (Q94: `x: i32[5]`, array `i32[3,m]` gives a cell
  `i32[m]`). Keep that, or type it as the meet of the cell and the neutral (`i32[5]`), which the
  split check guarantees at run time, so `|a, i32[5] b|` is provable? (asked in: refine)
  → The meet of the cell and the neutral.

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

### Decisions

- **D1. Flat form: a `Closure<I>` node, not an `Expr` variant.** `Closure<I> { params:
  Vec<VarId>, body: Block<I> }` in a new `ast/node/closure.rs`, like `Partition`: hooks
  `visit_closure` and `visit_closure_mut`, `RebuildNode` without a hook (params pass through,
  body through `rebuild_block`). `Fold<I>` becomes `{ neutral, fun: Closure<I>, arr }`, and
  `FoldFun` is removed. Reason: a closure only exists inside a construct (Q1), so it is a
  child node, not an expression; `fixpoint` will reuse it. No `Inv` slot changes: the
  closure's information is in its `VarId`s and its `Block<I>`. `Fold` no longer has a callee,
  so only `Call` uses `rebuild_callee`.
- **D2. Walk order of `Fold`:** uses `neutral`, uses `arr`, then `visit_closure`, which
  defines each parameter in order and then visits `body`. `blocks()` of `Fold` returns the
  closure body, so `defs`, `DCR`, `CF` and `HasPrint` see it like a comprehension body.
- **D3. `VarKind::ClosureParam`** for closure parameters. The bare-name desugaring (D5) gives
  them the names `__scpN`; a written closure gives them the source names.
- **D4. Parse form:** `ParseClosure { params: Vec<ParseClosureParam>, body: ParseBlock, span }`
  and `ParseClosureParam { name: Symbol, ty: Option<ParseType>, span }`, in
  `ast/node/closure.rs`. `ParseFold::fun: ParseClosure`; `ParseFoldFun` is removed. An
  expression body is a `ParseBlock` without statements. The printer writes `|a, b| e` when
  there are no statements, else a block; a typed parameter as `i32 a`.
- **D5. `SCP` desugars every bare fold function (Q13, Q14):** a name, an operator (via its
  overload name, as today) or a primitive `@p` becomes `|__scpN, __scpM| g(__scpN, __scpM)`
  (a `ParseCall`, or a `ParsePrf` for a primitive, whose arity the existing primitive table
  checks). Fresh names come from the existing `PhaseId` counter. All parts get the span of
  the bare name. A bare local variable (`fold(0, x, a)`) becomes a call of `x`, which `TI`
  reports as "no function `x` for (i32, i32)". That covers the Design's error without a
  special case.
- **D6. Lexer:** `Token::Bar` for a single `|`; `||` stays `Or`.
- **D7. Parser:** a closure is parsed only in `parse_fold`'s function position:
  `'|' param (',' param)* '|' body`, `param ::= [type] name`. A parameter has a type when the
  token after its first name is not `,` or `|` (the implementer follows how `parse_param`
  starts a type). `body` is a block if it starts with `{` (parsed like an `if` branch), else
  `parse_expr(None)`. Errors, all in `SCP`:
  - `|` where any other expression starts, including `fold`'s neutral and `arr` positions:
    "a closure is only allowed as the function argument of `fold`" (at the `|`). A `|` in
    infix position (`a | b`) gets the generic unexpected-token error, since `|` is not an
    operator.
  - `|(`: "tuple parameters are not supported yet" (Q5).
  - a fold closure with `k != 2` parameters: "a fold closure takes exactly two parameters,
    found k" (at the closure).
  - a bare fold name followed by `(`: "the hole syntax `f(.., _, ..)` was removed: write
    `|a, b| f(.., a, .., b)`" (at the `(`).
  - `||` in the function position stays the bare operator `or`, as the Design says.
- **D8. `LOWER`:** a closure opens a scope, binds each parameter to a fresh
  `VarKind::ClosureParam` variable (so a parameter shadows an outer name, and a `let` in the
  body may shadow a parameter, Q7), records each parameter annotation with the existing
  `annotate` (same rules: constants and wildcards only, Q9; the message says "closure parameter
  annotation" instead of "body annotation"), then lowers the body with `block_items` and pops
  the scope. A capture is a plain use of the outer `VarId`. A parameter variable gets the
  parameter's span.
- **D9. `TI` types the closure in place, in `fold`** (which becomes `&mut self`, and so does
  `infer`). TI overrides `visit_closure_mut` to do nothing, so the generic walk in
  `visit_stmt_mut` does not enter the body before its parameters are typed. In `fold`:
  1. Both parameters start as `TypeState::Error`. On any error before the loop (tuple array,
     split error, failed operand), the body is walked once with them `Error`, so every
     variable in it gets a type (the annotation check panics on `Unknown`), and the error is
     returned.
  2. Parameter 2 gets `meet_type(cell, neutral)` (Q15). `fold_cells` already rejects cells
     that provably differ, so the meet exists; `expect` it. (S2 gives it the `fold_cells`
     cell, as today; S3 switches to the meet.)
  3. Loop: set the accumulator type on parameter 1, remember `diags.len()`, walk the body with
     `visit_block_mut`, read the body's `ret` type. `Error` ends with `FromErrorOperand`;
     a tuple or a provable difference ends with "the fold function changes the accumulator's
     type" (Q93); an equal join ends with the result; otherwise truncate `diags` to the mark,
     widen, and repeat (Q91). Only the last iteration's diagnostics remain. Each iteration
     overwrites the body's variable types, its `defs.defs` entries and its
     `CallTarget::resolved`s; that is intended. A nested fold is re-typed on every
     iteration of the outer one, so the cost is (iterations)^depth; the type lattice is
     shallow, so this stays small. Do not keep types between iterations.

  Parameter annotations are ordinary `Annotation`s, so the existing check after the body
  proves them against the parameters' final types. The placeholder count error goes away.
  `Arg::unknown` stays (used elsewhere); its `var` doc no longer mentions folds.
- **D10. `CGL` inlines the body (Q1):** per cell, `assign` the accumulator (`lhs`'s slot) to
  parameter 1 and the cell to parameter 2, emit `block(&body)`, then `assign` `body.ret`
  back to `lhs`. `assign` boxes or unboxes where the representations differ. The cell is
  assigned with `from_scalar` from `fold_cells` (as today's cell load decides), while
  parameter 2's slot follows its own type (the meet, from S3). The two always agree: a
  scalar neutral makes both scalars, and otherwise neither is surely a scalar. CGL
  `debug_assert`s this rather than relying on `represent`. The cell stays a
  copy, since the body may return parameter 2. The split check is unchanged. In dry mode the
  body is emitted in dry mode like any nested block. `cg.rs`'s `Reached::visit_fold` is
  removed: the default walk finds the calls in the body.
- **D11. Validator:** `visit_closure` opens a scope and closes it after the walk, like
  `visit_partition`, so a parameter is in scope only in its closure. Fold's "argument count"
  check is removed (a closure has no callee).
- **D12. Printing (flat form):** always block layout, like `Cond`, parameters through
  `p.typed_var`:
  ```
  s: i32 = fold(_5, |x: i32, y: i32| {
      _7: i32 = add@0(x, y);
      _7
  }, a);
  ```
- **D13. Step split:** the flat-form change (S2) cannot be split further: `Fold`'s shape is
  used by `LOWER`, `TI` and `CGL` at once, and the JIT tests need all three. S1 adds the node
  alone. S2 is a pure refactor (same typing, cell from `fold_cells`), so the snapshot shows
  only the new printing; S3 is the Q15 behaviour change. S2 lowers today's parse form (name
  and holes) into a closure, so the parser change is its own step (S4).

### Header changes

No new phase.

- **SCP:** Examples: `fold(0, +, arr)` → `fold(0, |__scp1, __scp2| add(__scp1, __scp2), arr)`;
  add `fold(0i32, |a, b| (a + b) % m, arr)`. Edge cases: the `_` clause becomes "`_` is a
  wildcard in a type pattern; elsewhere it is an ordinary name"; add "A closure
  `|params| body` is parsed only as the function argument of `fold` (D7); `|` elsewhere is an
  error. A fold closure has exactly two parameters. An expression body ends at the `,` or `)`
  that ends the argument. `|(` is reserved for tuple parameters (Q5)." and "A bare fold
  function (a name, operator or primitive) becomes a closure with two fresh parameters
  `__scpN` (Q13, Q14); a `(` after it is an error (the hole syntax was removed)." Limitations:
  remove "A fold function cannot be a primitive function".
- **LOWER:** Edge cases, add "A closure is its own scope: each parameter is a fresh
  `ClosureParam` variable, which may shadow an outer name and be shadowed by a `let` in the
  body (Q7). Its annotation is recorded like a body annotation (Q9). A use of an outer
  variable is a plain use: there is no capture list." Update the fold example in the doc at
  `lower.rs:431`.
- **TI:** the two fold edge cases ("A fold function takes exactly two placeholders", "The
  accumulator starts as ...") become: "A fold's closure is typed in place: its first
  parameter has the accumulator type, its second the meet of the cell and the neutral (Q15),
  which the split check guarantees at run time. The accumulator starts as the neutral's type;
  a body result that provably differs is an error (Q93), a less precise one widens the
  accumulator to the join and the body is typed again until stable (Q91); only the last
  iteration's diagnostics are kept. A fold that fails before that types its parameters
  `Error` and walks the body once." Implementation: "`visit_closure_mut` does nothing; `fold`
  walks the body itself. Each widening iteration re-types the whole body, overwriting types,
  `defs` and resolved callees; nested folds multiply the iterations, which the shallow type
  lattice keeps small. Keeping types between iterations would be wrong."
- **CGL:** Folds: "per cell, the accumulator and the cell go into the closure's parameter
  slots, the body is emitted inline, and its result is the new accumulator: no call (Q1)."
  Dispatch: drop "a fold whose function is called through `Callee::Wrapper` reaches that
  family too". `fold.rs` header: the same.
- **DR:** unchanged.
- **Validator** (`ast/validate.rs`): "defined at most once: by a parameter, a `Let`, a
  comprehension's `iv` or a closure parameter"; "use in scope: ... a closure parameter only
  inside its closure"; argument count: `Call` only. **`visit.rs`**: "a fold's `neutral`, then
  `arr`, then its closure (parameters as defs, then the body)". **`rebuild.rs`, `inv.rs`**:
  `rebuild_callee` and `Callee` mention `Call` only.

### Test plan

- **S1** (`ast/node/closure.rs` tests): `walk` visits the parameters as defs, then the body;
  `clone_fresh` gives fresh parameter `VarId`s and renames their uses in the body; `show` of
  an untyped and a typed closure (D12).
- **S2:** existing tests updated to the new printing (TI `fold_fills_the_placeholders`,
  `a_less_precise_fold_result_widens_the_accumulator`,
  `fold_splits_its_array_by_the_neutral_rank`; `visit.rs` `bound_fold_args_are_uses`; the
  validator's fold tests; the `show.rs`, `clone.rs` and `rebuild.rs` fixtures). New:
  - LOWER: `fold(0i32, g(x, _, _), a)` lowers to a closure whose body calls `g(x, p1, p2)`,
    with `x` from the outer scope.
  - TI: the cell parameter has the `fold_cells` cell type, as today; widening still converges
    and leaves one set of diagnostics; an early error (`fold(x, add, pair(x))`) types the
    parameters `Error` and does not panic.
  - Validator: a closure parameter used outside its closure breaks "use in scope".
  - CGL (JIT, `fold.rs`): all existing fold tests pass unchanged (they use bare names and
    holes); `fold(z, second, arr)` still returns a copy of the cell.
  - DCR: a dead `Let` in a closure body is removed; a `debug_print` in one is kept.
- **S3** (TI and CGL): the cell parameter is the meet (`fold(x, foo, [y : iv < [3]])` with
  `x: i32[5]`, `y: i32[m]`: parameter 2 is `i32[5]`, and a UDF overload on `i32[5]` is now
  chosen for it); a JIT test of that fold. CGL `debug_assert`s that the cell's `from_scalar`
  equals parameter 2's `is_scalar` (D10): a scalar neutral makes both scalars, and otherwise
  neither type is surely a scalar.
- **S4** (SCP and LOWER unit tests, TI and CGL where noted):
  - Parse and print: `|a, b| a + b`, `|i32 a, i32 b| a + b`, a block body, a nested closure,
    `fold(false, ||, a)` (the operator `or`), `fold(0i32, @addSxS, a)`, `|a, b| a || b`.
  - SCP errors: a closure outside `fold` (`let f = |a, b| a;`), a closure as `fold`'s neutral
    (placement message), `a | b` (generic unexpected-token error), `|a| a` in a fold,
    `|(t, v)| t`, `fold(0, g(x, _, _), a)` (hole syntax).
  - LOWER: shadowing (the Design's `f`: parameter `x` shadows argument `x`, `let x` shadows
    the parameter, `s + x` uses the argument); `|i32[n] a, i32 b|` is an annotation error; a
    parameter that shadows a pattern variable (`fn g(i32[n] a)` with `|n, b| n + b`) lowers
    to the parameter, and with an annotation naming `n` (`|i32[n] x, b|`) gets the
    "closure parameter annotation" message for a local, not the pattern-variable one.
  - TI: `|i32[_] a, i32[_] b| a` with an `i32[d:shp]` neutral: "cannot prove the annotation";
    `|i32[5] a, i32[5] b|` in Q15's example is proven; `fold(0i32, |a, b| 1f64, a)`: "the
    fold function changes the accumulator's type"; `fold(0i32, x, a)` with a local `x`: "no
    function `x`", reported at the span of the bare name `x`.
  - CGL (JIT): `sum_mod([5, 7, 9], 10) == 1`, `sum_mod([], 10) == 0`, a closure capturing an
    array, and a nested closure capturing the outer closure's parameter
    (`fold(0i32, |x, y| fold(x, |u, v| u + v + 0i32 * y, [y]), a)` sums `a`).
- **S5** (`examples/basics`, run by `scripts/test.sh`): the Design's examples with host
  asserts: `sum_mod` (`[5, 7, 9]`, 10 → 1; `[]` → 0), `f` (`[3, 5]`, 100 → 101), `farthest`
  with `frt` by the absolute cross product (→ `[2., 3.]`), `sum`, `sum2`, `sum3`
  (`[1, 2, 3]` → 6).

### Steps

- [x] S1: `Closure<I>` node. `ast/node/closure.rs` (flat form only: `Node<I>` with walk and
  walk_mut per D2, `clone_fresh`, `show` per D12, empty `validate`, `blocks`;
  `RebuildNode<F, T>`), `VarKind::ClosureParam`, hooks `visit_closure`/`visit_closure_mut`,
  the validator's `visit_closure` scope (D11). In `ast/clone.rs`: a `ClosureParam` arm in the
  test that matches `VarKind` (`clone.rs:147`), and the `//!` header ("a `Let` lhs or a
  comprehension's `iv`") and the `defs` doc ("Parameters and index variables map to `None`")
  name closure parameters too. Nothing creates a closure yet. Files: `ast/node/closure.rs`,
  `ast/node.rs`, `ast/vars.rs`, `ast/visit.rs`, `ast/visit_mut.rs`, `ast/validate.rs`,
  `ast/clone.rs`. Done when: S1's unit tests pass and `scripts/test.sh` is unchanged.
- [ ] S2: `Fold` carries a closure (pure refactor). `Fold { neutral, fun: Closure<I>, arr }`,
  `FoldFun` removed (D1, D2). `LOWER` turns today's `ParseFoldFun` into a closure: bound
  arguments are lowered in the outer scope, each `_` becomes an unnamed `ClosureParam`, the
  body is one `Let` of the call. `TI` per D9, with parameter 2 typed as the `fold_cells` cell
  (as today), `CGL` per D10, `Reached::visit_fold` removed, validator per D11. Header changes
  for TI, CGL, `fold.rs`, the validator, `visit.rs`, `rebuild.rs`, `inv.rs`. Files:
  `ast/node/fold.rs`, `ast/node.rs`, `ast/validate.rs`, `ast/visit.rs`, `ast/rebuild.rs`,
  `ast/inv.rs`, `ast/show.rs`, `ast/clone.rs`, `lower.rs`, `tc/type_infer.rs`, `tc/rules.rs`
  (doc only), `cg.rs`, `cg/llvm.rs`, `cg/llvm/fold.rs`, `cg/llvm/dispatch.rs` (doc only).
  Done when: S2's tests pass, all existing fold tests and examples pass, and
  `scripts/snapshot.sh` differs from before only in how folds print. (The largest step, D13.)
- [ ] S3: the cell parameter is the meet (Q15). `TI` types parameter 2 as
  `meet_type(cell, neutral)` (D9 step 2); the TI header says so. Files: `tc/type_infer.rs`,
  `cg/llvm/fold.rs` (tests). Done when: S3's tests pass and `scripts/test.sh` passes.
- [ ] S4: closure syntax. `Token::Bar` (D6), `ParseClosure`/`ParseClosureParam` (D4),
  `ParseFold::fun: ParseClosure`, `ParseFoldFun` removed, the parser per D7 with the bare-name
  desugaring (D5), `LOWER` per D8 (replacing S2's `ParseFoldFun` lowering). Header changes for
  SCP and LOWER. Test fixtures that use the hole syntax (`mad(k, _, _, m)` and similar in
  `tc/type_infer.rs`, `cg/llvm/*.rs`) become closures. Files: `scp/lexer.rs`,
  `scp/parser.rs`, `scp.rs`, `ast/node/closure.rs`, `ast/node/fold.rs`, `ast/node.rs`,
  `ast/show.rs`, `lower.rs`, those test fixtures. Done when: S4's tests pass and
  `scripts/test.sh` passes.
- [ ] S5: examples and docs. The Design's examples in `examples/basics` with host asserts
  (test plan S5). `doc/fold.md`: closures, the bare-name shorthand, the removed hole syntax,
  the left-fold pitfall with the Design's Wrong/Right example (Q8), the unspecified number of
  calls (Q12). `doc/closure.md`: point to this design and answer its trampoline question.
  `doc/fixpoint.md:112`: the hole syntax example becomes a closure. `doc/glossary.md`: drop
  "*(proposed)*" from the existing "Closure" entry (second-class, inlined), and make the
  "Fold" entry's `foldfun` a closure or a bare name. `examples/matmul/src/matmul.imp:64`:
  delete the commented-out closure. Files: `examples/basics/src/basics.imp`,
  `examples/basics/src/main.rs`, `examples/matmul/src/matmul.imp`, `doc/fold.md`,
  `doc/closure.md`, `doc/fixpoint.md`, `doc/glossary.md`. Done when: `scripts/test.sh` passes
  with the new examples.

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

### Plan review 2026-12-17

Verdict: revise (small edits only; the structure of the plan is sound)

I checked the plan's claims against the code. `meet_type`, `fold_cells`, `PhaseId`/`__scpN`, `annotate`, `assign`/`represent`, `p.typed_var`, the per-VarId allocas in CGL, `Reached::visit_fold`, and the `rebuild_callee` uses in DR and `rebuild.rs` all exist and behave as the plan assumes. ATP only adds a prelude, so it does not need to know about closures.

Findings (most important first):
1. [risk] S2: this step mixes a refactor with a behaviour change. Moving to a `Closure` node with the same typing is a refactor. Typing the cell parameter as `meet_type(cell, neutral)` (Q15) is a behaviour change. It is also the largest step (about 15 files), and its "Done when" (the snapshot differs only in how folds print) cannot show that the meet is right. Suggested change: in S2, type parameter 2 with the `fold_cells` cell, as `Arg::unknown` does today. Then add a small step S2b, or put it in S3, that switches to the meet and adds the Q15 TI tests.
2. [gap] S1: `ast/clone.rs` is missing from the file list. Its test matches `VarKind` exhaustively (`clone.rs:147`), so adding `ClosureParam` breaks the build. Two of its docs also name only some defs and need updating:
   - the `//!` header says every def is "a `Let` lhs or a comprehension's `iv`";
   - `defs` says "Parameters and index variables map to `None`".
   Add `ast/clone.rs` to S1, with these doc lines and a `ClosureParam` arm in that test.
3. [gap] S4 docs: `doc/fixpoint.md:112` still uses the hole syntax `foo(x, _, y, _, z)`, and S4 does not list that file. Also, `examples/matmul/src/matmul.imp:64` has the commented-out closure `fold(0f64, |a, b| a + b, arr)`. Add fixpoint.md to S4, and either enable that example or delete the comment.
4. [inconsistency] S4: `doc/glossary.md:197` already has a "Closure *(proposed)*" entry. S4 should remove "(proposed)" and keep the entry, not add a new one. It should also check the "Fold" entry's term `foldfun` against "closure / bare name".
5. [ambiguity] D7, "`|` anywhere else" is an error: this only makes sense where an expression starts. In infix position (`|a, b| a | b`, or `x | y` anywhere), the parser would either give the closure-placement message, which misleads, or a generic unexpected-token error. Say which. Also say whether a closure in the neutral or `arr` position of `fold` gets the placement message.
6. [gap] Test plan: no test has a closure parameter that shadows a pattern variable, as in `fn g(i32[n] a)` with `|n, b| ...`. LOWER's `annotate` tells locals from pattern variables by looking up the name (`lower.rs:255`), and its message wording changes in D8. Add a LOWER test for this, and one with an annotation in that closure, to check the message.
7. [risk] D9: each widening iteration walks the body again, so nested folds re-type their bodies (iterations)^depth times. The type lattice is shallow, so this is fine, but the TI header should say it, so that nobody later "optimises" the loop by keeping types between iterations. Also state that `defs.defs` entries and `CallTarget::resolved` in the body are overwritten on each iteration and that this is intended.
8. [nit] D10: say that the cell is assigned to parameter 2 with `from_scalar` set by `fold_cells` (as today's cell load decides), while parameter 2's own representation follows its meet type. The two can differ, and `represent` then boxes or unboxes. That is safe only because the split check or a scalar neutral guarantees rank 0.
9. [nit] D5: the TI error for `fold(0, x, a)` is reported at the span of the body's `Let`, which D5 sets to the bare name. Good. A test should also check the span, not just the message.

Questions for the user:
- Should the Q15 meet be its own step (finding 1), or is it fine for S2 to stay one large step?

Resolution: all accepted. (1) S2 is now a pure refactor (cell typed by `fold_cells`); the meet
is a new step S3; syntax is S4, examples and docs S5 (D13). (2) `ast/clone.rs` added to S1. (3)
`doc/fixpoint.md` added to S5; the commented-out closure in `matmul.imp` is deleted there. (4)
S5 updates the existing glossary entries. (5) D7: the placement message where an expression
starts (also `fold`'s neutral and `arr`), the generic error for an infix `|`; tests in S4. (6)
pattern-variable shadowing tests in S4. (7) D9 and the TI header say that every iteration
re-types the body on purpose. (8) D10: the cell's and parameter 2's representations always
agree (a scalar neutral makes both scalars), so CGL `debug_assert`s it; the reviewer's
"can differ" case does not occur. (9) the span is checked in S4. The user did not want a
second review.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: `ast/node/closure.rs`, `ast/node.rs`, `ast/vars.rs`, `ast/visit.rs`, `ast/visit_mut.rs`,
`ast/validate.rs`, `ast/clone.rs`, `ast/show.rs`. Tests: 623 unit tests pass (4 new in
`closure.rs`), basics ok, cells ok. Four dead-code warnings (`Closure`, `ClosureParam`,
`visit_closure`, `visit_closure_mut`) stay until S2 uses them.
Deviations: two `#[cfg(test)]` helpers, `show_with` in `ast/show.rs` and `with_clone_fresh` in
`ast/clone.rs`, because `Printer` and `CloneFresh` have private fields and a node file cannot
build them; `show.rs` is not in S1's file list. I also updated the `//!` headers of
`validate.rs` and `visit.rs` and the `visit_def` doc for closure parameters (S2 lists them).

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->
