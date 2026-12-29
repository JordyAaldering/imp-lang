# closures

**Stage:** done

> Note: the `let` syntax changed in the while feature (`doc/design/while.md`, Q13, Q14). A tuple
> pattern needs parentheses (`let (a, b) = e;`) and a type comes before the name (`let T y = e;`).
> `let` examples in this historical design may still use the old forms `let a, b = e;` and
> `let y: T = e;`.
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
  (fresh names `__parseN`, so the parse form only has closures), or in `LOWER` (the parse form
  keeps a name variant)? (asked in: refine) → `SCP`.
- Q14 [answered] May a primitive be the bare fold function (`fold(0i32, @addSxS, a)`, meaning
  `|a, b| @addSxS(a, b)`)? `SCP` rejects it today ("not supported yet"). (asked in: refine)
  → Allow it.
- Q15 [answered] The second closure parameter (the cell) has the cell type from `fold_cells`,
  which may be less precise than the neutral (Q94: `x: i32[5]`, array `i32[3,m]` gives a cell
  `i32[m]`). Keep that, or type it as the meet of the cell and the neutral (`i32[5]`), which the
  split check guarantees at run time, so `|a, i32[5] b|` is provable? (asked in: refine)
  → The meet of the cell and the neutral.
- Q16 [answered] S2's deviations: `TI::fold` keeps the placeholder-count error until S4, and the
  DCR test for a dead `Let` in a closure body moves to S4. Accepted? (asked in: check) →
  Accepted. The parse form still allows any number of `_` until S4, and cannot produce a dead
  `Let` in a closure body.
- Q17 [answered] Two closure parameters with the same name (`|x, x| x`): `LOWER` accepts it today,
  and the body sees the second one. Report it at the second parameter, as for fundef
  parameters? (asked in: check S4) → Yes: an error at the second parameter, worded as for
  fundef parameters.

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
  them the names `__parseN`; a written closure gives them the source names.
- **D4. Parse form:** `ParseClosure { params: Vec<ParseClosureParam>, body: ParseBlock, span }`
  and `ParseClosureParam { name: Symbol, ty: Option<ParseType>, span }`, in
  `ast/node/closure.rs`. `ParseFold::fun: ParseClosure`; `ParseFoldFun` is removed. An
  expression body is a `ParseBlock` without statements. The printer writes `|a, b| e` when
  there are no statements, else a block; a typed parameter as `i32 a`.
- **D5. `SCP` desugars every bare fold function (Q13, Q14):** a name, an operator (via its
  overload name, as today) or a primitive `@p` becomes `|__parseN, __parseM| g(__parseN, __parseM)`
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
  2. Parameter 2 gets `meet_type(neutral, cell)` (Q15; on a tie it keeps the neutral's
     names). `fold_cells` already rejects cells that provably differ, so the meet exists;
     `expect` it. (S2 gives it the `fold_cells` cell, as today; S3 switches to the meet.)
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

- **SCP:** Examples: `fold(0, +, arr)` → `fold(0, |__parse1, __parse2| add(__parse1, __parse2), arr)`;
  add `fold(0i32, |a, b| (a + b) % m, arr)`. Edge cases: the `_` clause becomes "`_` is a
  wildcard in a type pattern; elsewhere it is an ordinary name"; add "A closure
  `|params| body` is parsed only as the function argument of `fold` (D7); `|` elsewhere is an
  error. A fold closure has exactly two parameters. An expression body ends at the `,` or `)`
  that ends the argument. `|(` is reserved for tuple parameters (Q5)." and "A bare fold
  function (a name, operator or primitive) becomes a closure with two fresh parameters
  `__parseN` (Q13, Q14); a `(` after it is an error (the hole syntax was removed)." Limitations:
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
  - TI: the cell parameter has the `fold_cells` cell type, as today; an early error
    (`fold(x, add, pair(x))`) types the parameters `Error` and does not panic.
  - Validator: a closure parameter used outside its closure breaks "use in scope".
  - CGL (JIT, `fold.rs`): all existing fold tests pass unchanged (they use bare names and
    holes); `fold(z, second, arr)` still returns a copy of the cell.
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
    function `x`", reported at the span of the bare name `x`; widening still converges and
    leaves one set of diagnostics (the `diags.truncate(mark)` path).
  - DCR: a dead `Let` in a closure body is removed; a `debug_print` in one is kept.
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
- [x] F1: fix S1 check nits. Reflow the edited `//!` headers to 100 columns
  (`ast/clone.rs:7`, `ast/validate.rs:13`, the ragged paragraph at `ast/validate.rs:37-40`).
  Drop the unused `k` parameter from the `closure(..)` test helper in `ast/node/closure.rs`
  (keep `k` in `untyped()`). Files: `ast/clone.rs`, `ast/validate.rs`, `ast/node/closure.rs`.
  Done when: `scripts/test.sh` is unchanged.
- [x] F2: fix F1 check nit. Reflow the whole second paragraph of the `//!` header in
  `ast/clone.rs` (lines 5-14) to 100 columns; line 8 is still 110 columns. Comment only.
  Files: `ast/clone.rs`. Done when: no `//!` line in `ast/clone.rs` exceeds 100 columns and
  `scripts/test.sh` is unchanged.
