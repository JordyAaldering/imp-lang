# ast-refactor

**Stage:** refine

## Summary

Redesign the AST and the traversal mechanism before more features are built on them. The
current structure is described in [../architecture.md](../architecture.md). This doc collects
its strengths and weaknesses and the alternatives to discuss, ending in the questions to settle
in the design stage.

This is a compiler-internal feature: the "design" is the Rust API of the AST and of
traversals, not language syntax.

**Priorities, in order (from the user):**

1. **Convenience for phase implementers.** A phase implements only the nodes it needs, with
   little boilerplate. The design must scale: adding a new compiler phase in the future (and,
   less often, a new node or a new representation) should be relatively easy.
2. **Type safety.** Catch mistakes in the AST as early as possible, preferably at compile time.
3. **Performance** matters, but it is not the main goal.

A more complicated internal implementation of the AST or the traversal machinery is acceptable
if it serves the first two priorities.

## Questions

- Q1 [answered] Should the pipeline's invariants stay enforced by the type system (`Invariant`), or are debug-mode validators between phases enough? (asked in: design) → Both. Types for every property that changes the representation (names → ids, nested → flat operands, call names → `FundefId`, optional → known types). Debug-build validators for what types cannot express (single assignment, scoping, argument counts). No gap like today's `FLT`→`SSA`.
- Q2 [answered] Do we keep one tree-shaped AST all the way to codegen, or move to a separate flat IR after `SSA`, built for optimisation (with-loop folding, scalarisation) and for an LLVM backend later? (asked in: design) → Separate representations, three in the end: (1) the **AST** for parsing, desugaring, and type patterns; (2) the **IR**, the most type-safe representation, for type checking and the main optimisation cycles; (3) a **codegen representation** with fewer structural rules, made for generating C or LLVM. Claude had recommended one AST for now (the post-SSA AST is already IR-shaped, and two node sets cost more `show`/walk code); the user chose the split. Claude agrees the third is needed, but for explicit memory management (reference counting, reuse, in-place updates) and for lowering comprehensions to loop nests. Removing flattening helps little: C compilers do not care, and LLVM wants flat SSA anyway. This feature builds (1) and (2). (3) gets its nodes with the first feature that needs it; until then codegen reads `IR<Typed>`. Where to split (1) from (2): Q6.
- Q3 [answered] References into typed arenas (`&'ast` + `RefCell`), or index handles (`VarId`, `ExprId`) with side tables? (asked in: design) → `VarId` handles into a per-fundef `IndexVec<VarId, VarInfo>`. Expressions are owned inline by their statement, with no `ExprId`. Per-variable data that only some phases need goes in side tables keyed by `VarId`. An SSA def link is a def-map lookup, not a pointer.
- Q4 [answered] Should we add snapshot tests of the `show` output per phase before refactoring, as a safety net? (Claude recommends yes.) (asked in: design) → No. The current compiler is broken or partly implemented, so preserving its output is not a goal. The goal is a smart, safe, scalable AST. Deterministic output (weakness 3) remains a design goal.
- Q5 [answered] Is `Printf` a permanent debugging statement, or will it go once the host can inspect values? (asked in: design) → Permanent, but not part of the semantics. Likely renamed `debug_print` (after Rust's debug-only helpers). It is only available in debug builds. There is no guarantee of when a print runs: it may be moved, and inside a (parallel) tensor comprehension the order is unspecified. It is a deliberate exception in an effect-free language, purely for debugging.
- Q6 [answered] Where is the tree AST lowered to the IR? (asked in: design) → At `SSA`. `FLT` and `SSA` merge into one lowering, AST → IR. `SCP`, `CTP`, `ATP` run on the AST. `VO`, `SO`, `TI`, `DR` and everything after run on the IR. IR invariants: `Untyped` → `Typed` (via `DR`).
- Q7 [answered] Do traversals still need per-node return values (`ExprOut`/`DeclOut`)? (asked in: design) → No. In the style of `syn`: `Visit` (`&`), `VisitMut` (`&mut`, may replace a node in place), and `Fold` (by value, changes the invariant; renamed `Rebuild` after the design review). Results go in the traversal struct or in side tables keyed by `VarId`.
- Q8 [answered] Should function arguments become ordinary variables? (asked in: design) → Yes. Parameters are `VarId`s, and an operand is always a `VarId`. `Id::Arg`/`Id::Var` go away.
- Q9 [answered] Should the AST drop the `Invariant` parameter? (asked in: design) → Yes, the AST is not generic. The user expects up to three representations eventually: a name-based AST after parsing, the IR for type checking and optimisation, and possibly a codegen-ready representation for C/LLVM. The third is out of scope here; the design only keeps another lowering cheap.
- Q10 [answered] How are the walks written? (asked in: design) → Hand-written `walk_*` functions that destructure every node without `..` and match exhaustively, so a new field or variant is a compile error in every walk that misses it.
- Q11 [answered] Where does the shape prelude live after lowering? (asked in: design) → As ordinary leading statements of the IR body, plus `Fundef::pattern_vars: Symbol → VarId`. The AST keeps a separate `shape_prelude`, because `ATP` produces it.
- Q12 [answered] May `DCR` delete a `debug_print` together with otherwise dead code? (asked in: design) → No. A print is a root: it keeps its operand and enclosing region alive (debug builds only, since release builds drop prints at lowering).
- Q13 [answered] Spans and diagnostics: spans on every AST `Expr` and on IR `Stmt`/`VarInfo`, and one `Diagnostic` type, with panics only for compiler bugs. Agreed? (asked in: design) → Yes, as drafted.
- Q14 [answered] Adopt the proposed glossary names in this refactor (extent/segment patterns for `FixedDim`/`VarDim`/`FixedShape`/`VarShape`, `debug_print` for `Printf`, instance), and add the new terms AST, IR, lowering, side table? (asked in: design) → Yes, all of them. The glossary is updated. The code keeps the old names until the refactor renames them.
- Q15 [answered] (design review, finding 2) Dispatch wrappers are generated by `CGC` and are not fundefs. What does a typed call refer to? (asked in: design) → `Callee::Instance(FundefId) | Callee::Wrapper(FamilyId)`. Wrappers stay a codegen concern. Turning them into IR fundefs can come with decision-tree dispatch or specialisation.
- Q16 [answered] (design review, finding 6) What switches `debug_print` on? (asked in: design) → An `imp_lang` CLI flag `--debug-print`, independent of how the compiler itself was built. `build.rs` passes it when the host's `PROFILE` is `debug`, so by default it follows the host build like Rust's `debug_assertions`.
- Q17 [answered] (design review, finding 7) What does a type annotation on an assignment mean, and where does it live in the IR? (asked in: design) → A check: the inferred type must be at least as precise as the declared one, statically where possible and at runtime otherwise. In the IR it is `VarInfo::declared: Option<Type>`, checked by `TI`. An annotated copy `T y = x;` lowers to `Let y = Copy(x)`, so the annotation has its own variable. *Revised by Q27:* `declared` and `Copy` are replaced by the `Check` expression.
- Q18 [answered] (design review, findings 1 and 8) Who resolves calls? (asked in: design) → `TI`. It resolves every call and fold, records the target in a side table keyed by the call site (the `lhs` of the `Let` whose rhs holds the call), and reports "no matching instance" as a diagnostic. `DR` is a `Rebuild<Untyped, Typed>` that only applies the table, so it cannot fail. *Revised after Q19:* phases communicate only through the program, so the result is stored in the IR rather than in a separate table: `Untyped::Callee = CallTarget { name, resolved: Option<Callee> }`, filled by `TI` and unwrapped by `DR`, the same pattern as `Option<Type>`.
- Q19 [answered] (second design review, finding 1) How does `compile()` run a phase? (asked in: design) → Through a phase driver. A phase is a plain function, `fn(&mut R, &Ctx) -> Result<(), Vec<Diagnostic>>`, or by value for a lowering or `Rebuild`. The driver sets the phase for `-d`, stops at `-b` with the right `show`, runs the validator, and collects diagnostics. `PhaseInfo` is dropped.
- Q20 [answered] (second design review, finding 2) Do IR phases run per fundef by default? (asked in: design) → Yes. `ir::each_fundef_mut` hands each fundef over as a `FundefMut`, with its borrows already split. Whole-program phases take `&mut Program`. `Visit`/`VisitMut` start at `Block`.
- Q21 [answered] (second design review, finding 3) Should `VisitMut` support inserting and deleting statements now? (asked in: design) → Yes: a `rewrite_stmt(s, out)` hook in `walk_block_mut`, plus `Vars::fresh`.
- Q22 [answered] (third review, finding 4 / critique C7) Are runtime failures effects that `DCR` must keep? Examples are a failed annotation check, no matching instance in a wrapper, and an out-of-bounds selection. Or may dead code that would fail be removed, as in SaC? This decides whether a check is a `DCR` root. (asked in: design) → A check is live exactly when the variable it guards is live. Dead code that would fail may be removed, as in SaC: an error is raised only for a value that is needed.
- Q23 [answered] (third review, finding 2 / critique C1) Must this refactor include a phase that makes types more precise and re-dispatches calls after `CF`, or only keep that possible? The design now keeps it possible: the typing and dispatch rules do not depend on the invariant, and `Typed` allows refinement in place. (asked in: design) → Keep it possible only. The phase comes with a later feature (type upgrade or specialisation).
- Q24 [answered] (third review, finding 9 / critique C3) Multiple return values (doc/cond.md: `res, b = if ...`): design them now (`Let { lhs: Vec<VarId> }`, `Block::ret: Vec<VarId>`), or record the single-value assumption and let that feature change it? (asked in: design) → Add them now, as tuples, as in Rust. A function, conditional, or expression has one result, which may be an N-tuple holding N values. Claude pushed back: "every value is an array" and the host boundary (`ImpArray` only) both assume no tuples, so fully Rust-like tuples (nested, inside arrays, as arguments) are a language change. The IR therefore gets flat tuples of arrays now. Their scope in the language is Q26.
- Q26 [answered] What may a tuple be in IMP? Proposal: a flat tuple of arrays (no nesting, no arrays of tuples), allowed as a function result and a conditional result, and taken apart right away by `a, b = e;`. Not a function argument, not a comprehension element. At the host boundary it becomes a Rust tuple of `ImpArray`s. Is this enough, or should tuples be first-class values? (asked in: design) → Flat results only, as proposed.
- Q27 [answered] (fourth review, finding 2 / second critique C2, C6) After `i32[5] y = x;`, what type does `y` get, and is the guarded variable a use? (asked in: design) → An annotation becomes one expression, `Let y = Check { var: x, ty }`. `x` is a use, and `y` gets the meet of the declared and inferred types, so annotations can steer static dispatch. Copy propagation must not look through a `Check`. `DCR` keeps it exactly when `y` is live (Q22, with no special rule). This replaces `Stmt::Check` and the annotated `Copy`.
- Q28 [answered] (fourth review, finding 4 / second critique C8) Which variables may an IR type name? (asked in: design) → Only the fundef's `pattern_vars`, which are in scope everywhere. Any other extent becomes a constant or unknown. `DCR` never deletes a pattern variable's definition, so any phase may turn a type extent into an operand.
- Q29 [answered] (fourth review, finding 11) How does a runtime failure reach the host? (asked in: design) → As a `Result`. The generated C returns an error code, and the generated Rust wrapper returns `Result<T, ImpError>`. IMP has no effects, so the host decides.
- Q30 [answered] (fourth review, finding 10 / second critique C7) Does the driver support optimisation cycles in this refactor? (asked in: design) → Later. Cycles, their "changed" signal, and their `-b` semantics come with the first cycle (for example with-loop folding).
- Q31 [answered] (fourth review, finding 5) What type does a call through a `Wrapper` get? (asked in: design) → Claude decided: the join (least precise common type) of the instances' return types, each after Q25 substitution. It is the only sound choice. *Correction (fifth review, finding 4):* not the only sound choice. A join over only the reachable UDFs is sound too, see Q45.
- Q25 [answered] (third review, finding 3 / critique C2) Pattern variables inside IR types: should IR types refer to them by `VarId` (`Type<N>`: `Symbol` in the AST, `VarId` in the IR), with `TI` substituting the callee's return pattern at each call, and extents known only inside the callee becoming unknown? See "Types in the IR". (asked in: design) → Yes, as proposed.
- Q32 [answered] (refine) Where are type checks done at runtime, and what does an annotation in a body mean? (asked in: refine) → Only the generated Rust wrapper checks at runtime: it checks the arguments of the exported function against its signature and returns `Err` on a mismatch. Inside IMP, the entry point is assumed strict enough that nothing can fail. The generated C never returns an error code. Internal failures, such as an out-of-bounds selection or a dispatch wrapper with no matching instance, panic (abort). In a body, an annotation must hold statically: `TI` removes it when it holds, and reports a compile error when it cannot prove it (`i32[5] y = x;` with `x: i32[*]` is an error). So `Check` never reaches `IR<Typed>`. An annotation may name a pattern variable that is not bound yet: `i32[n] y = x;` introduces `n` as a new pattern variable, usable below. Only the rank part must be proven (here: `x` has rank 1), and the extent is free, so it cannot fail. Claude pushed back: whether a program is accepted then depends on `TI`'s precision (a wrapper call's join type, often `i32[*]`, can no longer be narrowed by an annotation, only by a call that dispatches), and the internal panics mean IMP can fail anyway, so a panicking body check would be consistent. The user kept compile errors. This replaces the answers to Q17, Q27 (the meet, and annotations steering dispatch) and Q29 (C error codes), and makes Q22 moot for checks. The feature returned to design to update the Design and have the delta reviewed.
- Q33 [answered] (after Q32) After `i32[n] y = x;` with `n` new and `x: i32[.]`, what type does `y` get? (asked in: design) → `y` aliases `x` and keeps `x`'s inferred type (`i32[.]`). `n` is only a value (`n = @selVxA([0], @shapeA(x))`) and never appears in a type. Annotations therefore leave no trace in `IR<Typed>`. Claude had recommended giving `y` the type `i32[n]` through a type-narrowing copy, so that later annotations could name `n`. Q35 makes that moot: a body annotation may not name a bound pattern variable anyway.
- Q34 [answered] (after Q32) What does an internal call do when its match with an instance is not proven (`foo(a, b)` with `a, b: i32[.]`, only instance `foo(i32[n] a, i32[n] b)`)? (asked in: design) → `TI` resolves to `Callee::Instance` only when it proves that the instance matches and that no more precise instance could match. Otherwise the call goes through the family's dispatch wrapper, which panics when nothing matches. This corrects the first refine draft ("one instance → `Instance`").
- Q35 [answered] (after Q32) In a body annotation, what may an extent name? (asked in: design) → Only constants and **new** pattern variables. `int[n] y = x;` is allowed only if `x` is statically known to be a vector and `n` is not defined yet. `int[d:shp] y = foo(x);` admits any rank and shape, but `d` and `shp` must both be new. Naming a local or an already bound pattern variable is a compile error.
- Q36 [answered] (after Q32) May an annotation introduce a pattern variable inside a nested block? (asked in: design) → Yes. It is scoped to the rest of that block, like any local. (With Q33 it never appears in a type, so no type-scoping rule is needed.)
- Q37 [answered] (after Q35) Does "not defined yet" mean not in scope, or not defined anywhere earlier in the function? (asked in: design) → Not in scope. Sibling branches may each introduce `n`.
- Q38 [answered] (after Q32) How does the Rust wrapper know whether the arguments match an instance? (asked in: design) → The Rust wrapper does the type-pattern checks and the dispatch itself, and calls the matching C (later LLVM) instance directly. C dispatch wrappers exist for internal calls that are not dispatched statically. They only select the matching instance, or panic if there is none. Claude noted that the decision is then generated in two languages. Both generators read one shared `cg::dispatch_plan`, so they cannot drift apart.
- Q39 [answered] (after Q35) May a body annotation name a new pattern variable twice (`i32[n, n] y = x;`)? (asked in: design) → No, a compile error. Body annotations may only define new variables, and never add checks.
- Q40 [answered] (refine gap) IR `Fundef::params: Vec<VarId>` loses the declared parameter types that `signatures()` and `VO`/`SO` need. (asked in: refine) → Claude decided: `params: Vec<Param>` with `Param { var: VarId, ty: Type }`, the declared type pattern. `VarInfo::ty` stays the inferred type. *After critique F9:* `Param::ty` is the UDF's declared pattern and never changes. Only `VarInfo::ty` may become more precise.
- Q41 [answered] (third critique, F1) Under Q38, the Rust wrapper is compiled into the host and calls a C instance directly, so a specialisation added at runtime can never be reached from the host. How should the boundary work? (asked in: design) → Add a layer. A family is an ordered list (really a DAG, by precision) of **UDFs** (user-defined functions) with the same base signature. Each UDF has zero or more **specialisations**, and every specialisation belongs to exactly one UDF. The Rust wrapper does the type-pattern checks and dispatch over the UDFs (Q38 still holds at this level), returning `Err` when none matches. It then calls that UDF's **UDF wrapper** in C (later LLVM), which selects between the UDF and its specialisations. That selection always succeeds, because the UDF itself is a known match. Inside C, a call may go to a UDF wrapper, or directly to a UDF or a specialisation. This supersedes Q38's "calls the matching C instance directly".
- Q42 [answered] (third critique, F3) Should a dispatch wrapper's join (Q31) cover only the instances that are reachable for the argument types? (asked in: design) → Not needed, according to the user: all overloads of a family must be defined in the same file, so a new overload never appears behind a caller's back. Specialisations sit below a UDF (Q41), so they never widen a family's join. A call that was dispatched statically to a UDF still reaches a more concrete specialisation through the UDF wrapper. Re-dispatching it statically after recompilation is only an optimisation. *Revised by Q45:* the join covers only the selectable UDFs.
- Q43 [answered] (third critique, F8) Are new pattern variables in body annotations part of this refactor? (asked in: design) → No, they are a separate feature. In this refactor, a body annotation may contain only constants and wildcards. Naming any pattern variable is a compile error ("not supported yet"). The answers to Q35–Q37 and Q39 are kept as decisions for that follow-up feature, together with critique F7 (prove the annotation before typing the derived statements).
- Q45 [answered] (fifth review, finding 4; revisits Q42) Is a `Wrapper` call typed as the join of all the family's UDFs, or only of the selectable ones? (asked in: design) → Only the selectable ones: the UDFs that can match the argument types and are not shadowed by a more precise UDF that surely matches. With `foo(i32[5])`, `foo(i32[n])` and `foo(i32[*])`, a call with `x: i32[.]` joins `i32[5]` and `i32[n]` to `i32[.]`. Adding a UDF then makes a caller's type less precise only if the new UDF can actually be selected. This revises Q31 and replaces the conclusion of Q42.
- Q46 [answered] (fifth review, finding 2) Does a static call go to the UDF wrapper or to the function itself? (asked in: design) → `Callee::Instance` is renamed `Callee::Udf { family, udf }`: a call of that UDF's UDF wrapper, which today is the UDF itself. A direct call to a specialisation comes with that feature.
- Q47 [answered] (fifth review, finding 5) Are tuples generated in this refactor? (asked in: design) → Designed and built in this refactor, including the Rust host interface, except the C generation, which is `todo!()`, because the C backend may be replaced by LLVM.
- Q44 [answered] (after Q41) Terminology for the new layer. (asked in: design) → **UDF**: a user-written function, one per overload definition. **Instance**: any member of a family, either a UDF or a specialisation. **Specialisation**: a compiler-generated instance belonging to exactly one UDF. **UDF wrapper**: the generated function that selects between a UDF and its specialisations. The **dispatch wrapper** stays per family and selects among the UDFs.