- [x] S2: `Fold` carries a closure (pure refactor). `Fold { neutral, fun: Closure<I>, arr }`,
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
- [x] F3: fix S2 check findings 2-5. (a) Add Q16 [answered] to Questions: S2's deviations
  are accepted. `TI::fold` keeps the placeholder-count error until S4 (the parse form still
  allows any number of `_`), and the DCR test for a dead `Let` in a closure body moves to S4.
  (b) Add to S4's step and test plan: that DCR test, the TI test "widening leaves one set of
  diagnostics" (the `diags.truncate(mark)` path), and removing the placeholder-count error.
  (c) S2 log: replace "`scripts/snapshot.sh` was not compared" with the checker's result (only
  fold printing and CGL IR differ; no stderr or exit code changed). (d) Reflow the long or
  ragged comment lines: `ast/validate.rs` `//!` header (about line 26), the comment in
  `ast/rebuild.rs` test `callee_sites_are_let_lhs...`, the test doc of
  `blocks_are_the_directly_nested_ones` in `ast/clone.rs`, and the "Folds (`fold.rs`)" bullet
  in `cg/llvm.rs`. Comments and docs only. Files: `doc/design/closures.md`,
  `ast/validate.rs`, `ast/rebuild.rs`, `ast/clone.rs`, `cg/llvm.rs`. Done when:
  `scripts/test.sh` passes and no edited comment line exceeds 100 columns.
- [x] F4: fix F3 check findings 1-3. Docs only. (a) Test plan: move "DCR: a dead `Let` in a
  closure body is removed; a `debug_print` in one is kept" and "widening still converges and
  leaves one set of diagnostics" from the S2 bullet to the S4 bullet, under DCR and TI.
  (b) Reflow the S4 step paragraph so no line exceeds 100 columns. (c) S2 check finding 6:
  add `opt/dead_code_removal.rs` (`//!` header names fold closure bodies as nested blocks) to
  S4's files and work, next to the DCR test. Files: `doc/design/closures.md`. Done when: the
  Test plan's S2 and S4 bullets match the Steps, and no line edited in this step exceeds 100
  columns.
- [x] S3: the cell parameter is the meet (Q15). `TI` types parameter 2 as
  `meet_type(neutral, cell)` (D9 step 2); the TI header says so. Files: `tc/type_infer.rs`,
  `cg/llvm/fold.rs` (tests). Done when: S3's tests pass and `scripts/test.sh` passes.
- [x] F5: fix S3 check findings 1-4. (a) `fold_start` calls `meet_type(neutral, &cells.ty)`,
  so on a tie parameter 2 keeps the neutral's pattern names (Q15). Update D9 step 2 and the
  S3 step text to that order. (b) TI tests: `i32[n]` neutral with `i32[m]` cells and
  `same(i32[k], i32[k])` types parameter 2 `i32[n]` and resolves `same@0`; add an `i32[5]`
  overload to the existing Q15 TI test, as the Test plan asks. Document that the JIT test
  `cell_parameter_is_the_meet` covers code generation only. (c) Reword the `//!` header of
  `tc/type_infer.rs` (lines 61-63): the cell is met with the neutral and never widens the
  accumulator (Q15, Q94). (d) rustfmt `tc/type_infer.rs`; reflow the test comment at line 849.
  Files: `tc/type_infer.rs`, `cg/llvm/fold.rs`, `doc/design/closures.md`. Done when: the new
  TI tests pass, `scripts/test.sh` passes, and `rustfmt --check` is clean on
  `tc/type_infer.rs`.
- [x] S4: closure syntax. `Token::Bar` (D6), `ParseClosure`/`ParseClosureParam` (D4),
  `ParseFold::fun: ParseClosure`, `ParseFoldFun` removed, the parser per D7 with the bare-name
  desugaring (D5), `LOWER` per D8 (replacing S2's `ParseFoldFun` lowering). `TI::fold` drops
  the placeholder-count error (Q16). New tests: DCR removes a dead `Let` in a closure body and
  keeps a `debug_print` in one (Q16); TI "widening leaves one set of diagnostics" (the
  `diags.truncate(mark)` path). The `//!` header of `opt/dead_code_removal.rs` names fold
  closure bodies as nested blocks. Header changes for SCP and LOWER. Test fixtures that use
  the hole syntax (`mad(k, _, _, m)` and similar in `tc/type_infer.rs`, `cg/llvm/*.rs`)
  become closures. Files: `scp/lexer.rs`, `scp/parser.rs`, `parse.rs`, `ast/node/closure.rs`,
  `ast/node/fold.rs`, `ast/node.rs`, `ast/show.rs`, `lower.rs`, `opt/dead_code_removal.rs`,
  those test fixtures. Done when: S4's tests pass and `scripts/test.sh` passes.
- [x] F6: fix S4 check findings 1-3. (a) Duplicate closure parameter names, per Q17
  (recommended: an error at the second parameter, worded as for fundef parameters), with a
  LOWER test and a line in the LOWER `//!` header. (b) LOWER test: in `fn g(i32[n] a)`,
  `|n, b| n + b` binds the closure's own `n` (the output contains `|n#2, b|` and
  `add?(n#2, b)`). (c) `Fold::validate` checks that the closure has exactly two parameters,
  with a validator test. Files: `lower.rs`, `ast/node/fold.rs` (or `ast/validate.rs`),
  `doc/design/closures.md`. Done when: the new tests pass and `scripts/test.sh` passes.
- [x] F7: fix F6 check findings 1-2. (a) Run rustfmt on `lower.rs`. (b) In
  `duplicate_closure_parameters_are_reported`, also assert that the error's span is on the
  second parameter, as `duplicate_parameters_are_reported` does for fundefs. Files:
  `lower.rs`. Done when: `rustfmt --check` is clean on `lower.rs` and `scripts/test.sh`
  passes.
- [x] S5: examples and docs. The Design's examples in `examples/basics` with host asserts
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

I checked the plan's claims against the code. `meet_type`, `fold_cells`, `PhaseId`/`__parseN`, `annotate`, `assign`/`represent`, `p.typed_var`, the per-VarId allocas in CGL, `Reached::visit_fold`, and the `rebuild_callee` uses in DR and `rebuild.rs` all exist and behave as the plan assumes. ATP only adds a prelude, so it does not need to know about closures.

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

### F1
Files: `ast/clone.rs`, `ast/validate.rs`, `ast/node/closure.rs`. Tests: 623 unit tests pass,
basics ok, cells ok.
Deviations: none.

### F2
Files: `ast/clone.rs` (comment only). Tests: unchanged (623 unit tests pass; basics and cells ok).
Deviations: none.

### S2
Files: `ast/node/fold.rs`, `ast/node.rs`, `ast/validate.rs`, `ast/visit.rs`, `ast/visit_mut.rs`,
`ast/rebuild.rs`, `ast/inv.rs`, `ast/show.rs`, `ast/clone.rs`, `lower.rs`, `tc/type_infer.rs`,
`tc/rules.rs` (doc, panic text), `cg.rs`, `cg/llvm.rs`, `cg/llvm/fold.rs`,
`cg/llvm/dispatch.rs` (doc). Tests: 625 unit tests pass, basics ok, cells ok. New: a LOWER test
(`g(x, _, _)` becomes a closure), validator tests (closure parameter out of scope, a bad callee
and an extra argument inside a closure body), a visit order test for `Fold`. Existing fixtures
and TI expectations updated to the closure printing. The checker compared `scripts/snapshot.sh` against S1: only fold printing and
the CGL IR (the body is inlined) differ; no stderr or exit code changed.
Deviations: (1) `TI::fold` still reports "a fold function takes exactly two placeholders `_`,
found N" (the parser allows other counts until S4), typing the parameters `Error` and walking
the body once. (2) The DCR test (dead `Let` in a closure body) is not written: the parse
form cannot produce a closure body with a dead `Let` until S4; it goes there. (3) `visit_mut.rs`
and `rebuild.rs` test expectations changed with the closure's extra variables. (4) `visit.rs`
test `bound_fold_args_are_uses` became `fold_visits_its_operands_then_its_closure`.

### F3
Files: `doc/design/closures.md` (Q16, S4 step, S2 log), `ast/validate.rs`, `ast/rebuild.rs`,
`ast/clone.rs`, `cg/llvm.rs` (comments only). Tests: 625 unit tests pass, basics ok, cells ok.
Deviations: none. One 101-column line remains at `ast/validate.rs:432`, a `should_panic`
string that cannot be wrapped.

### F4
Files: `doc/design/closures.md` (Test plan, S4 step). Tests: `scripts/test.sh` not rerun (docs
only). Deviations: none.

### S3
Files: `tc/type_infer.rs` (`fold_start` meets the cell with the neutral; header and `fold` doc;
test expectation now `_11: i32[5]` and a direct `foo@0` callee), `cg/llvm/fold.rs` (new JIT test
`cell_parameter_is_the_meet`). Tests: 626 unit tests pass, basics ok, cells ok. The CGL
`debug_assert` on the cell representation already existed from S2.
Deviations: none.

### F5
Files: `tc/type_infer.rs` (`fold_start` calls `meet_type(neutral, cell)`; header reworded; the Q15
test gets an `i32[5]` overload, so it resolves `foo@1`; new test
`cell_parameter_keeps_the_neutral_names_on_a_tie`; rustfmt), `cg/llvm/fold.rs` (JIT test doc says
it covers code generation only), `doc/design/closures.md` (D9 step 2, S3 step). Tests: 627 unit
tests pass, basics ok, cells ok. `rustfmt --check` is clean on `tc/type_infer.rs`.
Deviations: none.

### S4
Files: `scp/lexer.rs`, `scp/parser.rs`, `parse.rs`, `ast/node/closure.rs`, `ast/node/fold.rs`,
`ast/node.rs`, `ast/show.rs` (fixture), `lower.rs`, `tc/type_infer.rs`,
`opt/dead_code_removal.rs`, `cg/llvm/fold.rs`. Tests: 648 unit tests pass, basics ok, cells ok.
New: lexer `Bar`; SCP round trips and error cases; LOWER scope, outer-use and annotation tests;
TI annotation, accumulator-type, bare-local, early-error and widening-diagnostics tests; a DCR
closure-body test; JIT tests for `sum_mod`, a captured array and a nested closure. The
`mad(k, _, _, m)` fixture in `cg/llvm/fold.rs` became a closure; TI fixtures with bare names
changed from `_N` to `__parseN` parameter names.
Deviations: (1) `parse_prf_call`'s primitive table moved into a helper `Parser::prf`, so the
bare primitive `@p` can reuse it. (2) `Lower::annotate` takes the annotation kind (`what`) for
the message; the body message is unchanged. (3) `LOWER` lowers a fold's neutral, closure, then
`arr` (source order), so temporaries are numbered differently from S2; the `lower.rs` fixture
changed. (4) The JIT tests use primitives, since test programs have no stdlib. (5) Plan test
items not written as separate tests: the `|i32[n] a, i32 b|` annotation error is covered by
`closure_parameter_annotations`; the "`|i32[5] a, i32[5] b|` is proven" case is in
`closure_parameter_annotations_are_proven`.

### F6
Files: `lower.rs` (duplicate closure parameter error at the second parameter, checked in the
closure's own scope so shadowing an outer name stays legal; `//!` header; tests
`duplicate_closure_parameters_are_reported` and `a_closure_parameter_shadows_a_pattern_variable`),
`ast/node/fold.rs` (`Fold::validate` checks two parameters), `ast/validate.rs` (header rule
"fold closure arity" and a test). Tests: 651 unit tests pass, basics ok, cells ok.
Deviations: none.