## Design

### Background: the current structure

#### Strengths

1. **Invariants are encoded in the types.** A traversal states which AST it accepts, and
   `Operand` changes from `&ExprCell` to `Id`, so "flat after SSA" and "calls are resolved
   after DR" are checked by the compiler, not by convention.
2. **Override only what you need.** Default methods walk the children, so a phase such as `CF`
   is about 80 lines.
3. **In-place replacement.** A rewrite of an expression is seen everywhere it is referenced.
4. **Cheap allocation.** Arenas give stable addresses and free everything at once.
5. **The pipeline is visible.** `lib.rs` lists every phase, and each can be stopped at (`-b`) or
   traced (`-d`).

#### Weaknesses

Structural:

1. **Invariant-changing phases cannot use `Traverse`.** `to_ssa` (~300 lines) and
   `resolve_dispatch` (~360 lines) repeat a full walk by hand. Adding a node type means
   touching `trav.rs`, `show.rs`, both of those walks, and every code generator.
2. **Phase-specific data sits on shared nodes.** `Fundef` carries `shape_prelude` and
   `shape_facts` in every invariant, and `Program` keeps the families map and the arena in sync
   by hand.
3. **Nondeterministic output.** Families are `HashMap`s, so arena order and generated code
   order change between runs.
4. **No source locations after parsing.** Errors are a mix of `String`s, typed enums, and
   panics.

Type level:

5. **`RefCell` plus a placeholder.** `trav_expr` swaps in `Const::Bool(false)` while it
   traverses. Following an SSA link into a cell being traversed silently reads `false`.
6. **`Default` is forced on outputs.** `Type` implements `Default` with `unreachable!()`.
7. **Identity by pointer.** `CF` and `DCR` key their maps on `*const ()`.
8. **Uneven method signatures** (`ExprOut`, `DeclOut`, `()` mixed).
9. **`'ast` lifetime everywhere**, including in phases that never hold references.
10. **Pattern variables are strings**, with no link to the variables the shape prelude creates.

### Decisions in brief

| Decision | Question | Addresses |
|---|---|---|
| A tree **AST** (parse to `ATP`) and a flat SSA **IR** (`VO` to codegen), connected by one **lowering** that replaces `FLT` and `SSA`. A third **codegen representation** is planned for later. | Q2, Q6 | W1 |
| The AST is not generic. The IR is generic over `Untyped` / `Typed`. | Q9, Q1 | W1, W2 |
| Debug-build validators check what the types cannot. | Q1 | |
| Variables are `VarId`s into a per-fundef `IndexVec`. Parameters are variables too. Expressions are owned by their statement. | Q3, Q8 | W5, W7, W9 |
| Traits `Visit`, `VisitMut`, `Rebuild`, all returning `()` or the rebuilt node. Walks are hand-written and destructure every node. | Q7, Q10 | W1, W6, W8 |
| `TI` resolves dispatch into `CallTarget::resolved` in the IR, and `DR` only applies it. Calls refer to an instance or a family's wrapper. | Q15, Q18 | W1 |
| A body annotation is a static assertion that `TI` proves or rejects. It exists only in `IR<Untyped>`, and it may not name pattern variables yet. Runtime checks happen only in the Rust wrapper, which dispatches over the UDFs and returns `Err`. A family is a list of UDFs, and each UDF may have specialisations. Internal failures panic. | Q32–Q44 (replaces Q17, Q27, Q29) | |
| The shape prelude becomes ordinary IR statements, plus a pattern-variable map. | Q11 | W2, W10 |
| Ordered collections (`IndexVec`, `IndexMap`) everywhere. | Q4 | W3 |
| Spans on AST nodes and IR statements, and one diagnostic type. | Q13 | W4 |
| A phase is a plain function, run by a **phase driver** that handles `-b`, `-d`, validation, and diagnostics. Phases communicate only through the program. | Q19 | W1, priority 1 |
| Multiple results are one value of a flat **tuple** type: `Expr::Tuple` builds one, and `Expr::Proj` takes one apart. Every `Let` still defines one variable. | Q24, Q26 | critique C3 |
| Typing and dispatch rules are functions that do not depend on the invariant. `Typed` allows a type to become more precise in place, and a `Wrapper` to become a `Udf`. | Q23 | critique C1 |
| IR phases are per fundef by default (`each_fundef_mut` → `FundefMut`). `VisitMut` can insert and delete statements. Side tables grow on demand (`VarMap`). | Q20, Q21 | priority 1 |

Kept: strengths 1, 2, 3 (a node has one owner, so an in-place replacement is the only copy),
and 5. Strength 4 is kept by `IndexVec` storage.

**Three representations (Q2).** The pipeline ends up with three representations, each with
its own rules:

| Representation | Used for | Rules |
|---|---|---|
| AST | parsing, desugaring, type patterns (`SCP`, `CTP`, `ATP`) | names, nested expressions, types optional |
| IR | type checking and the main optimisation cycles (`VO` … `DCR`) | flat SSA, `VarId`s, invariants checked by types plus validators: the strictest of the three |
| Codegen representation | generating C now, LLVM later | fewer structural rules. Expected contents: explicit memory operations (allocate, reference-count increments and decrements, reuse and in-place update) and comprehensions as loop nests |

This feature builds the AST and the IR. The codegen representation is planned, but its nodes are
designed with the first feature that needs it (memory management or loop lowering). Defining it
now would be guesswork, and an empty copy of the IR adds work without adding rules. Until
then codegen reads `IR<Typed>` directly. The design keeps adding
it cheap: a lowering is one translation function, and the new representation gets its own
`Visit`/`VisitMut` and walks, following the same conventions.

Claude's view on what the codegen representation should *not* be for: undoing flattening. C
compilers produce the same code either way, and LLVM wants flat SSA. If readable C output is
wanted, nested expressions can be printed by inlining single-use variables in the C emitter.

### Pipeline

```
source ─SCP→ ast::Program ─CTP, ATP→ ─LOWER→ ir::Program<Untyped> ─VO, SO, TI→
       ─DR→ ir::Program<Typed> ─CF, DCR→ ─CGH, CGC, CGRS→ .h, .c, .rs
```

`LOWER` does name resolution, flattening, and SSA renaming at once, because in IMP all three
are the same walk: there are no loops, only nested regions, so a stack of environments mapping
`Symbol` → `VarId` is enough (as `to_ssa` already does). It also builds the families, and it
drops `debug_print` unless `--debug-print` is given (Q16). In the `Phase` enum, `FLT` and `SSA`
are replaced by `LOWER`.

`RNF` stops being a phase (third review, finding 10). Today `CGC` silently depends on `RNF`
having run, but both take `Program<Typed>`, so nothing checks the order. Instead, the code
generators call one shared, deterministic function `cg::c_names(&Program<Typed>) -> CNames`.
It returns the C name of every instance, of every family's wrapper, and of every tuple struct,
so `CGH`, `CGC` and `CGRS` cannot disagree. A wrapper's tuple result struct is defined per
element: a scalar if every instance returns a scalar there, otherwise an array (fourth review,
finding 9). `RD` stays a `Phase`: the driver reads the source, and `-b RD`
prints it.

Each representation has its own `show`. `-b <phase>` prints the representation that phase
produces.

### Phase driver (Q19)

A phase is a plain function. It has one of three shapes:

```rust
// in place: most phases
fn phase(p: &mut R, ctx: &Ctx) -> Result<(), Vec<Diagnostic>>
// by value: a lowering, or a Rebuild between invariants
fn phase(p: A, ctx: &Ctx) -> Result<B, Vec<Diagnostic>>
// emit: a code generator (third review, finding 7)
fn phase(p: &R, ctx: &Ctx) -> Result<String, Vec<Diagnostic>>
```

`R`, `A` and `B` are `ast::Program`, `ir::Program<Untyped>`, or `ir::Program<Typed>`.
`Ctx` is read-only. It holds the CLI options (`--debug-print`, `--validate`, ...), the module
name, the output directory, and the current phase, which `phase_log!` reads.

`compile` names each phase exactly once:

```rust
pub fn compile(d: &mut Driver, src: &str) -> Result<Output, Stop> {
    let mut ast = d.run_into(Phase::SCP, src, scp::scanparse)?;
    d.run(Phase::CTP, &mut ast, tp::validate_tp)?;
    d.run(Phase::ATP, &mut ast, tp::analyse_tp)?;
    let mut ir = d.run_into(Phase::LOWER, ast, lower::lower)?;
    d.run(Phase::VO, &mut ir, tc::validate_overloads)?;
    d.run(Phase::SO, &mut ir, tc::sort_overloads)?;
    d.run(Phase::TI, &mut ir, tc::type_infer)?;
    let mut ir = d.run_into(Phase::DR, ir, tc::resolve_dispatch)?;
    d.run(Phase::CF, &mut ir, opt::constant_fold)?;
    // ...
}
// enum Stop { Breakpoint, Errors(Vec<Diagnostic>) }
```

`Driver::run` and `Driver::run_into` do everything around the phase:

1. set the current phase in `Ctx`, for `phase_log!` and `-d`
2. call the phase. On `Err`, return `Stop::Errors`.
3. run the representation's validator (`trait Repr { fn validate(&self); fn show(&self) -> String; }`,
   implemented by every program type)
4. if `-b` names this phase, print `show()` and return `Stop::Breakpoint`

A code generator uses the emit shape (`Driver::emit`). `-b CGC` prints the returned string.
Without `-b`, the driver writes it to the output directory.

**Optimisation cycles** come later (Q30). There is no cycle today. The first one (for example
with-loop folding) adds a "changed" result, a fixpoint loop in the driver, and a way for `-b`
to pick one run.

**Rules that keep adding phases easy:**

- **Phases communicate only through the program.** Anything a later phase needs (types, call
  targets) is stored in the IR, in a field whose type the invariant fixes. It is never a table
  passed between phases in `compile`. A side table lives only inside one phase.
- **One traversal is not one phase.** A phase may run several traversals, or none (`VO`, `SO`).
  Helper traversals shared between phases are ordinary structs in a shared module.

**Checklist: adding a phase**

1. Add a variant to `enum Phase`, with its abbreviation.
2. Add a module with a `//!` header (doc/conventions.md) and an entry function of one of the
   three shapes above.
3. Add one line to `compile`.