### F7
Files: `lower.rs` (rustfmt; `duplicate_closure_parameters_are_reported` also asserts the
error's span is the second parameter). Tests: 651 unit tests pass, basics ok, cells ok.
Deviations: none.

### S5
Files: `examples/basics/src/basics.imp`, `examples/basics/src/main.rs`,
`examples/matmul/src/matmul.imp`, `doc/fold.md`, `doc/closure.md`, `doc/fixpoint.md`,
`doc/glossary.md`. Tests: 651 unit tests pass, basics ok (with host asserts for `sum_mod`,
`shadow`, `farthest`, `sum2`, `sum3`), cells ok.
Deviations: the Design's `f` is named `shadow`, because basics already has an `f`; `mod` (i32),
`dist` and `frt` are defined in basics, which does not use the stdlib.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 623 unit tests passed, 0 failed (4 new in closure.rs); basics ok; cells ok. There are no failures, pre-existing or new.

S1 does what it set out to do:
- `Closure<I>` walks per D2: the parameters as defs in order, then the body through `visit_block`/`visit_block_mut`.
- `clone_fresh` gives the parameters fresh `VarId`s through `c.def` and renames their uses.
- `show` uses the block layout per D12, so an empty body prints inline, the same as `Cond` through `close_block`.
- `RebuildNode` has no hook, `blocks()` returns the body, and `validate` is empty.
- `VarKind::ClosureParam` is added. Nothing outside tests matches `VarKind` without a wildcard, so no existing pass silently mishandles the new kind.
- The validator's `visit_closure` opens a scope, walks, then closes it, like `visit_partition`.
- The clone.rs header, the `defs` doc and the test match arm are all updated.
- Nothing creates a closure yet, so behaviour is unchanged.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/closures.md (Implementation log, S1): the log lists deviations, and its own template says "the user must approve them before check". None of them has a matching answered question in Questions. The deviations are two `#[cfg(test)]` helpers (`show_with` in ast/show.rs, `with_clone_fresh` in ast/clone.rs) and the edit to show.rs, which is not in S1's file list. They are harmless, and they are needed because `Printer` and `CloneFresh` have private fields. Fix: record a question (for example Q16) with the user's approval, or have the user approve them before check.
2. [nit] Two edited `//!` header lines are about 115 characters long, and rustfmt does not wrap comments:
   - /home/jordy/Documents/imp-lang/imp_lang/src/ast/clone.rs:7 ("...inside the copied types are")
   - /home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs:13 ("...or a closure parameter. A variable")
   The paragraph edited at validate.rs:37-40 is now ragged: it has a short line ("...go out of scope at"). Fix: reflow these to 100 columns.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/closure.rs: the test helper `closure(k, x, y, z)` takes `k` and only returns it unchanged in a tuple. Fix: drop `k` from the helper and keep it in `untyped()`.
4. [test] The validator's closure scope (D11) has no test in S1. A closure parameter used outside its closure should break "use in scope", but nothing exercises that yet. The Plan defers this test to S2, which is acceptable because nothing can build a closure inside a `Fold` yet. S2 has to add it.
5. [nit] `Closure`'s `RebuildNode` impl has no test. The Plan did not ask for one, and the impl is trivial.

The `FoldFun` references in the visit.rs and validate.rs headers are left as they are, correctly, for S2.

### F1 2026-12-17

Verdict: changes needed
Tests: scripts/test.sh gives 623 unit tests passed, 0 failed, basics ok, cells ok. This is the same as after S1, so the "Done when" holds. There are no pre-existing failures.

Findings (most severe first):
1. [nit] imp_lang/src/ast/clone.rs:8: the reflow did not fix the long line, it only moved it down one line. Line 7 now ends at "inside", and line 8 is 110 columns long ("//! the copied types are renamed to match. Variables defined outside the block are renamed by the starting map"). F1 exists to bring this header to 100 columns, so this part of the step is not done. Fix: reflow the whole paragraph (lines 5-14) to 100 columns, so "by the starting map" joins the "`outer`: ..." line.

The rest of the step is correct:
- imp_lang/src/ast/validate.rs:13 and :37-40 are now under 100 columns, and the paragraph is no longer ragged. The only other line over 100 columns in validate.rs is a test string at :432 (101 columns), which was already in HEAD and is not a comment.
- imp_lang/src/ast/node/closure.rs: the `closure(x, y, z)` helper now returns `Closure<I>` directly, `untyped()` keeps `k`, and the helper's `///` doc is updated.
- Nothing outside the three planned files changed, apart from the design doc's Plan and log entries. The log says "Deviations: none", which matches the diff.

### F2 2026-12-17
Verdict: pass
Tests: scripts/test.sh: 623 unit tests passed, 0 failed. basics ok, cells ok. Same result as S1/F1, with no pre-existing failures.
Findings:
1. [nit] doc/design/closures.md (Implementation log): F2 has no log entry. The log stops at F1, and the Plan marks F2 `[x]`. Fix: add an entry like "### F2 / Files: `ast/clone.rs`. Tests: 623 pass, basics ok, cells ok. / Deviations: none."

What I checked: F2 only reflows lines 5-14 of the `//!` header in imp_lang/src/ast/clone.rs. The words are the same as in HEAD in the same order, and only the line breaks changed. No `//!` line in the file is now longer than 100 columns (the longest is 96). No code changed, and nothing outside the plan changed in this file.

### S2 2026-12-17
Verdict: pass (with docs fixes)
Tests: scripts/test.sh: 625 unit tests passed, 0 failed; basics ok; cells ok. No pre-existing failures. I also compared scripts/snapshot.sh output for HEAD (S1, extracted with `git archive` into my scratchpad) against the working tree. 96 files differ. For lower/ti/dr/cf/dcr the only change is fold printing (closure layout and renumbered variables). The other differing files are cgl/vo/so: the IR changes because the closure body is now inlined. No stderr or exit code changed anywhere, so the "Done when" holds.

What I checked and found correct:
- `Fold` walks, clones, rebuilds and prints per D2/D12, and `blocks()` returns the closure body.
- LOWER puts bound arguments in the outer scope and makes each `_` a `ClosureParam`.
- TI's `visit_closure_mut` does nothing. Its early-error path types the parameters `Error` and walks the body once. Its widening loop truncates diagnostics per iteration.
- CGL assigns the accumulator and cell to the parameter slots, inlines the body, and `debug_assert`s the cell's representation. `Reached::visit_fold` is removed; the default walk finds the wrapper calls.
- The validator has its closure-scope test.
- My test programs behave as expected:
  - Errors at the fold span: an unknown name, a tuple bound argument, `add(_)`.
  - These compile through CGL without panics: a fold inside a comprehension, a fold inside an `if`, a fold as a bound argument of another fold, and `second`.

Findings (most severe first):
1. [docs] doc/design/closures.md: the "### S2" log entry is at the end of the file, under "## Check report", not under "## Implementation log". Move it there.
2. [docs] doc/design/closures.md (S2 log): the Plan's own template says deviations need user approval, but none of the four has an answered question. The two that matter:
   - (1) TI still has the placeholder-count error, where D9 says "the placeholder count error goes away".
   - (2) The Plan's S2 DCR test is moved to S4.

   Both are reasonable, because S2's parse form still allows any number of holes and cannot produce a dead `Let` in a closure body. Still, record them as a question (e.g. Q16) or get the user's approval. Also, the log says "snapshot.sh was not compared", but that is one of S2's "Done when" criteria. I compared it (see Tests), so the log can say so.
3. [test] tc/type_infer.rs: the Plan asks for a test that "widening leaves one set of diagnostics", and none exists. In S2 it cannot be tested from source: the body is one call, so any body diagnostic makes the result `Error` and ends the loop before widening. Move it explicitly to S4, where the `diags.truncate(mark)` path becomes reachable. The early-error case is covered by the existing `fold(x, add, pair(x))` case in the tuple-operand test.
4. [nit] imp_lang/src/ast/validate.rs:26: the `//!` line "as the family's base signature has types for a `Wrapper`. In `Program<Untyped>` a wrong count is a user error, which `TI`" is about 125 columns. Reflow it.
5. [nit] Ragged or long comment lines:
   - imp_lang/src/ast/rebuild.rs, in the test `callee_sites_are_let_lhs...`: the comment is 104 columns.
   - imp_lang/src/ast/clone.rs, test doc of `blocks_are_the_directly_nested_ones`: the break after "and the" is ragged.
   - imp_lang/src/cg/llvm.rs, "Folds (`fold.rs`)" bullet: the break after "(no call); a non-scalar cell is a copy of its part" is ragged.
6. [nit] imp_lang/src/opt/dead_code_removal.rs:3: the header says nested blocks are "(conditionals and comprehensions)". Fold closure bodies are now nested blocks too, and DCR handles them through the generic walk, so the header should name them. This file is not in S2's list, so it can go into S4 or S5.
7. [nit] imp_lang/src/tc/type_infer.rs `fold`: the parameter count is now checked before the neutral and array types. So a fold with 3 placeholders and a failed neutral now reports "takes exactly two placeholders", where before it stayed silent with FromErrorOperand. This is harmless, and S4 removes the check.

Design-level: nothing new. D9's re-typing of the body per widening iteration is (iterations)^depth for nested folds, as the Plan already acknowledges.

### F3 2026-12-17

Verdict: changes needed (docs only; the code and comment parts of F3 are correct)
Tests: scripts/test.sh: 625 unit tests passed, 0 failed. basics ok, cells ok. No pre-existing failures.

What I checked and found correct:
- (a) Q16 is in Questions, marked answered, and its wording matches the S2 deviations.
- (c) The S2 log now gives the snapshot comparison result. It also now sits under "Implementation log", which fixes S2 check finding 1 as a side effect.
- (d) The reflows:
  - `ast/validate.rs`: the `//!` header, including the argument-count bullet that was about line 26.
  - `ast/rebuild.rs`: the comment in `callee_sites_are_let_lhs...`. It is now correct: site 10 is `sum` in the fold closure of `sample()`.
  - `ast/clone.rs`: the test doc of `blocks_are_the_directly_nested_ones`.
  - `cg/llvm.rs`: the Folds bullet.
  - None of the four `.rs` files has a comment line over 100 columns. The only remaining 101-column line is the `should_panic` string at `validate.rs:432`, as the log says.
- The F3 log entry ("Deviations: none") matches the diff.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/closures.md, Test plan: item (b) is only half done. The S4 Steps entry gained the DCR test, the widening-diagnostics test and the removal of the placeholder-count error. The "### Test plan" section did not change:
   - The **S2** bullet still lists "DCR: a dead `Let` in a closure body is removed; a `debug_print` in one is kept" and "widening still converges and leaves one set of diagnostics".
   - The **S4** bullet lists neither test.

   The S4 implementer reads the test plan, so these two tests could be missed again. Fix: move both items from the S2 test-plan bullet to the S4 bullet, under DCR and TI.
2. [nit] /home/jordy/Documents/imp-lang/doc/design/closures.md:518: the S4 step line that F3 edited is now 138 columns and ragged ("...Header changes for SCP and LOWER. Test fixtures that use the hole syntax (`mad(k, _, _, m)` and similar in"). F3's "Done when" says no edited line exceeds 100 columns. That is worded for comments, but it is the same rule. Fix: reflow the S4 step paragraph.
3. [nit] S2 check finding 6 was not carried forward. It says the `//!` header of `opt/dead_code_removal.rs` should name fold closure bodies as nested blocks, "into S4 or S5". F3 covered findings 2-5 only, and no step in the Plan picks up finding 6. Fix: add `opt/dead_code_removal.rs` (header) to S4's file list, next to the DCR test that already moved there.

### F4 2026-12-17

Verdict: pass
Tests: scripts/test.sh gives 625 unit tests passed, 0 failed, basics ok, cells ok. There are no failures, pre-existing or new. The F4 log says the run was skipped because the step is docs only, so I ran it.

F4 meets all three "Done when" criteria in /home/jordy/Documents/imp-lang/doc/design/closures.md:
- (a) The Test plan's S2 bullet no longer lists the DCR test or the widening test. The S4 bullet now has the widening test, with the `diags.truncate(mark)` path, under TI, and the DCR test on its own line.
- (b) The S4 step paragraph is reflowed, and no line in it is over 100 columns.
- (c) S4's file list and work now include `opt/dead_code_removal.rs` and its `//!` header change, next to the DCR test.

Nothing outside the design doc changed in this step. The S2 and S4 test-plan bullets now match the Steps. The removal of the placeholder-count error is step work rather than a test, and the S4 SCP-error test `|a| a` covers the arity case.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/doc/design/closures.md:631: one line in the S2 log is 130 columns and the paragraph is ragged ("...The checker compared `scripts/snapshot.sh` against S1: only fold printing and"). F3 edited this line and the F3 check missed it; F4 did not touch it. Fix: reflow it at the next edit of the doc. It does not block anything.

### S3 2026-12-17

Verdict: changes needed (small)
Tests: scripts/test.sh: 626 unit tests passed, 0 failed; basics ok; cells ok. No failures, so nothing pre-existing to set aside.

S3 is the `meet_type` line in `fold_start`, the TI header and `fold` doc, the updated expectation in `fold_split_errors`, and the new JIT test. It matches Q15 and D9 step 2. The CGL `debug_assert` from D10 is in place, and the log's "Deviations: none" is accurate. Rank-0 still works: `fold(x, add, i32[n])` gives `|_6: i32, _7: i32|` with `add@5`.

Findings:
1. [design] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:384: `meet_type(&cells.ty, neutral)` puts the cell first. `meet_type` is not symmetric on ties: two different pattern variables keep `a`, and when neither rank is known it returns `a` (rules.rs:676-680). So the parameter gets the cell's names, not the neutral's. Tried on two functions:
   - `fn f(i32[n] x, i32[j,m] y) { fold(x, same, y) }` with `same(i32[k] a, i32[k] b)` types the closure `|_14: i32[n], _15: i32[m]|` and resolves to `same@wrapper`.
   - `fn g(i32[d:shp] x, i32[e:shp2] y)` gives parameter 2 the type `i32[_:_]`, not `i32[d:shp]`.
   The split check guarantees at run time that the cell has the neutral's shape, so the neutral's names are the more useful choice. That is Q15's intent. With them, `same@0` resolves statically and an annotation can name the same type. Fix: call `meet_type(neutral, &cells.ty)` and add a TI test for the `i32[n]`/`i32[m]` case (expect `_: i32[n]` and `same@0`).
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs:317 (`cell_parameter_is_the_meet`): this JIT test would also pass without S3. Before S3 the cell `i32[m]` resolves `foo` through the run-time-checked wrapper, which gives the same result. Only the TI test at type_infer.rs:849-858 catches a regression. Also, the Test plan asks for an overload "on `i32[5]`" in TI, but the TI test uses `foo(i32[n], i32[n])`. Suggested fix: add an `i32[5]` overload to the TI test, or check that the JIT test's IR has a direct call rather than the wrapper. Otherwise, document that the JIT test only covers code generation.
3. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:61-63: the `//!` header still says "A less precise cell is accepted as it is". Since S3 the cell parameter is met with the neutral. Reword to: "the cell is met with the neutral and never widens the accumulator (Q15, Q94)".
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:101: the import line is 110 columns, and `rustfmt --check` reports it. The format hook skipped it because the file was not clean in HEAD. The new test comment at line 849 is 101 columns. Run rustfmt and reflow the comment.

### F5 2026-12-17

Verdict: pass
Tests: scripts/test.sh gives 627 unit tests passed, 0 failed; basics ok; cells ok. No pre-existing failures.

All four S3 check findings are fixed, and every F5 "Done when" criterion holds:
- (a) `fold_start` (/home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:384) now calls `meet_type(neutral, &cells.ty)`. D9 step 2 and the S3 step text both give the same order, and D9 adds "on a tie it keeps the neutral's names". I tried the AUD case from the S3 check, `g(i32[d:shp] x, i32[e:shp2] y) { fold(x, add, y) }`: parameter 2 is now `i32[d:shp]`, not `i32[_:_]`.
- (b) Both new TI tests would fail if the meet went back to cell-first:
  - `cell_parameter_keeps_the_neutral_names_on_a_tie` expects `|_14: i32[n], _15: i32[n]|` and `same@0`. With the cell first it would get `i32[m]` and the wrapper.
  - The Q15 test in `fold_split_errors` now has the `i32[5]` overload and expects `foo@1`.
  - The doc of the JIT test `cell_parameter_is_the_meet` says it covers code generation only.
- (c) The `//!` header (type_infer.rs:63-67) now says the cell is met with the neutral and never widens the accumulator (Q15, Q94).
- (d) `rustfmt --check` is clean on type_infer.rs, and no comment line in it is over 100 columns.
- The F5 log's "Deviations: none" is accurate. No files outside the plan were changed.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs:318: F5 added the sentence "This covers code generation only; the typing is tested in `tc/type_infer.rs`" at the end of line 318 without reflowing it. That line is now 140 columns. rustfmt does not wrap doc comments, so the hook will not fix it. Fix: reflow the doc comment (lines 317-319) to 100 columns.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:340-345: the `fold` doc paragraph is ragged: line 342 ("provably fails. The body is walked, and its result is joined") is short. It also does not mention the tie rule, which the Plan's D9 does. Fix: reflow it, and optionally add "on a tie it keeps the neutral's names".

Pre-existing, outside F5, for TODO.md if it is not already there: the type of a call to a function with segment patterns loses the segment. For `add(i32[d:shp] a, i32[d:shp] b) -> i32[d:shp]`, `add(x, x)` with `x: i32[d:shp]` resolves to `add@0` but gets the type `i32[_:_]`. In a fold this widens the accumulator to `i32[_:_]`, and the second iteration then resolves `add@wrapper`. This comes from `type_of_call`, not from this step.

### S4 2026-12-17

Verdict: pass (one design gap below should become a question before S5)
Tests: scripts/test.sh: 648 unit tests passed, 0 failed; basics ok; cells ok. No pre-existing failures.

I also ran the Design's `f` (shadowing), `sum_mod`, the nested closure, and `|n, b| n + b` (a parameter shadowing the pattern variable `n`) through TI with run.sh. All of them type as the Design says: `x#2` shadows the argument `x`, `let x` becomes `x#3`, the later `s + x` uses the argument, the nested closure uses the outer `y`, and the parameter is `n#2`.

Findings (most severe first):
1. [design] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:319 (`Lower::closure`): duplicate closure parameter names are accepted without any error. `fold(0i32, |x, x| x, a)` lowers to `|x, x#2| { x#2 }`, so the body silently gets the cell. A fundef with `fn f(i32 x, i32 x)` is reported ("A duplicate parameter name ... is reported at the second parameter", lower.rs header). The Design (Q7) allows shadowing an outer name, but it does not say anything about two parameters with the same name. Suggested fix: record a question in the design doc, then probably report this the same way as for fundef parameters, at the second parameter, and add a LOWER test.
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs (tests): the Plan asks for a LOWER test that `fn g(i32[n] a)` with `|n, b| n + b` lowers to the parameter. That test is missing, and deviation (5) in the log does not mention it. `closure_parameter_annotations` only checks the error messages. The behaviour itself is correct (I checked it manually). Suggested fix: add an assertion that the output contains `|n#2, b|` and `add?(n#2, b)`.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs (`fold`, `unreachable!`) and /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs (`panic!`): the rule that a fold closure has exactly two parameters is now enforced only by SCP. The flat-form validator does not check it. Optional: add a check to `Fold::validate` so that a broken rewrite fails in validation and not with a panic in TI or CGL.
4. [nit] /home/jordy/Documents/imp-lang/examples/matmul/src/matmul.imp:62: the commented-out closure was deleted, but the Plan schedules that for S5. /home/jordy/Documents/imp-lang/examples/mandelbrot/src/mandelbrot.imp and /home/jordy/Documents/imp-lang/imp_core/src/array.rs (a TODO comment with the typo "insteaf") are also changed in the working tree, and no step plans them. They may be the user's own edits. If so, ignore this.
5. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs, doc of `cell_parameter_is_the_meet`: the line is longer than 100 columns. It comes from F5, not S4, so I only note it.

Every S4 item in the Plan is met:
- Lexer: `Token::Bar` (D6).
- Parse form: `ParseClosure`/`ParseClosureParam` (D4); `ParseFoldFun` is removed.
- Parser (D7): every error message the Plan lists, and the desugaring of bare names, operators, `||` and primitives with `__parseN` (D5).
- LOWER (D8): scope and the "closure parameter annotation" message.
- TI: the placeholder-count error is gone.
- DCR: the header names fold closure bodies, and the closure-body test is in.
- The TI widening-diagnostics test actually goes through the `truncate` path, because `foo` returns `i32[_]`, which widens the accumulator.
- The SCP, LOWER, DCR and `fold.rs` docs match the code. rustfmt is clean on the touched files.

The log's deviations (1)-(4) are implementation details or follow from the planned tests, so none of them needs a question.

### F6 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 651 unit tests passed, 0 failed; basics ok; cells ok. No failures, so none are pre-existing.

F6 meets its three "Done when" criteria.
- (a) `Lower::closure` reports a duplicate parameter only within the closure's own scope, so a parameter can still shadow an outer name (Q7). The message is the same as for fundef parameters, and it is reported at the second parameter, as Q17 asks. I checked this by hand: `|x, i32 x| { let x = x; x }` gives one error, `duplicate parameter `x``, with the span on `i32 x`. The test and the LOWER `//!` header line are both there.
- (b) The test `a_closure_parameter_shadows_a_pattern_variable` checks both `|n#2, b|` and `add?(n#2, b)`.
- (c) `Fold::validate` now enforces the "fold closure arity" rule, and the validator's `//!` header lists it. The test `fold_closure_with_one_parameter` covers it.

Q17 is recorded as answered. The implementation log lists no deviations, which matches the diff. Besides the planned files, F6 also edits `ast/validate.rs`, which the plan allows ("or `ast/validate.rs`").

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:324: the file is not rustfmt-clean. `rustfmt --check` wants `self.env.last().is_some_and(...)` split as a chain. The file was clean in HEAD, so the format hook should have caught this. Fix: run rustfmt on lower.rs.
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:536: `duplicate_closure_parameters_are_reported` checks only the message. The header and Q17 promise the error is reported at the second parameter, but nothing tests the span. The fundef test `duplicate_parameters_are_reported` (line 743) does check its span. Fix: assert the span the same way.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs:794: the `should_panic` expected string makes the line 110 columns. There is a similar existing case at line 433 (101 columns), so this is acceptable. Shortening the expected text to a prefix would also work.

### F7 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 651 unit tests passed, 0 failed; basics ok; cells ok. The LOWER tests also pass on their own (25 passed). No failures, so none are pre-existing.
Findings: none. Both "Done when" criteria are met:
- (a) `rustfmt --check --edition 2024` reports nothing to change in /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs.
- (b) `duplicate_closure_parameters_are_reported` (/home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:540) now checks that the error's span covers exactly the second `x` in `|x, x|` (`rfind("x, x") + 3`, length 1). That matches `duplicate_parameters_are_reported` at line 751. If the error were reported at the first parameter, the test would fail. The span is one character because the closure parameter has no type, while the fundef test's span covers `i32 x`. This difference is correct.
The implementation log for F7 lists no deviations, and I found none.

### S5 2026-12-17

Verdict: pass (two small docs/test nits)
Tests: scripts/test.sh: 651 unit tests passed, 0 failed; basics ok; cells ok. No failures.

S5's files and "Done when" are met. The basics example covers the Design's examples with host asserts: `sum_mod` gives 1 for [5,7,9] and 0 for an empty frame, `shadow` (the Design's `f`) gives 101, `farthest` gives [2., 3.], and `sum2` and `sum3` give 6. The changes to doc/closure.md, doc/fixpoint.md, the glossary and matmul.imp match the plan. The only logged deviations are a rename and helper definitions, and neither needs a question.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/fold.md:51-53: the leftover sentence "Thus, writing `+` means the same as `|a, b| a + b`." now sits before the paragraph that introduces bare names and closures. The "Thus" refers to nothing, and the next paragraph says the same thing again ("A bare name `g` is shorthand for ..."). Suggested fix: delete the line, or move it after the shorthand sentence as an example.
2. [test] /home/jordy/Documents/imp-lang/examples/basics/src/main.rs:51-55: the test plan asks for `sum([1, 2, 3]) == 6` next to `sum2` and `sum3`, but only `sum2` and `sum3` are asserted on [1, 2, 3]. The existing generic `sum(i32[d:shp])` is still asserted on other inputs, so the bare-`+` case is covered. Suggested fix (optional): add `assert_eq!(sum(abc()).unwrap(), 6)` so all three spellings are checked on the same input.
3. [nit] Two files outside S5's file list (and every other step's) are changed in the working tree:
   - /home/jordy/Documents/imp-lang/examples/mandelbrot/src/mandelbrot.imp: a comprehension is reformatted.
   - /home/jordy/Documents/imp-lang/imp_core/src/array.rs:3: a `/// TODO: ... insteaf ...` comment, with a typo.
   The implementation log does not mention either, so they are probably the user's own edits. Confirm, and keep them out of this feature's change set if they are unrelated.

I spot-checked the Design's left-fold pitfall example `fold(0i32, |acc, x| acc + x * x, a)` up to TI, and it type-checks as the Design expects. It needs no separate diagnostic.

### Feature 2026-12-17

Verdict: pass

Tests: `scripts/test.sh` reports 651 unit tests passed, 0 failed; basics ok; cells ok. There are no failures, pre-existing or new.

The steps fit together and match the Design:
- **Parsing (SCP):** `|` is a token again. A closure is parsed only in fold's function position, and the error messages match D7. Bare names, operators, `||` and `@p` become `__parseN` closures.
- **Lowering (LOWER):** each closure is its own scope. Shadowing works (Q7), duplicate parameters are reported at the second one (Q17), and annotations go through the body-annotation rules (Q9).
- **Typing (TI):** the closure is typed in place. The cell parameter is the meet with the neutral (Q15), widening keeps only the last iteration's diagnostics, and an early error walks the body once with both parameters typed `Error`.
- **Code generation (CGL):** the body is inlined per cell, with no call. `Reached` finds the calls in the body through the default walk.
- **Validator and DCR:** the validator scopes closure parameters to their closure and checks the arity is 2. DCR treats a closure body as a nested block.

I also tried programs by hand and none of these showed a problem:
- a nested closure that shadows the outer closure's parameter;
- `fold(false, ||, a)` and `fold(0i32, @addSxS, a)`;
- an annotated `|i32 x, i32 y|` with an AUD array;
- a cell neutral `i32[d:s]` with a rank-1 array, through CGL in a debug build (the representation `debug_assert` holds);
- a body that returns a tuple ("changes the accumulator's type");
- `|a, b| a | b` and `|a, b,|` (both syntax errors);
- `|x, y| x, x` (the arr is resolved outside the closure scope, so `x` is undefined, as intended);
- `debug_print` and a `Cond` inside a body.

The SSA form is preserved: TI re-walks the body without adding `Let`s, and `clone_fresh` gives the parameters fresh ids.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/closures.md (Implementation log): three steps list deviations that have no matching answered question. Q16 covers only S2 and Q17 only F6. These are small and look harmless, but the log template requires user approval.
   - S1: the test helpers `show_with` and `with_clone_fresh`, and the edit to `show.rs` (also flagged by the S1 check).
   - S4 (1)-(5): the `Parser::prf` helper, the `what` parameter of `annotate`, lowering in the order neutral/closure/arr, JIT tests written with primitives, and two plan tests folded into others.
   - S5: `f` renamed to `shadow`, and local `mod`/`dist`/`frt` helpers.
   Fix: record one answered question approving them, or get the user's sign-off.
2. [docs] /home/jordy/Documents/imp-lang/doc/fold.md:50: "Thus, writing `+` means the same as `|a, b| a + b`." comes before closures and bare names are explained, so "Thus" points to nothing. It is a leftover of the old `+(_, _)` paragraph. Fix: delete it, or move it after "A bare name `g` is shorthand for ...".
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fold.rs:318: the doc comment of `cell_parameter_is_the_meet` is 140 columns wide (added in F5). Fix: reflow it to 100 columns.
4. [nit] Three changes are outside every step's file list and are probably your own edits:
   - /home/jordy/Documents/imp-lang/imp_core/src/array.rs:3 adds a TODO comment with the typo "insteaf".
   - /home/jordy/Documents/imp-lang/examples/mandelbrot/src/mandelbrot.imp:133 reformats a comprehension.
   - /home/jordy/Documents/imp-lang/imp_lang/src/ast/inv.rs adds blank lines between associated types.

   Fix: confirm they are intended, or leave them out of the feature.
5. [design] Q15 means TI types the cell parameter with the neutral's pattern names. In `fold(x: i32[n], same, [y: i32[m] ...])`, TI then treats `m` as `n` inside the body, so overload choice and annotation proofs rely on the run-time split check (`FoldSplit`). This is what the Design decided. The consequence is that a static proof in the body holds only if that check passes, and doc/fold.md does not mention it. Consider one sentence there for users.

The `__parseN` parameter names can show up in TI messages, for example in annotation or type errors inside a desugared bare call. This is acceptable for now.