**Checklist: adding a node** (each item is a compile error until it is done, because walks and
matches destructure exhaustively): AST `show`, `LOWER`, IR `walk_*` for `Visit` and `VisitMut`,
`Rebuild`'s walk, `clone_block_fresh`, IR `show`, the IR validator, the typing rules, and the
code generators (`CGC`, and `CGH`/`CGRS` if the node affects signatures).

**Checklist: adding a representation**: its types, `Visit`/`VisitMut` with walks if a phase walks it, `show`,
validator (`impl Repr`), a lowering phase, and `Phase` variants for its phases.

### Shared leaves

Used by both the AST and the IR:

```rust
pub struct Symbol(u32);                   // interned name; Copy, cheap Eq/Hash
                                          // global thread-safe interner: Symbol::intern("x"), sym.as_str()
pub struct Span { lo: u32, hi: u32 }      // byte offsets in the source file

pub struct Type<N> { pub base: BaseType, pub shape: TypePattern<N> }  // N: how pattern variables are named (Q25)
pub enum Const { Bool(bool), Usize(usize), U32(u32), /* ... */ }

/// Primitive functions, generic over the operand:
/// `Prf<Box<ast::Expr>>` in the AST, `Prf<VarId>` in the IR.
pub enum Prf<Op> { DimA(Op), ShapeA(Op), SelVxA(Op, Op), AddSxS(Op, Op), /* ... */ }
```

The interner is global and thread-safe, so `show`, diagnostics, and name mangling can turn a
`Symbol` into text without a context argument (first review, finding 11). A thread-local one
would break once per-fundef work runs on several threads (third review, finding 12).

### The AST (not generic)

```rust
pub struct Program { pub fundefs: Vec<Fundef> }

pub struct Fundef {
    pub name: Symbol,
    pub params: Vec<Param>,               // Param { name: Symbol, ty: Type, span }
    pub ret: Vec<Type>,                   // more than one = a tuple result (Q24)
    pub shape_prelude: Vec<Assign>,       // generated by ATP, still names
    pub body: Block,
    pub span: Span,
}

pub struct Block  { pub stmts: Vec<Stmt>, pub ret: Vec<Expr> }        // more than one = a tuple result
pub enum   Stmt   { Assign(Assign), DebugPrint { var: Symbol, span: Span } }
pub struct Assign { pub lhs: Vec<(Symbol, Option<Type>)>, pub rhs: Expr, pub span: Span }   // `a, b = e;`

pub struct Expr { pub kind: ExprKind, pub span: Span }
pub enum ExprKind {
    Cond   { cond: Box<Expr>, then: Block, els: Block },
    Call   { name: Symbol, args: Vec<Expr> },
    Prf(Prf<Box<Expr>>),
    Tensor(Tensor),                       // { iv: Symbol, lb: Option<Box<Expr>>, ub: Box<Expr>, body: Block }
    Fold(Fold),                           // { neutral: Box<Expr>, fun: FoldFun, selection: Tensor }
    Array(Vec<Expr>),
    Var(Symbol),
    Const(Const),
}
```

```rust
/// `f(a, _, b, _)`: `None` is a placeholder. The bare form `fold(n, f, ...)` is parsed as
/// `f(_, _)`, which doc/fold.md defines as equivalent.
pub struct FoldFun { pub name: Symbol, pub args: Vec<Option<Expr>>, pub span: Span }
```

Operands are nested `Expr`s. There are no ids and no invariant parameter.

### The IR (generic over the invariant)

```rust
pub trait Inv {
    type VarType: Clone + Debug;          // Untyped: TypeState;    Typed: ValueType
    type Callee:  Clone + Debug;          // Untyped: CallTarget;   Typed: Callee
    type Annotations: Clone + Debug;      // Untyped: Vec<Annotation>; Typed: () (Q32)
}
/// A body annotation, still to be proven by TI (Q32). `ty` cannot name a pattern variable
/// (`Never` is uninhabited). LOWER reports any name in a body annotation (Q43).
pub struct Annotation { pub var: VarId, pub ty: Type<Never>, pub span: Span }
/// Udf: call this UDF's UDF wrapper (today, the UDF itself). Wrapper: the family's dispatch
/// wrapper. A direct call to a specialisation comes with that feature (Q15, Q46).
pub enum Callee { Udf { family: FamilyId, udf: FundefId }, Wrapper(FamilyId) }
pub struct CallTarget { pub name: Symbol, pub resolved: Option<Callee> }  // Untyped::Callee; TI fills `resolved`
/// Untyped::VarType. `Error` means typing failed and was reported: a use of it reports
/// nothing more, so one user error gives one diagnostic, and TI never panics on user input
/// (third review, finding 5).
pub enum TypeState { Unknown, Known(ValueType), Error }
pub struct Untyped;
pub struct Typed;

pub struct Program<I: Inv> {
    pub fundefs:  IndexVec<FundefId, Fundef<I>>,
    pub families: IndexMap<(Symbol, BaseSignature), Vec<FundefId>>,   // FamilyId = index; the UDFs (Q41)
}

pub struct Fundef<I: Inv> {
    pub name: Symbol,
    pub params: Vec<Param>,                      // Param { var: VarId, ty: Type }: declared pattern (Q40)
    pub ret: ValueType,
    pub vars: Vars<I>,                           // IndexVec<VarId, VarInfo<I>> + fresh()
    pub pattern_vars: IndexMap<Symbol, VarId>,   // signature's n, d, shp → their variable (W10)
    pub annotations: I::Annotations,             // body annotations, until TI proves them
    pub body: Block<I>,                          // starts with the former shape prelude
    pub span: Span,
}

pub struct VarInfo<I: Inv> {
    pub name: Option<Symbol>,             // source name; None for temporaries (shown `_<VarId>`).
                                          // show prints `x#2` for the 2nd variable named x
    pub ty: I::VarType,
    pub kind: VarKind,                    // Param(usize) | Local | IndexVar
    pub span: Span,
}

pub struct Block<I: Inv> { pub stmts: Vec<Stmt<I>>, pub ret: VarId }
pub enum Stmt<I: Inv> {
    Let { lhs: VarId, rhs: Expr<I>, span: Span },
    DebugPrint { var: VarId, span: Span },
}
pub enum Expr<I: Inv> {
    Cond   { cond: VarId, then: Block<I>, els: Block<I> },
    Call   { callee: I::Callee, args: Vec<VarId> },
    Prf(Prf<VarId>),
    Tensor(Tensor<I>),                    // { iv: VarId, lb: Option<VarId>, ub: VarId, body: Block<I> }
    Fold(Fold<I>),
    Array(Vec<VarId>),
    Const(Const),
    Tuple(Vec<VarId>),                    // build an N-tuple (Q24)
    Proj { tuple: VarId, index: usize },  // take element `index` of a tuple
}

pub struct Fold<I: Inv>    { pub neutral: VarId, pub fun: FoldFun<I>, pub selection: Tensor<I> }
pub struct FoldFun<I: Inv> { pub callee: I::Callee, pub args: Vec<Option<VarId>> }  // None = placeholder
```

Notes:

- **Flatness is structural.** An operand is a `VarId`, so a nested operand cannot be written.
- **Each variable is defined at most once** (a parameter, a `Let`, or a comprehension's `iv`),
  and every used variable exactly once. "At most" because `DCR` deletes `Let`s but leaves their
  `VarInfo` in `vars`. `vars` is never compacted, because renumbering would invalidate side
  tables. The types cannot express this, so the validator checks it.
- **Call sites.** Every `Call` and `Fold` is the rhs of exactly one `Let`, so that `Let`'s
  `lhs` identifies the call site. A phase-local side table about calls is keyed by it.
- **Pattern variables.** Every `pattern_vars` entry keeps its definition, see "Pattern
  variables are never deleted" below (Q28). Other prelude statements are ordinary statements.
- **Definitions.** In SSA a forward walk reaches every definition before its uses. A phase
  that mutates and needs definitions (`TI` following `ub` to an array literal, later with-loop
  folding) records what it needs in a `VarMap` as it passes each `Let`, like `CF`'s `known`.
  Read-only phases may use `defs(&Block) -> VarMap<Option<&Expr<I>>>` instead. It borrows the
  body, so it cannot be held across a mutation (third review, finding 6).
- **Single-valued, with tuples** (Q24). Every `Let` defines one variable, and every block
  returns one. Multiple results are one variable of tuple type, so the call-site key, `DCR`'s
  liveness per `lhs`, and `Rebuild` stay as they are. See "Tuples".
- **Pattern variables are never deleted** (Q28). `DCR` keeps every statement that defines a
  `pattern_vars` entry, so a type extent can always be turned into an operand.
- **Per-variable data** that only one phase needs goes in a side table, `VarMap<T: Default>`,
  not on `VarInfo`. `VarInfo` holds only what every phase after lowering needs. A `VarMap` grows
  when written and returns the default when read past its end, so a phase that adds variables
  with `vars.fresh(..)` never makes its own tables too short (second review, finding 4).
- **Ids from another fundef.** In debug builds a `VarId` also carries the `FundefId` that
  owns it, and the validator compares the two. Release builds drop the field (fourth review,
  finding 6).
- **Copying code.** Inlining and unrolling need a copy of a block with fresh `VarId`s for every
  definition, with the uses and the `VarId`s inside types renamed to match. One shared
  function does it, built on an exhaustive walk plus `Type::map_vars`, so no phase renames by
  hand (third review, finding 11; fourth review, finding 3):

  ```rust
  pub fn clone_block_fresh<I: Inv>(src: &Block<I>, src_vars: &Vars<I>, dst: &mut Vars<I>)
      -> (Block<I>, VarMap<Option<VarId>>)   // the block, and old id → new id
  ```

  When inlining, the callee's pattern variables map to the caller's values for them, as at a
  call (Q25).
- **Reading other fundefs: collect, then apply** (second review, finding 5). A phase that needs
  information about other fundefs while it mutates one first builds a summary,
  `IndexVec<FundefId, T>` (as `signatures` does), or clones what it needs (later: a callee
  body to inline). Only then does it mutate. No phase takes fundefs out of the program
  temporarily.
- **Copies.** A `y = x`, annotated or not, creates no statement: the lowering binds the name
  `y` to `x`'s `VarId`. The IR has no copy expression.
- **Annotations** are covered in "Annotations and runtime failures (Q32)" below. In short,
  they are `Fundef::annotations` in `IR<Untyped>`, and `()` in `IR<Typed>`, so no phase after
  `TI` can see one.
- **Shape facts** (`ShapeFacts`) are not carried over. Their replacement belongs to the
  pattern-variable resolution work, which is a separate feature.
- **Remaining type-safety gaps.** `VarId`s are not tied to their fundef at the type level (only
  by the debug owner field), and a `FundefId` is not tied to an invariant. `Rebuild` keeps
  `FundefId`s stable, and the validator checks every `VarId`, including those inside types. Branding ids with a lifetime or a phantom
  type would close these gaps, but it brings back most of the lifetime noise (W9).

### Typing and dispatch rules (Q23)

The rules do not depend on the invariant, so a later phase can apply them again on
`IR<Typed>`:

```rust
// tc::rules
/// Every expression except Call and Fold, whose callee is opaque to a generic rule.
/// The lookup returns Err(()) for an operand whose typing already failed, so no second
/// diagnostic is produced.
pub fn type_of<I: Inv>(e: &Expr<I>, ty: impl Fn(VarId) -> Result<&ValueType, ()>)
    -> Result<ValueType, TypeError>;
/// Calls and folds, once the target is known. Does the Q25 substitution. For a Wrapper,
/// the result is the join of the selectable UDFs' substituted return types (Q31, Q45):
/// those that can match `args` and are not shadowed by a more precise UDF that surely matches.
pub fn type_of_call(target: &Callee, sigs: &Signatures, args: &[&Type]) -> ValueType;
pub fn resolve(family: FamilyId, sigs: &Signatures, args: &[&Type]) -> Option<Callee>;
```

- `TI` applies them on `Untyped`: `resolve` then `type_of_call` for calls, `type_of` for
  everything else. It stores the results in `TypeState`/`CallTarget`. Arguments are never
  tuples (Q26), so `resolve` takes `Type`s.
- On `Typed`, a phase may make a `ty` more precise in place (never less precise), and replace a
  `Callee::Wrapper` with a `Callee::Udf` when the new types decide it. Both keep the
  program valid, so `Typed` needs no new invariant. Example: after `CF` turns `s = @shapeA(a)`
  into `[500, 500]`, re-typing makes the tensor built from `s` `i32[500,500]`, and
  `matmul(t, t)` can then be dispatched statically.
- `VO` and `SO` are generic over `I`, so they can run again on `Typed`.
- **A specialisation** (execution-time specialisation, later) enters as a new fundef appended
  to `fundefs` and attached to exactly one UDF (Q41). It is not added to the family's UDF list,
  so `SO`, the family's dispatch wrapper, and the join (Q31) do not change. The UDF wrapper is
  generated from the UDF's specialisations, so it picks the new one up. A call fixed to
  `Udf` call of that UDF still reaches the specialisation through the UDF wrapper. Re-dispatching
  it straight to the specialisation is an optimisation, not needed for correctness (Q42).
  Adding a specialisation therefore never turns a `Udf` call back into a `Wrapper`, and never
  makes a type less precise (third critique, F2). Where specialisations are stored in the IR
  is left to that feature. In this refactor every family member is a UDF.

This refactor does not add a re-typing phase. It only keeps one possible (Q23).

**When a call is static (Q34).** `resolve` returns `Callee::Udf` only when it proves, from
the argument types, that the UDF matches (rank, extents, and repeated pattern variables
such as `foo(i32[n] a, i32[n] b)`) and that no more precise UDF of the family could
match. Otherwise it returns `Callee::Wrapper`, even for a family with one instance: the
wrapper is where the match is decided at runtime, and it panics when nothing matches. The proof
is syntactic on types: equal constants, the same pattern variable after Q25 substitution, or
the same argument `VarId` (`foo(a, a)` matches `foo(i32[n] a, i32[n] b)` whatever `a`'s extent;
third critique, F4). Under Q28, two different locals with unknown extents still need the
wrapper. Better shape knowledge belongs to the pattern-variable resolution feature.
`resolve` returns `None` (the "no matching instance" diagnostic) only when it proves that no
instance can match, for example on a rank mismatch.

### Annotations and runtime failures (Q32)

**Where runtime checks happen.** Only at the host boundary. The generated Rust wrapper of an
exported family checks the arguments against the type patterns of its UDFs, picks the most
precise matching UDF itself (Q38), and calls that UDF's UDF wrapper in C (later LLVM; Q41). If no
UDF matches, it returns `Err(ImpError)`. The UDF wrapper selects between the UDF and its
specialisations, and always succeeds, because the UDF itself matches. Until specialisations
exist, a UDF wrapper is just the UDF, and codegen calls the UDF directly. Inside IMP nothing
returns an error: the generated C has no error codes. Internal failures panic (abort): a C
dispatch wrapper with no matching UDF (Q34), and later an out-of-bounds selection. Dead code
that would panic may be removed (Q22).

The Rust wrapper and the C dispatch wrappers select among the same UDFs, so both are generated
from one shared function, `cg::dispatch_plan(&Program<Typed>, FamilyId) -> DispatchPlan`: the
UDFs in the order they are tried, with the rank, extent, and equality tests of each. This
mirrors `c_names`: one source, so the two generators cannot disagree. A C dispatch wrapper is
generated only for a family that some internal call reaches through `Callee::Wrapper`.

**Body annotations are static assertions.** In a body, `T y = e;` is a promise that `TI` must
prove, never a runtime check (Q32, Q39). In this refactor, an extent in `T` is a constant or a
wildcard (`.`, `*`). Naming any pattern variable is a compile error that says it is not
supported yet (Q43). Introducing new pattern variables in body annotations is a follow-up
feature, with its rules already decided in Q35–Q37 and Q39. An annotation on a variable of tuple
type is an error, so the tuple must be taken apart first. Examples, with `x: i32[.]`,
`v: i32[*]`, and `m` a pattern variable of the signature:

```imp
i32[.] y = x;          // ok: rank 1 proven; y is x
i32[*] z = v;          // ok: anything
i32[5] a = x;          // error: extent 5 not proven
i32[.] b = v;          // error: rank 1 not proven
i32[m] c = x;          // error: pattern variables in body annotations are not supported yet (Q43)
```

- **Lowering.** `T y = e;` binds `y` to `e`'s `VarId`, so there is no copy (Q33). It pushes
  `Annotation { var, ty, span }` onto `Fundef::annotations`. `ty` is a `Type<Never>`, so
  "names no pattern variable" holds by construction. `LOWER` reports any name in a body
  annotation. If the name is a pattern variable in scope, or is not bound at all, the message
  says that pattern variables in body annotations are not supported yet (Q43). If it is an
  ordinary local, the message says that extents must be constants or wildcards (Q35).
- **Typing.** `y` keeps `e`'s inferred type (Q33). After inferring a fundef, `TI` checks each
  annotation: the variable's type must be at least as precise as `ty`. Otherwise it reports an
  error at the annotation's span. A variable whose typing already failed (`TypeState::Error`)
  is skipped. An annotation never steers dispatch.
- **After `TI`.** `DR` drops the list through the required `Rebuild::rebuild_annotations`
  (`Typed::Annotations = ()`). Later phases only make types more precise, and adding a
  specialisation does not change a call's type (Q41), so a proven annotation stays true without
  being stored.
- **Off-tree, so guarded** (third critique, F6). Annotations are not part of the body, so walks
  and `clone_block_fresh` do not see them. Rule: no `Untyped` phase may rewrite or copy bodies
  before `TI` (today only `VO` and `SO` run there, and they do not touch bodies). The validator
  checks that each `Annotation::var` is in range and defined, and `show` prints the list after
  the body, so `-b LOWER` shows them.
- **Consequence** (Claude's objection to Q32, recorded). Whether a program compiles depends on
  how precise `TI` is. A wrapper call's join type (Q31) is often `i32[*]`, and an annotation
  cannot narrow it. Only a call that dispatches statically can.

### Types in the IR (Q25)

Today, types name pattern variables by string. `TI` copies the callee's return type into the
caller unchanged, so the callee's `n` silently means whatever `n` is in the caller, and a local
`n` cannot be told apart from a pattern variable `n`. Decided (Q25, Q28):

- `Type<N>` and `TypePattern<N>` are generic over how a pattern variable is named: `Symbol` in
  the AST, `VarId` in the IR.
- `LOWER` resolves the names in signatures by scope (body annotations may not name pattern
  variables yet, Q43). An IR type may name only
  the fundef's `pattern_vars` (Q28). Any other extent becomes a constant or unknown (`.`), so a
  type never refers to a variable that is out of scope, such as one defined inside a
  comprehension body.
- At each call, `TI` substitutes the callee's return pattern, putting the caller's argument
  extents in place of the callee's pattern variables. An extent that is known only inside the
  callee becomes unknown (`.`). A pattern variable bound by several arguments (`foo(i32[n] a,
  i32[n] b)` called with `i32[5]` and `i32[.]`) takes the most precise of their extents (`5`),
  because they are equal whenever that UDF is selected.
- A `VarId` inside a type is **not a use**. Pattern-variable definitions are never deleted
  (Q28), so it always refers to a defined variable, and a phase may turn it into an operand
  (for example `CF` folding `@shapeA(b)` with `b: i32[n]` into `[n]`). The validator checks
  that every `VarId` in a type is a `pattern_vars` entry.

### Tuples (Q24, Q26)

A variable holds either an array or a flat tuple of arrays:

```rust
pub enum ValueType<N = VarId> { Array(Type<N>), Tuple(Vec<Type<N>>) }
// Typed::VarType, TypeState::Known, Fundef::ret, and the result of the typing rules.
// Arguments, `resolve`, and `Annotation::ty` use Type: arguments are never tuples (Q26).
```

- **AST.** `Assign::lhs` holds one or more names (`a, b = e;`), and `Block::ret` and
  `Fundef::ret` hold one or more entries. More than one means a tuple.
- **Lowering.** `a, b = e;` becomes `t = e; a = Proj(t, 0); b = Proj(t, 1)`. A `return (x, y)`,
  or a conditional branch yielding `x, y`, ends its block with `t = Tuple([x, y])`, and the
  block returns `t`.
- **Typing.** `Tuple` and `Proj` have their own typing rules. Every other rule requires `Array`
  operands, and gives a diagnostic for a tuple operand. A conditional's branches must have the
  same `ValueType`.
- **Optimisation.** `Proj(t, i)` where `t = Tuple(xs)` simplifies to `xs[i]`. `DCR` treats a tuple
  as one value: it is live if any projection of it is live. Splitting tuples into separate
  variables (scalarisation) is a later optimisation.
- **Codegen and host** (Q47). On the Rust side, the host interface returns a tuple of
  `ImpArray`s. This is built in this refactor. The C side (one struct per tuple type that occurs,
  returned by value, named by `c_names`) is designed here but not built: the C generator has
  `todo!()` for `Tuple`/`Proj` and tuple results, because the C backend may be replaced by LLVM.
- Dispatch is unchanged, because arguments are never tuples (Q26). The family rule becomes:
  all instances have the same number of results and the same base type per result (`VO`
  checks it). doc/overloading.md and the glossary entry for family need this update when the
  refactor is implemented.

### Per-fundef phases (Q20)

`VarId`s are per fundef, so most IR phases work one fundef at a time. The standard entry point
hands each fundef over with its borrows already split:

```rust
pub struct FundefMut<'a, I: Inv> {
    pub id: FundefId,
    pub name: Symbol,
    pub params: &'a [Param],
    pub ret: &'a ValueType,
    pub pattern_vars: &'a IndexMap<Symbol, VarId>,
    pub annotations: &'a I::Annotations,
    pub vars: &'a mut Vars<I>,
    pub body: &'a mut Block<I>,
}

/// Calls `f` for every fundef, in `FundefId` order, and collects the results.
pub fn each_fundef_mut<I: Inv, R>(
    p: &mut Program<I>,
    f: impl FnMut(FundefMut<'_, I>) -> R,
) -> IndexVec<FundefId, R>
```

A traversal that needs variable information while it walks the body holds `f.vars` and is
started on `f.body`. Whole-program data comes from a summary built before the loop (collect,
then apply). Whole-program phases (`VO`, `SO`) take `&mut Program` directly, and code
generators take `&Program`.

### Traversal traits

`Visit`, `VisitMut` and `Rebuild` exist only in the `ir` module (generic over `I`). The AST gets
no traversal traits for now: `CTP` and `ATP` only look at signatures, and `LOWER` is a
hand-written translation, so AST walks would have no users (third review, finding 8). They are
added with the first AST phase that walks bodies (for example desugaring). The trait is not called `Fold`, which would
clash with the `Fold` node (review finding 3).

```rust
pub trait Visit<I: Inv> {                 // read-only; starts at a Block (Q20)
    fn visit_block(&mut self, b: &Block<I>)    { walk_block(self, b) }
    fn visit_stmt(&mut self, s: &Stmt<I>)      { walk_stmt(self, s) }
    fn visit_expr(&mut self, e: &Expr<I>)      { walk_expr(self, e) }
    fn visit_tensor(&mut self, t: &Tensor<I>)  { walk_tensor(self, t) }
    fn visit_fold(&mut self, f: &Fold<I>)      { walk_fold(self, f) }
    fn visit_use(&mut self, v: VarId) {}       // an operand
    fn visit_def(&mut self, v: VarId) {}       // a Let lhs, a param, or an iv
}

pub trait VisitMut<I: Inv> {              // in place; may replace any node through `&mut`
    fn visit_block_mut(&mut self, b: &mut Block<I>) { walk_block_mut(self, b) }
    /// Called by `walk_block_mut` for each statement in order, with the block's new statement
    /// list. Default: visit `s` and push it. Push more to insert, push nothing to delete (Q21).
    fn rewrite_stmt(&mut self, mut s: Stmt<I>, out: &mut Vec<Stmt<I>>) {
        self.visit_stmt_mut(&mut s);
        out.push(s);
    }
    fn visit_expr_mut(&mut self, e: &mut Expr<I>) { walk_expr_mut(self, e) }
    fn visit_use_mut(&mut self, v: &mut VarId) {}  // may substitute (copy propagation, CSE)
    fn visit_def(&mut self, v: VarId) {}           // by value: changing a def could break SSA
    // ... visit_stmt_mut, visit_tensor_mut, visit_fold_mut, as in Visit
}

/// Rebuilds a program in another invariant. Required methods are exactly the leaves whose
/// type changes, so the compiler forces every invariant change to be handled.
pub trait Rebuild<F: Inv, T: Inv> {
    fn rebuild_var_type(&mut self, var: VarId, ty: F::VarType) -> T::VarType;
    /// `site` is the lhs of the Let whose rhs holds this Call or Fold.
    fn rebuild_callee(&mut self, site: VarId, callee: F::Callee) -> T::Callee;
    /// DR: drops the proven annotations. Typed→Typed rebuilds pass `()` through.
    fn rebuild_annotations(&mut self, a: F::Annotations) -> T::Annotations;

    fn rebuild_program(&mut self, p: Program<F>) -> Program<T> { rebuild_program(self, p) }
    fn rebuild_fundef(&mut self, f: Fundef<F>) -> Fundef<T>    { rebuild_fundef(self, f) }
    fn rebuild_expr(&mut self, site: VarId, e: Expr<F>) -> Expr<T> { rebuild_expr(self, site, e) }
    // Rebuild works on whole programs; it is the by-value phase shape.
    // ...
}
```

- Every `walk_*` is a free function, so an override can do work before or after it, or
  instead of it.
- **Every `VarId` field is visited exactly once**, as a use (`visit_use`/`visit_use_mut`) or a
  def (`visit_def`). Uses: operands of `Prf`, `Call`, `Array`, `Tuple`, `Proj::tuple`,
  `Cond::cond`,
  `Tensor::lb`/`ub`, `Fold::neutral`, bound `FoldFun` args, `DebugPrint::var`, `Block::ret`.
  Defs: `Let::lhs` and `Tensor::iv`. Parameters are defs, but they are not in the `Block`: a
  phase that needs them reads `FundefMut::params`. Phases such as `DCR` rely on this list being
  complete (second review, finding 6).
- **Walks destructure every node without `..` and match exhaustively** (Q10). Adding a variant
  or a field is a compile error in every walk, `show`, and code generator that misses it.
- The required `Rebuild` methods cannot fail. Anything that can fail for a user reason
  happens in an earlier phase (for `DR`: in `TI`), so a failure inside a rebuild is a compiler
  bug.
- `rebuild_fundef` rebuilds `vars` before `body`.
- There is no per-traversal phase constant. The driver sets the current phase (Q19).
- **Whole-program data.** Before `TI`, a `signatures: IndexVec<FundefId, Signature>` is computed
  from the program. `TI` and `DR` borrow it immutably while they mutate or consume fundefs,
  which also covers recursion (review finding 9).

### Example phases

**`CF` (`VisitMut` on `IR<Typed>`)**: compare with today's 108 lines:

```rust
pub fn constant_fold(p: &mut Program<Typed>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    each_fundef_mut(p, |f| ConstantFold::default().visit_block_mut(f.body));
    Ok(())
}

#[derive(Default)]
struct ConstantFold { known: VarMap<Option<Const>> }

impl VisitMut<Typed> for ConstantFold {
    fn visit_stmt_mut(&mut self, s: &mut Stmt<Typed>) {
        walk_stmt_mut(self, s);                       // fold the rhs first
        if let Stmt::Let { lhs, rhs: Expr::Const(c), .. } = s {
            self.known[*lhs] = Some(*c);
        }
    }
    fn visit_expr_mut(&mut self, e: &mut Expr<Typed>) {
        walk_expr_mut(self, e);
        if let Expr::Prf(p) = e
            && let Some(c) = fold_prf(p, |v| self.known[v])
        {
            *e = Expr::Const(c);                      // replace in place
        }
    }
}
```

**`DCR` (`Visit` + `VisitMut` on `IR<Typed>`)**: `VarId`s are unique per function, so one
`used` table serves all nested regions, which removes today's comprehension bug. A `Let` is
live if its variable is used, if its rhs contains a `debug_print` (Q12), or if it defines a
pattern variable (Q28). A first `Visit`
computes the second condition bottom-up in one linear pass (second review, finding 9):

```rust
pub fn dead_code_removal(p: &mut Program<Typed>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    each_fundef_mut(p, |f| {
        let has_print = HasPrint::run(f.body);   // Visit: VarMap<bool>, keyed by Let lhs
        let pattern = VarMap::from_iter(f.pattern_vars.values().map(|&v| (v, true)));
        DeadCode { used: VarMap::default(), has_print, pattern }.visit_block_mut(f.body);
    });
    Ok(())
}

struct DeadCode { used: VarMap<bool>, has_print: VarMap<bool>, pattern: VarMap<bool> }

impl VisitMut<Typed> for DeadCode {
    // Backwards, so it overrides the block instead of using rewrite_stmt.
    fn visit_block_mut(&mut self, b: &mut Block<Typed>) {
        self.used[b.ret] = true;
        let mut kept = Vec::new();
        for mut s in mem::take(&mut b.stmts).into_iter().rev() {
            let live = match &s {
                Stmt::Let { lhs, .. } => self.used[*lhs] || self.has_print[*lhs] || self.pattern[*lhs],
                Stmt::DebugPrint { .. } => true,      // prints are roots (Q12)
            };
            if live { walk_stmt_mut(self, &mut s); kept.push(s); }
        }
        kept.reverse();
        b.stmts = kept;
    }
    fn visit_use_mut(&mut self, v: &mut VarId) { self.used[*v] = true; }
}
```

**`TI` (`VisitMut` on `IR<Untyped>`)**: no `ExprOut`. Operands are variables, so an
expression's type is a lookup plus a shared rule ("Typing and dispatch rules"). For a `Call`
or `Fold`, `TI` resolves the target, writes it into the node's `CallTarget::resolved` (Q18),
and types the call with `type_of_call`. After the body, it proves the fundef's annotations
(Q32):

```rust
pub fn type_infer(p: &mut Program<Untyped>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let sigs = signatures(p);                      // collect, then apply
    let mut diags = Vec::new();
    each_fundef_mut(p, |f| {
        for p in f.params { f.vars[p.var].ty = TypeState::Known(ValueType::Array(p.ty.clone())); }
        TypeInfer { vars: f.vars, sigs: &sigs, diags: &mut diags }.visit_block_mut(f.body);
        check_annotations(f.annotations, f.vars, &mut diags);   // skips TypeState::Error
    });
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

impl VisitMut<Untyped> for TypeInfer<'_> {
    fn visit_stmt_mut(&mut self, s: &mut Stmt<Untyped>) {
        walk_stmt_mut(self, s);                        // nested blocks first
        if let Stmt::Let { lhs, rhs, span } = s {
            // calls: resolve + type_of_call; everything else: rules::type_of
            match self.infer(*lhs, rhs) {
                Ok(ty) => self.vars[*lhs].ty = TypeState::Known(ty),
                Err(TypeError::FromErrorOperand) => self.vars[*lhs].ty = TypeState::Error,  // already reported
                Err(e) => {
                    self.diags.push(e.at(*span));      // incl. "no matching instance"
                    self.vars[*lhs].ty = TypeState::Error;
                }
            }
        }
    }

    fn visit_tensor_mut(&mut self, t: &mut Tensor<Untyped>) {
        self.vars[t.iv].ty = self.iv_type(t.lb, t.ub);   // iv before its body
        walk_tensor_mut(self, t);
    }
}
```

**`DR` (`Rebuild<Untyped, Typed>`)**: replaces the 360-line hand-written walk. It only applies
what `TI` stored in the IR, so it cannot fail:

```rust
pub fn resolve_dispatch(p: Program<Untyped>, _: &Ctx) -> Result<Program<Typed>, Vec<Diagnostic>> {
    Ok(ResolveDispatch.rebuild_program(p))
}

struct ResolveDispatch;

impl Rebuild<Untyped, Typed> for ResolveDispatch {
    fn rebuild_var_type(&mut self, _: VarId, ty: TypeState) -> ValueType {
        match ty {                                      // TI errors stop the driver before DR
            TypeState::Known(t) => t,
            _ => unreachable!("TI types every variable"),
        }
    }
    fn rebuild_callee(&mut self, _: VarId, c: CallTarget) -> Callee {
        c.resolved.expect("TI resolves every call")
    }
    fn rebuild_annotations(&mut self, _: Vec<Annotation>) {}   // proven by TI (Q32)
}
```

**`LOWER` (AST → `IR<Untyped>`)**: a sketch of the core. Flattening and SSA are one function:

```rust
fn lower_expr(&mut self, e: &ast::Expr, out: &mut Vec<ir::Stmt<Untyped>>) -> VarId {
    let rhs = match &e.kind {
        ast::ExprKind::Var(name) => return self.env.lookup(*name),   // no copy
        ast::ExprKind::Prf(p)    => ir::Expr::Prf(p.map(|a| self.lower_expr(a, out))),
        ast::ExprKind::Call { name, args } => ir::Expr::Call {
            callee: *name,
            args: args.iter().map(|a| self.lower_expr(a, out)).collect(),
        },
        // Cond, Tensor, Fold: lower each nested Block with env.push() / env.pop()
        // ...
    };
    let lhs = self.fresh_temp(e.span);        // no source name; show prints it as _<VarId>
    out.push(ir::Stmt::Let { lhs, rhs, span: e.span });
    lhs
}
```

### Validators

The driver runs `Repr::validate` after every phase when the compiler itself is built with
`debug_assertions`, or when `--validate` is given. This is unrelated to `--debug-print`, which
concerns the generated code. For the AST, `validate` does nothing: `CTP` and `LOWER` report
problems in the source as diagnostics. The IR validator checks:

- every `VarId` is in range, defined at most once, and every used `VarId` exactly once
- every `Call`/`Fold` is the rhs of a `Let`
- for `Untyped`: every `Annotation::var` is in range and defined (Q32)
- every use is in scope: defined earlier in the same block or an enclosing one, and an `iv` is
  used only inside its comprehension
- for `Typed`: every callee exists, and the argument count matches the instance. For
  `Untyped`, a wrong argument count is a user error, which `TI` reports.

A validator failure is a compiler bug. It reports the phase that ran last.

### Diagnostics

One `Diagnostic { span, message, labels }` type. Phases return
`Result<T, Vec<Diagnostic>>` for user errors. Panics are kept for compiler bugs only. Rendering
is done once, in `compile` (crate choice: refine).

### Naming (Q14)

The new types use the glossary terms: `AxisPattern::Extent { .. }` / `AxisPattern::Segment { .. }`
replace `FixedDim`, `VarDim`, `FixedShape`, `VarShape`. `Stmt::DebugPrint` replaces `Printf`.
A UDF is an element of a family (`FundefId`), and an instance is a UDF or one of its
specialisations (Q44). The exact variant fields are for refine.

### debug_print

- `Printf` is renamed `debug_print` (Q5). It is a statement in both the AST and the IR.
- Without `--debug-print` (Q16), `LOWER` drops it, so the IR never contains it.
- With it, a print is a root for `DCR`: it keeps its operand and its enclosing region alive
  (Q12).
- When it runs is unspecified. Phases may move it, and inside a comprehension the order of
  prints is unspecified. Code generators must not rely on its position for correctness.

### Testing (for refine)

Q4 rejected snapshot tests of the current output, not tests in general. Today `imp_lang/src`
has no `#[test]`. Every phase is rewritten, so the plan should add per-phase tests on small IR
fixtures, and end-to-end example programs with expected results (third review, finding 13).

### Out of scope

These were listed as alternatives earlier, but they are separate features with their own design
docs. The new IR should make them easier, and none of them change this design:

- Pattern-variable resolution as dependency solving (defining occurrences).
- Overload precision as a partial order over whole signatures, sorted topologically instead of
  with `sort_by`.
- Dispatch wrappers as decision trees (Maranget 2008).
- E-graph rewriting (`egg`).

### Alternatives considered

- **One AST to codegen** (generic over 3 invariants, with `Fold` between them). Claude's
  preference, rejected by the user in favour of separate representations (Q2). Reasons: each
  stage gets data structures and rules built for it. The IR can be strict because neither
  parsing nor codegen has to fit inside it.
- **Building the codegen representation now** as a copy of the IR. Rejected: it has no rules
  of its own until memory management or loop lowering exists.
- **Split after `DR`.** Rejected (Q6). It would keep `TI` and `DR` on a tree, so the AST would
  need 3 to 4 invariants.
- **Validators only** (rustc-style). Rejected (Q1): changes between representations and
  invariants would no longer be checked at compile time, against priority 2. Note the limit of
  what types check (critique C8): the order of phases *within* one invariant is not checked.
  The design reduces such hidden dependencies (`RNF` is gone, and phases communicate only
  through fields the invariant types), but does not eliminate them.
- **`&'ast` + `RefCell` arenas** (today). Rejected (Q3): it causes W5–W9.
- **Expressions in an arena (`ExprId`).** Rejected (Q3): a mutable walk must take a node out of
  the arena, which brings back the placeholder.
- **Generated walks** (`macro_rules!` or a proc-macro derive). Rejected for now (Q10): there are
  few node kinds, and exhaustive destructuring already gives compile-time completeness. Can be
  revisited if the node set grows.
- **Nanopass.** Too much code generation for this size.
- **`PhaseInfo` constant per traversal** (first draft). Rejected (Q19): it does not fit phases
  made of several traversals, phases with no traversal, or shared helper traversals.
- **A dispatch side table passed from `TI` to `DR`** (first answer to Q18). Replaced by
  `CallTarget::resolved` (Q19): phases communicate only through the program.
- **Runtime checks for body annotations** (Q17, Q27, Q29: `Check` expressions that the C
  evaluates, with failures returned as error codes and then as `Err`). Replaced by Q32: only the
  Rust wrapper checks at runtime, and body annotations are proven statically. Claude preferred
  keeping a panicking runtime check in bodies, because internal failures panic anyway and the
  static rule makes acceptance depend on `TI`'s precision. The user kept compile errors.
- **Annotations that narrow types** (Q33, option A): `y` gets `i32[n]` through a type-narrowing
  `Copy`. Rejected: body annotations may not name bound pattern variables (Q35), so the
  narrower type would never be used.
- **The Rust wrapper calling a C instance directly** (Q38 as first answered). Rejected (Q41):
  the host binary could never reach a specialisation added at runtime. The Rust wrapper now
  calls a UDF wrapper.
- **New pattern variables in body annotations in this refactor** (Q35–Q37, Q39). Deferred to a
  separate feature (Q43): they need derivation statements shared with `ATP`, scope rules, and
  ordering care in `TI` (third critique, F7), and nothing else in this refactor depends on them.
- **One dispatch decision, in C** (Q38): a C `foo_select(args) -> int` used by both the C
  wrapper and the Rust wrapper. Rejected by the user in favour of the Rust wrapper dispatching
  itself. Drift is prevented by the shared `cg::dispatch_plan`.
- **Whole-program traversal by default** (`visit_program`/`visit_fundef` in the traits).
  Rejected (Q20): every phase would repeat the borrow split between `vars` and `body`.

## Plan

Draft. The first refine session (2026-12-08) stopped at Q32, which sent the feature back to
design. Decisions already made with the user, to carry into the next refine:

- **Scope.** Tuples and annotations are implemented through parser syntax (`a, b = e;`,
  `(x, y)` results, `-> (T, U)`, `T y = e;`), AST, `LOWER`, typing rules, `CF`/`DCR`, `show`
  and the validator. *Revised by Q47:* the Rust host interface returns tuples in this
  refactor, and C codegen of tuples is `todo!()`. Runtime argument checks in
  the Rust wrapper follow Q32. Whether they are in this refactor is open for the next refine.
- **Migration.** S1 moves the old compiler unchanged into `imp_lang/src/legacy/` (a pure
  move plus path edits). New code is written at its final paths, unit-tested, and runnable
  through a temporary `--next` CLI flag, so `-b` works on the new pipeline as phases arrive.
  The last step switches `compile`, deletes `legacy/`, and drops `id-arena`/`typed-arena`.
- **Crates.** `indexmap` for `IndexMap`. `codespan-reporting` renders diagnostics. The
  interner and `IndexVec`/`VarMap` are small hand-written modules (`VarId`'s debug-only owner
  field does not fit the `index_vec` crate).
- **Dispatch in `TI`.** *Superseded by Q34:* `rules::resolve` returns `Callee::Udf` (Q46) only
  when the match is proven, and `Callee::Wrapper` otherwise, typed as the join (Q31).

Gaps found in the Design, to fix there or in the Plan:

- **Parameter types.** *Resolved in the Design (Q40):* `params: Vec<Param>` with
  `Param { var: VarId, ty: Type }`.
- **Spans.** The lexer's `Span` is line/column. The design (and `codespan-reporting`) needs
  byte offsets, so the shared lexer changes.

## Reviews

### Design review 2026-12-08

Verdict: revise
Findings (most important first):
1. [gap] IR and AST `Fold` nodes, Traversal traits: `Fold(Fold)` and `Fold<I>` are never defined. Today's `FoldFun` has two forms, `Name` and a partial application `Apply { args: [Placeholder | Bound] }`. `fold_callee(callee, args: &[VarId])` cannot describe the placeholders, whose types are the element type and the neutral type. Define `Fold<I> { neutral: VarId, fun: FoldFun<I>, selection: Tensor<I> }` with `args: Vec<Option<VarId>>`. Make `fold_callee` take argument types (`&[&Type]`) rather than VarIds, so Call and Fold share it.
2. [ambiguity] `Typed::Callee = FundefId`, DR example "or the family's wrapper": today CGC builds the dispatch wrappers, and they are not fundefs. Either DR appends wrapper fundefs to the IR (then say who builds their bodies during a by-value `Fold`), or use `Callee::Instance(FundefId) | Callee::Wrapper(Symbol, BaseSignature)`.
3. [inconsistency] Traversal traits: the trait `ir::Fold` clashes with the node `ir::Fold<I>` (traits and structs share a namespace), and `trait Phase { const PHASE: Phase; }` clashes with `enum Phase`. Rename the trait (`Rebuild` or `Folder`) and the phase trait.
4. [inconsistency] Validators vs DCR: "every VarId ... defined exactly once" fails once DCR deletes a `Let`, because its `VarInfo` stays in `vars` with no definition. `pattern_vars` can then point at a deleted prelude variable. Change the rule to "defined at most once, and every used variable defined exactly once". Say whether DCR may delete prelude statements, and what a dangling `pattern_vars` entry means, or compact `vars`.
5. [inconsistency] DCR example vs Q12: the sketch decides liveness only from `used[lhs]`. A dead `Let` whose Tensor or Cond body contains a `DebugPrint` is therefore deleted, print included, against "keeps its enclosing region alive". State the rule: a `Let` whose rhs contains a print is live. Fix the sketch to match.
6. [ambiguity] debug_print / Validators: "debug build" means two things. For validators it is the compiler's own `cfg(debug_assertions)`. For `debug_print` it is presumably the IMP module's build mode. Name the switch for prints (a CLI flag or a build.rs profile), and say whether a release-built compiler can emit them.
7. [gap] No copy expression, LOWER, TI: `ast::Assign.ty` annotations have no place in the IR. With `i32[5] y = x;` and `y` bound to x's `VarId`, the annotation can neither go on x's `VarInfo` nor be checked. The TI sketch also overwrites `VarInfo.ty` unconditionally. Decide where annotations live (seed `VarInfo.ty` and check it in TI?) and how annotated copies are lowered.
8. [gap] Diagnostics vs Fold: the required `Fold` methods cannot fail, so `fold_callee` must return a FundefId even when no instance matches. That brings back a placeholder (W6). State that TI reports "no matching instance", so a DR failure is a compiler bug, or make the `fold_*` methods return `Result`.
9. [risk] TI/DR examples, borrowing: `fold_program` consumes `Program<F>`, yet `resolve` needs the families and the other fundefs' signatures. TI mutably borrows one fundef while it needs the signatures of others, including its own for recursion. Specify a precomputed `IndexVec<FundefId, Signature>` passed to these phases.
10. [ambiguity] VisitMut operand hook: DCR overrides `visit_use(v: VarId)` inside `VisitMut`, but the other methods are named `*_mut`. Decide between `visit_use_mut(&mut VarId)`, which later substitution or CSE passes need, and read-only `visit_use`.
11. [ambiguity] Shared leaves / LOWER: who owns the `Symbol` interner (global, thread-local, or a context)? `show`, diagnostics and RNF mangling all need it. `self.fresh(None, span)` conflicts with the non-optional `VarInfo.name: Symbol`. Say how temporaries are named and when `show` prints `x#2`.
12. [nit] The AST `Program` has no `families`, so say which step builds them (LOWER?). Also state the `Phase` enum change (FLT/SSA → LOWER), and which `show` backs `-b` for each representation. The DCR heading says "VisitMut + Visit" but only `VisitMut` is shown.
Questions for the user:
- Should dispatch wrappers become IR fundefs, visible to CF and DCR, or stay something codegen produces?
- What switches `debug_print` on: an `imp_lang` CLI flag, or the Rust profile of the host build?
- Should an annotated copy `T y = x;` stay in the IR as a checked statement, or be checked during lowering?

**Resolution** (with the user, 2026-12-08):

1. Accepted. `Fold<I>`/`FoldFun<I>` are defined, and placeholders are `None`. Instead of passing argument types, `TI` resolves dispatch and `Rebuild::rebuild_callee` takes the call site (Q18).
2. Accepted: `Callee::Instance(FundefId) | Callee::Wrapper(FamilyId)`. Wrappers stay in codegen (Q15).
3. Accepted. The trait is renamed `Rebuild`, and the phase trait `PhaseInfo`.
4. Accepted. "At most once, and every used variable exactly once". `vars` is not compacted. A dangling `pattern_vars` entry means unused.
5. Accepted. A `Let` whose rhs contains a print is live. Sketch fixed.
6. Accepted: the `--debug-print` CLI flag, set by `build.rs` from the host's `PROFILE` (Q16). Validators use the compiler's own `debug_assertions`.
7. Accepted. Annotations are checks, stored in `VarInfo::declared`. An annotated copy lowers to `Copy(x)` (Q17). The runtime-check representation is left to refine.
8. Resolved by Q18. `TI` reports "no matching instance", and `Rebuild` cannot fail.
9. Accepted: a precomputed `signatures: IndexVec<FundefId, Signature>`.
10. Accepted: `visit_use_mut(&mut VarId)` in `VisitMut`.
11. Accepted. A global thread-local interner, `VarInfo::name: Option<Symbol>`, temporaries shown as `_<VarId>`, and renamed variables as `x#2`.
12. Accepted. `LOWER` builds the families, `FLT`/`SSA` → `LOWER` in `Phase`, there is one `show` per representation, and the `DCR` heading is fixed.

### Design review 2026-12-08 (second, with scalability focus)

Verdict: revise
The node and trait design is sound, and the first review's findings are all resolved. What is missing is the layer above `Visit`/`VisitMut`: how a phase plugs into the pipeline and how it handles per-fundef state. The "adding a phase is easy" goal depends on exactly that layer.

Findings (most important first):
1. [gap] Pipeline, `PhaseInfo`: the doc never says how `compile()` runs a phase. Today every phase is a free function plus `breakpoint!`. The design adds validation after each IR phase, `-b` through each representation's `show`, `-d` tracing, and `Result<_, Vec<Diagnostic>>`, but not where these are wired in. `const PHASE` on a traversal struct does not fit `LOWER`, `VO`, `SO`, a phase made of several traversals, or a helper traversal shared by phases. Suggested change: fix one phase signature, such as `fn(&mut ir::Program<I>, &Ctx) -> Result<(), Vec<Diagnostic>>`, or by value for `Rebuild`. Add one driver step, `run_phase(Phase::X, ...)`, that sets the log target and does breakpoint, validation and diagnostics. Then write down the checklist for a new phase: a `Phase` variant, a module with a `//!` header, and one line in `compile`.
2. [gap] Per-fundef state: `VarId`s are per fundef, so each side table has to be built for each fundef: CF `known`, DCR `used`, TI `dispatch`. None of the sketches shows where that happens. TI "is started per fundef rather than through `visit_fundef`", which is an ad-hoc borrow split that every phase needing `vars` inside `visit_expr_mut` will have to repeat. Suggested change: define one standard entry point, for example `ir::each_fundef_mut(prog, |id, vars, body| ...)` or a `FundefPass` trait that receives `&mut vars` and `&mut body` separately. Also say whether `visit_fundef`/`visit_program` stay trait methods at all.
3. [gap] Inserting statements: `VisitMut` can replace a node in place, but it cannot emit new `Let`s next to the current one. Most planned phases need that: with-loop folding, CSE with hoisting, inlining, scalarisation, and the runtime annotation checks from Q17. DCR already rewrites its block by hand. Suggested change: add a block-level hook to `walk_block_mut`, e.g. `fn rewrite_stmt(&mut self, s: Stmt<I>, out: &mut Vec<Stmt<I>>)`, and an IR helper `fresh_var(&mut vars, VarInfo)`.
4. [risk] Side tables vs new variables: `fundef.var_table()` returns a fixed-length `IndexVec`. A phase that adds variables leaves its own earlier tables too short, and so does any longer-lived table such as `dispatch`, so indexing panics. Suggested change: either require tables to be built after any additions, or give tables a growable `get`/`ensure`.
5. [risk] Cross-fundef access: only `signatures` is covered (finding 9). Inlining, specialisation and call-graph analyses must read other fundefs' bodies while mutating one. Suggested change: name the pattern, either collect-then-apply or take the fundef out with `mem::replace`, so each phase does not invent its own.
6. [ambiguity] Use/def hooks: does `VisitMut` have `visit_def_mut`, and does it take `&mut VarId` or `VarId`? A mutable def can break SSA, so by value seems safer. Also state that every `VarId` field is visited exactly once, as either a use or a def. That covers `Block::ret`, `Tensor` `lb`/`ub`/`iv`, `Fold` neutral and bound args, `Cond` cond, and params. Phases like DCR rely on this being complete.
7. [gap] TI sketch: the walk types nested blocks before the `Let`, but nothing types a comprehension's `iv` before its body is walked. Suggested change: say that TI overrides `visit_tensor_mut` to type `iv` from `lb`/`ub` first.
8. [ambiguity] Validators: the release-build switch is "a CLI flag". Name it. Also say whether the AST gets a validator for `CTP`/`ATP`, and whether `Untyped` argument counts are checked against families (Q1 lists argument counts as a validator concern).
9. [nit] DCR: `contains_print(rhs)` re-walks each nested rhs, which is quadratic in nesting depth. Return a "contains print" flag bottom-up from `visit_block_mut` instead.
10. [nit] Adding a node touches about 10 hand-written sites: ast `Visit`/`VisitMut`/show, `LOWER`, ir `Visit`/`VisitMut`/`Rebuild`/show, the validator, and 3 code generators. Exhaustive destructuring makes each one a compile error, which is fine, but list the sites in the doc as the checklist for a new node.

Questions for the user:
- Should a phase run per fundef by default, with whole-program phases as the exception, or the other way round?
- Should `VisitMut` support inserting statements now, or wait until the first optimisation that needs it?

Reviewed: /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md (Design section), checked against /home/jordy/Documents/imp-lang/doc/glossary.md and /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs.

**Resolution** (with the user, 2026-12-08):

1. Accepted: a phase driver with two phase shapes, `Repr` for validation and `show`, and checklists for adding a phase, a node, or a representation (Q19). Also added the rule "phases communicate only through the program", which moved `TI`'s dispatch results into `CallTarget::resolved`.
2. Accepted: per fundef by default, through `each_fundef_mut` and `FundefMut`. `Visit`/`VisitMut` start at `Block` (Q20).
3. Accepted: the `rewrite_stmt` hook and `Vars::fresh` (Q21). `TI` uses it for runtime annotation checks.
4. Accepted: `VarMap<T: Default>`, which grows on write and returns the default when read past its end.
5. Accepted: "collect, then apply" is the documented pattern.
6. Accepted. `visit_def` takes its argument by value in both traits, and the doc lists every `VarId` field with its use/def role.
7. Accepted. `TI` overrides `visit_tensor_mut` to type `iv` first. The sketch also types the parameters.
8. Accepted: `--validate`. There is no AST validator. `Untyped` argument counts are a user error that `TI` reports.
9. Accepted: a linear `HasPrint` pre-pass.
10. Accepted: a checklist for adding a node.

### Critique 2026-12-08 (section: Design)

Most likely to sink it: the IR only goes one way, `Untyped` → `Typed`, and its types still name variables by `Symbol`. So the first feature that needs re-typing after optimisation (type upgrade, static re-dispatch, specialisation, which is the user's research area) has to reopen both `Inv` and `Type`.

Findings (most damaging first):
1. [breaks] Pipeline / `Inv` / TI sketch: `TI` is `impl VisitMut<Untyped>` and writes `Option<Type>` and `CallTarget::resolved`. `DR` consumes the program, and nothing goes back. Q2 calls the IR the home of "the main optimisation cycles", but no type upgrade can run after `CF`. Scenario: `CF` folds `s = @shapeA(a)` to `[500,500]`. The tensor built from `s`, and the later `matmul(t,t)`, keep their `TI`-era type `i32[.,.]` and `Callee::Wrapper(fam)` forever. Reaching `Instance(matmul_500)` would need a second copy of every typing and dispatch rule written against `Typed`. The current `Inv` (two associated types, rules hard-coded per invariant) cannot express sharing them. Confidence: high.
2. [claim] Shared leaves, "names inside are Symbols" vs Q1 "names → ids": IR types still refer to variables by name. Today `TI` copies the callee's `ret_type` into the caller (`target.ret_type.clone()`) and names ub axes after variables (`extract_ub_axes`). In `fn g(i32[n] a, i32[m] b) { x = f(b); ... }` with `f: i32[n] -> i32[n]`, `x` gets type `i32[n]`, which in `g` means a's extent. A local `n` shadowing a pattern variable (n#2) cannot be told apart from n#1, and `pattern_vars` silently picks n#1. These name references are also uses that `Visit` never sees. `DCR` can delete the prelude `n = ...` while a `declared: i32[n]` runtime check (Q17) or a type still needs it. That breaks the "every VarId visited exactly once" promise DCR relies on. Confidence: high.
3. [assumption] `Let { lhs: VarId }`, `Block.ret: VarId`, "the call site is the Let's lhs", and `rebuild_callee(site, ..)` all assume single-valued expressions. doc/cond.md plans `res, b = if ...` as future work, and the RNF docs already say "the number of return values must stay the same". Multiple return values would break the call-site key, DCR's per-lhs liveness, the validator, and `Rebuild`. Confidence: medium.
4. [hard] "Definitions are an analysis" vs TI: `defs(&fundef)` borrows the body, while `TI` holds `&mut body` (it fills `resolved` and inserts checks). Today's `TI` needs definitions: `extract_ub_axes` follows the ub's def to an `Array` literal and its `Usize` constants. "Collect, then apply" means cloning every rhs, nested tensor bodies included, or each phase building its own ad-hoc def map. With-loop folding will hit the same wall, worse, because its rewrites change the definitions it reads. Confidence: high (borrow conflict), medium (cost).
5. [breaks] TI error recovery: `VarType = Option<Type>`, where `None` already means "not yet typed". There is no error type. With `x = foo(a); y = x + 1;` and no matching `foo`, the diagnostic is pushed, `vars[x].ty` stays `None`, and typing `y` either panics (a compiler-bug panic caused by a user error, against Q13) or cascades bogus errors. That defeats `Vec<Diagnostic>`. Confidence: medium.
6. [cost] AST `Visit`/`VisitMut`: `CTP` and `ATP` only touch signatures (`trav_farg`, `trav_fret`, `trav_fundef`). Neither walks a body, and `LOWER` is hand-written. Both AST walks have zero users, yet the node checklist makes them mandatory for every new node. Confidence: high.
7. [assumption] DCR liveness ("live iff used, or contains a print") assumes prints are the only observable effect. The Q17 runtime annotation checks and the "no instance matches" failures are effects too. Any check statement whose result is unused gets deleted, so `i32[n] y = g(v);` loses its check after `DCR`. The check's representation is deferred to refine, but this rule is fixed now. Confidence: medium.
8. [claim] Alternatives, "phase order checked at compile time": within one representation it is not. `LOWER` runs fine without `ATP`, then reports "undefined variable `n`" as a user diagnostic. `CGC` requires `RNF` (its header says so), yet `CF`, `DCR`, `RNF` and `CG*` all take `Program<Typed>` in any order. The design has the same 3 invariants as today. Confidence: medium.
9. [claim] "A new field or variant is a compile error in every walk" covers uses, but `visit_def` is by value. Inlining, with-loop folding and with-loop unrolling must give duplicated bodies fresh `VarId`s. They have to override `rewrite_stmt` (Let lhs) and `visit_tensor_mut` (iv) by hand, and a future def site is missed silently. A forgotten callee `VarId` that lands in range of a live caller variable passes the validator ("in range, defined once, in scope"), and `VarMap` returns a default instead of panicking. Confidence: medium.
10. [assumption] Phase driver / Shared leaves: the interner and the current phase are thread-local. `each_fundef_mut` is the obvious rayon target (priority 3), and an execution-time oracle would likely compile on a host background thread. `Symbol::as_str` on another thread reads a different interner and returns the wrong name or panics, while `Symbol` is still `Send`. Confidence: low-medium.
11. [claim] Phase driver, "one of two shapes": the code generators fit neither. They borrow the program and return a `String`, so they are not `&mut R -> ()` and not `A -> B` by value with `B: Repr`. `CGC` also needs `module_name`, which `Ctx` ("CLI options") does not hold. Confidence: medium.
12. [assumption] Q4 / testing: `imp_lang/src` has 0 `#[test]`, and snapshot tests were rejected. Every phase (about 6.6k lines) is rewritten against a new AST and IR, with nothing to show a phase still does what it did. Confidence: medium.

Stupid questions:
- Which phase re-types a variable whose type becomes more precise after `CF`, and on which invariant does it run?
- In the IR, what does the `n` inside `Type` resolve to: `pattern_vars`, the innermost `n`, or the callee's `n`?
- Who calls `ast::Visit` first?
- What does `TI` write into `vars[x].ty` when typing `x` fails?
- Once a check returns no used value, what keeps it alive?
- How does a specialised instance from the oracle get into a `Program<Typed>` whose wrappers exist only as strings in `CGC`?

Files: /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md, /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs (lines 227-258, 337-349), /home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp/analyse_tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/cg/rename_fundefs.rs, /home/jordy/Documents/imp-lang/doc/cond.md

**Handling** (2026-12-08). The `reviewer` assessed every finding (third review, below). C1 → rules that do not depend on the invariant, plus Q23. C2 → Q25 (proposal in "Types in the IR"). C3 → Q24. C4 → forward-walk `VarMap` pattern. C5 → `TypeState`. C6 → AST traits dropped. C7 → `Stmt::Check` plus Q22. C8 → claim reworded, and `RNF` replaced by `cg::c_names`. C9 → `clone_block_fresh`, and a debug panic in `VarMap`. C10 → thread-safe interner, and the phase moved into `Ctx`. C11 → a third phase shape (emit). C12 → a testing note for refine. Stupid questions: answered by Q23 (re-typing), Q25 (the `n` in types), finding 8 (no `ast::Visit`), `TypeState::Error`, Q22 (what keeps checks alive), and the specialisation note in "Typing and dispatch rules".

### Design review 2026-12-08 (third, assessing the critique)

Verdict: revise
Findings (most important first):
1. [inconsistency] IR notes, "Annotations are checks" (line 352) says "a declared type must be at least as precise as the inferred one". Q17 says the opposite: "the inferred type must be at least as precise as the declared one". Under line 352, `i32[.] y = x` with `x: i32[5]` is an error. Under Q17 it is not. Change line 352 to match Q17: a declared type more precise than the inferred one needs a runtime check, and a less precise one is fine.
2. [critique C1, holds] Typing only goes one way, so after `CF` no phase can make a type more precise or re-dispatch a call. Suggested change: write the typing and dispatch rules as functions that do not depend on the invariant, `type_of(e, |v| &Type)` and `resolve(family, &[&Type]) -> Callee`. Make `VO` and `SO` generic over `I`. Let a `Typed` phase make `ty` more precise in place and turn a `Wrapper` into an `Instance`. `Inv` does not need to change. This also answers how a specialisation gets in: append a fundef, push it onto its family, and sort again.
3. [critique C2, holds] Today `TI` copies the callee's `ret_type` unchanged (type_infer.rs:372), so the callee's pattern variable names end up in the caller. Suggested change: in the IR, types refer to pattern variables by `VarId` (for example `Type<N>`: `Symbol` in the AST, `VarId` in the IR). `LOWER` resolves annotation names by scope. `TI` substitutes the callee's return pattern at each call, and a variable known only to the callee becomes unknown. Say whether a `VarId` inside a type counts as a use. Simplest: it does not, and runtime checks are statements whose operands are the pattern variables, so `DCR` sees them.
4. [critique C7, holds] The `DCR` rule is fixed now, but the check representation is left to refine. Suggested change: a statement is a root if it is a print or it can fail. Make runtime checks a `Stmt` kind now. This depends on the first user question below.
5. [critique C5, holds] `Option<Type>` cannot tell "not typed yet" from "typing failed". Suggested change: `Untyped::VarType = Unknown | Known(Type) | Error`. A use of `Error` reports nothing more, and `TI` never panics on user input.
6. [critique C4, holds] `defs()` borrows the body while `TI` needs `&mut` to it. In SSA, a forward walk reaches every def before its uses. Suggested change: document that `TI` (and later with-loop folding) record what they need in a `VarMap` as they pass each `Let`, like `CF`'s `known`. Keep `defs()` for read-only phases.
7. [critique C11, holds] Code generators match neither phase shape, and `emit_c` needs `module_name`. Suggested change: add a third shape, `fn(&R, &Ctx) -> Result<String, _>`, and put the module name and output directory in `Ctx`. Say what `-b CGC` prints. The `RD` phase, which exists today, disappears from `compile` without being mentioned.
8. [critique C6, holds] `CTP` and `ATP` override only `trav_fundef`, `trav_farg` and `trav_fret`, and `LOWER` is hand-written, so the AST `Visit` and `VisitMut` have no users. Suggested change: drop them until an AST phase walks bodies, and remove them from the checklist for adding a node.
9. [critique C3, holds as a decision to record] Multiple return values are future work (doc/cond.md), and they would break the call-site key. Suggested change: either use `lhs: Vec<VarId>` and `ret: Vec<VarId>` now, which is cheap, or state "single-valued, a later multi-value feature adds a statement id".
10. [critique C8, holds] The claim "phase order checked at compile time" is too strong. Inside one invariant, the order is not checked: `CGC` needs `RNF` to have run, but both take `Program<Typed>`. Suggested change: reword the claim to "changes between representations and invariants are checked". Also remove that dependency, either with a `c_name` field that `RNF` fills and `CGC` reads, or by moving name mangling into codegen.
11. [critique C9, holds, minor] Suggested change: add one shared `ir::clone_block_fresh(&Block, &mut Vars)` built on an exhaustive walk, for inlining and unrolling. In debug builds, a `VarMap` read at an index ≥ `vars.len()` should panic rather than return the default.
12. [critique C10, holds, cheap] A thread-local interner breaks if per-fundef work later runs on several threads (rayon). Suggested change: make the global interner thread-safe. Store the current phase in `Ctx`, or have worker threads inherit it.
13. [critique C12, holds as a risk for the plan] The repository has 0 `#[test]`. Q4 rejected snapshot tests, not tests in general. The plan should add per-phase tests on small IR fixtures, plus end-to-end example programs with expected values. This changes nothing in the design.
Questions for the user:
- Are runtime failures (a failed annotation check, no matching instance, an out-of-bounds selection) effects that `DCR` must keep? Or may dead code that would fail be removed, as in SaC?
- Must this refactor support making types more precise and re-dispatching calls after `CF`, or only keep that possible later?
- Design multiple return values now, or record the single-value assumption?

Reviewed: /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md (Design section and Critique 2026-12-08). Checked against /home/jordy/Documents/imp-lang/doc/glossary.md, /home/jordy/Documents/imp-lang/doc/cond.md, /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp/analyse_tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs and /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs.

**Resolution** (2026-12-08): 1 fixed (matches Q17). 2 applied ("Typing and dispatch rules"), with scope as open Q23. 3 written as a proposal, open Q25. 4 `Stmt::Check` added, with the `DCR` rule as open Q22. 5 `TypeState`. 6 applied. 7 a third phase shape, with module name and output directory in `Ctx`. `RD` stays and `-b CGC` prints the string. 8 AST traits dropped. 9 open Q24. 10 claim reworded, and `RNF` replaced by `cg::c_names`. 11 applied. 12 applied. 13 a testing note for refine.

### Critique 2026-12-08 (second; section: Design; focus: changes after the first critique)

Most likely to sink it: the post-critique fixes (`Type<VarId>`, `Stmt::Check`, tuples, rules that don't depend on the invariant) were each added in one section, and the rest of the design was never updated to match. The first implementer who wires them together finds signatures that cannot express them.

Findings (most damaging first):
1. [breaks] "Copying code" + Q25: `clone_block_fresh(&Block<I>, &mut Vars<I>)` takes only the destination `Vars`. When inlining, the callee's `VarInfo`s (name, `ty`, `declared`, kind) are therefore looked up by callee `VarId`s in the *caller's* table, so they get unrelated caller entries. Even with a source `Vars`, the `VarId`s inside the copied types and `declared` are "not a use", so the exhaustive walk never renames them. Example: inlining `f(i32[n] a) -> i32[n]` gives a caller variable of type `i32[<callee n's id>]`, which names some caller variable. The validator checks uses only, and the `VarMap` panic only fires for ids ≥ len, so it goes unseen. The same holds for any `TI` path that forgets the Q25 substitution: every fundef numbers its ids from 0. Confidence: high.
2. [breaks] `Stmt::Check` / Q22 / "Copies" / "Tuples": the design never says whether the guarded variable is a use (the uses list omits `Check`, `Tuple` and `Proj`). Both answers fail. Take `i32[5] y = x; return y;` with `x: i32[.]`. If the guard is not a use, copy propagation ("may remove it after TI") or the designed `Proj(Tuple(xs), i)` → `xs[i]` simplification rewrites `return y` to `return x`. Then `y` is dead, the check is dead, and DCR deletes it while the value it guards is returned unchecked. If the guard is a use, propagation retargets the check to `x`, whose `declared` is `None`, so the check has nothing left to check. Also, any use-counting analysis then sees `y` kept alive by its own check. Confidence: medium-high.
3. [claim] "Typing and dispatch rules (Q23)": `type_of<I: Inv>(e: &Expr<I>, ...)` cannot type a `Call` or `Fold`. `I::Callee` is opaque (only `Clone + Debug`), so it gives no family or instance, and `&Expr` cannot fill `CallTarget::resolved`. `ty: Fn(VarId) -> Option<&Type>` merges `Unknown` and `Error`, so `TypeError::FromErrorOperand` cannot be produced. For a `Wrapper`, nothing says which instance's return pattern Q25 substitutes. The `TI` sketch calls `self.type_of`, not the shared rule, so it already does not use it. Confidence: high.
4. [breaks] Tuples (Q24/Q26) vs the rest of the doc: the AST has no way to write `a, b = e`. `Assign.lhs` is one `Symbol`, `ExprKind` has no tuple, and `Fundef::ret` is a `Type`. In the IR, `Fundef::ret: Type`, `FundefMut::ret: &Type`, `Inv` ("Typed: Type"), `TypeState::Known(Type)`, `rebuild_var_type -> Type`, `declared: Option<Type>`, `type_of -> Type`, and `resolve(args: &[&Type])` all contradict "`ValueType` is `Typed::VarType`". `t = f(x)` with `f -> (i32, i32[n])` has nowhere to store its type. Confidence: high.
5. [breaks] `VarMap`'s debug panic ("index ≥ `vars.len()` at creation and never written"): every sketch builds it with `VarMap::default()`, which has no length. With a length of 0, DCR's `self.used[*lhs]` panics on every dead `Let` (never written), and CF's `self.known[v]` panics on every non-constant operand. Otherwise the check is dead code. In both cases a callee id below the caller's `len` (the usual case) passes. Confidence: high.
6. [claim] TI sketch / Q17: after a check is inserted, `vars[y].ty` is set to the *inferred* type. So `i32[500,500] t = load(..); matmul(t, t)` still dispatches through `Wrapper`. An annotation never improves dispatch, which undercuts the Q23 matmul example. In SSA, the only way for `y` to get the declared type is that every use of `y` comes after a check that DCR may delete (Q22). Confidence: medium.
7. [hard] Phase driver: "compile names each phase exactly once", the phase result `Result<(), _>`, and "phases communicate only through the program" leave the "main optimisation cycles" (Q2) and re-running `VO`/`SO` on `Typed` (Q23) with no way to signal "changed". A fixpoint loop has to compare whole programs or run a fixed number of times. `-b CF` stops only in iteration 1, and `-b SO` cannot pick the `Typed` run. Confidence: medium.
8. [assumption] Q25 "a type whose def was deleted keeps its meaning as a static fact": this assumes no phase ever turns a type extent into an operand. Folding `s = @shapeA(b)` with `b: i32[n]` into `Array([n])`, a natural CF step that the Q23 example implies, creates a use of `n` after DCR deleted the prelude `n = ...`. Also, types may name locals ("resolved by scope", ub-following over `VarId`s that are no longer just params). A tensor whose body yields `{j -> 0 | j < [k]}`, with `k` defined per iteration, gets the type `i32[10, k]`: a rectangular claim, with `k` out of scope. Confidence: medium.
9. [claim] "A specialisation ... wrappers pick it up": only `Wrapper` → `Instance` refinement is allowed. A call that `TI` statically resolved to `Instance(matmul_general)` (when it was the most precise instance) never reaches a later `matmul_500` specialisation, and `Instance` has no back-link to its family for re-resolution. Confidence: medium.
10. [cost] `cg::c_names` vs the emit shape: the three emitters still have to agree, without a shared function, on wrapper names (CGC and CGRS name them separately today) and on "one C struct per tuple type". VO only enforces one return base type per family. So for `f(i32)->(i32,i32)` and `f(i32[n])->(i32[n],i32)`, the instances return a C struct of two scalars and a struct with an `ImpArrayRaw`, and the wrapper return struct is undefined. Confidence: medium-low.

Stupid questions:
- After `i32[5] y = x;` with a runtime check, is `y`'s type the declared one or the inferred one?
- When does an optimisation cycle stop if every phase returns `()`?
- From which `Vars` does `clone_block_fresh` read the callee's `VarInfo`s?
- May a `VarId` in a type refer to a variable defined inside a tensor body or a branch?
- Is a `Check`'s guarded variable a use? And where does the check's expected type live: in the `Check`, or in `vars[guard].declared`?
- What does `type_of` return for a call through a `Wrapper` whose instances have different return patterns?

Files: /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md (Design section: "IR notes", "Typing and dispatch rules", "Types in the IR", "Tuples", "Phase driver", "Example phases"), /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs (lines 228-259, 438-462), /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs (lines 105-135), /home/jordy/Documents/imp-lang/doc/glossary.md

**Handling** (2026-12-08). The `reviewer` assessed every finding (fourth review, below). C1 → `clone_block_fresh` with source and destination `Vars`, plus `Type::map_vars`. C2, C6 → the `Check` expression, with the meet type (Q27). C3 → `type_of` split from `type_of_call`, and the join for wrappers (Q31). C4 → `ValueType` used throughout, and tuple syntax in the AST. C5 → the `VarMap` panic replaced by a debug owner on `VarId`. C7 → cycles later (Q30). C8 → types name only pattern variables, which are never deleted (Q28). C9 → `Callee::Instance { family, fundef }`. C10 → `c_names` also covers wrappers and tuple structs. Stupid questions: answered by Q27 (y's type), Q30 (cycles), C1 (source `Vars`), Q28 (types name pattern variables only), Q27 (the check's type is in the expression), Q31 (wrapper result is the join).

### Design review 2026-12-08 (fourth, assessing the second critique)

Verdict: revise
Findings (most important first). C1 to C10 are the second-critique findings, and every one holds at least in part.
1. [C4 holds; gap] Tuples, IR, AST: `ValueType` never got past its own section. `Fundef::ret`, `FundefMut::ret`, `TypeState::Known`, `Inv` ("Typed: Type"), `rebuild_var_type` and `type_of` all still say `Type`. The AST has no way to write `a, b = e` or a tuple return. Change: use `ValueType<VarId>` for the IR return, `Known` and `type_of`. `declared` and the `resolve` argument types can stay `Type`, because arguments are never tuples. Give the AST `Assign.lhs: Vec<(Symbol, Option<Type>)>`, `Fundef.ret: Vec<Type>` and a tuple form for `Block.ret`. Extend the family rule in the glossary and overloading.md to "same number of results, and the same base type per result".
2. [C2 + C6 hold; gap] `Stmt::Check`: two things are unspecified. Is the guarded variable a use? What type does `y` get? Both possible answers fail, as the critique shows. Change: replace `Stmt::Check` and the annotated `Copy` with one expression, `Let y = Check { var: x, ty: declared }`. `y`'s type is the meet of the declared and inferred types, so annotations improve dispatch (the Q23 matmul example). `x` is a use. Copy propagation must not look through a `Check`. `DCR` keeps it exactly when `y` is live, which is Q22 with no special rule. `TI` lowers it to a plain alias when the check holds statically.
3. [C1 holds] "Copying code": `clone_block_fresh(&Block, &mut Vars)` has no source `Vars`, and it does not rename the `VarId`s inside `ty` and `declared`. Change: `clone_block_fresh(src: &Block, src_vars: &Vars, dst: &mut Vars) -> (Block, VarMap<VarId>)`, plus a `Type::map_vars`. The validator must also check the `VarId`s inside types, not only the uses.
4. [C8 holds] "Types in the IR": nothing limits which `VarId`s a type may name. Change: an IR type may name only `pattern_vars` entries, which are in scope for the whole fundef. Any other extent becomes a constant or `.`. Then either `DCR` never deletes the definitions of pattern variables, or a phase may turn a type extent into an operand only after it checks that the definition still exists. Pick one now.
5. [C3 holds] "Typing and dispatch rules": `type_of<I>` cannot type a `Call` or `Fold`, because `I::Callee` is opaque. Its lookup closure also cannot tell `Unknown` from `Error`. Change: limit `type_of` to expressions that are not calls, with a lookup that returns `TypeState`-like results. Add a shared `type_of_call(target: Callee, sigs, args) -> ValueType` that does the Q25 substitution. For a `Wrapper`, define the result as the join of the instances' substituted return types.
6. [C5 holds] The `VarMap` debug panic cannot work. `default()` records no length, and `DCR` legitimately reads `used[lhs]` before any write. Change: drop it. To catch ids from another fundef, give `VarId` a debug-only owner `FundefId` that the validator compares.
7. [new; inconsistency] Decisions table, line 105: "TI resolves dispatch into a side table" contradicts the revised Q18 and the glossary's "Side table … Never passed between phases". Reword it to `CallTarget::resolved`.
8. [C9 holds, performance only] Specialisation note: a call that `TI` fixed to `Instance(general)` never reaches a later specialisation. That is still correct, only slower. Change: `Callee::Instance { family, fundef }`, and say that adding an instance may turn an `Instance` back into a `Wrapper` for that family.
9. [C10 holds partially] `cg::c_names` covers fundefs only. Today CGC and CGRS each build wrapper names (codegen_c.rs:197/217, codegen_ffi.rs:105-135), and CGRS chooses scalar or `ImpArray` per family. Change: `c_names` also returns wrapper names and tuple struct names. Define the wrapper's return struct per element: scalar if all instances return a scalar there, otherwise an array.
10. [C7 holds, forward-looking] Phase driver: `lib.rs` has no cycle today, but Q2 and Q23 assume one. Change: either have in-place phases return `Result<Changed, _>` now and add `Driver::fixpoint`, with `-b CF:2` selecting a run, or record that cycles and their `-b` semantics come with the first cycle.
11. [gap, minor] The host-boundary behaviour of a failed check or wrapper is still "shared with dispatch wrappers" and never stated. Decide whether it panics in the FFI or returns a `Result` to the host.
Questions for the user:
- After `i32[5] y = x;`, should `y` have the declared type (the meet), so that annotations can steer static dispatch?
- May an IR type name a local variable, or only the fundef's pattern variables?
- Does a call through a `Wrapper` whose instances return different shapes get the join of their return types?
- Should a failed runtime check reach the host as a panic or as a `Result`?
- Should the driver support optimisation cycles (a "changed" result, and `-b` picking a run) in this refactor, or later?

Reviewed: /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md. Checked against /home/jordy/Documents/imp-lang/doc/glossary.md, /home/jordy/Documents/imp-lang/doc/overloading.md, /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs, /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs and /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs.

**Resolution** (2026-12-08): 1 applied. 2 applied (Q27). 3 applied. 4 Q28: pattern variables only, never deleted. 5 applied, wrapper result is the join (Q31). 6 applied. 7 fixed. 8 applied. 9 applied. 10 later (Q30). 11 `Result` to the host (Q29).

### Critique 2026-12-08 (third; section: Design; focus: Q32–Q40 changes)

Most likely to sink it: Q38 has the Rust wrapper do its own dispatch, so it is compiled into the host and cannot see instances added later. Execution-time specialisation, the planned feature the glossary describes, can then never take effect for host calls. Together with the join typing, adding an instance can also break programs that were already accepted.

Findings (most damaging first):
1. [breaks] Q38 against the glossary's "Execution-time specialisation": the glossary's own example is `matmul` called from the host with 500x500 arrays. After that, "the dispatch wrapper calls that [specialisation] from then on". Under Q38 the host never goes through the C dispatch wrapper. The Rust wrapper, built into the host binary by `build.rs`, picks a C instance from a fixed `dispatch_plan` and calls it directly. A specialisation compiled at runtime cannot be reached from the host, which is exactly where the design says shape information is lost. The rejected `foo_select` in C would not have had this problem. Confidence: high.
2. [breaks] "After `TI`" says "Later phases only make types more precise, so a proven annotation stays true without being stored." The Typing rules section says the opposite for specialisation: "adding an instance may turn it back into a `Wrapper`", and a Wrapper call is typed as the join of all instances (Q31). Take the family `foo(i32[*])->i32[*]`, `foo(i32[n])->i32[n]` and a call `r = foo(x)` with `x: i32[.]`. `TI` gives `Instance` with `r: i32[.]`, and `i32[k] s = r;` is proven and then thrown away. Specialisation appends `foo(i32[5])`. Re-resolving makes the call a `Wrapper` with join `i32[*]`, so `r` becomes less precise, and the derived `k = @selVxA([0], @shapeA(r))` loses its rank proof. That violates the "never less precise" rule on `Typed`, and no stored annotation is left to notice. Confidence: high.
3. [claim] Q32/Q34 together: whether a program compiles depends on the full set of instances in a family, including ones that can never match. Use the same family without the specialisation. A stdlib author adds `foo(i32[5])`. Every client `i32[n] r = foo(x);` with `x: i32[.]` stops compiling, because the call becomes a Wrapper typed as a join that includes `i32[*]`, so rank 1 is no longer provable. Adding an overload breaks callers who never use it. Confidence: high (unless Q31's "the instances" means only instances that could match, which the design does not say).
4. [hard] Q34's "proof is syntactic on types": `foo(a, a)` with `a: i32[.]` and `foo(i32[n] a, i32[n] b)` cannot be proven, because `.` vs `.` is not equal, so the call goes through a Wrapper with a panic path. Under Q28 every local's extent is `.`, so every elementwise call on two locals (results of comprehensions or wrapper calls) is dispatched at runtime. Q35 removes the only thing a user could do about it (`i32[n] p = x; i32[n] q = y;` is an error). Confidence: high.
5. [breaks] `Rebuild<F, T>` (only `rebuild_var_type` and `rebuild_callee` are required) cannot produce `Fundef<T>::annotations: T::Annotations` from `F::Annotations` in its generic default `rebuild_fundef`. No conversion exists. As written, DR's two-method impl does not compile. A new required method is needed, and every future `Rebuild` impl must write it, including a `Typed -> Typed` one that only passes `()` through. Confidence: high.
6. [assumption] Annotations live off-tree (`Fundef::annotations`). They are not on the "Every `VarId` field is visited exactly once" list, not covered by the validator, and not renamed by `clone_block_fresh`. Today only VO and SO run before `TI` and leave bodies alone. A future `Untyped` phase that inlines or rewrites before `TI` would leave annotations pointing at stale `VarId`s. The result is a silently wrong proof or an index panic, not a compile error. Also, `-b LOWER` shows `n = @selVxA(...)` with no visible annotation unless `show` prints a separate list. Confidence: medium.
7. [hard] Lowering emits the derivation before `TI` decides whether the rank holds. For `i32[n] b = v;` with `v: i32` (a scalar), `n = @selVxA([0], @shapeA(v))` selects from `[]`. If the `selVxA` rule rejects that, the user first sees a primitive-function error at code they never wrote, and only then the annotation error. With a segment pattern such as `i32[a, b, d:shp] y = x;` and `x: i32[.]`, the derived `drop` or `- 2` goes negative in the same way. Confidence: medium.
8. [claim] Q33 drops type narrowing because "the narrower type would never be used", but that is only true because Q35 forbids naming a bound variable. The two rules justify each other. What remains is a rank assertion plus syntax for `n = shape(x)[0]`. For that, the design adds `Inv::Annotations`, `Type<Never>`, erasure, a derivation shared between `ATP` (which works on AST names) and `LOWER` (which knows scopes), and the Q37 and Q39 scope rules. Confidence: medium.
9. [cost] Q40 keeps two sources of truth for a parameter's type: `Param::ty` (read by `signatures()`, `dispatch_plan` and the Rust wrapper's checks) and `vars[p.var].ty` (read by the body and by later re-typing). Nothing ties them together after `TI`. A specialisation or re-typing phase that narrows one has no rule saying it must narrow the other. Confidence: low.
10. [cost] There is now a terminology split. The glossary's "Pattern variable" means in scope in the whole body, and Q28 says its definition is never deleted. A body "new pattern variable" is a deletable local that never appears in a type. Meanwhile the IR Notes still say "`DCR` may delete prelude statements like any others", which contradicts Q28. A phase author reading "pattern variable" cannot tell which rule applies. Confidence: medium.

Stupid questions:
- In a Wrapper join, which argument's extent replaces a repeated `n` (`foo(a: i32[5], b: i32[.])`): `5` or `.`?
- `i32[n] a, i32[n] b = f(x);`: the second `n` is "already in scope" after the first derivation. Is it intended that the most natural tuple annotation is an error?
- If the Rust wrapper dispatches, what are the C dispatch wrappers of exported families for? Are both generated?
- What does `Annotation::ty: Type` (not `ValueType`) do for `i32[n] t = f(x)` when `f` returns a tuple?
- Why must new pattern variables be part of this AST refactor at all, rather than a separate feature?

Resolution (with the user):

1. Accepted, resolved differently (Q41). A family is a list of UDFs, and each UDF has its own specialisations. The Rust wrapper dispatches over the UDFs and calls the chosen UDF's UDF wrapper, which can reach specialisations added at runtime.
2. Resolved by Q41. Specialisations sit below a UDF and do not change the family's join, so a call never becomes less precise.
3. Q42: the user ruled it out at first, because all overloads of a family are in one file. *Later adopted after the fifth review (Q45).*
4. Partly fixed: the same argument `VarId` now counts as equal extents. The rest is a known limitation of Q28, to be addressed by pattern-variable resolution.
5. Fixed: `Rebuild::rebuild_annotations` is now required.
6. Fixed: added a rule that no `Untyped` phase may rewrite or copy bodies before `TI`, and annotations are now covered by the validator and by `show`.
7. Moot for this refactor (Q43). Recorded for the follow-up feature.
8. Accepted (Q43): new pattern variables are a separate feature, and body annotations hold constants and wildcards only.
9. Fixed: `Param::ty` is the UDF's declared pattern and never changes (Q40).
10. Fixed: the stale "`DCR` may delete prelude statements" note now refers to Q28. "Body pattern variable" is moot now (Q43).

Stupid questions: (a) a repeated `n` in a join takes the more precise argument extent, because the two are equal whenever that UDF is selected; (b) yes, that is an error (Q39), and moot now (Q43); (c) C dispatch wrappers are generated only for families that internal calls reach through `Callee::Wrapper`; (d) an annotation on a tuple variable is an error; (e) it no longer is (Q43).

### Design review 2026-12-08 (fifth, assessing the third critique)

Verdict: revise (small. The Q41–Q44 delta holds up, but the new terminology has not reached the whole Design section.)

Findings (most important first):
1. [inconsistency] Q44 redefines "instance" as "a UDF or a specialisation", but the Design still uses "instance" where it now has to mean UDF. Line 449: `type_of_call` "join of the instances' … return types". Line 477: `resolve` checks that "no more precise instance of the family could match". Line 871 (Naming): "An instance is an element of a family (`FundefId`)". Q31 has the same wording. Read literally, a specialisation would widen the join and turn an `Instance` back into a `Wrapper`. That is exactly the F2 failure Q41 was meant to remove. Fix: say "UDF" in all four places.
2. [ambiguity] `Callee::Instance { family, fundef }` (line 325) has two readings. Lines 466-468 say a call fixed to a UDF "still reaches the specialisation through the UDF wrapper", so `Instance` compiles to a call of the UDF wrapper. Q41 says "Inside C, a call may go to a UDF wrapper, or directly to a UDF or a specialisation". The IR cannot express that difference. Fix: for this refactor, rename it `Callee::Udf { family, udf }`, meaning "this UDF's UDF wrapper" (today the same thing as the UDF). Leave a direct-call variant to the specialisation feature.
3. [inconsistency] Line 323, the `Annotation` doc comment, says "new pattern variables are erased to `.` or `*`". Since Q43, naming any pattern variable is a compile error. Also state which phase reports that error (`LOWER`, since `Type<Never>` cannot hold a name), and what happens to a name that is not a pattern variable (a local or an unbound name). The message "not supported yet" is wrong for those.
4. [usability, assessing F3 and Q42] I think the user's reason for Q42 answers a different case than F3. doc/overloading.md already keeps overloads within one module. F3 is about a library author changing the library's own family: adding `foo(i32[5])` to a stdlib family breaks client modules (`i32[.] r = foo(x)` no longer compiles). It also costs precision in the same file: one more precise UDF turns an `Instance` typed `i32[.]` into a `Wrapper` joined to `i32[*]`. With Q32 making body annotations compile errors, that changes which programs are accepted. The reachable join is also sound, so Q31's "the only sound choice" is wrong. Recommend adopting the reachable join, or at least correcting Q31's wording and recording the library-evolution consequence.
5. [inconsistency] The glossary's "dispatch wrapper (`DR`)" (glossary.md around line 139) is stale: Q15 says `CGC` generates wrappers. The Plan draft's "Codegen of tuples is a follow-up" contradicts the Design, where `c_names` emits tuple structs and the host interface returns Rust tuples. Settle one in the Design.

Assessment of the third critique's resolution:
- F1, F2: resolved by Q41. The UDF and specialisation layering is coherent and matches the updated glossary entries for host interface, UDF, specialisation and UDF wrapper.
- F3: see finding 4. The reason given does not address the case.
- F4: the same-`VarId` rule is a reasonable partial fix, and the known limitation is recorded. Fine.
- F5, F9, F10: fixed.
- F6: guarded by a prose rule plus the validator and `show`. Acceptable for now.
- F7, F8: moot after Q43. Deferring new pattern variables is the right call: it removes the most fragile part of the delta.

Questions for the user:
- Should a `Wrapper` call's type be the join over the UDFs that could match these arguments, rather than all UDFs (finding 4)?
- In this refactor, does a statically resolved call target the UDF wrapper or the UDF itself, and should the variant be renamed `Udf` (finding 2)?
- Are tuples generated in C and Rust in this refactor (Design) or in a follow-up feature (Plan draft)?

Resolution (with the user):

1. Fixed: "UDF" now appears in `type_of_call`, `resolve`, Naming, and the Q31 correction.
2. Fixed (Q46): `Callee::Udf { family, udf }`, which calls the UDF wrapper.
3. Fixed: the `Annotation` comment is updated. `LOWER` reports names in body annotations, with separate messages for pattern variables or unbound names (Q43) and for locals (Q35).
4. Adopted (Q45): the join covers only the selectable UDFs. The "only sound choice" wording in Q31 is corrected.
5. Fixed: the glossary now says `CGC` for the dispatch wrapper. Tuples (Q47): built in this refactor, including the Rust host interface, with C generation left as `todo!()`. The Plan draft is updated.

## Implementation log

## Check report
