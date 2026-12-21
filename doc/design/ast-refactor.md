# ast-refactor

**Stage:** done

> Note: the `let` syntax changed in the while feature (`doc/design/while.md`, Q13, Q14). A tuple
> pattern needs parentheses (`let (a, b) = e;`) and a type comes before the name (`let T y = e;`).
> `let` examples in this historical design may still use the old forms `let a, b = e;` and
> `let y: T = e;`.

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
- Q32 [answered] (refine) Where are type checks done at runtime, and what does an annotation in a body mean? (asked in: refine) → Only the generated Rust wrapper checks at runtime: it checks the arguments of the exported function against its signature and returns `Err` on a mismatch. Inside IMP, the entry point is assumed strict enough that nothing can fail. The generated C never returns an error code. Internal failures, such as an out-of-bounds selection or a dispatch wrapper with no matching instance, panic (abort). In a body, an annotation must hold statically: `TI` removes it when it holds, and reports a compile error when it cannot prove it (`i32[5] y = x;` with `x: i32[_:_]` is an error). So `Check` never reaches `IR<Typed>`. An annotation may name a pattern variable that is not bound yet: `i32[n] y = x;` introduces `n` as a new pattern variable, usable below. Only the rank part must be proven (here: `x` has rank 1), and the extent is free, so it cannot fail. Claude pushed back: whether a program is accepted then depends on `TI`'s precision (a wrapper call's join type, often `i32[_:_]`, can no longer be narrowed by an annotation, only by a call that dispatches), and the internal panics mean IMP can fail anyway, so a panicking body check would be consistent. The user kept compile errors. This replaces the answers to Q17, Q27 (the meet, and annotations steering dispatch) and Q29 (C error codes), and makes Q22 moot for checks. The feature returned to design to update the Design and have the delta reviewed.
- Q33 [answered] (after Q32) After `i32[n] y = x;` with `n` new and `x: i32[_]`, what type does `y` get? (asked in: design) → `y` aliases `x` and keeps `x`'s inferred type (`i32[_]`). `n` is only a value (`n = @selVxA([0], @shapeA(x))`) and never appears in a type. Annotations therefore leave no trace in `IR<Typed>`. Claude had recommended giving `y` the type `i32[n]` through a type-narrowing copy, so that later annotations could name `n`. Q35 makes that moot: a body annotation may not name a bound pattern variable anyway.
- Q34 [answered] (after Q32) What does an internal call do when its match with an instance is not proven (`foo(a, b)` with `a, b: i32[_]`, only instance `foo(i32[n] a, i32[n] b)`)? (asked in: design) → `TI` resolves to `Callee::Instance` only when it proves that the instance matches and that no more precise instance could match. Otherwise the call goes through the family's dispatch wrapper, which panics when nothing matches. This corrects the first refine draft ("one instance → `Instance`").
- Q35 [answered] (after Q32) In a body annotation, what may an extent name? (asked in: design) → Only constants and **new** pattern variables. `int[n] y = x;` is allowed only if `x` is statically known to be a vector and `n` is not defined yet. `int[d:shp] y = foo(x);` admits any rank and shape, but `d` and `shp` must both be new. Naming a local or an already bound pattern variable is a compile error.
- Q36 [answered] (after Q32) May an annotation introduce a pattern variable inside a nested block? (asked in: design) → Yes. It is scoped to the rest of that block, like any local. (With Q33 it never appears in a type, so no type-scoping rule is needed.)
- Q37 [answered] (after Q35) Does "not defined yet" mean not in scope, or not defined anywhere earlier in the function? (asked in: design) → Not in scope. Sibling branches may each introduce `n`.
- Q38 [answered] (after Q32) How does the Rust wrapper know whether the arguments match an instance? (asked in: design) → The Rust wrapper does the type-pattern checks and the dispatch itself, and calls the matching C (later LLVM) instance directly. C dispatch wrappers exist for internal calls that are not dispatched statically. They only select the matching instance, or panic if there is none. Claude noted that the decision is then generated in two languages. Both generators read one shared `cg::dispatch_plan`, so they cannot drift apart.
- Q39 [answered] (after Q35) May a body annotation name a new pattern variable twice (`i32[n, n] y = x;`)? (asked in: design) → No, a compile error. Body annotations may only define new variables, and never add checks.
- Q40 [answered] (refine gap) IR `Fundef::params: Vec<VarId>` loses the declared parameter types that `signatures()` and `VO`/`SO` need. (asked in: refine) → Claude decided: `params: Vec<Param>` with `Param { var: VarId, ty: Type }`, the declared type pattern. `VarInfo::ty` stays the inferred type. *After critique F9:* `Param::ty` is the UDF's declared pattern and never changes. Only `VarInfo::ty` may become more precise.
- Q41 [answered] (third critique, F1) Under Q38, the Rust wrapper is compiled into the host and calls a C instance directly, so a specialisation added at runtime can never be reached from the host. How should the boundary work? (asked in: design) → Add a layer. A family is an ordered list (really a DAG, by precision) of **UDFs** (user-defined functions) with the same base signature. Each UDF has zero or more **specialisations**, and every specialisation belongs to exactly one UDF. The Rust wrapper does the type-pattern checks and dispatch over the UDFs (Q38 still holds at this level), returning `Err` when none matches. It then calls that UDF's **UDF wrapper** in C (later LLVM), which selects between the UDF and its specialisations. That selection always succeeds, because the UDF itself is a known match. Inside C, a call may go to a UDF wrapper, or directly to a UDF or a specialisation. This supersedes Q38's "calls the matching C instance directly".
- Q42 [answered] (third critique, F3) Should a dispatch wrapper's join (Q31) cover only the instances that are reachable for the argument types? (asked in: design) → Not needed, according to the user: all overloads of a family must be defined in the same file, so a new overload never appears behind a caller's back. Specialisations sit below a UDF (Q41), so they never widen a family's join. A call that was dispatched statically to a UDF still reaches a more concrete specialisation through the UDF wrapper. Re-dispatching it statically after recompilation is only an optimisation. *Revised by Q45:* the join covers only the selectable UDFs.
- Q43 [answered] (third critique, F8) Are new pattern variables in body annotations part of this refactor? (asked in: design) → No, they are a separate feature. In this refactor, a body annotation may contain only constants and wildcards. Naming any pattern variable is a compile error ("not supported yet"). The answers to Q35–Q37 and Q39 are kept as decisions for that follow-up feature, together with critique F7 (prove the annotation before typing the derived statements).
- Q45 [answered] (fifth review, finding 4; revisits Q42) Is a `Wrapper` call typed as the join of all the family's UDFs, or only of the selectable ones? (asked in: design) → Only the selectable ones: the UDFs that can match the argument types and are not shadowed by a more precise UDF that surely matches. With `foo(i32[5])`, `foo(i32[n])` and `foo(i32[_:_])`, a call with `x: i32[_]` joins `i32[5]` and `i32[n]` to `i32[_]`. Adding a UDF then makes a caller's type less precise only if the new UDF can actually be selected. This revises Q31 and replaces the conclusion of Q42.
- Q46 [answered] (fifth review, finding 2) Does a static call go to the UDF wrapper or to the function itself? (asked in: design) → `Callee::Instance` is renamed `Callee::Udf { family, udf }`: a call of that UDF's UDF wrapper, which today is the UDF itself. A direct call to a specialisation comes with that feature.
- Q47 [answered] (fifth review, finding 5) Are tuples generated in this refactor? (asked in: design) → Designed and built in this refactor, including the Rust host interface, except the C generation, which is `todo!()`, because the C backend may be replaced by LLVM.
- Q48 [answered] (refine) Are the Rust wrapper's runtime argument checks, its dispatch through `cg::dispatch_plan`, and `Result<_, ImpError>` part of this refactor? (asked in: refine) → Yes. `CGRS` is rewritten once, against `dispatch_plan`. `example/` and `stdlib/` hosts handle `Result`.
- Q49 [answered] (refine) Tuple surface syntax? (asked in: refine) → `fn f(..) -> (i32, i32[_])`; a function body or conditional branch ends in `(x, y)`; `a, b = f(x);`; annotated per name, `i32 a, i32[_] b = f(x);`. `(x)` with one element stays grouping. *Revised by Q74:* assignments start with `let`, annotations follow the name (`let a: i32, b: i32[_] = f(x);`).
- Q50 [answered] (refine) How are new phases tested? (asked in: refine) → A test helper compiles an IMP snippet to a phase and compares `show()` with a hand-written expected string, plus targeted assertions. No snapshot crate. End-to-end examples with asserted results are a follow-up (TODO.md), because IMP programs need not work yet (user, 2026-12-08).
- Q51 [answered] (refine) Where does `phase_log!` get the current phase? (asked in: refine) → A global atomic that the driver sets before each phase. `phase_log!("..")` takes no context argument. Deviates from the Design's "`Ctx` holds the current phase, which `phase_log!` reads"; `Ctx` keeps a copy.
- Q52 [answered] (plan review, finding 2) Should a call's result type keep the caller's segment pattern variables (`a + b` with `a, b: usize[d:shp]` stays `usize[d:shp]`)? (asked in: refine) → No, not in this refactor: too complex for now. A segment binds only to a fully known shape. Otherwise the substituted rank and shape are unknown, and Q34's "same pattern variable" proof applies only to extent variables. Belongs to pattern-variable resolution.
- Q53 [answered] (plan review, finding 3) `simple.imp`'s `we_could_statically_figure_this_error_out` is now a compile error. What happens to it? (asked in: refine) → It stays in `simple.imp`. A unit test checks that `simple.imp` gives exactly that one diagnostic. The stage checks of later steps use `stdlib.imp`.
- Q54 [answered] (plan review, finding 13) Type of an empty array literal `[]`? (asked in: refine) → `usize[0]`.
- Q44 [answered] (after Q41) Terminology for the new layer. (asked in: design) → **UDF**: a user-written function, one per overload definition. **Instance**: any member of a family, either a UDF or a specialisation. **Specialisation**: a compiler-generated instance belonging to exactly one UDF. **UDF wrapper**: the generated function that selects between a UDF and its specialisations. The **dispatch wrapper** stays per family and selects among the UDFs.
- Q55 [answered] (S2 check, deviation) Where is `VarId` defined? (asked in: implement) → In `common/index_vec.rs`, next to `VarMap`, which is keyed by it and tested in S2.
- Q56 [answered] (S2 check, finding 1) `VarId` cannot implement `Idx`, because `Idx::new` has no value for its debug-only owner. How is `Vars<I>` stored? (asked in: implement) → `Vars<I>` is its own small wrapper around `Vec<VarInfo<I>>`, not an `IndexVec<VarId, _>`. It mints every `VarId` with its `owner` in `fresh`/`fresh_typed` and indexes by the id's number, so the owner stamp stays where ids are created. Revises the `IndexVec<VarId, VarInfo>` wording of Q3 (user, 2026-12-08).
- Q57 [answered] (S2 check, deviation) `render` writes plain text how? (asked in: implement) → With `term::emit_to_string`, which writes plain text in codespan-reporting 0.13, instead of `termcolor::NoColor`.
- Q58 [answered] (S3 check, deviation) Who reads the source file? (asked in: implement) → `main.rs` reads it and passes `src: &str` to `compile_next`, matching the Design's `compile` signature. `RD` copies the source through, so `String` implements `Repr`.
- Q59 [answered] (S3 check, deviation) What does `compile_next` return before any phase after `RD` exists? (asked in: implement) → `Stop::Errors` with a diagnostic saying the pipeline stops after `RD`. Temporary until later steps add phases.
- Q60 [answered] (S3 check, deviation) What does `Driver::emit` produce? (asked in: implement) → It returns the generated `String`; `compile` builds `Output` from the three strings. Replaces the Plan's "`emit` collects `(extension, String)`". S20/S21 build on this.
- Q61 [answered] (S3 check, deviation) `write_output` signature? (asked in: implement) → `write_output(&Output, dir, module_name)`, because `Output` holds only the three texts. S20/S21 build on this.
- Q62 [answered] (S3 check, deviation) Unused `phase_log!`/`current_phase` until S6? (asked in: implement) → `#[allow]` attributes until S6 first uses them; S6 removes them.
- Q63 [answered] (S3 check, finding 3) The validator runs before the breakpoint, so `-b X` on a phase that produces a malformed representation panics before anything is shown. (asked in: implement) → At a breakpoint, the driver takes `show()` first, then validates; a validator panic is caught and reported together with the `show()` text. Without a breakpoint the order is unchanged (user, 2026-12-08). Fixed in F1.
- Q64 [answered] (F1 check, finding 1) Exit status when the validator fails at a breakpoint? (asked in: implement) → Nonzero. A validator failure is a compiler bug. `Stop::Breakpoint` gets a field for the failure (for example `Stop::Breakpoint { text, validator_failed: Option<String> }`); `main.rs` prints `text` to stdout, the failure to stderr, and exits 1 (user, 2026-12-08). Fixed in F2.
- Q65 [answered] (S4 check, finding 1) Wildcard surface syntax: `.`/`*` (as written in the Design) or `_`/`_:_` (legacy)? (asked in: implement) → `_` for an unknown extent and `_:_` for any rank and shape. `.`, `+` and `*` were SaC notation and are not part of IMP. `_:_` is a bit painful to write on purpose: users should normally name a pattern variable instead. The Design, Plan and test plan were rewritten to `_`/`_:_`; the Reviews keep the old notation (user, 2026-12-08).
- Q66 [answered] (S4 check, finding 3) `BaseType::Udf` (user-defined type) clashes with UDF (user-defined function). (asked in: implement) → Rename it to `BaseType::Udt`. UDF always means user-defined function; UDT means user-defined type (user, 2026-12-08). Fixed in F3.
- Q67 [answered] (S4 check, finding 2) What does a user-defined base type hold? (asked in: implement) → A `Symbol`, not a `String`, like the other shared leaves. S6–S8 and `c_names` (S18) build on this.
- Q68 [answered] (F3 check, finding 1) What does the bound in `d>k:shp` mean, and is `>=` allowed? (asked in: implement) → Only `>` is allowed, and it is strict: `d>k:shp` matches a non-scalar with at least k+1 axes. This is deliberate: a `>` always proves the argument is not a scalar, which `d>=0:shp` would not. `>=` is a parse error. `Rank::Var.min` stores the minimum number of axes (k+1 for `d>k`, 0 for no bound), `min_rank` counts it, and `Display` prints `>{min-1}` when `min > 0` (user, 2026-12-08). Fixed in F4 (types) and S6 (parser).
- Q69 [answered] (S5 check, finding 1) Format of the AST `show`. (asked in: implement) → As implemented in S5: constants carry a type suffix (`0i32`) except `usize` and `bool`; a non-empty prelude is followed by a `// body` marker; blocks with statements span several lines in the `stdlib.imp` style; a bare fold function prints as `f(_, _)`. `lib.rs` gets `mod ast`. The printed program need not be exactly the original: a constant that does not print as itself (`-3i32`, NaN, infinity) is fine (user, 2026-12-09).
- Q70 [answered] (S5 check, finding 3) May a function result, block result or assignment target be empty? (asked in: implement) → No. IMP has no side effects, so a function or block with no result makes no sense. `Fundef::ret`, `Block::ret` and `Assign::lhs` hold at least one element; the docs say so and the AST `validate` asserts it (user, 2026-12-09). Fixed in F5.
- Q71 [answered] (S6 check, finding 3) S6 deviations outside the Plan. (asked in: implement) → Accepted: the parser fixes the legacy bug where `fold(n, f(_, _), ..)` never parsed (`show` prints that form); folding with a primitive function is a diagnostic instead of a panic; `phase.rs` loses the Q62 `#[allow]`s now that `phase_log!` is used. The two inherited lexer bugs (keywords matched as prefixes, integer overflow panicking) are fixed in F6 rather than listed in TODO.md (user, 2026-12-09).
- Q72 [answered] (F6 check, findings 1, 2, 5) Overflow edge cases in `SCP` (a `d>usize::MAX` bound, overflowing literals outside an expression) and exponent notation? (asked in: implement) → Not now: listed in TODO.md. The F6 deviations (generic message outside expressions, an overflowing bare literal is an error) are accepted Also deferred: a signed literal too large even for `u32`/`u64` after a prefix `-` (`-4294967296i32`) is reported by the lexer without the `-` (F7 check) (user, 2026-12-09).
- Q73 [answered] (F6 check, finding 3) How is `i32::MIN` written? (asked in: implement) → The parser folds a prefix `-` whose next token is a signed integer or real literal into one negative constant (whitespace between them does not matter; reals fold too), so `-2147483648i32` is accepted. This happens only where `-` is a unary prefix: in binary position (`x - 1`) it stays subtraction of a positive literal A prefix `-` before an unsigned literal (`usize`, `u32`, `u64`, including a bare `-1`) is a parse error; `x - 1u32` stays a subtraction (it may underflow, ignored for now). `-1i32[0]` is a non-issue: selection on a literal is not valid syntax (user, 2026-12-09). Fixed in F7 and F8.
- Q74 [answered] (S7 check, findings 1–3; revises Q49) Can the syntax remove the parser's backtracking and look-ahead scan? The user prefers a smartly defined grammar over backtracking, and accepts a little extra syntax. (asked in: implement) → Yes. Every assignment starts with `let`: `let y = x + 1i32;`, `let a, b = f(x);`. A type annotation follows the name, Rust-style: `let a: i32, b: i32[_] = f(x);`, each name optional-typed. This deviates from parameters (`i32[n] a`) on purpose; annotations are rare in practice. A block item is a statement iff it starts with `let`, so `at_assign` and the S7 deviation (a) go away. Tuples stay in parentheses: `-> (i32, i32[_])`, a body or branch result `(x, y)`. They are parsed in one pass by the Pratt parser's `(` prefix parselet: after `(` and the first expression, `,` continues a tuple and `)` closes a grouping, so nothing is parsed twice (fixes the exponential S7 bug). The AST is unchanged: `Assign::lhs: Vec<(Symbol, Option<Type>)>`, `Block::ret: Vec<Expr>`. The shape prelude prints as `let n = @selVxA(..);` (user, 2026-12-09). Fixed in F9. *Revised by Q76:* tuples become AST expressions, and `let a, b = e;` parser sugar.
- Q75 [answered] (S7 check, finding 2b) Is a tuple allowed as the result of a comprehension or fold body? (asked in: implement) → Syntactically yes: a tuple is one value that happens to have several elements, like future structs/records. The parser accepts a tuple at the end of any block. Whether a tuple-valued comprehension or fold body is supported is a type-level question: in this refactor `TI` reports it as not supported yet (S15 test row) (user, 2026-12-09; the TI rule is the orchestrator's default, to be confirmed).
- Q76 [answered] (after F9; revises Q24's AST part, Q49 and Q74) Should a tuple be its own AST expression instead of `Vec`s in `Block::ret`, `Fundef::ret` and `Assign::lhs`? (asked in: implement) → Yes. Results and left-hand sides are always one element, which may be a tuple. `ExprKind::Tuple(Vec<Expr>)` builds one, and `ExprKind::Proj { tuple: Box<Expr>, index: usize }` (surface syntax `e.0`, a postfix `.` followed by an unsuffixed integer) takes one apart. `Block::ret: Box<Expr>`, `Fundef::ret: ValueType<Symbol>`, `Assign { lhs: Symbol, ty: Option<Type>, rhs, span }`. `let a, b = e;` is syntactic sugar, expanded by the parser into `let t = e; let a = t.0; let b = t.1;`, with each annotation moving to its projection (`let a: i32, b = e;` → `let a: i32 = t.0;`). The parser no longer restricts where a tuple may appear: a tuple operand, call argument or array element, a `.N` of a non-tuple, and an index out of range (which is how a wrong name count shows up) are `TI` diagnostics. The IR is unchanged: it already has single-valued `Let`s with `Tuple` and `Proj`, and `LOWER` maps the AST nodes onto them one-to-one (user, 2026-12-09). The expansion's tuple variable gets a fresh name from a counter, like the legacy `PhaseId` (`__parse1`, `__parse2`, ...: `__`, the phase name and a number; the `__` prefix chosen by the user after F10). Clashes with user names are ignored for now; the user resolves them later if they become an issue (user, 2026-12-09). Fixed in F10.
- Q77 [answered] (F9 check, finding 1) Are F9's four logged deviations accepted? (asked in: implement) → (1) the legacy lexer is unchanged, only its parser skips `let`: accepted; (2) S7's ticked step text keeps the old syntax as history: accepted; (3) the missing-`let` diagnostic only before `=`: fixed in F10 (also before `,` and `:`, F9 check finding 2); (4) tuple-operand detection only before `[` or a binary operator: moot, F10 moves that check to `TI` (Q76) (orchestrator; confirmed by the user, 2026-12-09).
- Q78 [answered] (F10 check, finding 2) Are F10's projection deviations accepted: `t.0.1` is a parse error (the lexer reads `0.1` as a real) and must be written `(t.0).1`, and `show` parenthesises a projection's operand unless it is a name, call, primitive, fold or tuple (`([x]).0`)? (asked in: implement) → Accepted: tuples are flat, so `t.0.1` never type-checks anyway (user, 2026-12-09). Clashes of fresh names with user names are a TODO.md entry (F10 check, finding 1). F10 check findings 3–5 are fixed in F11.
- Q79 [answered] (S8 check, findings 1, 4) A pattern variable with the same name as a parameter (`fn f(i32[a, n] a)`, `fn f(i32[d:s] d)`): the prelude names parameters by name, so a later prelude statement would read the pattern variable instead of the parameter (`let d = @dimA(d); let s = @shapeA(d);` silently makes `s` empty). (asked in: implement) → It is a type error: `a` is an array but is used in its type pattern as a scalar. It may be reported late, but where it is obvious in an earlier phase, report it there (user, 2026-12-09). It is a plain name comparison in `CTP`, so `CTP` reports it at the parameter: "pattern variable `a` has the same name as a parameter". This also removes legacy `CTP`'s quirk of counting parameter names as already-bound pattern variables. Fixed in F12. The same check applies to the return type, reported at `ret_span` (F12 check, finding 1; user, 2026-12-09). Fixed in F13.
- Q80 [answered] (S8 check, findings 2, 3) Are S8's logged deviations accepted: `CTP` reports an unconstrained return rank at the fundef (types have no span), and prelude assignments carry no type annotation (legacy's scalar `usize` was wrong for shape variables)? (asked in: implement) → Accepted; and `Fundef` gets `ret_span: Span` so the return-rank error points at the return type (user, 2026-12-09). Fixed in F12.
- Q81 [answered] (F13) The Q79 check on the return type rejects existing code that uses a parameter's *value* in the return type: `fn zeros(usize n) -> usize[n]`, `fn iota(usize n) -> usize[n]`, `fn zeros_i32(usize n) -> i32[n]` and `fn take(usize[o] sv, i32[o:oshp,i:ishp] arr) -> i32[o:sv,i:ishp]` in `example/src/simple.imp`, so `imp_files_pass_atp` fails. Here the name is not a pattern variable colliding with an array parameter but a dependent extent: the result's shape is the scalar (or shape-vector) parameter's value. Which is intended? (a) Reject as the plan says, and rewrite these examples (they then cannot be expressed). (b) In the return type, allow a parameter name where its value fits: a scalar parameter as an extent (`[n]`), a rank-1 parameter as a segment's shape (`[o:sv]`); reject only mismatches (`fn f(i32[n] x) -> i32[x]`). (c) Allow all parameter names in the return type for now, reword `CTP`'s "Establishes" to "in parameter types", and leave the return type to `LOWER`/type checking (S13). Note also that F12's parameter-side rule already rejects the analogous `fn f(usize n, i32[n] a)`. (asked in: implement) → (b), decided by Claude (fixer); confirmed by the user, 2026-12-09: dependent return shapes are intended. In the return type, a parameter name is allowed where its value fits: a rank-0 parameter as an extent (`-> usize[n]` with `usize n`), a rank-1 parameter (exactly one extent axis) as a segment's shape (`-> i32[o:sv]` with `usize[o] sv`). Any other use is rejected at `ret_span`: a non-scalar as an extent (`fn f(i32[n] x) -> i32[x]`), a non-vector as a shape (`fn f(i32[d:s] x) -> i32[d:x]`, `fn f(usize n, i32[d:s] a) -> i32[d:n]`), and a parameter as a segment's rank. Reasons: (a) would reject the meaningful `-> usize[n]` while LOWER accepts the meaningless `-> usize[nm]` as `_`, and break the S8/S13 done-criteria; (c) contradicts Q79's return-type addendum. Q79's prelude reason does not apply to the return type, since `ATP` never reads it. The parameter-side rule is unchanged: `fn f(usize n, i32[n] a)` stays rejected, because there the prelude would redefine `n`. LOWER turns such a return extent into `_` (Q28), so the dependency is lost; TODO.md records it.
- Q82 [answered] (F14 check, finding 1) May a scalar parameter of any element type be a return extent (`fn f(f32 n) -> i32[n]`)? (asked in: implement) → No: a parameter used as an extent or as a segment's shape in the return type must have base type `usize` (user, 2026-12-09). F14 check findings 2 (two diagnostics for `fn f(i32[n] n) -> i32[n]`) and 3 (once per name, not per misuse) are accepted as they are. When a parameter has both the wrong rank and the wrong base type, only the rank message is reported (one diagnostic per name, F15). Fixed in F15.
- Q83 [answered] (S9 check, finding 2) Are S9's logged deviations accepted: the `ShowInv: Inv` trait in `ir/show.rs`; the show format (`fn f@0(..) -> T {  // pattern vars: ..`, `// annotation: w: i32[_]` after the closing `}`, `x: <error> = ...`, a resolved `CallTarget` printed as its `Callee`); `ast.rs`/`ast/show.rs` making `show` and `constant` `pub(crate)` for reuse; and `ir::show::tests::sample()` as `pub(crate)`, the S9 fixture for S12? (asked in: implement) → Accepted (user, 2026-12-09). S9 check findings 1, 3, 4, 5, 7 are fixed in F16; finding 6 (temporaries print as `_<idx>`) is left as is.
- Q84 [answered] (F16 check, finding 1) Are F16's logged deviations accepted: (a) the new `Vars::get(v) -> Option<&VarInfo>`, which returns `None` for a foreign `VarId` only in debug builds (in release it returns this fundef's variable at that index, since `owner` is debug-only by design); (b) a foreign `VarId` printing as `?v0@fundef1` instead of a name plus a marker; (c) the type format `i32[n] v: i32[5]` for parameters and `iv: usize[1] < _5` for index vectors? (asked in: implement) → Accepted (user, 2026-12-09). F16 check findings 2–4 are fixed in F17.
- Q85 [answered] (S10 check, finding 4) Is the IR walk order a contract that later phases (CF, TI, DCR) may rely on, and is `defs` allowed to be a hand-written recursion instead of a `Visit`? (asked in: implement) → Yes to both (user, 2026-12-09). Walk order: a `Let` visits its rhs before its lhs; a comprehension visits `lb`, `ub`, `iv`, then its body; a fold visits `neutral`, its bound args, then its selection; a block visits its statements in order, then its result. `defs` is hand-written because a `Visit` method's borrow ends with the call, so it cannot keep `&Expr` references in the map; it must still match every node without `..`. S10 check findings 1–3 and 5 are fixed in F18.
- Q86 [answered] (S11 check, finding 2) Are S11's additions outside the planned files accepted: `Inv::map_var_type` (a new required method on the invariant trait), `ValueType::map_vars`, `Vars::push` made `pub(super)`, `Vars::map_types`, and `IntoIterator for IndexVec`? (asked in: implement) → Accepted (user, 2026-12-09): each follows from the planned `Rebuild` and `clone_block_fresh` signatures. S11 check findings 1, 3 and 4 are fixed in F19.
- Q87 [answered] (S12 check, finding 3) Are S12's logged deviations accepted: (1) `main.rs` changed, outside the step's files, so its breakpoint branch becomes `report_breakpoint(..., out, err) -> ExitCode` and can be unit-tested; (2) two extra validator rules from the Design, "every pattern variable stays defined" (Q28) and "types name only pattern variables" ("Types in the IR"); (3) "callee exists" also requires a `Udf` to be a member of its family; (4) no check for "every `Call`/`Fold` is the rhs of a `Let`", because the Rust types already guarantee it? (asked in: implement) → Accepted (user, 2026-12-09). S12 check findings 1, 2 and 4 are fixed in F21. Finding 5 goes into S13; finding 6 is in TODO.md.
- Q88 [answered] (S13, S12 check finding 5) How should the end-to-end test make the binary produce a *malformed* result at `-b LOWER --next`? A correct `LOWER` gives valid IR for every input, and I found no source program that breaks a validator rule. The integration test runs the real binary (built without `cfg(test)`), so it cannot inject a fault. Options: (a) a hidden test-only CLI flag or environment variable that corrupts the IR after `LOWER` (new surface in `main.rs`/`compile_next` just for the test); (b) drop the "malformed" part and keep the existing split (`report_breakpoint` unit test in `main.rs` plus the driver test in `validate.rs`), adding only an end-to-end test of a clean `-b LOWER --next` run (exit 0, `show` text on stdout); (c) defer it until some phase can genuinely produce a malformed result. I recommend (b). S13 is otherwise done; this test is not written yet. (asked in: implement) → (b), decided by fixer (2026-12-09): a test-only fault-injection flag would be permanent CLI surface for a one-line match arm. The malformed path stays covered by `breakpoint_reports_the_broken_rule` (`ir/validate.rs`) plus the `report_breakpoint` exit-1 test (`main.rs`); a new `imp_lang/tests/cli.rs` runs the binary at `--next --validate -b LOWER` on `stdlib.imp` and checks the wiring (exit 0, `show` text on stdout, empty stderr). The dropped "malformed" part of S13's Done-when is logged as a deviation.
- Q89 [answered] (S13 check, finding 4) Are S13's semantic choices accepted: (2) parameters, the shape prelude and the body's top level share one scope, so a body `let` may shadow a parameter or pattern variable (SSA gives it a fresh `VarId`); (4) an unbound name in a `debug_print` is reported even when the print is dropped, so turning on `--debug-print` never makes a program stop compiling? (asked in: implement) → Accepted (user, 2026-12-09). S13 check findings 1–3 are fixed in F23; finding 5 waits for `TI`'s messages (S15).
- Q90 [answered] (S14 check, finding 2) Are S14's logged deviations accepted: (1) a repeated variable is proven equal through one argument only on the same axes of that argument; (2) `satisfies` also requires equal base types; (3) an array literal gets one leading `Const(len)` axis on the join of its elements (`[1, 2]` is `i32[2]`, not a scalar as in legacy); (4) `@shapeA` gives `usize[k]` when the operand's rank `k` is known; (5) a comprehension's leading axes come only from its upper bound's type, so `{ .. | iv < [n] }` is `[_]` where legacy gave `[n]`; (6) a tuple-valued comprehension body is reported as not supported yet (Q75), and `tensor_type`/`iv_type` are public; (7) the `foo(i32[_:_])` test row uses `foo(i32[d:s]) -> i32[d:s]`; (8) `type_of_call` panics on a `Wrapper` with no selectable UDF? (asked in: implement) → (1), (2), (4), (6), (7), (8) accepted; (3) accepted: a scalar for a two-element literal was a legacy bug (user, 2026-12-09). (5) not accepted: the lost precision can make annotated programs fail to compile (Q32). `tensor_type`, and `type_of` for a comprehension, take an optional def lookup; `TI` passes the `defs` map (S10), so a bound defined by an `Array` gives its element types as leading axes (`[n]`). Without a lookup the result stays `[_]`. Fixed in F25, with S14 check findings 1, 3 and 4. F25's choices are also accepted (user, 2026-12-09; F25 check, finding 1): the lookup is a `Defs { defs, pattern_vars }` struct, and only an element that is a pattern variable becomes `Extent::Var` (types name only pattern variables, Q87), so a copy `m = n` gives `_` and a `usize` constant gives its value; and a pattern's own `Rank::Const` segment with unknown shape is expanded into `_` axes too, so a substituted type has one normal form.
- Q91 [answered] (S15 check, findings 2–4) (A) What does `TI` do when a fold function's result type differs from the accumulator's (neutral's) type? (B) Is a body's type checked against the declared return type? (C) Are S15's deviations accepted: (1) a fold function has exactly two placeholders; (2) the accumulator placeholder is bound to the fold's own `lhs`, the element to the selection body's result; (3) a fold checks its selection bounds, and a tuple-valued fold body gets its own message; (4) one annotation message, "cannot prove the annotation `T`: the value has type `U`", instead of separate extent/rank texts; (5) the normal form is applied in `TI` to parameter types and annotations; (6) `TI` clones each body to build `defs`; (7) `dead_code` stays allowed on `mod tc`? (asked in: implement) → (user, 2026-12-09) (A) The fold function is `(T[d:shp], T[d:shp]) -> T[d:shp]` (doc/fold.md). When the result provably differs from the accumulator type (base type, rank, or a known extent), `TI` reports "the fold function changes the accumulator's type". When the result is only less precise, the accumulator type is widened to the `join` and the call resolved again, until stable (types only lose precision, so this ends). (B) Yes: `TI` checks the body's type against the declared return type with `satisfies`, per tuple element, like an annotation; a mismatch is a diagnostic at the body's result. (C) (1)–(5) and (7) accepted. (6) not accepted: `TI` records definitions in a `VarMap` as it passes each `Let` (Design rule), with no clone. Fixed in F26, with S15 check findings 1, 5 and 6.
- Q92 [answered] (F26, Q91 B) How does `satisfies` treat the pattern variables of a declared return type? Annotations have none, so "like an annotation" does not say. A strict check (match the declared type as a pattern, require `surely_matches`) rejects most of `stdlib.imp`: `fn add(i32 a, i32[d>0:shp] b) -> i32[d>0:shp] { { a + b[iv] | iv < shp } }` types its body as `i32[_:_]` (the rank of `shp` is unknown, Q52), which proves neither the rank nor `d>0`; likely the same for `mul`, `genarray -> i32[n:shp]`, `transpose` and `simple.imp`'s `take` (by reading the code, not run). It would also accept `fn f(i32[n] a, i32[m] b) -> i32[n] { b }`, since `bind` does not require `n` to be bound to the fundef's own `n`. Options: (a) erase first: each pattern-variable extent becomes `_`, each segment with a variable rank (and its bound) becomes `_:_`, then `satisfies` as for an annotation, so only base type, tuple arity, constant rank and constant extents are checked (`fn f(i32 x) -> bool { x }` and `-> usize[5]` with a `usize[4]` body are caught; `-> i32[n]` with an `i32[m]` body is not); (b) like (a), but a pattern-variable extent `n` must be `Var(n)` or `_` in the body type (`i32[m]` rejected, `i32[_]` accepted); (c) strict, and rewrite the stdlib bodies or annotate them. I recommend (a) now, (b) as a TODO.md item. Everything else in F26 is done; only (B) waits for this. (asked in: implement) → (a), decided by Claude (fixer), 2026-12-09. Before `satisfies`, the declared return type's pattern variables are erased: `Extent::Var` becomes `_`, a variable-rank segment becomes `_:_` (dropping `min`), a constant-rank segment with a shape becomes `k` `_` axes (via `normal_form`). This follows Q32 (a pattern variable in an annotation is free; only constant structure must be proven) and catches what `TI` can decide: base type, tuple arity, constant rank and constant extents. (c) cannot work: by Q52 a segment binds only to a fully known shape, so bodies such as `add`'s type as `i32[_:_]`, and no annotation could prove more (Q32). (b) is not done: rejecting `Var(m)` or `Const(5)` against `n` while letting `_` through is an ad-hoc rule; checking pattern variables in return types belongs with pattern-variable resolution (Q32, Q52), recorded in TODO.md. A test documents the gap: `fn f(i32[n] a, i32[m] b) -> i32[n] { b }` is accepted.
- Q93 [answered] (F26 check, findings 1–3) (A) Must a fold's element (the selection body's type) also have the accumulator's type? (B) Where is a return-type mismatch reported, given that `Block::ret` has no span? (C) Are F26's deviations (1)–(4) accepted: (1) the fold checks its bounds with `array`, not `tensor_type`, so a tuple-valued body keeps the fold's own message; (2) `Defs` stores a small `Def` per variable and is no longer generic over `I`; (3) "provably different" compares ranks only when both are known and extents only when both are constants on the same axis; (4) a tuple-valued fold result counts as changing the accumulator's type? (asked in: implement) → (user, 2026-12-09) (A) Yes, as doc/fold.md says (widening clause revised by Q94: the element does not widen the accumulator) (neutral, element, function result and fold result are all `T[d:shp]`): the element joins the Q91 (A) rule, an error "the fold's element type differs from the accumulator's type" when it provably differs, and widening of the accumulator to the `join` when it is only less precise. (B) At the fundef's declared return type (`-> T`), with "cannot prove the return type `T`: the body has type `U`"; the IR fundef carries the return type's span if it does not already. A span on `Block::ret` can come later if messages need it. (C) Accepted; (4) because an accumulator cannot be a tuple (Q75). `ir::defs` stays: it is the Design's lookup for read-only phases (F26 check, finding 4). Fixed in F27.
- Q94 [answered] (F27, Q93 A) Widening the accumulator to the join with a less precise element breaks `simple.imp`'s `sumlast` (`fn sumlast(i32[d:shp,n] arr) -> i32[n]`, `fold(neutral, +, { arr[iv] | iv < shp })`): the neutral is `i32[n]`, the element `arr[iv]` is `i32[_:_]` (the rank of `shp` is unknown, Q52), so the accumulator widens to `i32[_:_]` and the return check (Q92) now reports "cannot prove the return type `i32[n]`: the body has type `i32[_:_]`" at `-> i32[n]`, a second diagnostic besides Q53. Before F27 the accumulator started as the neutral's type and `+` on `(i32[n], i32[_:_])` kept rank 1. Options: (a) keep Q93 A as decided and accept the extra `sumlast` diagnostic (rewrite the `simple_imp_has_exactly_the_q53_diagnostic` test, or change `sumlast`); (b) check the element only for being provably different, without widening the accumulator by it: the element is passed to the call with its own type, and the call's result already decides the accumulator (Q91), so soundness does not need the element in the join; (c) wait for symbolic segments (Q52), which would type `arr[iv]` as `i32[n]`. I lean to (b). F27 is otherwise done with (a)'s behaviour in place: the element check, the new tests and the return-type span pass; only the simple.imp test fails. (asked in: implement) → (b) (user, 2026-12-09). The element is checked only with `provably_differs` (an error when it provably differs from the accumulator type); it does not widen the accumulator. The accumulator starts as the neutral's type and is widened only by call results (Q91 A). Sound for the current codegen: a fold is a sequential loop `acc = f(acc, elem)`, so an accumulator value is always the neutral or a call result, and the element is passed with its own type, so static dispatch holds. A future parallel fold combining partial results through `f(acc1, acc2)` would need its own resolution. This revises the widening clause of Q93 (A); a less precise element is accepted, which is weaker than doc/fold.md's `expr(iv) :: T[d:shp]`, noted there.
- Q95 [answered] (S18) The Plan's `Test` enum cannot express the `sel`/`take` row of the test plan. In `sel(usize[o] idx, i32[o:oshp,i:ishp] arr)`, `o` is a runtime value (`idx`'s extent), so the boundary between `oshp` and `ishp` is at "front + o", not at a constant `AxisRef`, and the UDF needs the test "rank of `arr` ≥ o", which neither `RankGe(arg, usize)` nor `Equal(Measure, Measure)` can state. Without that test the plan would pick `sel` for `idx: [5]`, `arr` of rank 2, and the generated code would read past the shape. Options: (a) a position or rank bound is a constant plus a sum of runtime ranks: `struct Len { axes: usize, plus: Vec<Measure> }`, `AxisRef::{Front(Len), Back(usize)}`, `RankEq(arg, Len)`, `RankGe(arg, Len)`, where each `plus` measure is the defining occurrence of an earlier-bound rank variable (for `sel`: `Extent(idx, Front(0))`); tests within a UDF are ordered so every rank test comes before an extent or segment read that depends on it; (b) like (a) but as an explicit ordered program: `Bind(var, Measure)` steps that compute each pattern variable once, and tests/positions that name those variables, which CGC/CGRS turn into locals; (c) do not split at runtime: a segment whose length is a runtime value gets no position, only a `RankGe(arg, Measure)` test, and any variable inside it that also occurs elsewhere is not checked (unsound for a repeated `oshp`, fine for every UDF in `simple.imp`/`stdlib.imp` today). I lean to (a): closest to the Plan's shape, and CGC/CGRS only need to print a `Len` as `k + m1 + m2`. Also, for `c_names`: the tuple struct name `IMP_tuple__<mangled types>` is per C layout (one struct per family, fields scalar or `ImpArrayRaw`, Design "Pipeline"), so I propose mangling the layout, one element per field: `<base>` for a scalar field, `<base>_arr` for an array field (`IMP_tuple__i32_arr__i32`), not the declared pattern types. (asked in: implement) → (a), with two corrections: `AxisRef::Back(Len)` (in `f(usize[i] t, i32[d:s, i:ishp] b)`, `ishp` starts at `Back(i)` while `d` is unbound), and `Measure::Segment { arg, start: AxisRef, end: AxisRef }` so a "rest" segment whose rank variable is unbound still has a position. For `sel`: `RankEq(idx, 1)`, then `RankGe(arr, Len{0, [Extent(idx, Front(0))]})`; add a rejected test row (`idx: [5]`, `arr` of rank 2). (b) rejected: a binding/locals layer in both generators for no current case. (c) rejected: unsound for a repeated runtime-length segment (priority 2). Tuple struct names follow the C layout, as proposed (`IMP_tuple__i32_arr__i32`); families with the same layout share a struct. Wrapper names follow the Plan (`IMP_<name>__<base sig>`), not legacy's single underscore. Plan's `Test` line updated. (decided by fixer, asked in: implement)
- Q96 [answered] (S18) `dispatch_plan` cannot test the minimum of a segment whose rank variable is already bound, as in `sel(usize[n] idx, u32[n>0:shp] arr)` from `simple.imp`: the segment's length is the runtime `Len` `n`, and no `Test` compares a `Len` with a constant, so `idx: []` with a scalar `arr` selects this UDF. Options: (a) add `Test::LenGe(Len, usize)`; (b) generalise `RankGe` to `Ge(Len, Len)`; (c) leave it, documented as a limitation (done for now in the `dispatch_plan` header). I lean to (a). Not blocking S18; S19/S20 would print the new test. (asked in: implement) → (a) `Test::LenGe(Len, usize)`: "the value of the `Len` is at least the constant". A later occurrence of a rank variable with a minimum > 0 adds `LenGe(<its defining Len>, min)` in `param`'s front, back and middle placement paths, before the `RankEq`/`RankGe` that uses the same `Len`. No `RankGe` can stand in for it (in `i32[n>0:s, d:t]` with `n` bound, `rank >= 1` does not imply `n >= 1`). Rejected: `Ge(Len, Len)` replacing `RankGe` (larger change than needed); leaving it as a Limitation (unsound, priority 2). Tests: the plan for simple.imp's `u32` `sel` contains `LenGe(.., 1)`; `idx: [0]`, `arr: []` is rejected and `idx: [2]`, `arr: [3,4]` accepted. The module header's Limitations bullet goes. Plan's `Test` line updated. (decided by fixer, asked in: implement)
- Q97 [answered] (S18 check, finding 2) A parameter pattern can have a middle part that `dispatch_plan` cannot place from either end: `fn f(i32[d:s, n, n:t] a)` passes CTP, but `n` and `n:t` sit between an unconstrained `d:s` and the end, so binding needs a search, and the plan only tests `RankGe(0, 1)` (accepting `[2,3]`, which has no valid binding). Reject in CTP, or have `dispatch_plan` search? → (user, 2026-12-10) CTP rejects it: a parameter is rejected when, after placing items from the front and then from the back as `dispatch_plan` does, more than one item is left in the middle (it can be placed neither from the front nor from the back). (Wording corrected in F29: the first draft, "an item after an unconstrained rank capture that defines a variable", would also have rejected `sumlast(i32[d:shp,n])`, which was not the intent. Corrected wording confirmed by the user, 2026-12-10.) Same spirit as the existing "at most one unconstrained rank capture" rule; no stdlib or example UDF has this shape. The `dispatch_plan` Limitation is replaced by an `unreachable!` naming CTP. (asked in: implement)
- Q98 [answered] (S18 check, findings 3–4) `c_names` can give two definitions one C name: `foo(i32[n_5])` and `foo(i32[n, 5])` both mangle to `IMP_foo__i32_n_5`; `d1` and `d>9:s` both give `d10_…`; a UDF named `tuple` can match a tuple struct name; a zero-parameter family's wrapper and UDF are both `IMP_f__void`. How are C names made unique? Also: is the segment minimum in the mangled name (`d1_shp`, legacy wrote `d0`) accepted? → (user, 2026-12-10) Keep the readable mangling, and make `c_names` check uniqueness across all names it produces (UDFs, wrappers, tuple structs): on a clash, later names get a deterministic suffix `_2`, `_3`, … (UDFs in `FundefId` order, then wrappers, then tuple structs). The minimum in the mangled name is accepted. (asked in: implement)
- Q99 [answered] (S19 check, finding 1) S19 logged three deviations without a question: (1) where caller and callee disagree on scalar vs array (calls, function results, a fold's neutral and accumulator, `Cond` branches), CGC boxes a scalar into a rank-0 `ImpArrayRaw` (new `imp_box_<T>` helpers) or unboxes an array with `*(T *)x.data`, while dispatch wrappers keep taking and returning `ImpArrayRaw`; (2) a new `imp_shape_eq` helper for the dispatch test comparing two segments; (3) C variables are named `<name>_<index>` or `_<index>`, helpers `<var>__<what>`, replacing legacy's counters and `cond_ret`. Accepted? → (user, 2026-12-10) Yes, all three. (1) is semantically right, since a scalar is a rank-0 array, and fixes the mismatched C legacy emitted; (2) and (3) are implementation details. (asked in: implement)
- Q100 [answered] (F31 check, finding 1) F31 logged three deviations without a question: (1) a variable named `_` maps to `_<index>` (as an unnamed variable) rather than a new stem; (2) the legacy CGC special case that stored `iv[0]` when a rank-1 comprehension's body returned its index vector is removed, so `{ iv | iv < [n] }` now gets the "not yet supported" diagnostic; (3) for a bare-variable element the diagnostic points at the variable's definition, since the IR has no use-site span. Accepted? → (user, 2026-12-10) Yes, all three. (2) is a fix, not a loss: `TI` types `{ iv | iv < [n] }` as `usize[n,1]`, but the special case built a rank-1 array of shape `[n]` (right data, wrong shape); rejecting it is better than wrong output, and the only use in the repo is commented out (stdlib.imp:114). The F31 check's nits 2–4 went to TODO.md. (asked in: implement)
- Q101 [answered] (S20 check, finding 2) S20 logged five deviations without a question: (1) generated Rust wrapper parameters are `arg<i>`, since UDFs in one family name their parameters differently (legacy used source names; the Plan said "arguments as today"); (2) `RankGe(_, 0)` is left out of the condition (rustc warns `len() >= 0` is always true); (3) a zero-parameter family is named `<name>_void` when its name has several families; (4) every family dispatches, including one with a single UDF, so a wrong shape gives `Err(NoMatchingUdf)` (legacy's direct wrapper had no `Err` path); (5) `cg.rs` was edited outside the step's file list. Accepted? → (user, 2026-12-10) Yes, all five. (4) is required for type safety: without it a wrong shape passed to a single-UDF family reaches C unchecked. (1) only changes IDE hints, since Rust calls are positional. (asked in: implement)
- Q102 [answered] (S21 check, finding 5) S21 logged two deviations without a question: (1) `scripts/lib.sh` and `scripts/phases.sh` were changed outside the step's file list, because `phases.sh` stopped working once `legacy.rs` was gone (`file_of_phase` now reads only the `d.run*`/`d.emit` lines in `lib.rs`); (2) the tests calling `compile_next` (`test_util.rs`, `lower.rs`, `opt/dead_code_removal.rs`) follow the rename, and `imp_lang/tests/cli.rs` no longer passes `--next`. Accepted? → (user, 2026-12-10) Yes, both: the step forced them. (asked in: implement)
- Q103 [answered] (S21 check, finding 2) `example/src/simple.imp`'s `we_could_statically_figure_this_error_out` fails to compile on purpose (Q53), so `example` can never build and `scripts/test.sh` can never pass while it stays there. Keep it, or move it? → (user, 2026-12-10) Move it out of `simple.imp` into a unit test in `tc/` that asserts the Q53 diagnostic ("no matching instance of `add` for (usize[4], usize[5])"), so `example` builds and runs end to end. (asked in: implement)
- Q104 [answered] (F33) With `we_could_statically_figure_this_error_out` gone and `overload_demo` renamed, `example` builds and every call in `main.rs` runs except `sumlast`, which aborts with "runtime overload dispatch failed: add". Cause: the known `ATP` bug (TODO.md, "binds segment variables to the whole argument"): in `sel(usize[o] idx, i32[o:oshp,i:ishp] arr)` `ishp` is the whole shape of `arr`, so `sel` returns `i32[2]` for a `[2,3]` argument and the fold adds it to an `i32[3]` neutral. F33's "Done when `cargo run -p example` runs" cannot hold without either (a) commenting out the `sumlast` block in `main.rs` until `ATP` is fixed (TODO.md already notes it), or (b) fixing `ATP`'s segment bindings, which is a separate step. Which? (asked in: implement) → (a): comment out the `sumlast` block in `example/src/main.rs` with a one-line comment pointing at the TODO.md ATP segment-binding item, keep `sumlast` and `sel` in `simple.imp` (they still compile and serve as the reproduction), and reword the TODO.md example item to say the call is disabled until the ATP item is fixed. (b) is ruled out by the Plan's "Faithful ports" decision: `CTP`/`ATP` keep their known bugs, and their TODO.md items stay open. Not a regression: legacy's `example` never built (Q103). S22's TODO.md addition "end-to-end examples with asserted results" should mention re-enabling `sumlast`. (decided by fixer, asked in: implement)
- Q105 [answered] (F33 check, finding 4) `example` prints `sum2d = 3` / `6` for arrays summing to 21. Cause (not ATP): `CGC` emits one loop per axis of a comprehension's index vector *type*, always one for `iv < shp` with a runtime rank, so only the first axis is iterated and its elements are read as scalars (TODO.md, ported in S19). The Plan's "Faithful ports" decision would allow leaving it documented. Fix it in the refactor? → (user, 2026-12-10) Yes, as F34: it makes stdlib `sum`/`prod` silently return wrong results for rank ≥ 2, and a "not yet supported" error would make them uncompilable. When the index vector's length is not statically known, `CGC` emits one flat loop from 0 to the product of the bound and unravels `iv` from the flat counter (div/mod). (asked in: implement)
- Q106 [answered] (F34 check, finding 2) With a lower bound, what is a comprehension's result shape? The glossary ("elements below it are zero") and `TI` (Q90: extents from `ub`'s literal elements) say `ub`; `CGC` (legacy, and both the static and F34's flat path) builds `ub - lb`, so for `{ e | [2] <= iv < [5] }` `TI` says `[5]` and the C builds `[3]`, and static dispatch trusts the wrong shape. → (user, 2026-12-10) Shape `ub`, as the glossary and `TI` say (SaC genarray): `CGC` allocates the result with shape `ub`, zero-filled, and writes the element for `iv` at position `iv`, in both the static and the flat path. Folds are unaffected (they iterate `lb <= iv < ub`). (asked in: implement)
- Q107 [answered] (F34 check, finding 3) F34 allocates the flat path's `iv` data once before the loop and reuses it, so a value that keeps `iv` past its iteration sees later indices (the static path's stack-scoped `iv` would dangle instead). Accepted? → (user, 2026-12-10) Yes. The `codegen_c.rs` header's Limitations say "`iv` must not outlive its iteration". (asked in: implement)
- Q108 [answered] (F35 check, finding 4) F35 logged three deviations without a question: (1) the static path needs no explicit clamp (its extents are `ub`, and its `lb <= i < ub` loop never runs when `lb > ub`), although the Plan said "clamped in the flat and the static path"; (2) the result is zero-filled only when there is a lower bound; (3) a flat comprehension's length is always the product of `ub`. Accepted? → (user, 2026-12-10) Yes, all three; F35's Plan text is annotated. Also decided: after F36, further `CGC` edge cases go to TODO.md rather than new fix steps, unless they are silent miscompiles. (asked in: implement)
- Q109 [answered] (F35 check, finding 2) A comprehension's or fold's `lb` and `ub` may have different lengths: `TI` does not relate them, nothing checks them at run time, and a shorter `lb` makes the generated loop read past it (silent memory corruption). → (user, 2026-12-10) `TI` reports an error when the lengths provably differ, and when they are not statically known equal the C checks `lb.len == ub.len` before the loop and, if not, prints the function name and the two lengths to `stderr` and aborts (like a failed dispatch wrapper). (asked in: implement)
- Q110 [answered] (F36 check, finding 2) F36's `run_c` tests compile and run the generated C, so `cargo test -p imp_lang` now needs `cc` on the `PATH`; no question covered that. (F36's deviation (1), the run-time check on the static path, is already covered by Q109's "not statically known equal".) Accepted? → (user, 2026-12-10) Yes: building `stdlib` and the examples already needs a C compiler through the `cc` crate, so the tests add no new requirement. (asked in: implement)
- Q111 [answered] (F37 check, finding 3) F37 logged two deviations without a question: (1) its test is in `type_infer.rs`, next to F36's bounds test and its `errors`/`typed` helpers, not in `rules.rs`; (2) the error message gives the bound's rank rather than its type, because `rules.rs` has no names to print a `Type<VarId>`. Accepted? → (user, 2026-12-10) Yes, both. (asked in: implement)
- Q112 [answered] (S22 check, finding 4, deviation 1) S22 also closed the TODO.md item "`ShapeFacts` are recorded but never used" and dropped the glossary's "Shape facts" entry, because `ShapeFacts` no longer exists in the code. Accepted? → (user, 2026-12-10) Yes. (asked in: implement)
- Q113 [answered] (S22 check, finding 4, deviation 2) S22 changed CLAUDE.md's Conventions line from `trav_*` methods to `visit_*`/`rebuild_*`. Accepted? → (user, 2026-12-10) Yes. (asked in: implement)
- Q114 [answered] (S22 check, finding 4, deviation 3) S22 closed the release-mode-tests TODO.md item, as the F33 check (finding 3) asked. Accepted? → (user, 2026-12-10) Yes. (asked in: implement)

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
| Multiple results are one value of a flat **tuple** type: `Expr::Tuple` builds one, and `Expr::Proj` takes one apart, in the AST as in the IR. Every `let` and `Let` defines one variable; `let a, b = e;` is parser sugar. | Q24, Q26, Q76 | critique C3 |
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
3. if `-b` names this phase, take `show()` first (Q63)
4. run the representation's validator (`trait Repr { fn validate(&self); fn show(&self) -> String; }`,
   implemented by every program type). At a breakpoint, a validator panic is caught and the
   `show()` text is printed with it, so a malformed result can still be inspected.
5. if `-b` names this phase, return `Stop::Breakpoint` with the `show()` text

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
    pub ret: ValueType<Symbol>,           // `-> (i32, i32[_])` is a tuple type (Q24, Q76)
    pub ret_span: Span,                   // the return type (Q80)
    pub shape_prelude: Vec<Assign>,       // generated by ATP, still names
    pub body: Block,
    pub span: Span,
}

pub struct Block  { pub stmts: Vec<Stmt>, pub ret: Box<Expr> }        // one result, maybe a Tuple (Q76)
pub enum   Stmt   { Assign(Assign), DebugPrint { var: Symbol, span: Span } }
pub struct Assign { pub lhs: Symbol, pub ty: Option<Type>, pub rhs: Expr, pub span: Span }   // `let a: T = e;`; `let a, b = e;` is parser sugar (Q76)

pub struct Expr { pub kind: ExprKind, pub span: Span }
pub enum ExprKind {
    Cond   { cond: Box<Expr>, then: Block, els: Block },
    Call   { name: Symbol, args: Vec<Expr> },
    Prf(Prf<Box<Expr>>),
    Tensor(Tensor),                       // { iv: Symbol, lb: Option<Box<Expr>>, ub: Box<Expr>, body: Block }
    Fold(Fold),                           // { neutral: Box<Expr>, fun: FoldFun, selection: Tensor }
    Array(Vec<Expr>),
    Tuple(Vec<Expr>),                     // `(x, y)`, two or more elements (Q76)
    Proj { tuple: Box<Expr>, index: usize },  // `t.0`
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
    pub vars: Vars<I>,                           // Vec<VarInfo<I>> + owner + fresh() (Q56)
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
  pub fn clone_block_fresh<I: Inv>(
      src: &Block<I>,
      src_vars: &Vars<I>,
      dst: &mut Vars<I>,
      outer: VarMap<Option<VarId>>,          // outer src id → dst id; empty when unrolling
  ) -> (Block<I>, VarMap<Option<VarId>>)     // the block, and old id → new id (incl. `outer`)
  ```

  When inlining, the callee's parameters map to the caller's argument values, as at a call
  (Q25): the caller passes them in `outer`, and one call renames both the uses and the
  `VarId`s inside types (S11 check, finding 3). This includes parameters that are pattern
  variables themselves (`fn f(usize n)`). A pattern variable defined by a prelude `Let` (such
  as `n = @selVxA(...)`) is a def inside the block: it is copied fresh, and the copied prelude
  recomputes it from the renamed arguments, so it never goes in `outer` (F19 check,
  finding 1). An outer variable not in `outer` is left unchanged, which is right for
  unrolling within one fundef.
- **Reading other fundefs: collect, then apply** (second review, finding 5). A phase that needs
  information about other fundefs while it mutates one first builds a summary,
  `IndexVec<FundefId, T>` (as `signatures` does), or clones what it needs (later: a callee
  body to inline). Only then does it mutate. No phase takes fundefs out of the program
  temporarily.
- **Copies.** A `let y = x`, annotated or not, creates no statement: the lowering binds the name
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
is syntactic on types: equal constants, the same pattern variable after Q25 substitution (extent variables only in this refactor, Q52), or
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

**Body annotations are static assertions.** In a body, `let y: T = e;` is a promise that `TI` must
prove, never a runtime check (Q32, Q39). In this refactor, an extent in `T` is a constant or a
wildcard (`_`, `_:_`). Naming any pattern variable is a compile error that says it is not
supported yet (Q43). Introducing new pattern variables in body annotations is a follow-up
feature, with its rules already decided in Q35–Q37 and Q39. An annotation on a variable of tuple
type is an error, so the tuple must be taken apart first. Examples, with `x: i32[_]`,
`v: i32[_:_]`, and `m` a pattern variable of the signature:

```imp
let y: i32[_] = x;     // ok: rank 1 proven; y is x
let z: i32[_:_] = v;   // ok: anything
let a: i32[5] = x;     // error: extent 5 not proven
let b: i32[_] = v;     // error: rank 1 not proven
let c: i32[m] = x;     // error: pattern variables in body annotations are not supported yet (Q43)
```

- **Lowering.** `let y: T = e;` binds `y` to `e`'s `VarId`, so there is no copy (Q33). It pushes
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
  how precise `TI` is. A wrapper call's join type (Q31) is often `i32[_:_]`, and an annotation
  cannot narrow it. Only a call that dispatches statically can.

### Types in the IR (Q25)

Today, types name pattern variables by string. `TI` copies the callee's return type into the
caller unchanged, so the callee's `n` silently means whatever `n` is in the caller, and a local
`n` cannot be told apart from a pattern variable `n`. Decided (Q25, Q28):

- `Type<N>` and `TypePattern<N>` are generic over how a pattern variable is named: `Symbol` in
  the AST, `VarId` in the IR.
- `LOWER` resolves the names in signatures by scope (body annotations may not name pattern
  variables yet, Q43). An IR type may name only
  the fundef's `pattern_vars` (Q28). Any other extent becomes a constant or unknown (`_`), so a
  type never refers to a variable that is out of scope, such as one defined inside a
  comprehension body.
- At each call, `TI` substitutes the callee's return pattern, putting the caller's argument
  extents in place of the callee's pattern variables. An extent that is known only inside the
  callee becomes unknown (`_`). A pattern variable bound by several arguments (`foo(i32[n] a,
  i32[n] b)` called with `i32[5]` and `i32[_]`) takes the most precise of their extents (`5`),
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

- **AST** (Q76). A tuple is an expression like any other: `ExprKind::Tuple` (`(x, y)`) and
  `ExprKind::Proj` (`t.0`). `Assign::lhs` is one name, `Block::ret` one expression, and
  `Fundef::ret` one `ValueType`. The parser expands `let a, b = e;` into
  `let __parse1 = e; let a = __parse1.0; let b = __parse1.1;`, moving each annotation to its projection.
  `__parse1` is a fresh name from a `PhaseId`-style counter. The parser accepts a tuple anywhere an
  expression may stand; where it may be used is decided by `TI`.
- **Lowering.** One-to-one: AST `Tuple` becomes `t = Tuple([x, y])` after its elements are
  lowered, and AST `Proj` becomes `Proj(t, i)`. A body or branch ending in `(x, y)` therefore
  returns `t`.
- **Typing.** `Tuple` and `Proj` have their own typing rules. `Tuple` requires `Array`
  elements (flat, Q26). `Proj` requires a tuple operand and an index below its arity; a
  destructuring with the wrong number of names fails here, at the name's projection. Every
  other rule requires `Array` operands, and gives a diagnostic for a tuple operand. A conditional's branches must have the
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
    fn visit_def(&mut self, v: VarId) {}       // a Let lhs or an iv (params are not visited)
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
    fn visit_def_mut(&mut self, v: VarId) {}           // by value: changing a def could break SSA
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
  def (`visit_def`/`visit_def_mut`). Uses: operands of `Prf`, `Call`, `Array`, `Tuple`, `Proj::tuple`,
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
concerns the generated code. For the AST, `validate` only checks that results and assignment targets are non-empty (Q70):
`CTP` and `LOWER` report problems in the source as diagnostics. The IR validator checks:

- every `VarId` is in range, defined at most once, and every used `VarId` exactly once
- every `Call`/`Fold` is the rhs of a `Let` (guaranteed by the Rust types, so not checked;
  Q87)
- for `Untyped`: every `Annotation::var` is in range and defined (Q32)
- every use is in scope: defined earlier in the same block or an enclosing one, and an `iv` is
  used only inside its comprehension
- every `pattern_vars` entry is in scope at the end of the body's top level: a parameter or a
  top-level `Let` (Q28, Q87; S12 check, finding 1)
- the `VarId`s inside types name only pattern variables ("Types in the IR", Q87)
- for `Typed`: every callee exists (a `Udf` is a member of its family), and the argument count
  matches the instance. For `Untyped`, a callee whose `CallTarget::resolved` is `Some` must
  exist too, so a bad id from `TI` is reported after `TI` (S12 check, finding 2); a wrong
  argument count is a user error, which `TI` reports.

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

### Decisions

**Process**

- **Migration (carried over from the first refine).** S1 moves the old compiler unchanged into
  `imp_lang/src/legacy/`. New code is written at its final paths, unit-tested, and run through
  a temporary `--next` CLI flag, so `-b` works on the new pipeline as phases arrive. `build.rs`
  of `example/` and `stdlib/` keeps using the legacy pipeline until the switch (S21), which
  deletes `legacy/`. Reason: every step compiles and the old behaviour stays available for
  comparison, without keeping two node sets in one module.
- **Faithful ports.** `CTP`, `ATP`, `VO`, `SO` and `CF` are ported to the new types with
  their current behaviour, including the known bugs in TODO.md (ATP segment binding, SO's
  non-total comparator, CF on `u32` only). Exceptions are named in their step. Reason: keeps
  the refactor from absorbing the pattern-variable resolution and overload-ordering features.
  Their TODO.md items stay open.
- **Step size.** Pure moves and ports (S1, S6, S8, S19) exceed ~200 lines. They are reviewed
  as "same behaviour, new types", not line by line. S13 and S15 are new code that may also
  exceed it; they are not split further because their halves would not be testable alone.
- **Phase headers.** The Plan's header texts are the starting point for each phase's `//!`
  header. Once a step is done, the header in the code is the source of truth: fix steps
  update the code's header, not the Plan's copy, and a checker does not report drift between
  the two (F23 check, finding 3).

**Crates and leaves**

- `indexmap` is added. `codespan-reporting` (already a dependency) renders diagnostics.
  `id-arena`, `typed-arena` and the unused `interner` are removed at the switch.
- **Interner** (`common/symbol.rs`): `Symbol(u32)`, global `static` table behind a `Mutex`
  (`Vec<&'static str>` + `HashMap<&'static str, u32>`, strings leaked). `Symbol::intern`,
  `Symbol::as_str`, `Display`. Reason: thread-safe without a context argument (design).
- **Index types** (`common/index_vec.rs`): `trait Idx: Copy { fn new(usize) -> Self; fn index(self) -> usize }`,
  a `newtype_index!` macro, `IndexVec<I, T>` (push returns `I`, `Index<I>`, `iter_enumerated`),
  and `VarMap<T: Default + Clone>` (grows on write, default past the end). `FundefId` and
  `FamilyId` come from the macro.
- **`VarId`** is hand-written: `struct VarId { idx: u32, #[cfg(debug_assertions)] owner: FundefId }`.
  `Eq`/`Hash` compare `idx` only. `Vars<I>` stores its owner `FundefId` and stamps it in
  `fresh()`. `VarMap` indexes by `idx`. The validator compares `owner` with the fundef.
- **Span** (`common/span.rs`): `Span { lo: u32, hi: u32 }`, byte offsets, `Span::to`. The new
  lexer produces it; the legacy lexer keeps its own line/column span.
- **Diagnostic** (`diag.rs`): `Diagnostic { span: Span, message: String, labels: Vec<(Span, String)> }`
  with constructors `error(span, msg)` and `with_label`. `render(&[Diagnostic], file_name, src) -> String`
  uses `codespan-reporting` with `termcolor::NoColor`, so it is testable.
- **Types** (`common/ty.rs`), with the glossary names (Q14):

  ```rust
  pub struct Type<N> { pub base: BaseType, pub shape: TypePattern<N> }
  pub struct TypePattern<N>(pub Vec<AxisPattern<N>>);
  pub enum AxisPattern<N> {
      Extent(Extent<N>),                             // one axis: `5`, `n`, `_`
      Segment { rank: Rank<N>, shp: Option<N> },     // zero or more axes: `5:shp`, `d>0:shp`, `_:_`
  }
  pub enum Extent<N> { Const(usize), Var(N), Any }
  pub enum Rank<N> { Const(usize), Var { name: Option<N>, min: usize } }
  ```

  Old → new: `FixedDim{len}` → `Extent(Const)`, `VarDim{Some(n)}` → `Extent(Var(n))`,
  `VarDim{None}` → `Extent(Any)`, `FixedShape{dim, shp}` → `Segment{Const(dim), shp}`,
  `VarShape{dim, min_dim, shp}` → `Segment{Var{dim, min_dim}, shp}`. `_:_` is
  `Segment{Var{None, 0}, None}`. Methods from `typ.rs`, `type_pattern.rs` and
  `shape_knowledge.rs` are ported generically. `Type::map_vars<M>(&self, f: impl Fn(&N) -> M) -> Type<M>`
  (and a fallible variant `try_map_vars`). `enum Never {}` for `Type<Never>`.
  `ValueType<N = VarId> { Array(Type<N>), Tuple(Vec<Type<N>>) }` lives here too.
- **Prf** (`common/prf.rs`): `Prf<Op>` with the current variants, plus `map`, `try_map`,
  `operands() -> impl Iterator<&Op>` and `operands_mut`.

**Driver** (`driver.rs`)

- As designed: `Driver { ctx: Ctx, breakpoint: Option<Phase> }`, `Driver::run`, `run_into`,
  `emit`, `trait Repr { fn validate(&self); fn show(&self) -> String; }`.
- `Stop::Breakpoint(String)` carries the `show()` text instead of printing it. The caller
  (`main.rs`) prints it. Reason: the test helper and `build.rs` can use it without capturing
  stdout.
- `Ctx { debug_print: bool, validate: bool, module_name: String, phase: Phase }`. The driver
  owns the output directory: `emit` returns the generated `String` (Q60), and `compile` builds
  `Output { h, c, rs }` from them. Writing files is done by a `write_output(&Output, dir, module_name)` helper (Q61) that
  `main.rs` and the two `build.rs` call.
- **`phase_log!`** (Q51): `static CURRENT_PHASE: AtomicU8` in `phase.rs`, set by the driver.
  `phase_log!("..", args)` logs to `current_phase().log_target()`. The legacy macro, which reads
  `Self::PHASE`, moves to `legacy/` in S1 under the name `legacy_phase_log!`.
- **CLI** (`main.rs`): `--next` (temporary), `--debug-print`, `--validate`. Validation runs
  when `cfg!(debug_assertions) || ctx.validate`.
- **`Phase`**: `LOWER` is added in S3. `FLT`, `SSA`, `RNF` are removed in S21. `SHOW` stays
  (log target of `show`).

**AST** (`ast.rs`, `ast/show.rs`)

- Exactly as in the Design ("The AST"), with `Type = common::Type<Symbol>`, and
  `Param { name: Symbol, ty: Type<Symbol>, span: Span }`. `ExprKind::Var` and `Stmt::DebugPrint`
  hold `Symbol`s. `Fundef::ret: ValueType<Symbol>`, `Block::ret: Box<Expr>`,
  `Assign { lhs: Symbol, ty: Option<Type<Symbol>>, rhs, span }`; tuples are `ExprKind::Tuple`
  and `ExprKind::Proj` (Q76).
- `Repr for ast::Program`: `validate` checks that a `Tuple` has at least two elements and a
  tuple `ValueType` at least two types (replaces Q70's non-empty check, which the types now
  guarantee). `show` prints IMP-like source in the Q74 syntax, a tuple as `(x, y)`, a
  projection as `t.0`, and the shape prelude as a `// prelude` block before the body. An
  expanded `let a, b = e;` prints as its three `let`s.

**Parser** (`scp/`)

- The lexer, operator table and parser are copied from legacy and changed to byte-offset
  `Span`s, `Symbol`s, and the new AST. `ParseError` becomes `Diagnostic`. Binary operators
  and selection stay sugar for calls (`a + b` → `Call add`, `a[i]` → `Call sel`), as today.
- New syntax (Q49, revised by Q74 and Q76), with the statement grammar:

  ```bnf
  <stmt>   = "let" <lhs> ("," <lhs>)* "=" <expr> ";" | "debug_print" "(" <id> ")" ";"
  <lhs>    = <id> (":" <type>)?
  <ret>    = <type> | "(" <type> ("," <type>)+ ")"
  <expr>   = ... | "(" <expr> ")" | "(" <expr> ("," <expr>)+ ")" | <expr> "." <nat>
  ```

  A block item is a statement iff it starts with `let` or `debug_print`; the last item is the
  block's one result expression. `(e)` with one element remains grouping. After `(` and the
  first expression, `,` makes a `Tuple` and `)` a grouping, in one pass: the parser never
  backtracks. A tuple is an ordinary expression to the parser (Q76); `TI` decides where it
  may be used. `.` followed by an unsuffixed integer literal is a postfix `Proj`, binding as
  tightly as selection.
- `let a, b = e;` (two or more names) expands to `let __parse1 = e; let a = __parse1.0; let b = __parse1.1;`,
  each annotation on its projection, all statements with the span of the whole `let`, the
  projections narrowed to their name. One name is a plain `Assign`. The tuple variable's name
  comes from a `PhaseId` (`imp_lang/src/phase.rs`, as in `legacy/phase_id.rs`: phase name plus
  a counter, `__parse1`, `__parse2`, ...), one counter per parse. Clashes with user names are not
  handled yet (Q76).

**IR** (`ir.rs`, `ir/`)

- Exactly as in the Design ("The IR"), plus:
  - `BaseSignature = Vec<BaseType>` (argument base types). `Program::families:
    IndexMap<(Symbol, BaseSignature), Vec<FundefId>>`, `FamilyId` = its index. The reverse
    map (fundef → family) is not stored; `signatures` computes it.
  - `Param { var: VarId, ty: Type<VarId>, span: Span }`.
  - `VarKind { Param(usize), Local, IndexVar }`.
  - `Vars<I>`: its own wrapper (not an `IndexVec`, Q56) around `Vec<VarInfo<I>>` plus `owner`, `fresh(name, kind, span) -> VarId`
    (type initialised by `I::VarType::default()`; `Untyped` → `TypeState::Unknown`). For
    `Typed`, `fresh_typed(.., ValueType)`. So `Inv::VarType` needs no `Default`: `fresh` lives in
    `impl Vars<Untyped>` and `fresh_typed` in `impl Vars<Typed>`.
- Files: `ir/inv.rs` (traits, invariants, `Callee`, `CallTarget`, `TypeState`, `Annotation`),
  `ir/program.rs` (nodes), `ir/vars.rs`, `ir/fundef_mut.rs`, `ir/visit.rs`, `ir/visit_mut.rs`,
  `ir/rebuild.rs`, `ir/clone.rs` (`clone_block_fresh`, `defs`), `ir/show.rs`, `ir/validate.rs`.
- `show` format: one `Let` per line, `x#2 = @addSxS(a, _7);`, types after the name once known
  (`x#2: i32[n] = ...`), `Callee` as `add@3` (UDF) or `add@wrapper`, `CallTarget` as `add?`.
  Pattern variables listed in the fundef header. Annotations after the body (design).

**LOWER** (`lower.rs`)

- One struct `Lower { vars: Vars<Untyped>, env: Vec<IndexMap<Symbol, VarId>>, out: .., diags }`
  per fundef, plus a program-level loop building `fundefs` and `families` in source order.
- Per fundef, in order: (1) allocate a `VarId` per parameter (`VarKind::Param(i)`) and bind its
  name; (2) lower the shape prelude as ordinary statements and record `pattern_vars[name]` for
  each prelude `lhs`; (3) resolve the parameter and return types (`Type<Symbol>` → `Type<VarId>`):
  a name in `pattern_vars` becomes `Var`, any other name becomes `Extent::Any`, an unknown
  segment `rank` name becomes `Rank::Var{None, min}`, an unknown `shp` becomes `None` (Q28;
  this covers `-> usize[nm]` in `cat` and `-> i32[d:shp_t]` in `transpose`); (4) lower the
  body.
- `lower_expr` returns a `VarId` as sketched in the Design. `Assign` with one name: if the rhs
  lowered to a fresh temporary, that temporary's `VarInfo::name` becomes the source name (no
  extra `Let`); if the rhs is a `Var`, the name is bound to the existing `VarId` (no copy).
- Tuples and annotations as in the Design ("Tuples", "Annotations"). An annotation's type is
  converted with `try_map_vars` to `Type<Never>`; a name produces the diagnostics of Q43/Q35.
  AST `Tuple` and `Proj` lower one-to-one to the IR's (Q76).
- Errors (diagnostics): use of an unbound name. A wrong name count in `let a, b = e;` is a
  `Proj` index out of range, reported by `TI`.
- `debug_print` is dropped unless `ctx.debug_print`.

**Typing and dispatch** (`tc/rules.rs`, `tc/signatures.rs`)

- `Signature { params: Vec<Type<VarId>>, param_vars: Vec<VarId>, ret: ValueType<VarId> }`,
  in the callee's `VarId` space. `signatures(&Program<I>) -> Signatures` with
  `IndexVec<FundefId, Signature>` and the families in SO order.
- **Binding** a callee's params against argument types (`bind`): params are bound left to
  right (CTP's order), and the bindings found so far are used for the next param. Within one
  param pattern, axes are matched from the left until a segment whose rank is not yet bound,
  then from the right. A segment whose rank variable is already bound (to a constant) has a
  known length, so matching continues past it; this splits `i32[o:oshp,i:ishp]` once `o` is
  bound by `usize[o] idx`. Result per callee pattern variable:
  `enum Binding { Extent(Extent<VarId>), Rank(Option<usize>), Shape(Option<Vec<Extent<VarId>>>) }`
  in the caller's space. A variable used both as a rank and as an extent (`o` above, `d` in
  `-> usize[d]`) converts: `Rank(Some(k))` read as an extent is `Const(k)`, `Rank(None)` is
  `Any`, an extent `Const(k)` read as a rank is `Rank(Some(k))`, and an extent `Var(_)` or
  `Any` read as a rank is `Rank(None)` (Q52). When a param's segments cannot be split (more
  than one segment of unknown rank remains), every remaining segment of that param binds
  `Rank(None)`/`Shape(None)`, and the axes between them are not matched. A variable bound twice
  takes the more precise binding (Q31 answer (a)).
- **Segments are not tracked symbolically (Q52).** A segment binds to `Shape(Some(..))` only
  when the number of argument axes it covers is known (its extents may be `Var` or `Any`); otherwise `Rank`/`Shape` are `None`.
  The caller's own segment variables (`d:shp`) are never carried into a callee's result, so
  `a + b` with `a, b: usize[d:shp]` is typed `usize[_:_]` and goes through a `Wrapper` unless
  another UDF surely matches.
- **`can_match`** (no contradiction is provable: ranks compatible, which with unsplit segments
  means only rank ≥ the number of fixed axes; constant extents equal where both are constants;
  a repeated variable not bound to two contradicting values: two different constants, or two
  known shapes whose lengths differ or that differ in a pair of constant extents) and
  **`surely_matches`** (Q34: rank proven, every constant extent proven, every repeated variable
  bound to equal constants, the same extent pattern variable, or the same argument `VarId`;
  a repeated segment or rank variable is proven only by equal constants or the same argument
  `VarId`, Q52).
  So the argument list is `&[(VarId, &Type<VarId>)]` instead of the Design's `&[&Type]`.
- **`resolve(family, sigs, args) -> Option<Callee>`**: walk the family's UDFs in SO order; collect
  each one that `can_match`; stop after the first one that `surely_matches`. None collected →
  `None`. Exactly one collected and it surely matches → `Callee::Udf`. Otherwise
  `Callee::Wrapper(family)`. The collected list is the selectable set of Q45.
- **`type_of_call`**: for `Udf`, substitute the callee's `ret` with the bindings (Q25): an
  extent becomes the bound extent or `Any`; a segment with a known `Shape` binding becomes its
  extents; otherwise its rank becomes the bound rank or unknown. For `Wrapper`, the join of the
  selectable UDFs' substituted returns.
- **Join** of two `Type`s (same base): identical patterns stay as they are; both ranks known
  and equal (no variable-rank segment) → per axis after expanding constant-rank segments,
  equal extents stay, others become `Any`; both ranks known but different → `_:_`; any
  variable-rank segment → `_:_`. Tuples of equal arity join per element.
- **`satisfies(ty: &Type<VarId>, ann: &Type<Never>) -> bool`**: the annotation check of `TI`.
  True when `ty`'s rank is proven to fit `ann` and every constant extent of `ann` is a proven
  constant extent of `ty`. Wildcards always fit.
- `type_of` for every other expression, ported from today's `type_infer.rs` rules, plus
  `Tuple`/`Proj` and the "operand is a tuple" diagnostic. An empty array literal `[]` is
  `usize[0]` (Q54).

**Phases on the IR**

- `VO`, `SO`: generic over `I`, whole program. `VO` adds the tuple rule (same result count and
  base type per result).
- `TI`: as in the Design's sketch. Calls: argument types → `BaseSignature` → family lookup by
  `(name, base signature)`; a missing family is a diagnostic ("no function `f` for (i32, usize)").
  Folds: the bound arguments plus the accumulator and element types fill the placeholders, as
  today. A `Cond`'s type is the join of its branches; it is an error only when the base types
  or the tuple arity differ.
- `DR`: as in the Design.
- `CF`: ported, plus `Proj(t, i)` with `t = Tuple(xs)`: the `Let` is deleted through
  `rewrite_stmt`, and later uses are substituted through `visit_use_mut` (a `VarMap<Option<VarId>>`).
- `DCR`: as in the Design.

**Codegen** (`cg/`)

- `cg::c_names(&Program<Typed>) -> CNames`: instance names with the mangling of today's
  `RNF` (`IMP_<name>__<mangled args>`), dispatch wrapper names (`IMP_<name>__<base sig>`),
  and tuple struct names (`IMP_tuple__<mangled types>`). Deterministic.
- `cg::dispatch_plan(&Program<Typed>, FamilyId) -> DispatchPlan`:
  `Vec<(FundefId, Vec<Test>)>` in SO order, with
  `enum Test { RankEq(arg, Len), RankGe(arg, Len), LenGe(Len, usize), ExtentEq { arg, axis: AxisRef, value: usize }, Equal(Measure, Measure) }`,
  `struct Len { axes: usize, plus: Vec<Measure> }` (a constant plus the defining occurrences of
  earlier-bound rank variables, printed as `k + m1 + m2`),
  `enum AxisRef { Front(Len), Back(Len) }`, and
  `enum Measure { Rank(arg), Extent(arg, AxisRef), Segment { arg, start: AxisRef, end: AxisRef } }`
  (Q95). A segment's position is known from the front when every axis before it has a known
  length, using rank variables bound by earlier params (left to right, as in `bind`), and from
  the back otherwise. Within a UDF, a rank test on an argument comes before any read of that
  argument's extents or segments and before any `Len` that uses it; codegen emits the tests as
  a short-circuit `&&` chain. Computed from the declared `Param::ty`,
  not from `ATP`.
- `CGH`, `CGC`: ported to `IR<Typed>`. Calls: `Callee::Udf` → the UDF's C name (the UDF
  wrapper is the UDF itself until specialisations exist); `Callee::Wrapper` → the family's C
  dispatch wrapper, emitted only for families some call reaches that way. A dispatch wrapper
  tests the plan and calls the first match, else prints the function name to `stderr` and
  calls `abort()`. `Tuple`, `Proj`, and tuple results are `todo!("tuples in C (Q47)")`.
- `CGRS`: one `pub fn` per family, named as today (`<name>`, or `<name>_<base sig>` when the
  name has several families). Arguments as today (`T` where every UDF has a scalar there,
  else `ImpArray<T>`). Returns `Result<R, ImpError>` with `R` a Rust tuple for tuple results.
  The body evaluates the plan on the `ImpArray` shapes and calls the matching UDF's C symbol;
  no match → `Err(ImpError::NoMatchingUdf { function: "<name>" })`.
  For a tuple-returning UDF, the Rust side declares `#[repr(C)] struct <c_names tuple name> { f0, f1, .. }`
  with each field `ImpArrayRaw`, or the scalar type where every UDF returns a scalar there; the
  `extern "C"` declaration returns that struct, and the wrapper converts it to a Rust tuple.
  Only the C side of tuples is `todo!()`.
- `imp_core`: `#[derive(Debug, Clone, PartialEq, Eq)] pub enum ImpError { NoMatchingUdf { function: &'static str } }`
  with `Display` and `std::error::Error`.

**Testing**

- `#[cfg(test)] mod test_util` (`imp_lang/src/test_util.rs`): `fn run_to(src: &str, phase: Phase) -> Result<String, Vec<Diagnostic>>`
  (runs the new pipeline with `validate: true` and returns the breakpoint text), and
  `fn errors(src, phase) -> Vec<String>` (messages only). Expected strings are hand-written.
- **Scope of testing (user, 2026-12-08).** IMP programs do not need to work yet: the compiler
  must be implemented, pass the Rust type checker, and pass its unit tests. End-to-end
  examples with asserted results (formerly S22) are a follow-up, added to TODO.md in S22.

### Phase headers

New `LOWER` header (`imp_lang/src/lower.rs`):

```rust
//! # Lowering (`LOWER`)
//!
//! Translates the AST into the IR: resolves names to `VarId`s, flattens nested expressions so
//! every operand is a variable, and gives every definition its own variable (SSA). In IMP
//! these are one walk, because there are no loops, only nested regions. Also builds the
//! overload families, turns the shape prelude into ordinary statements, and records the body
//! annotations for `TI` to prove.
//!
//! **Runs:** after `ATP`, before `VO`. **Input:** `ast::Program`.
//! **Output:** `ir::Program<Untyped>`, with every type `Unknown` and every call unresolved.
//! **Establishes:** the IR validator's rules; `pattern_vars` holds every pattern variable of
//! the signature; types name only `pattern_vars`; no `DebugPrint` without `--debug-print`.
//!
//! ## Examples
//!
//! ```imp
//! let y = a + b * c;  // before
//! _3 = mul(b, c);      // after: one Let per nested expression
//! y = add(a, _3);
//! let x = y;           // binds `x` to y's VarId: no statement
//! let a, b = f(v);     // t = f(v); a = Proj(t, 0); b = Proj(t, 1)
//! ```
//!
//! ## Edge cases
//!
//! - A name in a signature type that is not a pattern variable becomes `_` (or an unknown
//!   segment): an IR type may name only `pattern_vars` (Q28). This includes a parameter name:
//!   `zeros(usize n) -> usize[n]` returns `usize[_]`.
//! - A body annotation that names any variable is an error: pattern variables in annotations
//!   are not supported yet (Q43); locals are never allowed (Q35).
//! - A copy `let y = x` binds the name, so a variable may have several source names; it keeps the
//!   first.
//!
//! ## Implementation
//!
//! Per fundef: parameters, then the prelude (filling `pattern_vars`), then the signature types,
//! then the body. A stack of `Symbol → VarId` environments follows the nested blocks.
//! `lower_expr` returns the `VarId` holding the expression's value, appending `Let`s.
//! Errors are collected as diagnostics; lowering continues with a fresh variable.
//!
//! ## Limitations
//!
//! - Inherits `ATP`'s prelude, including its known bugs (TODO.md).
```

Changes to existing headers (each in the step that ports the phase):

- `SCP`: gets a header (it has none): AST with byte spans, the Q49/Q74 syntax, diagnostics instead
  of `ParseError`.
- `CTP`, `ATP`: **Input** `ast::Program`. `ATP` no longer records `ShapeFacts`; the shape
  prelude is `Vec<Assign>` with names.
- `FLT`, `SSA`: removed (replaced by `LOWER`). `RNF`: removed (replaced by `cg::c_names`).
- `VO`: generic over the invariant; adds the tuple family rule.
- `SO`: generic over the invariant; **Input** `IR<I>`.
- `TI`: rewritten, new header below.
- `DR`: a `Rebuild<Untyped, Typed>` that applies `TI`'s results; cannot fail.
- `CF`: `VisitMut` on `IR<Typed>`; adds `Proj` of `Tuple`. `DCR`: liveness per Design, roots
  are prints and pattern-variable definitions; fixes the comprehension bug.
- `CGH`, `CGC`: **Input** `IR<Typed>`; names from `c_names`; dispatch wrappers from
  `dispatch_plan`, only where reached, abort on no match; tuples `todo!()`.
- `CGRS`: dispatches over UDFs through `dispatch_plan`, returns `Result<_, ImpError>`.

New `TI` header (`imp_lang/src/tc/type_infer.rs`):

```rust
//! # Type inference (`TI`)
//!
//! Gives every variable a type, resolves every call to a UDF or to its family's dispatch
//! wrapper, and proves the body annotations. Uses the shared rules in `tc::rules`, so a later
//! phase can re-type on `IR<Typed>` (Q23).
//!
//! **Runs:** after `SO`, before `DR`. **Input:** `IR<Untyped>`, families sorted by `SO`.
//! **Establishes** (when it returns `Ok`): every `VarInfo::ty` is `Known`, every
//! `CallTarget::resolved` is `Some`, every annotation holds. `DR` relies on all three.
//!
//! ## Examples
//!
//! ```imp
//! // foo(i32[5]), foo(i32[n]), foo(i32[_:_]); x: i32[_]
//! let r = foo(x);     // Wrapper(foo), r: i32[_]  (join of i32[5] and i32[n], Q45)
//! // only foo(i32[n] a, i32[n] b); a: i32[_]
//! let s = foo(a, a);  // Udf(foo#0), s: as foo's return with n := a's extent
//! let y: i32[5] = x;  // error: extent 5 not proven
//! ```
//!
//! ## Edge cases
//!
//! - A variable whose typing failed is `TypeState::Error`. Uses of it report nothing more, so
//!   one user error gives one diagnostic.
//! - A tuple operand of anything but `Proj` is an error (Q26), and so is a tuple element
//!   that is itself a tuple. `Proj` of a non-tuple, or past the arity, is an error (Q76).
//! - A `Cond`'s type is the join of its branches; differing base types or tuple arity are an
//!   error.
//!
//! ## Implementation
//!
//! Per fundef (`each_fundef_mut`), with `signatures` built once before (collect, then apply).
//! Parameters get their declared types. A forward `VisitMut`: `visit_tensor_mut` types the `iv`
//! from `lb`/`ub` before the body; `visit_stmt_mut` walks nested blocks first, then types the
//! `Let`'s rhs with `rules::type_of`, or with `resolve` + `type_of_call` for `Call`/`Fold`,
//! writing the callee into `CallTarget::resolved`. After the body, each annotation is checked
//! with `rules::satisfies`.
//!
//! ## Limitations
//!
//! - Proofs are syntactic (Q34), and segments are not tracked symbolically (Q52): calls on
//!   values of unknown rank usually go through a dispatch wrapper.
//! - Inherits `SO`'s ordering limits (TODO.md).
```

### Test plan

Unit tests per step are listed in the steps. `.imp` cases taken from the Design, used by the
unit tests of the step named:

| Case | Expected | Step |
|---|---|---|
| `let y: i32[_] = x;` with `x: i32[_]` | accepted, no statement for `y` | S13, S15 |
| `let z: i32[_:_] = v;` | accepted | S15 |
| `let a: i32[5] = x;` with `x: i32[_]` | error: extent 5 not proven | S15 |
| `let b: i32[_] = v;` with `v: i32[_:_]` | error: rank 1 not proven | S15 |
| `let c: i32[m] = x;` with `m` a pattern variable | error: not supported yet (Q43) | S13 |
| `let c: i32[k] = x;` with `k` a local | error: extents must be constants or wildcards | S13 |
| `foo(i32[5])`, `foo(i32[n])`, `foo(i32[_:_])`, call with `x: i32[_]` | `Wrapper`, typed `i32[_]` (Q45) | S14, S15 |
| family with only `foo(i32[n] a, i32[n] b)`, call `foo(a, a)` | `Udf` (same `VarId`) | S14 |
| same family, call `foo(a, b)` with `a, b: i32[_]` | `Wrapper` (Q34) | S14 |
| call with rank mismatch | "no matching instance" | S14, S15 |
| `fn f(i32 x) -> (i32, i32) { (x, x) }`, `let a, b = f(1);` | lowered to `Tuple` in `f` and `Proj`s in the caller | S13 |
| hand-built `IR<Typed>`: `t = Tuple([x, y]); a = Proj(t, 0); r = f(a)` (also from source since Q76: `let t = (x, y); let a = t.0; let r = f(a);`) | `CF` deletes `a`'s `Let` and `r = f(x)` | S17 |
| `sel(usize[o] idx, i32[o:oshp,i:ishp] arr)` and `take(..)` from `simple.imp` | bound: `oshp`/`ishp` split once `o` is bound | S14, S18 |
| `add` with `a, b: usize[d:shp]` | `Wrapper`, typed `usize[_:_]` (Q52) | S14 |
| `[]` | `usize[0]` | S14 |
| `simple.imp` | exactly one diagnostic, at `four + five` in `we_could_statically_figure_this_error_out` (Q53); the `four + five` in `add_demo` is a `Wrapper` call | S15 |
| `a[iv]` with `iv: usize[d]` against `sel(usize[n] idx, usize[n:shp] arr)` | `n` used as a rank gives `Rank(None)`; `can_match` true, not `surely_matches` | S14 |
| `let res, b = if c { (x, y) } else { (y, x) };` | branches typed as one tuple | S15 |
| `let a, b, c = f(1);` with `f` returning a pair | `Proj` index 2 out of range, at `c` | S15 |
| `(x, y) + 1`, `g((x, y))`, `[(x, y)]`, `x.0` with `x: i32` | tuple operand / not a tuple diagnostics | S15 |
| `debug_print(x)` with and without `--debug-print` | kept as a root / dropped by `LOWER` | S13, S17 |
| a dead `Let` inside a comprehension body using an outer variable | outer use kept, dead `Let` removed | S17 |
| a dispatch through the Rust wrapper with a shape no UDF accepts | `Err(NoMatchingUdf)` in the generated text | S20 |

### Steps

- [x] S1: Move the old compiler into `legacy/`. Files: `imp_lang/src/legacy/**` (moved from
  `ast*`, `trav.rs`, `show.rs`, `scp*`, `tp*`, `pre*`, `tc*`, `opt*`, `cg*`, `phase_id.rs`),
  `imp_lang/src/lib.rs`, `imp_lang/src/phase.rs`. `compile` becomes `legacy::compile`, the old
  `phase_log!` becomes `legacy_phase_log!`. Pure move plus path edits. Done when
  `scripts/test.sh` gives the same result as before (16 unit tests pass; `example` fails with
  the same C errors).
- [x] S2: Leaves without types. Files: `imp_lang/src/common.rs`, `common/symbol.rs`,
  `common/span.rs`, `common/index_vec.rs`, `imp_lang/src/diag.rs`, `imp_lang/Cargo.toml`
  (`indexmap`). Done when unit tests cover: interning returns equal symbols for equal strings
  across threads; `IndexVec::push` ids; `VarMap` reads default past its end and grows on write;
  `render` of one diagnostic shows the line and the label.
- [x] S3: Driver and CLI. Files: `imp_lang/src/driver.rs`, `phase.rs` (`LOWER`,
  `CURRENT_PHASE`, new `phase_log!`), `lib.rs` (`compile_next` with only `RD`), `main.rs`
  (`--next`, `--debug-print`, `--validate`, printing `Stop::Breakpoint`), `scripts/lib.sh`
  (`file_of_phase` also finds `d.run*(Phase::X, …, module::function)` in `lib.rs`),
  `scripts/run.sh` (a `--next` option, removed again in S21). Done when
  `imp_lang --next -b RD example/src/simple.imp` prints the source, the legacy path is
  unchanged, `scripts/phases.sh` still lists every legacy phase, and a unit test runs a dummy phase through `Driver::run` and gets
  `Stop::Breakpoint` with its `show` text.
- [x] F1: Fixes from the S3 check. Files: `imp_lang/src/main.rs`, `imp_lang/src/driver.rs`,
  `imp_lang/src/lib.rs` (tests), this doc (S3 log line). `-b` and `-d` accept phase names in any
  case (`ignore_case`), so `imp_lang --next -b RD …` works and the "use -b RD" message is valid.
  The driver implements Q63: at a breakpoint it takes `show()` before validating, catches a
  validator panic, and reports it with the `show()` text. Correct the S3 log line about `-b RD`.
  Done when unit tests check: `compile_next` with breakpoint `RD` on a short string returns
  `Stop::Breakpoint` with that string; a dummy phase whose `validate` panics, with `-b` on it,
  yields the `show()` text together with the validator failure; without `-b`, the panic still
  propagates; and `imp_lang --next -b RD example/src/simple.imp` prints the source.
- [x] F2: Fixes from the F1 check. Files: `imp_lang/src/driver.rs`, `imp_lang/src/main.rs`,
  `imp_lang/src/lib.rs` (tests, if they match on `Stop::Breakpoint`). Implements Q64: the
  validator failure at a breakpoint is a separate field of `Stop::Breakpoint`, not appended to
  the `show()` text; `main.rs` prints the text to stdout, the failure to stderr, and exits 1.
  The `leave` doc comment notes that catching the panic needs `panic = "unwind"`. Done when unit
  tests check that a validator panic at the breakpoint gives the unchanged `show()` text plus the
  failure in its own field, and a clean breakpoint has no failure; and running the CLI on a clean
  breakpoint still exits 0.
- [x] S4: Shared types. Files: `common/ty.rs`, `common/prf.rs`, `common/constval.rs`. Ported
  generically from `legacy/ast/{typ,type_pattern,shape_knowledge,prf,constval}.rs` with the
  new variant names. Done when the ported `shape_knowledge` tests pass on the new types, and new
  tests cover `map_vars`, `try_map_vars`, and `Prf::map`.
- [x] F3: Fixes from the S4 check. Files: `imp_lang/src/common/ty.rs`, `doc/glossary.md` (if
  it names the type), any `legacy/` use only if it shares the type (it does not; leave legacy
  alone). Rename `BaseType::Udf` to `BaseType::Udt` (Q66) and make the doc comments on
  `AxisPattern`, `Rank` and `Display` use `_`/`_:_` only (Q65). Add tests: `Display` of an
  unnamed bounded segment (`Rank::Var { name: None, min: 2 }`, shown as `_>2:_`), and
  `shape_knowledge` of a constant-rank segment (`5:shp` gives AKD, never AKS). Done when those
  tests pass and no `Udf` remains in `common/`.
- [x] F4: Rank bounds (Q68). Files: `imp_lang/src/common/ty.rs`, `TODO.md` (remove the
  `min_rank` entry). Document `Rank::Var.min` as the minimum number of axes (k+1 for `d>k`, 0
  for no bound). `min_rank` adds `min` for a variable-rank segment. `Display` prints
  `d>{min-1}:shp` when `min > 0`, and `d:shp` when `min == 0`. Fix `rank_and_shape_queries`
  and `display_unnamed_bounded_segment` for the new meaning. Done when unit tests check:
  `i32[d>0:shp]` has `min_rank` 1, `is_scalar` `Some(false)`, and `shape_knowledge` `AUDGN(1)`;
  `i32[5,n,d>1:shp,_,2:_]` has `min_rank` 7; `Display` round-trips `_>0:_` and `d>2:shp`;
  an unbounded `d:shp` still has `min_rank` 0.
- [x] S5: AST and its `show`. Files: `imp_lang/src/ast.rs`, `ast/show.rs`. Done when a unit
  test builds a small AST by hand (a tuple result, an annotated lhs, a comprehension, a fold)
  and checks its `show` text.
- [x] F5: Fixes from the S5 check. Files: `imp_lang/src/ast.rs`, `imp_lang/src/ast/show.rs`.
  `///` docs on `Fundef::ret`, `Block::ret` and `Assign::lhs` say "at least one" (Q70), and
  `impl Repr for Program`'s `validate` asserts it for every fundef, block and assignment
  (panicking with the rule, like any validator). Reword the `constant` doc so it no longer
  claims every constant lexes back as itself (Q69). Add an `F32` row to
  `show_constants_with_suffix`. Done when unit tests check that `validate` passes on the
  `show_sample` program and panics (`#[should_panic]`) on an empty `Fundef::ret`, an empty
  `Block::ret` and an empty `Assign::lhs`.
- [x] S6: Lexer and parser for the existing syntax. Files: `imp_lang/src/parse.rs`,
  `scp/{lexer,operator,parser}.rs` (copied from legacy, then changed), `lib.rs` (`SCP` in
  `compile_next`). Done when `-b SCP --next` prints `example/src/simple.imp` and
  `stdlib/src/stdlib.imp`, a unit test round-trips a snippet per construct through
  `run_to(.., SCP)`, and a syntax error renders with a span. The parser stores `d>k:shp` as
  `Rank::Var { min: k + 1 }` and rejects `>=` in a type pattern with a diagnostic (Q68); unit
  tests check both, and that `_>0:_` and `d>2:shp` parse and `Display` back unchanged (F4 check).
- [x] F6: Fixes from the S6 check. Files: `imp_lang/src/parse/parser.rs`, `scp/lexer.rs`,
  `imp_lang/src/parse.rs` (tests, Limitations in the header). A parenthesised expression's span
  covers its parentheses, so operators and selections built on it start at the `(`. The lexer
  reads a whole word before deciding whether it is a keyword, so `iffy`, `fnord`, `fold_sum`
  and a UDT `boolean` are names. An integer literal too large for its type becomes an error
  token and a diagnostic, not a panic. Remove both from the Limitations list. Done when unit
  tests check: the spans of `(a + b) * c` and `(x)[0]` start at `(`; `iffy`, `fold_sum` and
  `boolean` lex as identifiers while `if`, `fold` and `bool` stay keywords; `99999999999i32`
  gives a diagnostic with its span; and both `.imp` files still round-trip.
- [x] F7: Negative literals (Q73). Files: `imp_lang/src/parse/parser.rs`, `scp/lexer.rs` (only if
  the literal's magnitude must be kept until the sign is known), `imp_lang/src/parse.rs` (tests).
  In prefix position, `-` followed directly by a numeric literal parses as one negative
  `Const`, whose range check includes the sign, so `-2147483648i32` and `-9223372036854775808i64`
  are accepted and `2147483648i32` alone is still an error. `x - 1i32` stays a binary
  subtraction with a positive literal, and `-x` stays a negation call. Unsigned literals
  (`usize`, `u32`, ...) with a `-` stay a negation call. Also add a round-trip snippet using the
  UDT `boolean` as a parameter and return type. Done when unit tests check: `-2147483648i32`
  and `-5i32` parse to negative constants; `x - 1i32` and `x - -1i32` give a subtraction (the
  second with constant `-1`); `-x` is a negation; and the `boolean` snippet round-trips.
- [x] F8: Negating an unsigned literal is a parse error (Q73). Files: `imp_lang/src/parse/parser.rs`,
  `imp_lang/src/parse.rs` (header, tests). A prefix `-` whose next token is an unsigned literal
  (`usize`, `u32`, `u64`, so also a bare `-1`) gives a diagnostic spanning the `-` and the
  literal. Binary `x - 1u32` and `x - 1` stay subtractions. Update the header line that says
  `-1u32` stays a `neg` call, and the F7 test that expects it. Done when unit tests check:
  `-1u32` and `-1` are errors with that span; `x - 1u32`, `x - 1` and `-x` are unchanged.
- [x] S7: Parser: tuple and annotation syntax (Q49). Files: `scp/parser.rs`. Done when unit
  tests parse `-> (i32, i32[_])`, `(x, y)` results in a body and in both branches, `a, b = f(x);`,
  `i32 a, i32[_] b = f(x);`, `i32[_] y = x;`, a user-defined base type annotation, and `(x)`
  as grouping; and reject `(x, y)` in operand position.
- [x] F9: `let` syntax and one-pass tuples (Q74, Q75). Files: `imp_lang/src/parse/lexer.rs`
  (`let` keyword), `scp/parser.rs`, `imp_lang/src/parse.rs` (header, tests), `imp_lang/src/ast/show.rs`
  (prints `let`, `name: type`; tests), `stdlib/src/stdlib.imp` and `example/src/simple.imp`
  (every assignment gets `let`), `imp_lang/src/legacy/parse/{lexer,parser}.rs` (accept and skip an
  optional leading `let`, so `build.rs`'s legacy pipeline still reads the converted files until
  S21; no other legacy change), this doc (rewrite statement examples in the Design, Plan and test
  plan to the Q74 syntax; leave Reviews and Check reports as they are), and the examples in
  `tutorial/` and `doc/*.md` that show assignments. Parser: a block item is a statement iff it
  starts with `let`; `let` name (`:` type)? (`,` name (`:` type)?)* `=` expr `;`. Remove
  `at_assign` and the `parse_result` checkpoint: the `(` prefix parselet parses the first
  expression, then `,` makes a tuple and `)` a grouping, in one pass. A tuple stays an error as
  an operand, call argument or `let` right-hand side, with a message naming the tuple (the
  `(x, y) + 1` and `(x, y)[0]` cases give "a tuple can only be the result of a block" rather
  than "expected RBrace"). A tuple is accepted as the result of any block (Q75). Done when unit
  tests check: `let` with and without types, mixed (`let a: i32, b = g(x);`), a UDT annotation
  (`let y: myty[_] = x;`), a missing `let` (`y = x;`) gives a diagnostic at `y`, tuple results in
  a body, both branches and a comprehension body, `(x)` as grouping, the tuple-operand errors
  above with their spans, both `.imp` files round-trip through `SCP` and `show`, the legacy
  build still parses both `.imp` files (`scripts/test.sh` reaches the same `example` C errors as
  before), and a nested-parentheses program 30 levels deep parses in well under a second.
- [x] F10: Tuples as AST expressions; `let a, b = e;` as parser sugar (Q76, Q77; F9 check
  findings 2–5). Files: `imp_lang/src/ast.rs` (`ExprKind::{Tuple, Proj}`, `Block::ret: Box<Expr>`,
  `Fundef::ret: ValueType<Symbol>`, single-name `Assign` with `ty`; `validate` per the Plan),
  `imp_lang/src/ast/show.rs`, `imp_lang/src/phase.rs` (a `PhaseId` counter, as in
  `legacy/phase_id.rs`; legacy keeps its own), `imp_lang/src/parse/parser.rs`, `imp_lang/src/parse.rs` (header, tests), any other new-AST
  user the compiler finds (not `legacy/`), `doc/glossary.md` (the Tuple entry: a value built by
  `(x, y)` and taken apart by `t.0` or `let a, b = e;`, still flat and not an argument; and
  `let` in the shape-prelude examples, F9 finding 3), and this doc's examples only if they
  show the old AST. Parser: the `(` parselet yields `Tuple` or a grouping in one pass; postfix
  `.N` yields `Proj`; the tuple-operand parse errors of F9 are removed (now `TI`'s, S15);
  `let` with several names expands as in the Plan ("Parser"). The missing-`let` diagnostic
  also fires when a one-element result is followed by `,` or `:` (F9 finding 2). Tests: add
  `let`/`letter` rows to `keywords_are_whole_words` (finding 4); reword or delete
  `selection_result_is_not_an_annotation` (finding 5). Done when unit tests check: `(x, y)`
  as a result, as an operand (`(x, y) + 1` parses) and nested in a call; `t.0` and `f(x).1`;
  `let a, b = f(x);` and `let a: i32, b: i32[_] = f(x);` expand to the three `let`s with the
  annotations on the projections and fresh names `__parse1`, `__parse2` for two expansions, shown by
  `show` and re-parsed by `SCP`; `a, b = g(x);` and `y: i32 = x;` report "an assignment starts with `let`";
  `(x)` stays grouping; the 30-deep nesting test still passes; both `.imp` files round-trip.
- [x] F11: F10 check findings 3–5. Files: `imp_lang/src/parse/parser.rs`, `imp_lang/src/parse.rs`
  (header edge cases, tests), `imp_lang/src/ast.rs` (header). (3) A tuple index whose source
  text has a leading zero (`x.01`) is a parse error, as in Rust; `x.0` stays valid. (4) When a
  block's result is followed by `,` (`{ a, b }`), the "an assignment starts with `let`"
  diagnostic adds a hint that a tuple result needs parentheses, `(a, b)`. (5) The `ast.rs`
  header says `validate` checks a tuple's and a tuple return type's length. Done when unit
  tests check `x.01` is rejected with its span, `x.0` and `x.10` parse, and `{ a, b }` gives the
  message with the hint.
- [x] S8: `CTP` and `ATP` on the AST. Files: `imp_lang/src/tp.rs`, `tp/validate_tp.rs`,
  `tp/analyse_tp.rs` (ported; `ShapeFacts` dropped; errors as diagnostics), `lib.rs`. Done
  when the two `CTP` examples of its header are rejected with spans, `-b ATP --next` shows the
  prelude of `fn f(i32[n] v, i32 x)` as `let n = @selVxA([0], @shapeA(v));`, and both `.imp` files
  pass `ATP`.
- [x] F12: S8 check findings 1–4 (Q79, Q80). Files: `imp_lang/src/ast.rs` (`Fundef::ret_span`,
  the span of the type after `->`), `imp_lang/src/parse/parser.rs` (sets it), any test helper that
  builds a `Fundef`, `imp_lang/src/tp/validate_tp.rs` (Q79 diagnostic at the parameter; parameter
  names no longer count as bound pattern variables; the unconstrained-return-rank error at
  `ret_span`), `imp_lang/src/tp.rs` (header edge cases, tests). Done when unit tests check:
  `fn f(i32[a, n] a)` and `fn f(i32[d:s] d)` are rejected by `CTP` with the Q79 message at the
  parameter; `fn f(i32[n] a, i32[n] b)` is still accepted; the `bar` header example's
  return-rank error is reported at the return type's span; `ret_span` covers `(i32, i32[_])` for
  a tuple return type.
- [x] F13: F12 check findings 1–2 (Q79). Files: `imp_lang/src/tp/validate_tp.rs` (the Q79 name
  check also on the return type, reported at `ret_span`; "Establishes" covers both),
  `imp_lang/src/tp/analyse_tp.rs` (header: "Requires: no pattern variable is named like a
  parameter (`CTP`, Q79)"), `imp_lang/src/tp.rs` (tests). Done when unit tests check that
  `fn f(i32[n] x) -> i32[x] { x }` and `fn f(i32[d:s] x) -> i32[d:x] { x }` are rejected by
  `CTP` with the Q79 message at the return type's span, and that `fn f(i32[n] x) -> i32[n] { x }`
  is still accepted.
- [x] F14: F13 check findings 2–5 (Q81). Files: `imp_lang/src/tp/validate_tp.rs`,
  `imp_lang/src/tp.rs` (tests). (2) The return-type error gets its own messages, one per misuse:
  "parameter `x` is used as an extent but is not a scalar", "parameter `x` is used as a shape
  but is not a vector", "parameter `x` cannot be a segment's rank"; the parameter-side Q79
  message stays. (3) A rank-1 parameter is one whose type is exactly one extent axis or exactly
  one segment with `Rank::Const(1)` (`usize[1:s] sv`). (4) The header's Limitations say that a
  shape vector's length is not checked against the segment's rank (`fn f(usize[2] sv, i32[3:q]
  a) -> i32[3:sv]` is accepted; that belongs to type checking). Done when unit tests check: each
  of the three messages at `ret_span`, `fn f(usize n, i32[d:s] a) -> i32[n:s]` alone giving the
  rank message, `fn f(usize[1:s] sv, i32[1:q] a) -> i32[1:sv]` accepted, and a tuple return
  where one element misuses a name and the other uses it validly gives one diagnostic.
- [x] F15: `usize` dependent extents (Q82). Files: `imp_lang/src/tp/validate_tp.rs` (a return-type
  extent or segment shape named by a parameter requires that parameter's base type to be
  `usize`, with its own message, e.g. "parameter `n` is used as an extent but is not `usize`";
  header: drop "element types are not checked", add the rule), `imp_lang/src/tp.rs` (tests).
  Done when unit tests check: `fn f(f32 n) -> i32[n]` and `fn f(i32[o] sv, i32[o:s] a) -> i32[o:sv]`
  are rejected at `ret_span` with the new message; `fn f(usize n) -> usize[n]` and
  `fn f(usize[o] sv, i32[o:s] a) -> i32[o:sv]` are still accepted; both `.imp` files pass `ATP`.
- [x] S9: IR types and `show`. Files: `imp_lang/src/ir.rs`, `ir/{inv,program,vars,fundef_mut,show}.rs`.
  Done when a unit test builds a small `IR<Untyped>` by hand (with a comprehension, a call, a
  tuple and an annotation), runs `each_fundef_mut`, and checks the `show` text.
- [x] F16: S9 check findings 1, 3, 4, 5, 7 (Q83). Files: `imp_lang/src/ir/show.rs`,
  `imp_lang/src/ir/vars.rs`. (1) `show` never panics on a malformed IR (Q63): an out-of-range
  `VarId`, `FundefId` or `FamilyId` prints as a placeholder (`?v12`, `?fundef7`, `?family3`), and
  in debug builds a `VarId` owned by another fundef prints with a marker. (3) The `sample()`
  fixture's `add` family gets a real UDF, so the fixture is valid IR for S12. (4) The fundef
  header prints `pattern_vars` as the map (`n=n#2`). (5) Parameters and comprehension index
  variables print their `VarInfo::ty` once known (`Typed`), as `Let` lhs already do. (7)
  `Index<VarId> for Vars` checks `v.owner()` against `self.owner` with `debug_assert_eq!`. Done
  when unit tests check: a fixture with a stray `VarId`, a bad `FundefId` and a bad `FamilyId`
  shows with placeholders and does not panic; the header shows `n=n#2`; a `Typed` fixture shows
  parameter and index-variable types; indexing `Vars` with another fundef's `VarId` panics in
  debug (`#[should_panic]`); the updated `sample()` still matches its expected text.
- [x] F17: F16 check findings 2–4 (Q84). Files: `imp_lang/src/ir/show.rs` (tests),
  `imp_lang/src/ir/vars.rs`. (2) In `sample()`, `sum@1`'s comprehension gets a well-typed lower
  bound: a `usize` vector (`[0]`) instead of `0i32`, so the fixture stays valid for later typed
  checks. (3) A `#[should_panic]` test for the owner assert in `IndexMut`. (4) A comment on each
  `#[cfg(debug_assertions)]` around the owner assert, saying `VarId::owner()` exists only in
  debug builds. Done when the updated `sample()` matches its expected text and the new test
  passes in debug.
- [x] S10: `Visit`, `VisitMut` and their walks. Files: `ir/visit.rs`, `ir/visit_mut.rs`,
  `ir/clone.rs` (`defs`). Done when tests show: a counting `Visit` sees every `VarId` field of
  a fixture exactly once, as a use or def per the Design's list; `rewrite_stmt` inserts and
  deletes statements; `defs` maps each `Let` lhs to its rhs.
- [x] F18: S10 check findings 1–3 and 5 (Q85). Files: `imp_lang/src/ir/clone.rs`,
  `imp_lang/src/ir/visit.rs`, `imp_lang/src/ir/visit_mut.rs`. (1) A test with a local fixture
  (not `sample()`, so the S9 show text is unchanged) that has a `Let` inside a `Cond` branch
  and inside a fold's selection body, asserting `defs` finds both. (2) `defs_in_expr` matches
  `Call` and `Proj` with all fields written out, no `..` (Q10). (3) The `visit.rs` header
  states the full walk order of Q85, including the fold. (5) Rename `VisitMut::visit_def` to
  `visit_def_mut`, for symmetry with `visit_use_mut`, and update its callers. Done when the
  new test passes and fails if the `Cond` or `Fold` arm of `defs_in_expr` is removed.
- [x] S11: `Rebuild` and `clone_block_fresh`. Files: `ir/rebuild.rs`, `ir/clone.rs`. Done when
  tests show: an identity `Rebuild<Typed, Typed>` returns a program with the same `show` text; `clone_block_fresh`
  gives fresh ids for every def, renames uses consistently, maps `VarId`s inside types, and
  leaves uses of outer variables alone.
- [x] F19: S11 check findings 1, 3 and 4 (Q86). Files: `imp_lang/src/ir/clone.rs`,
  `imp_lang/src/ir/rebuild.rs` (tests). (3) `clone_block_fresh` takes a starting map `outer:
  VarMap<Option<VarId>>` from outer source ids to destination ids, as in the Design's
  "Copying code"; uses and `VarId`s inside types of outer variables in `outer` are renamed,
  others are left alone; the returned map includes `outer`. Update existing callers and tests
  (pass an empty map). (1) The identity-rebuild test also compares against text not produced
  by the default walk: an identity `Rebuild<Untyped, Untyped>` of `sample()` must give
  `show(sample())`. (4) A test runs `clone_block_fresh` on the local fixture with `Let`s in a
  `Cond` branch and a fold body. Done when tests show: an inlining-style copy with `outer`
  mapping a parameter renames its uses and a fresh variable's type that mentions it; the
  `Untyped` identity rebuild matches `show(sample())`; the nested `Let`s get fresh ids.
- [x] F20: F19 check findings 1–2. Files: `imp_lang/src/ir/clone.rs`. (1) The `//!` header and
  the `clone_block_fresh` doc say only parameters (including parameter pattern variables)
  belong in `outer`; prelude-defined pattern variables are copied as defs (Design, "Copying
  code"). Add `debug_assert!` in the def handler that the def is not already mapped, so an
  `outer` key that is also a def of `src` panics in debug, with a `#[should_panic]` test.
  (2) Reword the test comment "Into a fresh fundef's `Vars`, as inlining would" to say `v` is
  deliberately not in `outer`. Done when the new test passes in debug and all others still
  pass.
- [x] S12: IR validator. Files: `ir/validate.rs`, `impl Repr` for both IR invariants. Done when
  one test per rule feeds a broken fixture and gets a panic naming the rule (`#[should_panic]`),
  and the S9 fixture passes, and a test checks that a validator failure at a breakpoint makes
  the CLI exit 1 with the failure on stderr (Q64; F2 check, finding 2). Before that, fix the
  S9 fixture: `sample()`'s `sum@1` comprehension body returns `x`; make it select an element
  with `@selVxA(iv, x)` and update the expected show text (F17 check, finding 1).
- [x] F21: S12 check findings 1, 2 and 4 (Q87). Files: `imp_lang/src/ir/validate.rs`. (1) The
  rule "pattern variable defined" checks scope, not a fundef-wide map: each `pattern_vars`
  entry must be a parameter or defined by a top-level `Let` of the body, in scope at the end
  of the body's top level. A `#[should_panic]` test moves `n`'s definition into the
  comprehension body. (2) For `Untyped`, when `CallTarget::resolved` is `Some`, check that the
  family and fundef exist (and a `Udf` is a member of its family), without the argument
  count, so a bad id written by `TI` is reported after `TI`. A `#[should_panic]` test per
  case. (4) A `#[should_panic]` test for a `Typed` fold whose `fun.args` has the wrong length.
  Done when the new tests pass and `sample()` still validates.
- [x] F22: F21 check findings 1 and 3. Files: `imp_lang/src/ir/validate.rs` (tests). (1) A
  positive test: a fundef whose `pattern_vars` maps a name to a parameter (`fn f(usize n)`,
  `pattern_vars` `n` → `params[0].var`) validates. (3) The fold tests find the fold by
  searching for the first `Expr::Fold`, not by statement position. Done when the new test
  passes and the fold tests still panic with their rules.
- [x] S13: `LOWER`. Files: `imp_lang/src/lower.rs`, `lib.rs`. Done when `-b LOWER --next`
  works on both `.imp` files with validation on, and unit tests check: flattening and naming
  (header example), copies bind without a statement, scoping in nested blocks and
  comprehensions, `pattern_vars` and parameter types resolved to `VarId`s, unknown signature
  names become `_`, tuple lowering, the annotation rows of the test plan, `debug_print` kept or
  dropped by the flag, unbound names reported. Also an end-to-end test that runs the binary at
  `-b LOWER --next` on a malformed result and expects exit 1 with the failure on stderr (S12
  check, finding 5).
- [x] F23: S13 check findings 1–3 (Q89). Files: `imp_lang/src/lower.rs`, and the Plan's `LOWER`
  header text. (1) `LOWER` reports a duplicate parameter name (`fn f(i32 x, i32 x)`) as a
  diagnostic at the second parameter. (2) In a body annotation, a name counts as a pattern
  variable only when it resolves to that pattern variable (`pattern_vars.get(name) ==
  find(name)`); otherwise a local gets "extents must be constants or wildcards", as the
  Design's Annotations section says (`let m = n; let z: i32[m] = a;`). (3) The header example
  (and the Plan's header text) uses `_3` to match the test `flattens_and_names_nested_expressions`.
  Done when a test for each of (1) and (2) passes and the header matches the test.
- [x] F24: F23 check findings 1–2. Files: `imp_lang/src/lower.rs`. (1)
  `duplicate_parameters_are_reported` also asserts the diagnostic's span: it starts at the
  second `x` parameter, not the first or the fundef. (2) The header's annotation edge-case
  bullet says how the two messages are told apart: a name counts as a pattern variable only
  while it still resolves to that pattern variable, so a shadowing local or a copy gets the
  "local" message. Done when the test asserts the span and passes.
- [x] S14: Typing and dispatch rules. Files: `imp_lang/src/tc.rs`, `tc/rules.rs`,
  `tc/signatures.rs`. Done when unit tests cover `type_of` for every expression kind
  (including `[]`), `bind` (including `sel` and `take` from `simple.imp`, and a rank variable
  used as an extent), `can_match`/`surely_matches`, `resolve` (the dispatch rows of the test
  plan), the Q25 substitution, `join` (including `i32[5]` ⊔ `i32[n]` = `i32[_]`, identical
  segment patterns, and a segment against a fixed rank), and `satisfies` (the annotation rows).
- [x] F25: S14 check findings 1, 3, 4 and deviation (5) (Q90). Files: `imp_lang/src/tc/rules.rs`.
  (1) `proven_equal` counts two occurrences of one variable as proven equal by origin only
  when both bindings are the same kind (extent and extent, rank and rank, shape and shape);
  mixed kinds are not proven. (4) A regression test: `fn foo(i32[n] a, i32[n:s] b)` called as
  `foo(x, x)` with `x: i32[_]` is not surely matched, so `resolve` gives no static `Udf`.
  (3) `substitute_type` expands a segment whose rank becomes `Const(k)` and whose shape stays
  unknown into `k` `_` axes (`i32[_,_,7]`, not `i32[2:_,7]`); update the `take` test.
  (Q90 (5)) `tensor_type`, and `type_of` for a comprehension, take an optional def lookup
  (`Option<&VarMap<Option<&Expr>>>` or a closure, as fits); when the upper bound is defined by
  an `Array`, its elements' values give the leading axes, as legacy's `extract_ub_axes` did.
  Without a lookup the result stays `[_]`. Done when the regression test passes,
  `{ .. | iv < [n] }` types as `[n]` with a lookup and `[_]` without, and the `take` test shows
  the expanded form.
- [x] S15: `VO`, `SO`, `TI` on the IR. Files: `tc/{validate_overloads,sort_overloads,type_infer}.rs`
  (VO, SO ported), `lib.rs`. Done when `-b TI --next` on `stdlib.imp` shows every variable
  `Known` and every call resolved, `simple.imp` gives exactly the Q53 diagnostic (in `we_could_statically_figure_this_error_out`), the ported SO
  test passes, and unit tests cover the annotation rows,
  tuple conditionals, the tuple-misuse rows of the test plan (Q76), a tuple-valued comprehension or fold body
  reported as not supported yet (Q75), a missing family, and one diagnostic only for an
  error that propagates. Annotated types get the same normal form as substituted ones (a
  `Segment { Const(k), shp: None }` becomes `k` `_` axes), normalised once where they enter
  the IR or in the type constructor, so `join` and `satisfies` never compare two spellings of
  one type (F25 check, finding 3).
- [x] F26: S15 check findings 1, 5, 6 and Q91. Files: `imp_lang/src/tc/type_infer.rs`,
  `imp_lang/src/tc/rules.rs`. (1) A fold checks its bounds (`tensor_type`) before reading the
  body's type, so a tuple `ub` is reported; after each fundef, `debug_assert!` that no `Error`
  type remains when no diagnostic was pushed; add the case to `tuple_misuse_is_reported`.
  (Q91 A) Fold result vs accumulator: error "the fold function changes the accumulator's
  type" when provably different (base type, rank, known extent); widen to the `join` and
  re-resolve until stable when only less precise. Tests: the `foo(i32[5], i32) -> i32[6]`
  counterexample is an error; a result of `i32[_]` widens the accumulator and the fold goes
  through the wrapper. (Q91 B) The body's type is checked against the declared return type
  with `satisfies`, per tuple element; test `fn f(i32 x) -> bool { x }` and a tuple case.
  (Q91 C6) Definitions are recorded in a `VarMap` in `visit_stmt_mut` as each `Let` is
  passed; no body clone. (5) `fold_fills_the_placeholders` asserts the resolved callee and
  the fold's type; new tests: an annotation on a tuple variable gives the "value is a tuple"
  message; an annotation on a variable whose typing failed gives no second diagnostic.
  (6) A `Cond` checks its condition before returning on an `Error` branch. Done when all new
  tests pass, `stdlib.imp` still types fully, and `simple.imp` still gives exactly the Q53
  diagnostic.
- [x] F27: F26 check findings 1–2 (Q93). Files: `imp_lang/src/tc/type_infer.rs`,
  `imp_lang/src/tc/rules.rs`, and `ir/program.rs` plus `lower.rs` if the IR fundef needs a
  return-type span. (A) A fold's element type is checked against the accumulator type like
  the function result: an error when it provably differs, widening to the `join` when it is
  only less precise. Change `fold_function_must_keep_the_accumulator_type` and
  `a_less_precise_fold_result_widens_the_accumulator` so their elements have the accumulator's
  type; add a test that `fold(0i32, add, { [x, x] | iv < [3] })` (an `i32[2]` element, `i32`
  accumulator) is an error. (B) A return-type mismatch is reported at the declared return
  type's span; tests check the span for `fn g(i32 x) -> bool { x }`. Done when the tests pass,
  `stdlib.imp` still types fully, and `simple.imp` still gives exactly the Q53 diagnostic.
- [x] S16: `DR`. Files: `tc/resolve_dispatch.rs`, `lib.rs`. Done when `-b DR --next` works on
  `stdlib.imp` with validation on, and a test checks that annotations are gone and callees
  are `Udf`/`Wrapper` as `TI` resolved them.
- [x] S17: `CF` and `DCR`. Files: `imp_lang/src/opt.rs`, `opt/{constant_fold,dead_code_removal}.rs`,
  `lib.rs`. Done when unit tests cover the `CF`/`DCR` rows of the test plan, `shouldbefolded`
  folds to `9u32`, and pattern-variable definitions survive `DCR`.
- [x] F28: S17 check findings 1–3. Files: `imp_lang/src/opt/constant_fold.rs`,
  `opt/dead_code_removal.rs`, `TODO.md`. (1) `CF` folds `u32` arithmetic with
  `wrapping_add`/`wrapping_sub`/`wrapping_mul`, matching C `uint32_t`, so it never panics on user
  code; update the header's Limitations and remove the TODO.md entry "`CF` folds only `u32`
  arithmetic, and can overflow in the compiler" (keep a note that only `u32` is folded if that
  is still true). Tests: `@subSxS(2u32, 3u32)` folds to `4294967295u32`, and an overflowing
  `@mulSxS` folds without panicking. (2) A `DCR` test for `let a, b = f(y); a` with `f`
  returning a pair: the call `Let` and the `.0` projection are kept, the `.1` projection is
  removed. (3) `pattern_variable_definitions_survive` matches `n: usize = @selVxA(` rather than
  LOWER's temporary names. Done when the tests pass.
- [x] S18: `c_names` and `dispatch_plan`. Files: `imp_lang/src/cg.rs`, `cg/{names,dispatch_plan}.rs`.
  Done when unit tests check names for overloaded families (deterministic across two runs) and
  plans for `foo(i32[5])`/`foo(i32[n])`/`foo(i32[_:_])`, `foo(i32[n] a, i32[n] b)`,
  `foo(i32[d:shp, 3])` (an axis counted from the back), and `sel`/`take` from `simple.imp`.
- [x] F29: S18 check findings 1–7 (Q97, Q98). Files: `cg/dispatch_plan.rs`, `cg/names.rs`,
  `tp/validate_tp.rs`, `tp.rs`. (1) The from-the-back guard is `RankGe(arg, front + back)`; an
  eval test shows a scalar `a` is rejected for `fn f(i32[n, d:s, n:t] a)` without reading an
  axis. (2) CTP rejects patterns whose middle cannot be placed (Q97), with a test for
  `fn f(i32[d:s, n, n:t] a)`; `dispatch_plan` replaces the Limitation with an `unreachable!`
  naming CTP and fixes its header. (3) `c_names` makes names unique as Q98 says; tests for each
  clash in Q98 (`n_5` vs `n, 5`, `d1` vs `d>9:s`, a UDF `tuple` vs a tuple struct, `IMP_f__void`).
  (4) The plan row `foo(i32[_:_])` is tested as written, and so is the real
  `take(usize[o] sv, i32[o:oshp,i:ishp] arr)`. (5) `names_are_deterministic` says it compares
  two runs in one process. Done when the tests pass and `stdlib.imp` still runs to `DCR` with
  `--validate`.
- [x] F30: F29 check findings 2–5. Files: `tp/validate_tp.rs`, `tp.rs`. (2) The header states
  that the Q97 error is suppressed for the whole function when it already has the "unconstrained
  rank captures" error. (3) A parameterized CTP test also rejects `i32[d:s, d:t]` and
  `i32[d>0:s, d:t]`, and the header's Edge cases name that shape. (4) Limitations lists that the
  capture count runs left to right within a parameter too, so `i32[d:s, n:t, n]` is rejected
  although placing from the back would handle it. (5) Wrap validate_tp.rs:58 to 100 characters.
  Done when the tests pass.
- [x] S19: `CGH` and `CGC`. Files: `cg/{codegen_h,codegen_c}.rs`, `lib.rs`. Done when
  `-b CGC --next` prints C for `stdlib.imp` without a compiler panic, and a unit test checks that a dispatch wrapper is emitted only for a family reached through `Wrapper`
  and calls `abort()` on no match.
- [x] F31: S19 check findings 2–5 (Q99). Files: `cg/codegen_c.rs`, `cg/codegen_h.rs`, `lib.rs` if
  CGC must return diagnostics. (2) An array literal or comprehension element that is not surely
  a scalar gets a user-facing "not yet supported" diagnostic at the element's span, not invalid
  C and not a panic; test with `fn nest(i32 x) -> i32[2,2] { [[x,x],[x,x]] }`. (3) A test that a
  fold function called through `Callee::Wrapper` gets its wrapper emitted, if some program `TI`
  accepts reaches that; otherwise say so in the Implementation log and leave the override
  documented. (4) A source variable named `_` maps to a C name that does not start with `__`.
  (5) Zero-parameter prototypes and definitions are written `(void)`. Done when the tests pass
  and the C for `stdlib.imp` still compiles with `gcc -std=c11 -Wall -c`.
- [x] S20: `ImpError` and `CGRS`. Files: `imp_core/src/lib.rs`, `cg/codegen_ffi.rs`, `lib.rs`.
  Done when unit tests check the generated text for a one-UDF family, a multi-UDF family, a
  scalar/array argument position, and a tuple result (`Result<(ImpArray<i32>, i32), ImpError>`,
  with its `#[repr(C)]` struct and `extern "C"` declaration).
- [x] F32: S20 check findings 1, 3–5 (Q101). Files: `cg/codegen_ffi.rs`. (1) A wrapper emits
  `let shp<i> = arg<i>.shape();` only when some test of its plan reads that shape, so the
  generated Rust gives no unused-variable warning. (3) The header says UDFs are declared in
  `FundefId` order but tested in `dispatch_plan` (SO) order. (4) The header's Edge cases list the
  host-visible behaviour: a single-UDF family also dispatches and can return `Err`, parameters
  are `arg<i>`, a plan with no tests gives `if true`. (5) Tests for a family whose only UDF is
  `fn g(i32[_:_] a)` and for a zero-parameter family: no unused `shp` binding. Done when the tests
  pass.
- [x] S21: Switch to the new pipeline. Files: `lib.rs` (`compile` = new pipeline, `--next`
  removed), `main.rs`, `phase.rs` (remove `FLT`, `SSA`, `RNF`), `example/{build.rs,src/main.rs}`,
  `stdlib/{build.rs,src/lib.rs}` (use `write_output`, pass `--debug-print` when `PROFILE` is
  `debug` (Q16), handle `Result`), `scripts/run.sh` (drop `--next`), `imp_lang/Cargo.toml` (drop `id-arena`, `typed-arena`,
  `interner`), delete `imp_lang/src/legacy/`. Done when `cargo check -p imp_lang -p imp_core` passes and the
  `imp_lang` unit tests pass. `example` and `stdlib` need not build or run (user, 2026-12-08).
- [x] F33: S21 check findings 1–4 (Q102, Q103). Files: `example/src/simple.imp`,
  `example/src/main.rs`, a `tc/` test module, `imp_lang/src/lib.rs`, `imp_lang/src/phase.rs`,
  `TODO.md`, plus any file whose dead code the narrowed `#[allow]`s reveal. (1) Move
  `we_could_statically_figure_this_error_out` from `simple.imp` into a `tc` unit test that
  asserts the Q53 diagnostic (Q103). (2) `main.rs` calls `overload_demo`, the name `CGRS` emits,
  and any other call that no longer matches the generated Rust. (3) Remove the
  `#[allow(dead_code, unused_imports)]` attributes on `common` and `ir` in `lib.rs` (or narrow
  them with a current reason) and delete the dead code that shows up. (4) Delete
  `PhaseId::next_s`. (5) TODO.md: reword or close "`example/` does not build (dispatch
  wrappers)". Done when `cargo run -p example` runs, `scripts/test.sh` passes, and
  `cargo check` gives no warnings.
- [x] F34: Rank-generic comprehension loops (Q105). Files: `cg/codegen_c.rs`, `example/src/main.rs`,
  `TODO.md`. When a comprehension's index vector length is not statically known, `CGC` emits one
  flat loop over the product of the bound's elements and computes `iv` from the flat counter
  (row-major div/mod); a statically known length keeps the current per-axis nest. Unit tests: the
  generated C for `{ arr[iv] | iv < shp }` with `i32[d:shp] arr` has the flat loop; a statically
  rank-1 comprehension is unchanged. Re-enable the two `sum2d` asserts in `main.rs` (both 21) and
  close the TODO.md "one loop per axis" item. Done when `cargo run -p example` runs with those
  asserts, `cargo test -p stdlib` passes, and `scripts/test.sh` passes.
- [x] F35: F34 check findings 1–4 (Q106, Q107). Files: `cg/codegen_c.rs`, `example/src/main.rs`
  or `stdlib/src/lib.rs` for the end-to-end assert, `doc/glossary.md` only if its wording needs
  sharpening. (1) Each axis's iteration extent is clamped to 0 when `lb > ub`, in the flat and
  the static path, so a fold over an empty-by-inversion range returns its neutral and nothing is
  written out of bounds; the header's Edge cases list it. (2) Q106: a comprehension's result has
  shape `ub`, zero-filled, with the element for `iv` at position `iv`, in both paths. (3) Q107:
  the Limitations line. (4) Unit tests on the generated C for: `lb > ub` (clamped), `iv < []`,
  a zero extent, and a comprehension with `lb` (shape `ub`, write at `iv`). One more end-to-end
  assert that runs: a rank-3 `sum`, or a comprehension with a lower bound checking its shape
  and leading zeros. Done when the tests pass and `scripts/test.sh` passes. (Q108: the static path needs no explicit clamp.)
- [x] F36: F35 check findings 1–2 (Q109). Files: `tc/rules.rs` and/or `tc/type_infer.rs`,
  `cg/codegen_c.rs`, `TODO.md`. (1) Q109: `TI` reports an error when a comprehension's or fold's
  `lb` and `ub` lengths provably differ (test: `usize[2]` vs `usize[3]`); when they are not
  statically known equal, `CGC` emits a run-time `lb.len == ub.len` check that prints the
  function name and both lengths to `stderr` and aborts (test on the generated C, and a run of
  the generated C with mismatched lengths). (2) A comprehension whose index vector has static
  length 0 (`{ 7 | iv < [] }`) evaluates the body once and assigns it as a scalar (or the body's
  array), matching `TI`'s type; test that the C compiles and returns 7. (3) TODO.md: the empty
  index vector's `size_t iv__data[0] = { };` is a GNU/C23 extension. Header Edge cases updated.
  Done when the tests pass and `scripts/test.sh` passes.
- [x] F37: F36 check finding 1. Files: `tc/rules.rs` (`bounds`), its tests. A comprehension's or
  fold's `lb` and `ub` must be rank-1 vectors: `bounds` reports an error when a bound's rank
  provably differs from 1 (a scalar `usize lb`, a matrix `usize[2,2] lb`), and the doc comment
  says so. Tests for both. Done when the tests pass and `stdlib.imp` still compiles.
- [x] F38: F37 check findings 1–2 (Q109 by analogy). Files: `cg/codegen_c.rs`,
  `tc/type_infer.rs` (header). (1) When a comprehension's or fold's bound does not have a rank
  statically known to be 1 (`usize[_:_]`, `usize[d:s]`), `CGC` emits a `dim == 1` check before
  the loop that prints the function name and the bound's rank to `stderr` and aborts, like the
  Q109 length check; header Edge cases updated. Test on the generated C, and a `run_c` test with
  a rank-2 `ub` that expects the abort. (2) The `type_infer.rs` header says a bound whose rank
  provably differs from 1 is a `TI` error, and an unknown rank is checked at run time by `CGC`.
  Done when the tests pass and `scripts/test.sh` passes apart from the known `example` package
  failure.
- [x] S22: Documentation. Files: `doc/architecture.md` (rewritten for AST/IR/driver),
  `doc/conventions.md` (traits, `phase_log!`, test helper), `doc/overloading.md` and
  `doc/glossary.md` (family rule with tuples), `CLAUDE.md` layout, `scripts/phases.sh` if it
  lists `pre/`, `TODO.md` (close: nondeterminism, spans/errors, `DCR` comprehension, `SSA`
  renaming of pattern variables, `FLT` copies, naming, `TI::resolve_overload` stub, dispatch
  wrappers, AST refactor; add: end-to-end examples with asserted results, symbolic segment
  bindings (Q52)). Done when `scripts/phase-docs.sh` lists every phase with its new
  header and no doc mentions `Traverse`, `FLT`, `SSA` or `RNF` as current.
- [x] F39: S22 check findings 1–3, plus the agent configuration. Files: `TODO.md` (the
  "End-to-end examples" item keeps only the `sumlast`/ATP segment-binding part; `sum2d` was
  fixed by F34), `doc/design/_template.md` (`visit_*`/`rebuild_*` instead of `trav_*`),
  `scripts/fn-doc.sh` (usage example with a current method name), `doc/glossary.md` (drop
  *(proposed)* from **Phase driver**), `.claude/agents/{checker,implementer}.md` and
  `.claude/skills/{design,quick,refine}/SKILL.md` (no `Traverse`, `trav_*`, `Invariant`,
  `ast.rs`/`trav.rs` or `legacy/` as current; point at the new layout in CLAUDE.md and
  `doc/architecture.md`). Done when `grep -rn 'trav_\|Traverse\|Invariant\|trav\.rs\|legacy/'`
  over `.claude/`, `doc/` (except `doc/design/ast-refactor.md`) and `scripts/` finds nothing
  that describes current code, and `scripts/test.sh` passes.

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

### Plan review 2026-12-08

Verdict: revise

Findings (most important first):
1. [gap] Plan, Typing and dispatch, `bind`: "from the left until a variable-rank segment, then from the right" cannot split a pattern with two segments. CTP allows that when one segment's rank is bound by an earlier argument: `sel(usize[o] idx, i32[o:oshp,i:ishp] arr)` and `take(...)` in example/src/simple.imp. A variable can also be used as both a rank and an extent (`o`; `d` in `shape -> usize[d]`), and `Binding` has no rule for crossing between the two kinds. The same gap affects `dispatch_plan`, whose `Measure` "rank of a segment" is undefined when there are two segments. Suggested change: bind arguments in CTP's left-to-right order, split a segment using an already-bound rank, and convert a `Rank` binding used as an extent (and the reverse). Test `sel` and `take` in S14 and S18.
2. [inconsistency] Plan, `Binding::Rank(Option<usize>)` and `Shape(Option<Vec<Extent>>)`: these cannot hold "the caller's segment `d:shp`" (pattern-variable `VarId`s). As a result, Q25 substitution loses `d:shp`: `my_add_after_iota`'s `a + b` returns `*`. Q34's "same pattern variable after substitution" proof is also impossible for segments, ranks, and a repeated `shp` (the Design, "When a call is static"). Suggested change: let a binding be a caller `Rank<VarId>` or a caller segment.
3. [risk] S15, S16, S17 and S19 "Done when": the new rules make simple.imp contain user errors (`we_could_statically_figure_this_error_out`: four + five has no matching UDF), and the driver returns `Stop::Errors` before `-b TI` prints anything. So "`-b TI` types every variable of simple.imp" and "`-b DR`/`CGC` works on both .imp files" cannot be observed. Suggested change: name a fixture that has no errors (stdlib.imp, or simple.imp without that function), and add a separate check that the expected diagnostic appears.
4. [inconsistency] Test plan row "`a, b = f(1)` … `CF` removes the `Proj`s": the tuple comes from a `Call`, not a `Tuple`, so CF has nothing to fold without inlining. Suggested change: use `t = (x, y)` inside one fundef, for example a `Cond` that yields a tuple.
5. [inconsistency] Test plan row "`@shapeA` on a constant array, then `@selVxA` → `CF` folds": this contradicts "Faithful ports … CF on `u32` only". Today's CF folds only `u32` `add/sub/mul/div`. Suggested change: drop the row, or list it as a named exception in S17.
6. [gap] S22, scripts: `scripts/lib.sh::file_of_phase` finds a phase by `const PHASE: Phase = Phase::X` or by `breakpoint!(breakpoint, Phase::X, …)` in lib.rs. Both disappear, so `phases.sh` and `phase-docs.sh` break, and with them S22's own "Done when". `run.sh` also has no `--next` during the migration. Suggested change: update lib.sh to match `d.run*(Phase::X, …, mod::fn)` (in S3, or at the latest in S21), and give run.sh an option to pass `--next`.
7. [ambiguity] TI, Cond: "branches must have equal `ValueType`s after the join (else a diagnostic)". A join of two values with the same base always succeeds, so it is unclear when this is an error. The Design says the branches must have the "same ValueType". Suggested change: the Cond's type is the join, and it is an error only when the base types or the tuple arity differ.
8. [ambiguity] Join: "equal ranks → per axis" is undefined when either side contains a segment, for example `i32[d:shp]` ⊔ `i32[d:shp]` or `i32[d:shp]` ⊔ `i32[5]`. Suggested change: state the rule for segments (identical patterns stay as they are; otherwise the result is `*`, or a known rank and `.`).
9. [gap] TI annotation check: the plan does not name the function for "at least as precise as" (is it `surely_matches` against `Type<Never>`?), and S14 does not test it. Suggested change: name it in `tc/rules.rs` and add it to S14.
10. [gap] CGRS, tuple results: the plan does not say what `extern "C"` declaration and `#[repr(C)]` struct the Rust side declares for a tuple-returning UDF, while C tuples are `todo!()`. Suggested change: specify it, or let the S20 text test cover only the wrapper signature.
11. [nit] Phase headers: TI, DR, CF and DCR are rewritten but only get bullet notes. TI at least needs a drafted header with examples. The LOWER header should list the edge case that a parameter name in a return type (`zeros(usize n) -> usize[n]`) becomes `.`.
12. [nit] Q50's answer still says end-to-end tests go in `example/`. The Testing section moves them to a TODO "in S22", but S22's TODO.md list does not include that item.
13. [nit] `type_of` for an empty array literal `[]` (its base type, rank 1 with extent 0) is not specified, and no test covers it.

Questions for the user:
- Should a `Wrapper` call keep the caller's segment pattern variables in its type (finding 2), or is losing them acceptable until pattern-variable resolution?
- Is it acceptable that simple.imp no longer compiles past TI because of `we_could_statically_figure_this_error_out`? Should that function move to a negative test?

Reviewed: doc/design/ast-refactor.md (Plan, against the Design). Code checked: example/src/simple.imp, imp_lang/src/tp/validate_tp.rs, imp_lang/src/opt/constant_fold.rs, scripts/lib.sh.

Resolution (with the user):

1. Fixed: `bind` works left to right in CTP's order, splits a segment whose rank is already bound, and converts between rank and extent bindings. `dispatch_plan` positions follow the same rule. Tests for `sel` and `take` added to S14 and S18.
2. Not adopted (Q52, user): symbolic segment bindings are too complex for now. Recorded as a limitation in Typing and dispatch and in the `TI` header, with a TODO for pattern-variable resolution.
3. Fixed (Q53): `simple.imp` is unchanged and must give exactly that one diagnostic. The S15–S19 stage checks use `stdlib.imp`.
4. Fixed differently: the reviewer's `Cond` suggestion does not work either, because a `Cond` result is not a `Tuple` expression. Under Q49 no source program produces a `Proj` of a known `Tuple` before inlining exists, so the `CF` rule is tested on a hand-built IR fixture.
5. Fixed: the row is dropped, and `CF` stays a faithful port.
6. Fixed: S3 updates `scripts/lib.sh` and gives `scripts/run.sh` a `--next` option, which S21 removes.
7. Fixed: a `Cond`'s type is the join, and it is an error only when the base types or the tuple arity differ.
8. Fixed: the join rule now covers segments.
9. Fixed: `rules::satisfies`, tested in S14.
10. Fixed: the Rust side declares a `#[repr(C)]` struct and an `extern "C"` function for tuple results, and S20 tests them. Only the C side is `todo!()`.
11. Fixed: drafted a `TI` header, and added the parameter-name edge case to the `LOWER` header. `DR`, `CF` and `DCR` keep bullet notes, because the Design's sketches describe them fully.
12. Fixed: Q50 updated, and S22 adds the TODO.md item.
13. Fixed (Q54): `[]` is `usize[0]`.

Questions: (a) Q52, (b) Q53.

### Plan review 2026-12-08 (second, on the resolution of the first)

Verdict: revise (small; the resolution is sound, but two rules still leave decisions to the implementer)

Findings (most important first):
1. [gap] Plan, `bind` conversion (around line 1124): only `Rank(Some(k))` to extent and extent `Const(k)` to rank are defined. Nothing says what happens when an extent `Var(v)` or `Any` is read as a rank. simple.imp hits this: `a[iv]` in `add`, where `iv: usize[d]`, calls `sel(usize[n] idx, usize[n:shp] arr)`, so `n` is bound to `Extent(Var(d))` and then used as a rank. `sel(usize[o], i32[o:oshp,i:ishp])` hits it too when `idx` has a variable extent. In that case two segments of unknown rank remain, and the plan does not say what `bind` and `can_match` do with them. Suggested change: an extent that is not a constant, read as a rank, gives `Rank(None)`. When segments cannot be split, every remaining segment of that param gets `Rank(None)`/`Shape(None)`, and `can_match` only requires rank >= the number of fixed axes.
2. [ambiguity] Plan, `can_match` ("repeated variables not bound to two different constants") and the Q52 bullet ("fully determined"): the Q53 diagnostic depends on a repeated segment `shp` bound to `[4]` and `[5]` counting as a contradiction, but the wording only covers constants. Separately, "fully determined" can mean either that every extent is a constant, or only that the number of axes is known (with `Var` extents allowed, since `Shape` holds `Extent<VarId>`). Two implementers would type `add_demo`'s `four + five` differently. Suggested change: state that two known shapes contradict when their lengths differ or a pair of constant extents differs. Define "fully determined" as "the number of axes is known".
3. [nit] Test plan row and S15, Q53 ("exactly one diagnostic, at `four + five`"): `add_demo` also contains `four + five`, which is legal (`Wrapper`). Name the fundef `we_could_statically_figure_this_error_out` in the expected result.
4. [nit] Design, "When a call is static (Q34)": it still says "the same pattern variable after Q25 substitution" without the Q52 restriction to extent variables. Add a pointer to Q52 so the Design and the Plan agree.

The other resolutions are consistent with the Plan and adequately tested: finding 1's left-to-right order and the `sel`/`take` tests, Q54's `[]` as `usize[0]`, the join for segments, `satisfies`, the `lib.sh`/`run.sh` changes in S3/S21, and the Q52 TODO in S22.

Questions for the user:
- Should an extent bound to a caller's pattern variable (`n := d`), when used as a callee rank, stay symbolic, or is `Rank(None)` acceptable under Q52?

Reviewed: doc/design/ast-refactor.md (Plan Decisions, TI header, Test plan, S3/S14–S22, Plan review resolution, Q52–Q54), example/src/simple.imp.

Resolution:

1. Fixed as suggested: a `Var`/`Any` extent read as a rank is `Rank(None)`; unsplittable segments bind `Rank(None)`/`Shape(None)`, and `can_match` then requires only rank ≥ the fixed axes. Test row added (`a[iv]` against `sel`). The question follows from Q52: `Rank(None)`.
2. Fixed: contradiction between two known shapes is defined; "fully determined" now means the number of axes is known.
3. Fixed: the fundef is named in the test row and in S15.
4. Fixed: the Design's Q34 paragraph points to Q52.

## Implementation log

### S1
Files: `imp_lang/src/legacy.rs` (new: old `compile`, `legacy_phase_log!`, breakpoint macros),
`imp_lang/src/legacy/**` (moved; `crate::` paths became `crate::legacy::`, `phase_log!` became
`legacy_phase_log!`), `imp_lang/src/lib.rs` (`pub use legacy::compile`), `imp_lang/src/phase.rs`
(macro removed), `scripts/lib.sh`, `scripts/phases.sh`. Tests: 16 unit tests pass; `example`
fails with the same C errors as before (legacy `CGC` output order is nondeterministic, also at
HEAD, so line numbers vary between runs; `CGRS` output is identical to HEAD's).
Deviations: `scripts/lib.sh` (`file_of_phase`) and `scripts/phases.sh` also read `legacy.rs`
and resolve its modules under `legacy/`, because the phase list and the `RD`/`SCP` lookup read
only `lib.rs`. Without this, `scripts/phases.sh` failed and `phase-docs.sh` lost `SCP`. Not in
the step's file list; S3 edits `file_of_phase` again and S21 can drop the `legacy` entry.

### S2
Files: `imp_lang/Cargo.toml` (`indexmap`), `imp_lang/src/lib.rs` (`mod common; mod diag;`, with
`#[allow(dead_code)]` (plus `unused_imports` for the macro re-export) until S3 uses them), `imp_lang/src/common.rs`, `common/symbol.rs`,
`common/span.rs`, `common/index_vec.rs`, `imp_lang/src/diag.rs`, `TODO.md` (release-mode legacy
test build failure, pre-existing). Tests: 25 unit tests pass (16 legacy + 9 new: interning
within and across threads, `Span::to`, `IndexVec::push` ids, `VarMap` default/growth/`from_iter`,
`VarId` equality ignoring the owner, `render`); `example` fails with the same C errors as after S1.
Deviations: `VarId` is defined in `common/index_vec.rs` in this step (the plan does not name its
file), because `VarMap` is keyed by `VarId` and S2 tests `VarMap`. `VarId` does not implement
`Idx` (its debug owner has no value in `Idx::new`). `render` uses `term::emit_to_string`, which
in `codespan-reporting` 0.13 writes plain text, instead of `termcolor::NoColor`.

### S3
Files: `imp_lang/src/driver.rs` (new: `Repr`, `Ctx`, `Stop`, `Output`, `write_output`, `Driver::{run, run_into, emit}`),
`imp_lang/src/phase.rs` (`LOWER`, `CURRENT_PHASE`, `phase_log!`), `imp_lang/src/lib.rs` (`compile_next`,
`pub mod diag`, `pub mod driver`), `imp_lang/src/main.rs` (`--next`, `--debug-print`, `--validate`),
`scripts/lib.sh` (`file_of_phase` reads `d.run*(Phase::X, …, module::function)`/`d.emit(…)` statements in
`lib.rs`, also when wrapped over several lines), `scripts/run.sh` (`--next`). Tests: 31 unit tests pass
(25 before + 5 driver tests: breakpoint with `show` text, no breakpoint, `Stop::Errors`, validator runs,
`emit` breakpoint; + 1 phase test: `value_variants` order matches the stored discriminants); `example`
fails with the same C errors as before. `imp_lang --next -b rd example/src/simple.imp` prints the source
unchanged; the legacy `-b rd` does too (`-b RD` was rejected by clap until F1 made phase names case-insensitive); `scripts/phases.sh` lists every legacy phase.
Deviations: `main.rs` reads the file and passes `src: &str` to `compile_next` (as the Design's `compile`
signature does), so it can also render diagnostics; `RD` is an identity `run_into` with an inline closure,
using `impl Repr for String`. Without further phases, `compile_next` ends with a `Stop::Errors` diagnostic
("ends after RD") instead of returning an empty `Output`. `Driver::emit` returns the generated text and
`compile` will build `Output` from it, instead of the driver collecting `(extension, String)` pairs.
`write_output` takes the module name as a third argument, since `Output` holds only the three texts.
`phase_log!` and `current_phase` carry `#[allow]`s until S6 uses them.

### F1
Files: `imp_lang/src/main.rs` (`ignore_case` on `-b` and `-d`), `imp_lang/src/driver.rs` (`leave`
implements Q63, header updated), `imp_lang/src/lib.rs` (test), this doc (S3 log line). Tests: 34 unit
tests pass (31 before + 3: `compile_next` with `-b RD` returns the source; a panicking validator at the
breakpoint yields the `show` text plus the failure; without the breakpoint the panic propagates);
`example` fails with the same C errors as before (pre-existing). `imp_lang --next -b RD
example/src/simple.imp` prints the source unchanged, and `-d rd,Cf` is accepted.
Deviations: the validator failure is reported inside `Stop::Breakpoint`'s text (appended as
`validator failed after <phase>: <message>`), not as a new `Stop` variant, so `-b` still exits 0.
The default panic hook still prints the panic to stderr as well.

### F2
Files: `imp_lang/src/driver.rs` (`Stop::Breakpoint { text, validator_failed }`, `leave` doc notes
`panic = "unwind"`, header updated), `imp_lang/src/main.rs` (failure to stderr, exit 1),
`imp_lang/src/lib.rs` (test matches the new variant). Tests: 34 unit tests pass (the breakpoint
tests now check `validator_failed`: the panicking validator leaves the `show` text unchanged and
puts the failure in its own field; clean breakpoints in `run`, `emit` and `compile_next` have
`None`); `example` fails with the same C errors as before (pre-existing). `imp_lang --next -b RD
example/src/simple.imp` exits 0.
Deviations: none.

### S4
Files: `imp_lang/src/common.rs` (`mod constval, prf, ty`), `imp_lang/src/common/ty.rs` (`Type<N>`,
`TypePattern<N>`, `AxisPattern<N>`, `Extent<N>`, `Rank<N>`, `BaseType`, `ShapeKnowledge`, `Never`,
`ValueType<N>`, `map_vars`, `try_map_vars`), `imp_lang/src/common/prf.rs` (`Prf<Op>`, `map`, `try_map`,
`operands`, `operands_mut`), `imp_lang/src/common/constval.rs` (`Const`). Tests: 57 unit tests pass (34
before + 15 ported `ShapeKnowledge` cases + 8 new: `Display`, `map_vars` order, `try_map_vars` to
`Type<Never>` and stopping at the first error, rank/shape queries, `Prf::map`, `Prf::try_map`, operands);
`example` fails with the same C errors as before (pre-existing).
Deviations: `BaseType::Udf` holds a `Symbol` instead of a `String` (shared leaves name things by
`Symbol`). `Const` implements `Display` instead of `ToString` (same `to_string()`). `map_vars` takes
`FnMut` instead of `Fn`. Dropped the panicking `Type::default()` and the commented-out methods.
`Display` keeps the legacy syntax, `_` for an unknown extent and `_:_` for `*`. `Type`, `TypePattern`
and `Prf` also derive `PartialEq`/`Eq`, for tests.

### F3
Files: `imp_lang/src/common/ty.rs` (`BaseType::Udf` renamed to `BaseType::Udt`, Q66; the `aud` doc
comment says `_:_` instead of `*`, Q65). Tests: 60 unit tests pass (57 before + 3 new: `Display` of
`_>2:_`, `5:shp` gives `AKD(5)` and not `AKS`, a UDT displays its name); `example` fails with the same
C errors as before (pre-existing). No `Udf` remains in `common/`.
Deviations: the doc comments on `AxisPattern`, `Rank` and `Display` already used only `_`/`_:_`; the
one `*` was on `TypePattern::aud`, so that comment was changed instead. `doc/glossary.md` does not
name the type, so it is unchanged. Added a third test (UDT display), not asked for.

### F4
Files: `imp_lang/src/common/ty.rs` (`Rank::Var.min` documented as the minimum number of axes;
`min_rank` counts it; `Display` prints `>{min-1}`; the `sample` and `display_unnamed_bounded_segment`
tests use the new meaning), `TODO.md` (`min_rank` entry removed). Tests: 63 unit tests pass (60 before
+ 3 new: `d>0:shp` gives `min_rank` 1, `is_scalar` `Some(false)` and `AUDGN(1)`; unbounded `d:shp` has
`min_rank` 0; `Display` of `_>0:_` and `d>2:shp`). `rank_and_shape_queries` now expects `min_rank` 7
and `AUDGN(7)`. `example` fails with the same C errors as before (pre-existing).
Deviations: the `ShapeKnowledge::AUDGN` doc comment said "Unknown rank >N"; changed to "at least N
axes", which is what `shape_knowledge` stores. "Round-trips" is tested as `Display` output only,
since there is no parser until S6.

### S5
Files: `imp_lang/src/ast.rs` (new: `Program`, `Fundef`, `Param`, `Block`, `Stmt`, `Assign`, `Expr`,
`ExprKind`, `Tensor`, `Fold`, `FoldFun`, `type Type = Type<Symbol>`, `impl Repr`), `imp_lang/src/ast/show.rs`
(new: `show`), `imp_lang/src/lib.rs` (`mod ast` with `#[allow(dead_code)]` until S6). Tests: 66 unit tests
pass (63 before + 3 new: `show` of a hand-built two-fundef program with a prelude, `debug_print`, an annotated
tuple assignment, a fold, a comprehension with statements and a lower bound, and a tuple result holding a
conditional; no `// prelude`/`// body` markers without a prelude; constant suffixes); `example` fails with the
same C errors as before (pre-existing).
Deviations: `lib.rs` is not in the step's file list but needs `mod ast`. `show` prints constants with a type
suffix (`0i32`) except `usize` and `bool`, so S6 can parse its output back; the bare fold form is shown as
`add(_, _)`; a non-empty prelude is followed by a `// body` marker; a block with statements is printed over
several lines in the style of `stdlib.imp` (`| iv < [n] }` on its own line). All AST nodes derive
`Clone, Debug, PartialEq` (for parser tests).

### F5
Files: `imp_lang/src/ast.rs` (`///` "at least one" on `Fundef::ret`, `Block::ret`, `Assign::lhs`; `//!` header
names Q70; `validate` walks every fundef, prelude, block, statement and nested expression and asserts the
rule), `imp_lang/src/ast/show.rs` (`constant` doc reworded per Q69; `F32` row; validate tests). Tests: 70 unit
tests pass (66 before + 4 new: `validate` passes on the `show_sample` program, and panics on an empty
`Fundef::ret`, an empty comprehension `Block::ret` and an empty `Assign::lhs` inside a conditional branch);
`example` fails with the same C errors as before (pre-existing).
Deviations: the validate tests live in `show.rs`'s test module, because the `sample` program is defined there.

### S6
Files: `imp_lang/src/parse.rs` (new: `//!` header, `scanparse(&str, &Ctx)`, tests), `imp_lang/src/parse/lexer.rs`
(byte-offset `Span`s, `Identifier(Symbol)`, token `Printf` renamed `DebugPrint`), `scp/operator.rs`
(`NonAssociative` instead of `ParseError`), `scp/parser.rs` (new AST, `Diagnostic`s, `d>k` as `min: k + 1`,
`>=` rejected, spans on every node, `phase_log!` per fundef), `imp_lang/src/lib.rs` (`SCP` in `compile_next`,
`mod scp`, `mod test_util`, `#[allow]` on `mod ast` removed), `imp_lang/src/phase.rs` (Q62 `#[allow]`s
removed), `imp_lang/src/test_util.rs` (new: `run_to`, `errors`). Tests: 100 unit tests pass (70 before + 30
new: round-trip per construct, operator and selection sugar, rank bounds `d>2:shp`/`_>0:_` stored and
displayed, expression spans, 8 syntax errors including `>=`, a rendered error at `t.imp:2:9`, lexer byte
spans, and `simple.imp`/`stdlib.imp` parse with a `show`/parse fixpoint). `-b SCP --next` prints both files.
`example` fails with the same C errors as before (pre-existing).
Deviations: `test_util.rs` is not in the step's file list but is the Testing decision's helper, first
needed here. `parse_stmt` returns `Ok(None)` for "not a statement" instead of an `ExpectedStatement` error,
so `ParseError` is gone entirely; the checkpoint/backtrack loop stays. The legacy fold-function parser
consumed `(` and then expected it again, so `fold(n, f(_, _), ..)` never parsed; fixed, since `show` prints
that form. Folding with a primitive function was a `panic!`; it is now a diagnostic. The lexer works on
byte offsets throughout (legacy mixed char and byte indices). Spans on binary operators cover both
operands (legacy kept the first token's span).

### F6
Files: `imp_lang/src/parse/lexer.rs` (`keyword_or_identifier` reads a whole word, then matches keywords; `natural`
parses a suffixed or bare integer literal; new error token `IntegerOverflow`), `imp_lang/src/parse/parser.rs`
(`(e)` gets the span of its parentheses; `IntegerOverflow` becomes a diagnostic), `imp_lang/src/parse.rs` (header:
both lexer limitations removed, edge cases added; tests). Tests: 111 unit tests pass (100 before + 11 new:
spans of `(a + b) * c`, `(x)[0]` and `(a)` start at `(`; `iffy`, `fnord`, `fold_sum`, `boolean` lex as
identifiers and `if`, `fold`, `bool` as keywords; `99999999999i32` gives one diagnostic whose span is the
literal); `simple.imp`/`stdlib.imp` still round-trip. `example` fails with the same C errors as before
(pre-existing). Run in a scratch copy of the workspace, because the untracked `tests/` member has no targets
and stops every cargo command in the repository.
Deviations: the overflow diagnostic is raised only where an expression is expected; elsewhere (for example a
type pattern extent) the token gives the generic "expected .., found IntegerOverflow(..)" diagnostic. A bare
integer literal (`NatValue`, `usize`) that overflows is also an error token.

### F7
Files: `imp_lang/src/parse/lexer.rs` (`I32Value`/`I64Value` hold the magnitude as `u32`/`u64`),
`imp_lang/src/parse/parser.rs` (`src` field; `is_signed_literal`; prefix `-` directly before a signed integer or
real literal folds into one constant; `signed_const` applies the sign and range-checks `i32`/`i64`),
`imp_lang/src/parse.rs` (header edge cases; tests). Tests: 126 unit tests pass (111 before + 15 new:
`-5i32`, `-2147483648i32`, `-9223372036854775808i64`, `-2.5`, `-2.5f64` are constants spanning the `-`;
`x - 1i32` and `x - -1i32` are subtractions with constants 1 and -1; `-x`, `-(1i32)`, `-1u32`, `-1` are `neg`
calls; `2147483648i32`, `-2147483649i32`, `9223372036854775808i64` give one diagnostic with the literal's span;
a `boolean` parameter/return type round-trips). `example` fails with the same C errors as before (pre-existing).
Deviations: real literals (`2.5`, `f32`, `f64`) fold too, as "numeric literal" in the step includes them; a bare
`-1` (a `usize` literal) stays `neg`. A signed literal that overflows only after lexing is reported by the parser
with the source text of its span (including the `-`); one that does not even fit `u32`/`u64` is still the
lexer's `IntegerOverflow`, whose message omits the `-`.

### F8
Files: `imp_lang/src/parse/parser.rs` (`is_unsigned_literal`; a prefix `-` directly before a `usize`, bare, `u32` or
`u64` literal is a diagnostic spanning both), `imp_lang/src/parse.rs` (header edge cases; tests). Tests: 130 unit
tests pass (126 before; `-1u32` and `-1` moved out of the negation test, plus 6 new: `-1u32`, `-1`, `- 1usize`,
`-7u64` give one diagnostic with the span of `-` and the literal; `x - 1u32` and `x - 1` are subtractions).
`example` fails with the same C errors as before (pre-existing).
Deviations: none.

### S7
Files: `imp_lang/src/parse/parser.rs` (`parse_ret`, `parse_result`, `parse_lhs`, `at_assign`,
`base_type_keyword`; tuple-operand diagnostic in `parse_binary`), `imp_lang/src/parse.rs` (header:
Establishes, Examples, Edge cases, Implementation, Limitations; tests). Tests: 148 unit tests pass
(round-trips of a tuple result type and body result, tuples in both branches, `a, b = g(x);`,
`i32 a, i32[_] b = g(x);`, a mixed lhs, `i32[_] y = x;`, UDT annotations `myty y` and
`myty[_:_] z`, an annotation in a comprehension body; `(x)` is grouping; `a[i]` as a result is a
selection, not an annotation; errors for `-> (i32)`, a tuple as call argument, operand, rhs and
nested tuple, with the span of the whole tuple). `example` fails with the same C errors as before
(pre-existing).
Deviations:
- Statement detection is a lookahead scan instead of the checkpoint/backtrack loop in
  `parse_body` that the Plan says stays: an item is a statement if a `=` comes before the next
  `;`, `{`, `}` or `|`. Reason: with annotations, `a[i]` starts both a selection result and an
  annotated `lhs`, and backtracking on any `lhs` error would hide real annotation errors
  (`i32[>] a = x;` would report "expected an expression"). `parse_stmt` now consumes nothing
  when it returns `None`, so the loop needs no checkpoint. A checkpoint is still used in
  `parse_result` to tell `(x, y)` from grouping.
- The tests and header are in `parse.rs`, which the step does not list (as in earlier steps).
- The parser accepts a tuple at the end of any block, including a comprehension body (the
  Plan grammar's `<result>` is "last item of a block"); rejecting it there is left to `TI`.
- `parse_basetype` uses the new `base_type_keyword` helper (shared with `parse_lhs`) instead of
  its own keyword match.

### F9
Files: `imp_lang/src/parse/lexer.rs` (`Let` keyword), `imp_lang/src/parse/parser.rs` (`let`
statements, `<id> (":" <type>)?` lhs, `Paren` and `parse_paren` shared by `parse_result` and
the `(` prefix parselet, `parse_operators` split out of `parse_binary`, missing-`let` diagnostic;
`at_assign` and the `parse_result` checkpoint removed), `imp_lang/src/parse.rs` (header; tests),
`imp_lang/src/ast/show.rs` (header, `let` and `name: type`; sample test), `stdlib/src/stdlib.imp`,
`example/src/simple.imp`, `imp_lang/src/legacy/parse/parser.rs` (skips a leading `let`),
`doc/cond.md`, `doc/fold.md`, `doc/conventions.md`, `doc/glossary.md`, this doc (Design, Plan,
test plan). Tests: 159 unit tests pass (148 before). Round-trips now cover `let` with and
without types, a mixed lhs, UDT annotations, and a tuple as a comprehension body; new tests: the
tuple-operand error and its span for `(x, y) + 1`, `(x, y)[0]`, `g((x, y))`, `1 + (x, y)`;
`y = x;` and a later `b = a;` report "an assignment starts with `let`" at the lhs; a grouped
conditional nested 30 deep parses in under a second; `let i32 a = x;` and `let let = x;` are
errors. Both `.imp` files round-trip through `SCP`. `example` fails with the same C errors as
before (pre-existing), so the legacy pipeline still reads the converted files.
Deviations:
- Legacy: only `legacy/parse/parser.rs` changed. Its lexer already reads `let` as an identifier,
  and adding a keyword to its prefix-matching lexer would break names starting with `let`.
- The ticked S7 step text keeps the old syntax, as a record of what S7 did.
- The missing-`let` diagnostic fires when a result is followed by `=`. `a, b = g(x);` without
  `let` still gives "expected RBrace, found Comma" at the `,`.
- A tuple result is reported as an operand only when `[` or a binary operator follows it; any
  other token gives the usual "expected RBrace" error.
- The glossary and `doc/conventions.md` examples are updated too (they are `doc/*.md`).

### F10
Files: `imp_lang/src/ast.rs` (`ExprKind::{Tuple, Proj}`, `Block::ret: Box<Expr>`,
`Fundef::ret: ValueType<Symbol>`, single-name `Assign` with `ty`; `validate` checks tuples have
at least two elements), `imp_lang/src/ast/show.rs` (tuples, projections, `let name: ty`; tests),
`imp_lang/src/phase.rs` (`PhaseId`), `imp_lang/src/parse/parser.rs` (`parse_paren` yields `Tuple`
or a grouping, `parse_proj` in `parse_postfix`, `let` expansion with `PhaseId`, missing-`let`
also before `,` and `:`; `Paren`, `tuple_operand` and `parse_result` removed),
`imp_lang/src/parse.rs` (header, tests), `doc/glossary.md` (Tuple entry, `let` in the shape
prelude examples). No other new-AST users exist. Tests: 167 unit tests pass (159 before). New:
tuples as result, operand and nested call argument, with their span; `t.0`, `f(x).1`, `-t.0`,
`a[i].0`, `(t.0).1` with spans; `let a, b = f(x);` and `let c: i32, d: i32[_] = f(x);` expand to
`scp1`/`scp2` lets, shown and re-parsed; expansion spans; `t.0.1`, `t.0u32`, `t.x` errors;
`a, b = g(x);` and `y: i32 = x;` report the missing `let`; `let`/`letter` lexing; projection
printing; one-element tuple and one-type tuple return panic in `validate`. `example` fails with
the same C errors as before (pre-existing).
Deviations:
- `show` parenthesises a projection's operand unless it is a name, call, primitive, fold or
  tuple, so the text re-parses: `(t.0).1` (`t.0.1` lexes `0.1` as a real), `(1).0`, `([x]).0`
  (an array, conditional or comprehension is not followed by postfix operators in the parser).
- `t.0.1` is a parse error ("expected a tuple index, found RealValue(0.1)"); write `(t.0).1`.
- The missing-`let` check fires for any result followed by `=`, `,` or `:`, since a result is
  now always one expression.
- `selection_result_is_not_an_annotation` is deleted (finding 5): with `let`, a result can no
  longer be mistaken for an lhs, and `operators_are_calls` covers selection.
- `PhaseId` (new) has only `next`; legacy's `next_name` is not needed.
- `let a, b = e;` round-trip rows moved from `round_trip` (they no longer print back as
  written) to `let_with_several_names_expands`.

### F11
Files: `imp_lang/src/parse/parser.rs` (`parse_proj` rejects an index with a leading zero at the
index; `parse_body` adds the tuple-parentheses hint before `,`), `imp_lang/src/parse.rs` (header
edge cases; tests), `imp_lang/src/ast.rs` (header: `validate` also checks tuple return types).
Tests: 171 unit tests pass. New: `t.01` and `t.00` rejected with the index's span;
`t.10` parses (`t.0` already covered); `{ a, b }` and `a, b = g(x);` give the message with the
hint at `a`. (At first `let_with_several_names_expands` failed: the user changed
`PhaseId::next` to print `__parse1` during this step; the orchestrator then updated the test, the
doc comments and this doc to `__parse1`.) `example` fails with the same C
errors as before (pre-existing).
Deviations:
- `a, b = g(x);` also gets the hint, as any result before `,` does; its row moved from
  `missing_let_is_a_diagnostic` to the new `result_before_comma_hints_at_tuple`.

### S8
Files: `imp_lang/src/tp.rs` (new; tests), `imp_lang/src/tp/validate_tp.rs` and
`tp/analyse_tp.rs` (ported from legacy to `ast::Program`, plain functions run by
`Driver::run`), `imp_lang/src/lib.rs` (`mod tp`; `CTP` and `ATP` in `compile_next`, which now
ends after `ATP`).
Tests: 180 unit tests pass. New: both `CTP` header examples rejected (ambiguous split at the
parameter, unbound return rank at the fundef); a second capture in another parameter is
reported there; tuple return types are checked; bound ranks accepted; `ATP` prelude of
`fn f(i32[n] v, i32 x)` is `let n = @selVxA([0], @shapeA(v));`; each variable defined once in
parameter order (`@dimA`, `@shapeA`, extent index); no prelude without pattern variables; both
`.imp` files pass `ATP` (also via `--next -b ATP`). `example` fails with the same C errors as
before (pre-existing).
Deviations:
- `CTP` reports an unconstrained return rank at the whole fundef's span, since types and the
  return type have no span of their own.
- The prelude's assignments carry no annotation (legacy declared them scalar `usize`, which
  was wrong for shape variables); that Limitation is gone from the `ATP` header.
- `ATP` drops repeated occurrences and the return-type analysis entirely (only `ShapeFacts`
  used them); the header's Runs line says "before `LOWER`".

### F12
Files: `imp_lang/src/ast.rs` (`Fundef::ret_span`), `imp_lang/src/parse/parser.rs` (`parse_ret`
returns the return type's span), `imp_lang/src/ast/show.rs` (test fixture),
`imp_lang/src/tp/validate_tp.rs` (Q79 diagnostic at each parameter whose type names a
parameter, once per name; `defined` starts empty; return-rank error at `ret_span`; header),
`imp_lang/src/tp.rs` (tests), `imp_lang/src/parse.rs` (test).
Tests: 187 unit tests pass. New: `fn f(i32[a, n] a)`, `fn f(i32[d:s] d)`, `fn f(i32[2:s] s)`
and `fn f(i32 n, i32[n, n] a)` rejected once with the Q79 message at the parameter;
`fn f(i32[n] a, i32[n] b)` accepted; a parameter name no longer binds a return rank
(`fn f(i32 d) -> i32[d:s]` rejected); the `bar` return-rank error is at `i32[d:shp]` and a
tuple return type's error at `(i32, i32[_:_])`; `ret_span` covers `(i32, i32[_])` and
`i32[5]`. `example` fails with the same C errors as before (pre-existing).
Deviations:
- The edge cases went into the `validate_tp.rs` header (where `CTP`'s header lives), not
  `tp.rs`, whose header only names the two phases.
- The `ret_span` parser test is in `parse.rs` (not in the step's file list), next to the
  other span tests.

### F13
Files: `imp_lang/src/tp/validate_tp.rs` (`misused_params`: return-type check at `ret_span`,
once per name; header), `imp_lang/src/tp/analyse_tp.rs` (header: "Requires"),
`imp_lang/src/tp.rs` (tests).
Tests: 194 unit tests pass. New: `fn f(i32[n] x) -> i32[x]`, `fn f(i32[d:s] x) -> i32[d:x]`,
a tuple return naming `x` twice, and `fn f(usize n, i32[d:s] a) -> i32[d:n]` rejected once
with the Q79 message at the return type; `fn f(i32[n] x) -> i32[n]`, `fn f(usize n) ->
usize[n]` and `fn f(usize[o] sv, i32[o:s] a) -> i32[o:sv]` accepted; both `.imp` files pass
`ATP`. `example` fails with the same C errors as before (pre-existing).
Deviations:
- The return-type check follows Q81 (b), not the step text: a parameter name is allowed where
  its value fits (rank-0 as an extent, rank-1 as a segment's shape) and rejected otherwise,
  including as a segment's rank. The step's literal rule rejected `example/src/simple.imp`
  (`zeros`, `iota`, `take`). See Q81.
- `ctp_param_names_are_not_bound_pattern_variables` now expects two errors for
  `fn f(i32 d) -> i32[d:s]`: the new return-type error and the unconstrained return rank.

### F14
Files: `imp_lang/src/tp/validate_tp.rs` (`Misuse` with one message per kind of misuse;
`misused_params` also takes a `usize[1:s]` parameter as a vector; header edge cases and
Limitations), `imp_lang/src/tp.rs` (tests).
Tests: 198 unit tests pass. New: the extent, shape and rank messages at `ret_span`;
`fn f(usize n, i32[d:s] a) -> i32[n:s]` gives only the rank message; `fn f(usize n, i32[2] x)
-> (usize[n], i32[x])` gives one diagnostic; `fn f(usize[1:s] sv, i32[1:q] a) -> i32[1:sv]`
and `fn f(usize[2] sv, i32[3:q] a) -> i32[3:sv]` accepted. `example` fails with the same C
errors as before (pre-existing).
Deviations:
- For the rank message to come alone, a return rank named like a parameter no longer also
  gets the unconstrained-return-rank error. `fn f(i32 d) -> i32[d:s]` now gives one error
  (the rank message) instead of two; `ctp_param_names_are_not_bound_pattern_variables` and
  the header say so.

### F15
Files: `imp_lang/src/tp/validate_tp.rs` (`Misuse::ExtentNotUsize`, `Misuse::ShapeNotUsize`;
`misused_params` checks the parameter's base type; header "Establishes" and edge cases, with
"Element types are not checked" dropped), `imp_lang/src/tp.rs` (tests).
Tests: 201 unit tests pass. New: `fn f(f32 n) -> i32[n]` ("is used as an extent but is not
`usize`") and `fn f(i32[o] sv, i32[o:s] a) -> i32[o:sv]` ("is used as a shape but is not
`usize`") rejected at `ret_span`; `fn f(i32[o, p] sv, i32[o:s] a) -> i32[o:sv]` gives only the
vector message. `fn f(usize n) -> usize[n]` and `fn f(usize[o] sv, i32[o:s] a) -> i32[o:sv]`
are still accepted; both `.imp` files pass `ATP`. `example` fails with the same C errors as
before (pre-existing, legacy pipeline).
Deviations:
- A parameter of the wrong rank and the wrong base type gets only the rank message (one
  diagnostic per name, as in F14); the step did not say which wins.

### S9
Files: `imp_lang/src/ir.rs` (module header, re-exports), `ir/inv.rs`, `ir/program.rs`,
`ir/vars.rs`, `ir/fundef_mut.rs`, `ir/show.rs`, `imp_lang/src/lib.rs` (`mod ir`, with
`#[allow(dead_code, unused_imports)]` until the pipeline uses it), `imp_lang/src/ast.rs` and
`ast/show.rs` (`show` module and `constant` made `pub(crate)`).
Tests: 205 unit tests pass (4 new: `Vars::fresh`/`fresh_typed` ids and owner stamp; the
hand-built `IR<Untyped>` sample with a comprehension, resolved/unresolved/wrapper calls, a
fold, a conditional, a tuple, a projection, a debug print and an annotation, run through
`each_fundef_mut` and checked against its `show` text; a `Typed` program's `show`). `example`
fails with the same C errors as before (pre-existing, legacy pipeline).
Deviations:
- `show` needs per-invariant printing of `VarType`, `Callee` and `Annotations`, so `ir/show.rs`
  adds a trait `ShowInv: Inv` implemented for `Untyped` and `Typed`; `show` is
  `fn show<I: ShowInv>`. `Inv` itself is as designed.
- Format choices the Plan left open: the header is `fn f@0(i32[n] v) -> i32[n] {  // pattern
  vars: n` (the fundef's id, matching `add@3`); annotations follow the fundef's `}` as
  `// annotation: w: i32[_]`; a failed typing prints `x: <error> = ...`; a resolved
  `CallTarget` prints as its `Callee`. Blocks, comprehensions and constants as in the AST `show`.
- `ast::show::constant` is reused for constants instead of copied, hence the two visibility
  changes in `ast.rs` and `ast/show.rs` (outside the step's file list).
- The sample program is `ir::show::tests::sample()` (`pub(crate)`), for S12 to reuse as "the S9
  fixture".

### F16
Files: `imp_lang/src/ir/show.rs` (header; placeholders in `Names::get` and `resolved_callee`;
`typed_var` for `Let` lhs, parameters and index vectors; `pattern_vars` printed as a map;
`sample()` gains `add@2`; tests), `imp_lang/src/ir/vars.rs` (`debug_assert_eq!` on the owner in
`Index`/`IndexMut`; `Vars::get`; tests).
Tests: 210 unit tests pass. New: a fixture with an out-of-range `VarId` (also as a `Let` lhs),
a foreign `VarId`, a bad `FundefId` and a bad `FamilyId` shows with placeholders; the header
shows `n=n#2, m=n#2`; a `Typed` fixture shows `usize[_] x: usize[3]` and `iv: usize[1] < _1`;
indexing `Vars` with another fundef's `VarId` panics in debug; `Vars::get` returns `None` for
out-of-range and foreign ids. `sample()`'s expected text gains `n=n` and `add@2`; the existing
`Typed` test now prints `i32 x: i32`. `example` fails with the same C errors as before
(pre-existing, legacy pipeline).
Deviations:
- `Vars::get(v) -> Option<&VarInfo>` added (not in the step): with the new owner assert,
  `show` can no longer index `Vars` to read a variable's type without risking a panic.
- A foreign `VarId` (debug builds) prints as `?v0@fundef1` rather than its name plus a marker:
  the name looked up in this fundef's `Vars` would be another variable's.
- A parameter's inferred type follows its name (`i32[n] v: i32[5]`), an index vector's type
  follows it inside the bounds (`iv: usize[1] < _5`); the step left the format open.

### F17
Files: `imp_lang/src/ir/show.rs` (`sample()`'s `sum@1` comprehension gets the lower bound
`[0]`, a `usize` vector built from two new `Let`s; expected text renumbered),
`imp_lang/src/ir/vars.rs` (a comment on each `#[cfg(debug_assertions)]` around an owner check,
in `get`, `Index` and `IndexMut`; test).
Tests: 211 unit tests pass. New: indexing `Vars` mutably with another fundef's `VarId` panics
in debug. `sample()` matches its updated text (`_2 = 0; _3 = [_2]; ... { x | _3 <= iv < _4 }`).
`example` fails with the same C errors as before (pre-existing, legacy pipeline).
Deviations: none.

### S10
Files: `imp_lang/src/ir/visit.rs` (new: `Visit`, `walk_{block,stmt,expr,tensor,fold}`),
`imp_lang/src/ir/visit_mut.rs` (new: `VisitMut` with `rewrite_stmt`, `walk_*_mut`),
`imp_lang/src/ir/clone.rs` (new: `defs`; `clone_block_fresh` follows in S11),
`imp_lang/src/ir.rs` (modules, re-exports, header).
Tests: 216 unit tests pass. New: a recording `Visit` sees every `VarId` field of `sample()`'s
`f@0` and `sum@1` exactly once, as a use or def, in walk order; a bound `FoldFun` arg is a use;
`rewrite_stmt` deletes `debug_print`s and inserts one after each `Prf` `Let`, also in a
comprehension body; `visit_use_mut` substitutes uses but not defs; `defs` maps each `Let` lhs
(also nested) to its rhs and params/index variables to `None`. `example` fails with the same C
errors as before (pre-existing, legacy pipeline).
Deviations: walk order, which the Design does not fix: a `Let`'s rhs before its lhs; a
comprehension's `lb`, `ub`, then `iv`, then its body; a fold's `neutral`, bound args, then its
selection. `defs` is a small hand-written exhaustive recursion rather than a `Visit`, because a
`Visit` method's borrow cannot outlive the call, so it cannot store `&Expr` in the map.

### F18
Files: `imp_lang/src/ir/clone.rs` (`defs_in_expr` writes out the `Call` and `Proj` fields;
test), `imp_lang/src/ir/visit.rs` (header states the full walk order of Q85, including the
fold), `imp_lang/src/ir/visit_mut.rs` (`visit_def` renamed to `visit_def_mut`, two callers).
Tests: 217 unit tests pass. New: a local fixture with a `Let` in a `Cond` branch and in a
fold's selection body; `defs` finds both. Checked by hand that the test fails when the `Cond`
or the `Fold` arm of `defs_in_expr` stops recursing. `example` fails with the same C errors as
before (pre-existing, legacy pipeline).
Deviations: none.

### S11
Files: `imp_lang/src/ir/rebuild.rs` (new: `Rebuild` with required `rebuild_var_type`,
`rebuild_callee`, `rebuild_annotations`, and overridable `rebuild_{program,fundef,block,stmt,expr,tensor,fold}`
backed by free functions of the same name), `imp_lang/src/ir/clone.rs` (`clone_block_fresh`,
header), `imp_lang/src/ir.rs` (module, re-exports, header), `imp_lang/src/ir/inv.rs`
(`Inv::map_var_type`), `imp_lang/src/ir/vars.rs` (`push` made `pub(super)`, new `map_types`),
`imp_lang/src/common/ty.rs` (`ValueType::map_vars`), `imp_lang/src/common/index_vec.rs`
(`IntoIterator for IndexVec`).
Tests: 221 unit tests pass. New: an `Untyped` to `Typed` test rebuild of `sample()` followed
by an identity `Rebuild<Typed, Typed>` gives the same `show` text; callee sites are the `Let`
lhs (also for a fold) and `vars` are rebuilt in `VarId` order; cloning each `sample()` body
gives a fresh id per def, uses follow the map, outer variables (params) are unmapped and kept;
cloning into another fundef's `Vars` renames a `VarId` defined in the block inside a copied
type and leaves an outer one alone. `example` fails with the same C errors as before
(pre-existing, legacy pipeline).
Deviations: four files outside the step's list, each needed by the planned signatures:
`Inv::map_var_type` (a generic `clone_block_fresh<I: Inv>` cannot otherwise rename the
`VarId`s inside `I::VarType`), `ValueType::map_vars` (used by it), `Vars::push` `pub(super)`
(copying a `VarInfo` of either invariant) and `Vars::map_types` (rebuilding `vars` by value;
its fields are private), and `IntoIterator for IndexVec` (rebuilding fundefs by value).
`clone_block_fresh` renames types after the copy, so the order of defs and type mentions does
not matter.

### F19
Files: `imp_lang/src/ir/clone.rs` (`clone_block_fresh` takes `outer: VarMap<Option<VarId>>` as
its starting map, header updated; the `defs` test's fixture moved into a shared `nested()`
helper; three callers in tests pass an empty map), `imp_lang/src/ir/rebuild.rs` (tests).
Tests: 224 unit tests pass. New: an identity `Rebuild<Untyped, Untyped>` of `sample()` gives
`show(sample())`; `clone_block_fresh` on the nested fixture gives a distinct fresh id to each
of the six defs (including the `Let`s in the `Cond` branch and the fold body) and the copy's
fields equal the original's renamed through the map; an inlining-style copy with `outer`
mapping the parameter `v` to a caller variable renames every use of `v` and the type
`i32[v]` of a fresh variable, and the returned map includes `outer`. `example` fails with the
same C errors as before (pre-existing, legacy pipeline).
Deviations: none.

### F20
Files: `imp_lang/src/ir/clone.rs` (`//!` header and `clone_block_fresh` doc: only parameters,
including parameter pattern variables, belong in `outer`; prelude-defined pattern variables
are defs and copied fresh; `debug_assert!` in the def handler that the def is not already
mapped; reworded test comment saying `v` is deliberately not in `outer`).
Tests: 225 unit tests pass. New: a debug-only `#[should_panic]` test passes the prelude-defined
pattern variable `n` of `f@0` in `outer` and panics. `example` fails with the same C errors as
before (pre-existing, legacy pipeline).
Deviations: none.

### S12
Files: `imp_lang/src/ir/validate.rs` (new: `validate`, `ValidateInv` with `check_callee`, `impl
Repr` for `Program<Untyped>` and `Program<Typed>`, header listing the rules), `imp_lang/src/ir.rs`
(module, re-exports, header), `imp_lang/src/ir/show.rs` (`sample()`'s `sum@1` fold body is
`e = @selVxA(iv, x); e`, expected text updated), `imp_lang/src/ir/{visit,visit_mut,rebuild}.rs`
(tests: `sum@1`'s `VarId`s after `iv` shift by one), `imp_lang/src/main.rs`
(`report_breakpoint`, tests).
Tests: 245 unit tests pass. New: one `#[should_panic]` test per rule, each expecting the rule's
name (range, owner of a `VarId` (debug only) and of `Vars`, defined twice, use in scope as an
undefined use, an `iv` outside its comprehension, a `Let` outside its block and a use before
its def, pattern variable defined, a type naming a parameter or a local, annotation defined,
callee exists as a missing family and a UDF outside its family, argument count); `sample()` and
a small `Typed` fixture pass; an `Untyped` fold with a wrong argument count passes; through the
driver at `-b LOWER`, a broken IR gives the unchanged `show` text and the rule in
`validator_failed`; `report_breakpoint` exits 1 with the failure on stderr, and 0 on a clean
breakpoint. `example` fails with the same C errors as before (pre-existing, legacy pipeline).
Deviations: (1) `main.rs` is outside the step's files: the breakpoint branch moved into
`report_breakpoint(text, validator_failed, out, err) -> ExitCode` so a unit test can check exit
status and stderr; no IR is reachable from the CLI before S13, so the test feeds it a failure
directly, and the driver test in `validate.rs` covers the other half. (2) Two rules the
Design states outside the "Validators" list are checked: "pattern variable defined" (Q28) and
"types name only pattern variables" ("Types in the IR"). (3) "callee exists" also requires a
`Udf`'s fundef to be a member of its family. (4) "Every `Call`/`Fold` is the rhs of a `Let`"
is structural (an `Expr` occurs only as a `Let` rhs), so it has no check or test; the header
says so.

### F21
Files: `imp_lang/src/ir/validate.rs` (header: the two changed rules; "pattern variable defined"
checks that each `pattern_vars` entry is in scope at the end of the body's top level, so
`fundef` opens the body's scope itself and checks before closing it; the `Typed` callee check
moved into `callee_exists`, which `Untyped` also calls when `CallTarget::resolved` is `Some`,
without the argument count; tests).
Tests: 250 unit tests pass. New `#[should_panic]` tests: `n`'s `Let` moved into the
comprehension body (with `ub = [0]` so no use goes out of scope); an `Untyped` call resolved to
a missing family, an `Untyped` call resolved to a UDF outside its family, an `Untyped` fold
resolved to a missing family; a `Typed` fold whose `fun.args` has two entries for a one-parameter
family. `sample()` still validates. `example` fails with the same C errors as before
(pre-existing, legacy pipeline).
Deviations: none.

### F22
Files: `imp_lang/src/ir/validate.rs` (tests only).
Tests: 251 unit tests pass. New positive test `pattern_variable_is_a_parameter`: an `Untyped`
`fn f(usize n) -> usize { n }` whose `pattern_vars` maps `n` to `params[0].var` validates. The
two `sum@1` fold tests (`untyped_fold_resolved_to_a_missing_family`,
`untyped_argument_count_is_not_checked`) find the fold with a new helper `sum_fold`, which
searches `sum@1`'s top-level statements for the first `Expr::Fold`; they still panic with, or
pass, their rules. `typed_fold_wrong_argument_count` is unchanged: it builds its own fold in
place of the fixture's only statement. `example` fails with the same C errors as before
(pre-existing, legacy pipeline).
Deviations: none.

### S13
Files: `imp_lang/src/lower.rs` (new: `LOWER`, header as in the Plan plus one edge case; tests),
`imp_lang/src/lib.rs` (`mod lower`; `compile_next` runs `LOWER` and now ends after it),
`imp_lang/tests/cli.rs` (new: end-to-end test of the binary).
Tests: 264 tests pass (263 unit, plus the new CLI test: `--next --validate -b LOWER` on
`stdlib.imp` exits 0 with the `show` text on stdout and an empty stderr). New (12): flattening and naming (`_3 = mul?(b, c); y = add?(a, _3)`);
copies bind without a statement; nested `if` branches and comprehension bodies are scopes, the
fold's bound argument and bounds are in the outer scope; prelude statements fill
`pattern_vars` and the parameter types name them; a parameter name and unknown names in the
return type become `_` (`usize[n]`, `usize[m]`, `i32[d:q]`); an unknown rank name becomes an
unnamed rank keeping its minimum (hand-built type, since `CTP` rejects it in source); tuples
and `let a, b = f(..)` lower to `Tuple`/`Proj`; wildcard annotations are recorded on the
copied variable; `m` (pattern variable), `k` (local) and an unbound name in annotations give
the Q43/Q35 messages; `debug_print` kept with and dropped without the flag; unbound names
(also in a dropped `debug_print`, and after their block) reported; families grouped by name
and base signature in source order; `simple.imp` and `stdlib.imp` lower and validate. Also
checked by hand: `imp_lang --next --validate -b LOWER` exits 0 on both `.imp` files. `example`
fails with the same C errors as before (pre-existing, legacy pipeline).
Deviations: (1) The statement buffer is passed as an `out` argument, as in the Design's
`lower_expr` sketch, not stored in `Lower`. (2) The parameters, the prelude and the body's top
level share one scope. (3) A comprehension's `iv` gets the comprehension's span (the AST has
none for it); an annotation's span is the whole `let`. (4) A `debug_print` of an unbound name
is reported even when the print is dropped (added to the header's edge cases). (5) Message
wording, which the Plan left open: "`x` is not defined", "pattern variable `m` in a body
annotation: not supported yet", "`k` in a body annotation: extents must be constants or
wildcards". (6) The "malformed result" part of the end-to-end test is dropped (see Q88): no
source program makes a correct `LOWER` produce malformed IR. The malformed path stays covered
by `breakpoint_reports_the_broken_rule` (ir/validate.rs) and the `report_breakpoint` exit-1
test (main.rs); the new CLI test covers the binary's wiring on a clean run.

### F23
Files: `imp_lang/src/lower.rs` (duplicate-parameter diagnostic; annotation names resolved
against their own pattern variable; header example uses `_3`, new edge case for duplicate
parameters), `doc/design/ast-refactor.md` (Plan's `LOWER` header example uses `_3`).
Tests: 266 tests pass (263 lib, 2 `main.rs`, 1 CLI). New: `duplicate_parameters_are_reported`
(`fn f(i32 x, i32 x)` gives "duplicate parameter `x`" at the second parameter) and
`copy_of_a_pattern_variable_is_a_local_in_annotations` (`let m = n; let z: i32[m] = a;` gives
the "extents must be constants or wildcards" message). `example` fails with the same C errors
as before (pre-existing, legacy pipeline).
Deviations: none. The second parameter is still bound (shadowing the first) so lowering continues.

### F24
Files: `imp_lang/src/lower.rs` (`duplicate_parameters_are_reported` asserts the span; header's
annotation bullet says a name is a pattern variable only while it resolves to it, so a
shadowing local or a copy gets the "local" message).
Tests: 266 tests pass. The span check expects exactly the second parameter's span, `i32 x`
(a parameter's span runs from its type to its name). `example` fails with the same C errors as
before (pre-existing, legacy pipeline).
Deviations: none.

### S14
Files: `imp_lang/src/tc.rs` (new, module header), `imp_lang/src/tc/signatures.rs` (new:
`Signature`, `Signatures`, `signatures`), `imp_lang/src/tc/rules.rs` (new: `type_of`,
`tensor_type`, `iv_type`, `bind`/`Match`/`Binding`, `resolve`, `type_of_call`, `join`,
`join_type`, `satisfies`, `TypeError`), `imp_lang/src/lib.rs` (`mod tc`, `dead_code` allowed
until S15).
Tests: 284 lib tests pass (19 new in `tc::rules`). `example` fails with the same C errors as
before (pre-existing, legacy pipeline).
Deviations: (1) Repeated-variable proofs by "the same argument `VarId`" also require the same
axes of that argument (an `Origin` per binding), so `foo(i32[n,n] x)` with `x: i32[_,_]` is not
proven. (2) `satisfies` also requires equal base types. (3) Array literals: the old rule made
`[1, 2]` a scalar; now one leading `Const(len)` axis on the join of the elements, and an error
only when base types differ or both ranks are known and differ. (4) `@shapeA` gives `usize[k]`
when the operand's rank `k` is known (old: always `usize[_]`). (5) A comprehension's leading
axes come from its upper bound's type only (`type_of` has no def lookup), so
`{ .. | iv < [n] }` is `[_]`; the old rule read the bound's defining array. (6) `type_of` also
reports a tuple-valued comprehension body (Q75), and `tensor_type`/`iv_type` are public for
`TI`'s folds. (7) The test for the `foo(i32[_:_])` row uses `foo(i32[d:s]) -> i32[d:s]`,
because `CTP` rejects `_:_` in a return type. (8) `type_of_call` panics on a `Wrapper` with no
selectable UDF (`resolve` never returns one); a later re-typing phase on `Typed` must keep that.

### F25
Files: `imp_lang/src/tc/rules.rs` (`proven_equal` compares origins only between bindings of
the same kind; `substitute_type` expands a segment of known rank and unknown shape into `_`
axes; new `Defs` lookup, taken as `Option<&Defs<I>>` by `type_of` and `tensor_type`; header
updated).
Tests: 286 unit tests pass (2 new: `repeated_variable_as_extent_and_rank_of_one_axis_is_not_proven`,
`type_of_tensor_reads_an_array_upper_bound`); the `take` test now expects `i32[_,_,7]`.
`example` fails with the same C errors as before (pre-existing, legacy pipeline).
Deviations: (1) The lookup is a struct `Defs { defs, pattern_vars }`, not the bare `defs` map:
an element becomes `Extent::Var` only if it is a pattern variable, since types may name only
pattern variables (validator rule, Q87). A `usize` constant element gives `Const(k)`; any other
element gives `_`, like legacy's local variables. (2) `substitute_type` also expands a segment
whose rank was already `Const(k)` in the pattern, for the same normal form.

### S15
Files: `imp_lang/src/tc/validate_overloads.rs`, `tc/sort_overloads.rs`, `tc/type_infer.rs` (new),
`imp_lang/src/tc.rs` (modules, re-exports, header), `imp_lang/src/tc/rules.rs` (`array` is
public; new `normal_form`; header line), `imp_lang/src/lib.rs` (`compile_next` runs `VO`, `SO`,
`TI` and ends after `TI`).
Tests: 302 unit tests pass (16 new: 3 `VO`, 3 `SO` including the ported parameterized test,
10 `TI`: annotation rows, the Q45 wrapper row, rank mismatch, missing family, one diagnostic
for a propagating error, tuple conditional, `let a, b, c` index out of range at `c`, the
tuple-misuse rows plus tuple-valued comprehension and fold bodies, fold placeholders,
`stdlib.imp` fully typed and resolved, `simple.imp` with exactly the Q53 diagnostic and
`add_demo` through `add@wrapper`). `example` fails with the same C errors as before
(pre-existing, legacy pipeline).
Deviations: (1) A fold function must have exactly two placeholders; any other count is a
diagnostic (the Plan does not say). (2) In `bind`, the accumulator placeholder uses the fold's
own `lhs` as its `VarId` (never another argument, so nothing is proven equal through it by
mistake) and the element placeholder the selection body's result. (3) A fold also checks its
selection's bounds through `tensor_type`, and a tuple-valued fold body has its own message.
(4) One message for every failed annotation, "cannot prove the annotation `T`: the value has
type `U`", instead of separate "extent not proven" / "rank not proven" texts; a tuple value
gets "the value is a tuple". (5) The normal form (F25 check, finding 3) is applied in `TI`
(`rules::normal_form` on parameter types and annotations), not in `LOWER` or `Type::new`, so
the AST and IR `show` keep the written form. (6) `TI` clones each body to build `defs`, because
the walk mutates the body while `Defs` borrows it. (7) `lib.rs` keeps `#[allow(dead_code)]` on
`mod tc`: `Match::binding` and `Signature::param_vars` are used only by tests so far.

### F26
Files: `imp_lang/src/tc/type_infer.rs` (a fold checks its bounds before its body; the
accumulator is widened to the join until stable, and a provably different result is an error;
definitions recorded in `Defs` as each `Let` is passed, no body clone; `debug_assert!` that an
`Error` type comes with a diagnostic; header updated), `imp_lang/src/tc/rules.rs` (`Defs` owns a
`VarMap<Def>`, where `Def` keeps only a `usize` constant or an array literal's elements, so it is
no longer generic over `I`; new `provably_differs` and `erase_pattern_vars`; a `Cond` checks its
condition before its branches; header lines). `TI` checks the body's result against the
declared return type per tuple element (arity first) with `satisfies` (Q91 B).
Tests: 309 unit tests pass (7 new: `provably_differs_on_base_rank_or_constant_extent`,
`erase_pattern_vars_keeps_only_constants`, `body_is_checked_against_the_return_type`
(`-> bool` with an `i32` body, `usize[5]`/`usize[4]`, a tuple element, a tuple arity mismatch,
a `-> i32[d>0:shp]` return passing after erasure), `return_type_pattern_variables_are_not_compared`
(the Q92 gap),
`fold_function_must_keep_the_accumulator_type`, `a_less_precise_fold_result_widens_the_accumulator`,
`annotation_on_a_tuple_or_a_failed_variable`; extended: `tuple_misuse_is_reported` (tuple `ub`
of a fold), `fold_fills_the_placeholders` (callee and type), `type_of_cond_joins_its_branches`
(bad condition with an `Error` branch)). `stdlib.imp` still types fully and `simple.imp` still
gives exactly the Q53 diagnostic. `example` fails with the same C errors as before
(pre-existing, legacy pipeline).
Deviations: (1) The fold checks its bounds with `array` directly, not with `tensor_type`, which
would report a tuple-valued body with the comprehension's message instead of the fold's.
(2) `Defs` holds a narrow `Def` per variable instead of `Option<&Expr>`, because the walk
mutates the body and cannot borrow it. (3) "Provably different" compares ranks only when both
are known and extents only when both are constants on the same axis (`i32[5]` against `i32[n]`
is not provably different). (4) A tuple-valued fold function result counts as changing the
accumulator's type. (5) The return type is erased before `satisfies` (see Q92): pattern
variable extents become `_`, variable-rank segments `_:_`, constant-rank segments lose their
shape variable; a pattern variable is therefore never compared. (6) The return-type mismatch is
reported at the result variable's span (`VarInfo::span`), because `Block::ret` has no span of
its own: for a result that is a parameter (`fn f(i32 x) -> bool { x }`) this points at the
parameter, not at the `x` in the body.

### F27
Files: `imp_lang/src/tc/type_infer.rs` (a fold's element that provably differs from the
neutral's type is an error, "the fold's element type differs from the accumulator's type"; a
return-type mismatch is reported at `Fundef::ret_span`; header and `fold` doc updated),
`imp_lang/src/ir/program.rs` (`Fundef::ret_span`), `imp_lang/src/lower.rs` (sets it from the
AST), `imp_lang/src/ir/fundef_mut.rs` (`FundefMut::ret_span`), `imp_lang/src/ir/rebuild.rs`,
`imp_lang/src/ir/validate.rs`, `imp_lang/src/ir/show.rs` (field threaded through, test
fixtures), `doc/fold.md` (note on less precise elements, Q94). `tc/rules.rs` unchanged.
Tests: 311 unit tests pass. Changed: `fold_function_must_keep_the_accumulator_type` and
`a_less_precise_fold_result_widens_the_accumulator` now fold elements of the accumulator's
type (`i32[5]`). New: `fold_element_must_have_the_accumulator_type` (an `i32[2]` element with an
`i32` accumulator is an error; an `i32[m]` element with an `i32[5]` accumulator is accepted and
the fold stays `i32[5]`), `return_type_mismatch_is_reported_at_the_return_type` (span is `bool`
for `fn g(i32 x) -> bool { x }`). `stdlib.imp` still types fully and `simple.imp` gives exactly
the Q53 diagnostic. `example` fails with the same C errors as before (pre-existing).
Deviations: (1) "Widening to the join when only less precise" (Q93 A) applies to call results
only: a less precise element is accepted and does not widen the accumulator, because widening
broke `simple.imp`'s `sumlast` (see Q94). (2) Adding `Fundef::ret_span` also meant threading it
through `ir/fundef_mut.rs`, `ir/rebuild.rs`, `ir/validate.rs` (destructuring) and the
`ir/show.rs`/`ir/validate.rs` test fixtures (`Span::default()`), beyond the planned
`program.rs` and `lower.rs`.

### S16
Files: `imp_lang/src/tc/resolve_dispatch.rs` (new: `DR` as a `Rebuild<Untyped, Typed>` with
only the three required methods, as in the Design's sketch; `//!` header), `imp_lang/src/tc.rs`
(module, re-export, header), `imp_lang/src/lib.rs` (`DR` in `compile_next`; the pipeline now
ends after `DR`).
Tests: 312 unit tests pass. New: `annotations_are_dropped_and_callees_kept` (a `Wrapper` and a
`Udf` call keep the callee `TI` resolved, the annotation is gone, and the `-b DR` text equals the
`-b TI` text without its annotation line). `--next --validate -b dr` on `stdlib.imp` prints the
typed IR with no unresolved call. `example` fails with the same C errors as before
(pre-existing, legacy pipeline).
Deviations: none.

### S17
Files: `imp_lang/src/opt.rs` (new: module, re-exports, header), `imp_lang/src/opt/constant_fold.rs`
(new: `CF` as a `VisitMut<Typed>` per fundef: the faithful `u32` port, plus deletion of
`Proj(t, i)` with `t = Tuple(xs)` through `rewrite_stmt` and substitution of later uses through
`visit_use_mut`; `//!` header), `imp_lang/src/opt/dead_code_removal.rs` (new: `DCR` as in the
Design's sketch: a `HasPrint` `Visit` computing "rhs contains a print" bottom-up in one pass,
then a backwards `DeadCode` `VisitMut` with one `used` table per fundef; roots are prints,
`Let`s containing a print, and pattern-variable definitions; `//!` header),
`imp_lang/src/lib.rs` (`mod opt`; `CF` and `DCR` in `compile_next`; the pipeline now ends after
`DCR`).
Tests: 322 unit tests pass. New: `shouldbefolded_folds_to_nine`, `division_by_zero_is_not_folded`,
`other_base_types_are_not_folded`, `projection_of_a_tuple_is_substituted` (the test plan row,
from source), `projection_as_block_result_is_substituted`, `dead_lets_are_removed`,
`folded_operands_are_removed`, `outer_use_in_comprehension_is_kept` (test plan row),
`debug_print_is_a_root` (with and without `--debug-print`, including a print inside a dead
comprehension), `pattern_variable_definitions_survive`. `--next --validate -b DCR` on
`stdlib.imp` passes. `example` fails with the same C errors as before (pre-existing, legacy
pipeline).
Deviations: none.

### F28
Files: `imp_lang/src/opt/constant_fold.rs` (`u32` `add`/`sub`/`mul` fold with `wrapping_*`;
header: wrapping moved from Limitations to Edge cases; tests `subtraction_wraps`,
`multiplication_wraps`), `imp_lang/src/opt/dead_code_removal.rs` (new test
`tuple_is_live_if_one_projection_is`; `pattern_variable_definitions_survive` matches
`n: usize = @selVxA(` only), `TODO.md` (the `CF` entry now only says that only `u32` is folded).
Tests: 325 unit tests pass (3 new). `example` fails with the same legacy C errors as before (pre-existing).
Deviations: none.

### S18
Files: `imp_lang/src/cg.rs` (new: module, re-exports, header, a test helper `typed` that runs
`SCP`..`DR` and returns the `Program<Typed>`), `imp_lang/src/cg/names.rs` (new: `c_names` with
`CNames { udfs, wrappers, tuples }`, `TupleStruct`, `TupleField`), `imp_lang/src/cg/dispatch_plan.rs`
(new: `dispatch_plan`, `Test` (with `LenGe`, Q96), `Len`, `AxisRef`, `Measure` as in Q95), `imp_lang/src/lib.rs` (`mod cg`,
`#[allow(dead_code, unused_imports)]` until S19).
Tests: 334 `imp_lang` lib tests pass (12 new). `names`: UDF mangling for an overloaded family,
segments, wildcards and zero parameters; determinism across two runs; wrapper names; tuple struct
layout names (`IMP_tuple__i32_arr__i32`, shared layout per family, `None` for an array result).
`dispatch_plan`: `foo(i32[5])`/`foo(i32[n])`/`foo(i32[d:s])` in `SO` order; `foo(i32[n] a, i32[n] b)`;
`foo(i32[d:shp, 3])` (`Back(1)`); `add(i32[d>0:shp], i32[d>0:shp])`; `sel` from `simple.imp`
(including the rejected `idx: [5]`, rank-2 `arr` row); `take` with an extra `i32[i:ishp]` parameter so
the position of `ishp` is tested; a guard for `i32[n, n:s]`; `LenGe(.., 1)` for `simple.imp`'s `u32`
`sel` (`idx: [0]`, `arr: []` rejected, `idx: [2]`, `arr: [3,4]` accepted), also in the `add` plan. The plan tests also evaluate the plans
on concrete shapes. `example` fails with the same legacy C errors as before (pre-existing).
Deviations: (1) A pattern variable's value is its first occurrence; a later occurrence adds `Equal`,
except a bound rank variable used as a segment's rank, which fixes the segment's length (its `RankEq`/
`RankGe` then checks it). As a number, a `Segment` measure is its length; `Equal` of two segments
compares shapes, otherwise numbers. A rank variable spanning a whole argument is `Measure::Rank(arg)`.
(2) Before an item whose length reads its own argument (`i32[n, n:s]`), a `RankGe` guard on the axes
placed so far is emitted, so the evaluation order rule also holds inside a `Len`. (3) A segment's
minimum mangles as the stored `min` (`d>0:shp` is `d1_shp`, `d:shp` is `d0_shp`); legacy `RNF`
printed `d0` for both. (4) Wrapper base signatures are joined with `_` (`IMP_add__i32_i32`), a
zero-parameter family is `IMP_f__void`, the same as its UDF's name; harmless while a zero-parameter
family always resolves statically. (5) `lib.rs` declares `mod cg` (not in the step's file list).
(6) Q96 applied: a segment whose rank variable is already bound and has a minimum gets
`LenGe(len, min)` before its rank test, in the front, back and several-item middle paths (see Q96).

### F29
Files: `imp_lang/src/cg/dispatch_plan.rs` (the from-the-back guard is `RankGe(arg, front + back)`;
the several-item middle arm is an `unreachable!` naming `CTP` and Q97; header: Limitation removed,
Implementation mentions `CTP` and the both-ends guard; tests: `foo(i32[_:_])` as in the Plan row,
`take_from_simple_imp` with the real signature, `guard_from_the_back_counts_the_front` with a scalar
`a` for `i32[n, d:s, n:t]`), `imp_lang/src/cg/names.rs` (`c_names` makes names unique with `unique`:
UDFs in `FundefId` order, then wrappers, then tuple structs, each layout renamed once; header
explains it; test `clashing_names_get_a_suffix` for `n_5`/`n, 5`, `d1`/`d>9`, UDF `tuple` vs a tuple
struct, `IMP_z__void`; `wrappers_are_named_by_name_and_base_signature` now expects
`IMP_baz__void_2`; `names_are_deterministic` documents the one-process limit),
`imp_lang/src/tp/validate_tp.rs` (`has_unplaceable_middle`/`place` replay the front-then-back placement
per parameter; header: Establishes, Edge cases, Implementation), `imp_lang/src/tp.rs` (tests:
rejection of `i32[d:s, n, n:t]` at the parameter; acceptance of `i32[d:s, n]`, `i32[n, d:s, n:t]`,
`i32[d:s, 2:t, _]`, `usize[n] b, i32[d:s, n:t] a`).
Tests: 345 unit tests pass (8 new incl. parameterized cases). `stdlib.imp` runs to `DCR` with `--next --validate`.
`example` fails with the same legacy C errors as before (pre-existing).
Deviations: (1) Q97's rule read literally ("an item after an unconstrained rank capture defines a
variable") would reject `sumlast(i32[d:shp,n] arr)` in `simple.imp`, against Q97's "no stdlib or
example UDF has this shape". `CTP` follows Q97's parenthetical instead: it rejects a parameter
only when more than one item is left between the parts placed from the front and from the back, with
variables bound left to right in the front part and right to left in the back part (see Q97). (2) The
new error is not reported when the function already has two unconstrained captures, so
`i32[d1:s1, d2:s2]` keeps its single diagnostic.

### F30
Files: `imp_lang/src/tp/validate_tp.rs` (header only: Edge cases name `i32[d:s, d:t]` and
`i32[d>0:s, d:t]` as rejected, and state that the Q97 error is suppressed for the whole function
when it has the "unconstrained rank captures" error; Limitations list that the capture count runs
left to right within a parameter, so `i32[d:s, n:t, n]` is rejected; Implementation paragraph
wrapped to 100 characters), `imp_lang/src/tp.rs` (`ctp_rejects_unplaceable_middle_at_param` is
parameterized over `i32[d:s, n, n:t]`, `i32[d:s, d:t]` and `i32[d>0:s, d:t]`).
Tests: 347 unit tests pass (2 new parameterized cases). `example` fails with the same legacy C errors as before (pre-existing).
Deviations: none. Finding 5's `names.rs` formatting is not in F30's files and was left alone.

### S19
Files: `imp_lang/src/cg/codegen_h.rs` (new: `codegen_h`, plus `prototype`, `c_var`, `c_type`,
`array_type` shared with `CGC`), `imp_lang/src/cg/codegen_c.rs` (new: `codegen_c`, `Reached` (a
`Visit` finding families called through `Callee::Wrapper`), dispatch wrappers rendered from
`dispatch_plan`, `FunGen` per UDF), `imp_lang/src/cg.rs` (`mod`/`pub use` of both, header line),
`imp_lang/src/lib.rs` (`compile_next` emits `CGH` and `CGC`, then stops with "ends after CGC";
the `allow` on `mod cg` stays, for the tuple structs until S20), `TODO.md` (comprehension loop
count, below).
Tests: 358 unit tests pass (11 new). `codegen_h`: prototypes with C names and types; tuple result
panics with `todo!`. `codegen_c`: a wrapper only for the family reached through `Wrapper` (not for
one called through `Udf`); the wrapper text with the plan's tests in order and `abort()`; unboxing a
scalar wrapper result; boxing scalar arguments and unboxing them for the UDF; segment `Equal` via
`imp_shape_eq`; an axis from the back; comprehension, fold and both conditional forms.
`--next -b CGC stdlib/src/stdlib.imp` prints C without a panic, and `gcc -c -Wall` compiles it with
only unused-variable warnings. `example` fails with the same legacy C errors as before
(pre-existing).
Deviations: (1) Dispatch wrappers take and return only `ImpArrayRaw`s, as in legacy. Unlike legacy,
every call converts where the caller's and callee's C representation differ: a scalar is boxed into a
rank-0 array (`imp_box_<T>`, new helpers in the `.c` prelude), an array unboxed (`*(T *)x.data`).
The same conversion applies to a fundef's result, a fold's neutral element and accumulator call, and
a conditional's branches. Legacy emitted mismatched C here. (2) New helper `imp_shape_eq` for
`Equal` of two segments. (3) C variables are `<name>_<index>` or `_<index>`, and helper variables
`<var>__<what>` (`x_3__data`, `iv_5__ub0`), replacing legacy's global counters and the fixed
`cond_ret`; a conditional with statements declares its lhs and assigns it in each branch.
(4) Ported unchanged and listed as Limitations: one loop per axis of the index vector's type (so
one; added to TODO.md), `debug_print` printing `Hello, <name>`, array literal and comprehension
elements assumed scalar. (5) `cg.rs` is not in the step's file list (module declarations).

### F31
Files: `imp_lang/src/cg/codegen_c.rs` (`FunGen` collects `errors`; `require_scalar` reports an
array literal or comprehension element that is not surely a scalar, at the element variable's span;
`codegen_c` returns them as `Err`; header: Edge cases, Limitations), `imp_lang/src/cg/codegen_h.rs`
(`c_var` treats a variable named `_` as unnamed, giving `_<index>`; `prototype` writes `(void)` for
no parameters; header: Implementation). `lib.rs` unchanged: `codegen_c` already returned diagnostics.
Tests: 363 unit tests pass (5 new): `non_scalar_array_literal_elements_are_reported` (`nest`, two
errors at `[x,x]`), `non_scalar_comprehension_elements_are_reported`, `wrapper_for_a_fold_function`
(finding 3: `fn f(i32[d:s] n, i32[k] arr) -> i32[d:s] { fold(n, +, ...) }` with `add` overloaded on
`i32` and `i32[d>0:s]`; `TI` accepts it and the fold calls `add@wrapper`, which is emitted),
`wildcard_index_vector_is_not_a_reserved_c_name`, `wildcard_variable_is_not_a_reserved_c_name`;
`prototypes_use_c_names_and_types` now expects `IMP_one__void(void)`. The C for `stdlib.imp` (with
its `CGH` header) compiles with `gcc -std=c11 -Wall -c`, only unused-variable warnings. `example`
fails with the same legacy C errors as before (pre-existing).
Deviations: (1) `_` maps to `_<index>`, the same as an unnamed variable, rather than a new stem such
as `w_<index>`; the index keeps it unique. (2) The comprehension special case that wrote `iv[0]` when
the body returned the index vector itself is removed: such an element is an array and now gets the
new diagnostic, so the case was unreachable. (3) An element that is a bare variable (a parameter, say)
is reported at the variable's definition, since the IR keeps no span for a variable's use.

### S20
Files: `imp_core/src/lib.rs` (`ImpError::NoMatchingUdf { function }` with `Display` and
`std::error::Error`), `imp_lang/src/cg/codegen_ffi.rs` (new: `codegen_ffi`, emitting the tuple
structs, the `extern "C"` block, and one `pub fn` per family that evaluates `dispatch_plan` on the
argument shapes), `imp_lang/src/cg.rs` (`mod`/`pub use`, header line), `imp_lang/src/lib.rs`
(`compile_next` emits `CGRS` and returns `Ok(Output)`; the `allow` on `mod cg` narrowed to
`unused_imports`, for `DispatchPlan` and `TupleField`, which only tests use).
Tests: 367 unit tests pass (4 new): `one_udf_family` (the whole generated function, including the
`Err(NoMatchingUdf)` fall-through), `multi_udf_family` (plan order, extent and segment `Equal`,
`<name>_<base sig>` naming), `scalar_and_array_positions` (`T` vs `ImpArray<T>`, `unwrap_scalar`,
`ImpArray::scalar`), `tuple_result` (run on the IR directly, since `CGH` panics on tuples: the
`#[repr(C)]` struct, the `extern "C"` declaration returning it, and
`Result<(ImpArray<i32>, i32), ImpError>`). The generated Rust for a test program covering these
cases, plus a tuple family, passes `cargo check` against `imp_core` without warnings (scratch crate).
`--next -b CGRS stdlib/src/stdlib.imp` prints 17 functions. `example` fails with the same legacy C
errors as before (pre-existing).
Deviations: (1) Wrapper parameters are `arg<i>`, not source names, since the UDFs of a family name
them differently. (2) `RankGe(_, 0)` is left out of the Rust condition, because it always holds and
rustc warns about `len() >= 0`. (3) A zero-parameter family whose name has several families is
named `<name>_void`. (4) Every family dispatches, also one with a single UDF (legacy called it
without tests), so a wrong shape gives `Err` rather than undefined behaviour in C. (5) `cg.rs` is not
in the step's file list (module declarations).

### F32
Files: `imp_lang/src/cg/codegen_ffi.rs` (the plan is filtered once, before the bindings;
`test_reads` and its helpers collect the arguments whose `shp<i>` a Rust condition reads, and only
those are bound; header: declaration order vs dispatch order, and Edge cases for single-UDF
dispatch, `arg<i>` parameters and `if true`).
Tests: 366 `imp_lang` unit tests pass (2 new): `any_rank_binds_no_shape` (`fn g(i32[_:_] a)`: `if true`, no
`shp`), `zero_parameters` (`fn z()`: `if true`, no `shp`). `scripts/test.sh` fails only on the
`example` build's legacy C errors (pre-existing).
Deviations: none.

### S21
Files: `imp_lang/src/lib.rs` (`compile_next` renamed `compile`, `mod legacy` and its re-export
removed), `imp_lang/src/main.rs` (`--next` removed; `compile_next` renamed `compile`),
`imp_lang/src/phase.rs` (`FLT`, `SSA`, `RNF` removed), `imp_lang/Cargo.toml` (`id-arena`,
`typed-arena` dropped; `interner` was no dependency any more), `imp_lang/src/legacy.rs` and
`imp_lang/src/legacy/` deleted, `example/build.rs` and `stdlib/build.rs` (read the source, call
`compile` with `debug_print` set when `PROFILE` is `debug`, render diagnostics into the build
panic, `write_output`, then `cc` on `<module>.c`), `example/src/main.rs` and `stdlib/src/lib.rs`
(`.unwrap()` on every `Result`), `scripts/run.sh` (`--next` dropped).
Tests: 353 unit tests pass (`imp_lang` and `imp_core`; legacy's own tests are gone with it).
`cargo check -p imp_lang -p imp_core` passes, with one warning (`PhaseId::next_s` unused, also
before: only legacy's own copy of `PhaseId` used it). `cargo test -p stdlib` builds through the new
pipeline and its 18 tests pass. `example` fails at build time with the intended `simple.imp`
diagnostic (Q53), as allowed by the step.
Deviations: (1) `scripts/lib.sh` (`file_of_phase` keeps only the `lib.rs` `d.run*`/`d.emit`
lookup; the `const PHASE` and `breakpoint!` lookups served only legacy) and `scripts/phases.sh`
(reads only `lib.rs`) are not in the step's file list, but failed once `legacy.rs` was gone (see
the S1 log). (2) Callers of `compile_next` in tests (`test_util.rs`, `lower.rs`,
`opt/dead_code_removal.rs`) and `imp_lang/tests/cli.rs` (no `--next`) follow the rename.

### F33
Files: `example/src/simple.imp` (`we_could_statically_figure_this_error_out` removed),
`imp_lang/src/tc/type_infer.rs` (`known_shape_mismatch_is_no_matching_instance` asserts the Q53
diagnostic and its span; `simple_imp_has_exactly_the_q53_diagnostic` becomes
`simple_imp_is_typed_and_add_demo_goes_through_the_wrapper`), `example/src/main.rs`
(`overload_demo_usize_usize` → `overload_demo`, stale "ovl" comment removed, `sumlast` block
commented out with a pointer to TODO.md, see Q104), `imp_lang/src/lib.rs`
(`#[allow]`s on `common` and `ir` removed), `imp_lang/src/phase.rs` (`PhaseId::next_s` deleted),
`common/index_vec.rs` (`newtype_index` re-export and `is_empty` deleted), `common/ty.rs`
(`Type::type_pattern`, `Type::is_maybe_array`, `TypePattern::new` deleted; a test asserts
`is_array() == None` instead), `ir.rs` (unused re-exports dropped), `ir/vars.rs` (`is_empty`
deleted), `ir/fundef_mut.rs` (`FundefMut::id` deleted), `ir/program.rs`, `ir/show.rs` (test
import), `TODO.md` (dispatch-wrapper item reworded: the `sumlast` call is disabled until the `ATP`
segment-binding item is fixed, then re-enabled).
Tests: 354 unit tests pass; `cargo check --workspace --all-targets` has no Rust warnings;
`cargo run -p example` runs to the end; `scripts/test.sh` passes.
Deviations: (1) Kept with a narrow `#[allow(dead_code)]` and a reason instead of deleted, because
they are planned IR API used only by tests: `mod clone` (`defs`, `clone_block_fresh`, S10/S11),
`Vars::fresh_typed`, `Param::span`. (2) The `ir.rs` re-exports no phase uses (`rebuild_*`,
`show`, `validate`, `walk_block`, ...) are removed rather than allowed; the items stay in their
modules. (3) `ir/show.rs`'s test imports `FundefMut` from `ir::fundef_mut`. (4) `sumlast` is
disabled in `main.rs` (see Q104).

### F34
Files: `imp_lang/src/cg/codegen_c.rs` (`bounds` returns the index vector's static length, if
any, and otherwise declares `<iv>__n`, `<iv>__lb`/`<iv>__ub` and `<iv>__count`; new
`flat_extent`; `open_loops`/`close_loops` emit one flat loop that unravels `iv` row-major from
`<iv>__flat`; `tensor` writes the result shape in a runtime loop and stores at `<iv>__flat`;
header Implementation, Edge cases and Limitations updated; tests
`comprehension_of_unknown_length_is_one_flat_loop`, `flat_loop_starts_at_the_lower_bound`, and
`fold_calls_its_function_on_the_accumulator_and_the_element` updated to the flat loop),
`example/src/main.rs` (both `sum2d` asserts re-enabled), `TODO.md` ("one loop per axis" item
removed).
Tests: 356 unit tests pass; `cargo run -p example` prints `sum2d = 21` twice with the asserts
on; `cargo test -p stdlib` passes; `scripts/test.sh` passes.
Deviations: (1) "Statically known length" means the index vector's type is `T[k]` with a
constant `k`; `iota`'s `iv < [n]` keeps the per-axis loop, unchanged. (2) The unit test uses
`@selVxA(iv, arr)` rather than `arr[iv]`, which would need a `sel` UDF in the snippet. (3) The
flat loop's `iv` data is allocated once before the loop (not per iteration), so a long fold does
not leak one allocation per index.

### F35
Files: `imp_lang/src/cg/codegen_c.rs` (`flat_extent` clamps `ub - lb` to 0 when `lb > ub`;
`tensor` gives the result shape `ub` in both paths, allocates it with the new
`IMP_ALLOC_ZEROED` (calloc) when there is a lower bound, and writes at `iv`'s row-major
position in `ub` (static: `i<d>` without subtracting `lb`; flat: `<iv>__pos` computed from
`iv`, or `<iv>__flat` without a lower bound); header Edge cases (`lb > ub`, shape `ub`) and
Limitations (`iv` must not outlive its iteration) updated; tests
`inverted_axis_has_extent_zero`, `empty_index_vector_runs_the_body_once`,
`zero_extent_gives_an_empty_index_space`, `comprehension_with_lower_bound_has_shape_ub`, and
the expected C of two F34 tests updated), `example/src/main.rs` (rank-3 `sum` assert, 300),
`doc/glossary.md` (comprehension: shape `ub`; zeros where `iv` is not `>= lb` on every axis).
Tests: 360 unit tests pass; `cargo run -p example` prints `sum3d = 300`; `scripts/test.sh`
passes. The generated C was also linked against a small C driver: `lb > ub` folds to 0,
`iv < []` runs once, `[n, 0]` has length 0, and lower-bound comprehensions of rank 2 and 3
have shape `ub` with zeros outside `lb`.
Deviations: (1) The static path needs no explicit clamp: its extents are now `ub` (Q106), and
its loop `lb <= i < ub` never runs when `lb > ub`; the header says so. (2) Zero-filling uses a
new `IMP_ALLOC_ZEROED` macro, only when the comprehension has a lower bound, so comprehensions
without one keep their C unchanged. (3) The flat comprehension's length is now always the
product of `ub` (was `<iv>__count`), so the F34 flat-loop test's expected C changed.

### F36
Files: `imp_lang/src/tc/rules.rs` (new `bounds`: both bounds are arrays, and two different
constant lengths are an error; used by `tensor_type`), `imp_lang/src/tc/type_infer.rs` (`fold`
uses `bounds`; header Edge cases; test `bounds_of_provably_different_lengths_are_an_error`),
`imp_lang/src/cg/codegen_c.rs` (`bounds` emits a `lb.len != ub.len` check that prints the
function name and both lengths and aborts, unless `same_length` shows one constant or pattern
variable as both extents; `tensor` with static length 0 assigns the body's value, converted to
the comprehension's type; header Edge cases; tests
`bounds_not_known_equal_in_length_are_checked_at_run_time`,
`bounds_of_different_lengths_abort_at_run_time` and
`empty_static_index_vector_gives_the_body_once`, the last two compile the C with `cc` and run
it through a new `run_c` helper), `TODO.md` (`size_t iv__data[0] = { };`).
Tests: 364 unit tests pass, `cargo test -p stdlib` passes. `scripts/test.sh` fails only at
`cargo run -p example`: `example` is not a workspace member since HEAD's "adjust example
structure" commits (pre-existing; the new `examples/*` build scripts also fail to compile).
Deviations: (1) The run-time check also applies on the static path (statically known `ub`
length, unknown `lb` length), since that path reads `lb`'s first `rank` elements too.
(2) The `CGC` run tests need `cc` on the `PATH`.

### F37
Files: `imp_lang/src/tc/rules.rs` (`bounds` reports "the lower/upper bound must be a vector,
but its rank is R" when a bound's rank is known and not 1, or its minimum rank is above 1
("at least M"); doc comment updated), `imp_lang/src/tc/type_infer.rs` (header Edge cases; test
`bounds_of_a_rank_other_than_1_are_an_error`: scalar `usize lb`, `usize[2, 2] lb`, a fold over
`usize[d>1:s] ub`, and `usize[d:s] ub` still accepted).
Tests: 365 unit tests pass (including `stdlib_is_fully_typed_and_resolved`); `cargo build -p
stdlib` passes. `scripts/test.sh` fails only at `cargo run -p example` (pre-existing, see F36).
Deviations: (1) The new test sits in `type_infer.rs` next to F36's bounds test, where the
`errors`/`typed` helpers are, not in `rules.rs`. (2) The message gives the rank, not the
bound's type, since `rules.rs` has no names to print a `Type<VarId>`.

### F38
Files: `imp_lang/src/cg/codegen_c.rs` (new `FunGen::vector_check`, called by `bounds` for `lb`
then `ub` before the Q109 length check: unless the bound's type has rank 1, emits
`if (b.dim != 1)` that prints "lower/upper bound of rank R in f, expected rank 1" to `stderr`
and aborts; header Edge cases; tests `bounds_not_known_to_be_vectors_are_checked_at_run_time`
(`usize[_:_] ub`, `usize[d:s] lb`, no check for `usize[_] ub`) and
`bound_that_is_not_a_vector_aborts_at_run_time` (`run_c`, rank-2 `ub`)),
`imp_lang/src/tc/type_infer.rs` (header: the rank sentence split from the run-time length
sentence, saying a provably wrong rank is a `TI` error and an unknown rank a `CGC` run-time
check).
Tests: 367 unit tests pass. `scripts/test.sh` fails only at `cargo run -p example`
(pre-existing, package not in the workspace, see F36).
Deviations: none.

### S22
Files: `doc/architecture.md` (rewritten: pipeline, AST and IR, phase driver, invariants,
traversal traits, checklists), `doc/conventions.md` (phase shapes, `Visit`/`VisitMut`/`Rebuild`,
`VarMap` side tables, `phase_log!`, `Diagnostic`s, `test_util::run_to`/`errors`),
`doc/overloading.md` (new "Families" section with the tuple rule), `doc/glossary.md` (family
rule with tuples; "planned by ast-refactor" markers dropped; Traversal, Invariant, Flattening,
SSA, Shape prelude, Lowering, extent/segment code names, dispatch wrapper aborts, `DebugPrint`
updated), `CLAUDE.md` (Layout), `TODO.md` (closed: nondeterminism, spans/errors, `DCR`
comprehension, `SSA` renaming, `FLT` copies, naming, `TI::resolve_overload`, dispatch wrappers,
AST refactor, release-mode tests; added: end-to-end examples with asserted results (with
`sumlast` and `sum2d`, Q104 and F33 check finding 4), symbolic segment bindings (Q52)).
`scripts/phases.sh` needed no change: it reads `lib.rs` and never listed `pre/`.
Tests: 367 unit tests pass, `example: ok`. `scripts/phase-docs.sh` prints a header for all 13
phase modules (`RD` is inline in `lib.rs`).
Deviations: (1) TODO.md also closes "`ShapeFacts` are recorded but never used" (no
`ShapeFacts` left in the code), and the glossary drops its "Shape facts" entry. (2) CLAUDE.md's
Conventions line pointed to `trav_*` methods; it now names the traversal methods. (3) The
release-mode-tests TODO item was closed as the F33 check (finding 3) asked. Not changed, outside
the step's files: `.claude/agents/checker.md`, `.claude/agents/implementer.md`,
`.claude/skills/refine/SKILL.md` and `.claude/skills/quick/SKILL.md` still mention `trav_*`,
`Traverse` or `Invariant`, and `.claude/skills/design`/`refine` point to `ast.rs`/`trav.rs`.

### F39
Files: `TODO.md` ("End-to-end examples" keeps only `sumlast` and the `ATP` segment-binding
cause), `doc/design/_template.md` (Plan comment: IR invariant, `visit_*`/`rebuild_*`),
`scripts/fn-doc.sh` (example `rebuild_callee imp_lang/src/tc`, checked to work),
`doc/glossary.md` (**Phase driver** no longer *(proposed)*), `.claude/agents/implementer.md`
and `checker.md` (`visit_*`/`rewrite_stmt`/`rebuild_*`, IR invariants `Untyped`/`Typed`),
`.claude/skills/refine/SKILL.md` (read `doc/architecture.md` and `ast/`/`ir/`; `Inv` slot;
`Visit`/`VisitMut`/`Rebuild`), `.claude/skills/quick/SKILL.md` (AST or IR, `Inv`, traversal
traits), `.claude/skills/design/SKILL.md` (`ast/`, `ir/` instead of `ast.rs`/`trav.rs`).
Tests: 367 unit tests pass, `example: ok`. The Done-when grep finds only the glossary's
**Invariant** entry and architecture.md's "Invariants" section, which describe the current IR.
Deviations: (1) `checker.md`'s "Are aliased `ExprCell`s handled?" (no `ExprCell` in the new
code) is replaced by "Is the IR still SSA (one `Let` per `VarId`) after a rewrite?".

## Check report

### S1 2026-12-08

Verdict: pass

Tests: `scripts/test.sh` reports 16 unit tests passed, 0 failed. `example` fails with the same C type errors in IMPsimple.c (sel/add argument and return mismatches) that S1 expects. Those errors come from legacy code and were there before this step. The build gives 17 warnings, all unused variables or dead functions in legacy cg/tc. They look like they were there before too; I did not build HEAD to compare.

Checks I made:
- **The move is faithful.** I diffed every file under `imp_lang/src/legacy/` against its HEAD original. The only differences are `crate::X` becoming `crate::legacy::X` and `phase_log!` becoming `legacy_phase_log!` (in flatten, sort_overloads and analyse_tp). No logic changed.
- **`legacy.rs` matches the old `compile`.** Its `compile` and breakpoint macros are the old `lib.rs` body unchanged. `legacy_phase_log!` keeps the `Self::PHASE` behaviour, and the SO trace still logs to `imp_lang::phase::so`.
- **`lib.rs` and `phase.rs`.** `lib.rs` is now `mod legacy; mod phase; pub use legacy::compile; pub use phase::Phase;`, so the public API is unchanged. The old macro is removed from `phase.rs`, as planned.
- **Running phases.** `scripts/run.sh example/src/simple.imp SSA` works. `scripts/phases.sh`, `phase-docs.sh` and `fn-doc.sh` find every phase under `legacy/`.

Findings (most severe first):
1. [severity: nit, process] /home/jordy/Documents/imp-lang/scripts/lib.sh:23-38 and /home/jordy/Documents/imp-lang/scripts/phases.sh:7: these two files are not in S1's file list. The Implementation log records the change as a deviation, but no question in Questions covers it.
   - The change itself is needed and correct: without it `phases.sh` breaks and `SCP` cannot be found.
   - Suggested fix: add a short answered question, or a note in the Plan, so the log entry has a matching record. S3 edits `file_of_phase` again, and the `legacy` loop entry should go in S21 (or S22, which already names `phases.sh`).
2. [severity: nit, docs] /home/jordy/Documents/imp-lang/CLAUDE.md (Layout section), /home/jordy/Documents/imp-lang/doc/architecture.md and /home/jordy/Documents/imp-lang/.claude/skills/{design,refine}/SKILL.md still point to `imp_lang/src/ast.rs`, `trav.rs` and the `tc/`, `opt/` and other directories, which now live under `legacy/`. S22 already plans the docs update, so nothing is needed now. Until then, stages that follow these pointers will not find the files at those paths.

No problems in semantics, tests or traversal: S1 is a pure move and contains no new logic.

### S2 2026-12-08

Verdict: pass (one docs follow-up)
Tests: scripts/test.sh: 25 unit tests pass (16 legacy + 9 new). The `example` build fails with the same C errors in IMPsimple.c as after S1. That failure predates this step. `cargo test --release` fails to compile in legacy/cg/rename_fundefs.rs because `used_names` exists only in debug builds. That also predates this step (HEAD has it) and is now listed in TODO.md. Because of it, I could not test the release-only (`not(debug_assertions)`) paths of `VarId`. They look correct when read.

All of S2's "Done when" criteria are covered by tests:
- equal strings give equal symbols across 8 threads
- `IndexVec::push` returns consecutive ids, and `iter_enumerated` works
- `VarMap` reads the default past its end and grows on write
- `render` shows `t.imp:2:5`, the source line and the label

Clippy reports nothing in the new files. The only unplanned edits are the TODO.md entry and the `#[allow]`s in lib.rs, and the log explains both.

Findings (most severe first):
1. [docs] doc/design/ast-refactor.md, Implementation log S2: the log lists three deviations, and none has a matching answered entry in Questions:
   - `VarId` is placed in common/index_vec.rs.
   - `VarId` does not implement `Idx`.
   - `render` uses `emit_to_string` instead of `termcolor::NoColor`.
   The second one matters beyond S2. The Design (Design section, around "vars: Vars<I>, // IndexVec<VarId, VarInfo<I>>") assumes `IndexVec<VarId, _>`, which needs `VarId: Idx`. So `Vars<I>` in its later step must be its own wrapper with its own indexing, not an `IndexVec`. Fix: add a short answered Question, and correct the Design or Plan comment for `Vars`, so the implementer of the step that adds `Vars` does not run into this.
2. [design] imp_lang/src/common/index_vec.rs:78-90: `VarId`'s `Eq` and `Hash` ignore `owner`, as the Plan says. `VarMap` also indexes by `idx` only. As a result, using a `VarId` from another fundef in a `VarMap` or `HashMap` is caught only by the validator, never at the point of use. This is acceptable by design, but a `debug_assert` inside `VarMap` cannot be added later without storing an owner. A one-line note in the `VarMap` doc would help. No change needed now.
3. [nit] imp_lang/src/common/index_vec.rs:50: `VarId` does not derive `PartialOrd` or `Ord`, unlike `FundefId` and `FamilyId`. Phases that want deterministic order (`BTreeMap`/sort by var) will need it. It can be added when first needed.
4. [nit] imp_lang/src/common/symbol.rs:44: `as_str` takes the global mutex on every `Display`/`Debug`. That is fine now, but under parallel tests or heavy name mangling it will contend. An append-only `RwLock` or a `boxcar`-style vector would avoid it. Not worth changing in this step.

### S3 2026-12-08

Verdict: changes needed (small: the process gap in finding 1 and the CLI/log mismatch in finding 2; the code itself is sound)

Tests: `scripts/test.sh` gives 31 unit tests passed, 0 failed. `example` fails with the C errors in `IMPsimple.c` (incompatible `ImpArrayRaw` arguments in the dispatch wrappers). That failure is pre-existing and already in TODO.md. The build has dead-code and unused-variable warnings in legacy code, also pre-existing.

What I checked by hand:
- `--next -b rd example/src/simple.imp` prints the source unchanged.
- `--next` without `-b` exits 1 with a rendered diagnostic. The same holds for an empty file: the `Span(0,0)` diagnostic renders without panicking.
- A file that does not exist gives a clean error and exit 1.
- `scripts/run.sh --next <f> RD` works, and the legacy `run.sh <f> SCP` is unchanged.
- `scripts/phases.sh` lists every legacy phase. `file_of_phase` handles the new `d.run_into(Phase::RD, …closure…)` line correctly: the closure contains no `a::b` path, so it falls through to "inline".

Findings (most severe first):
1. [docs] doc/design/ast-refactor.md, Implementation log S3: the log lists five deviations, but none has a matching answered question. The last ones in Questions are Q55–Q57, all from S2. The five deviations are:
   - `main.rs` reads the source, not the driver. The Design says "the driver reads the source".
   - `compile_next` ends with a `Stop::Errors` "ends after RD" diagnostic.
   - `Driver::emit` returns a `String`, where the Plan says it "collects (extension, String)".
   - `write_output` takes `module_name` as a third argument. The Plan says `write_output(&Output, dir)`.
   - `#[allow]`s on `phase_log!` and `current_phase`.
   All five look reasonable. The `emit` and `write_output` ones change Plan signatures that S20/S21 depend on, so record them as questions answered in implement, like Q55–Q57.
2. [bug/docs] imp_lang/src/lib.rs:18 and the Plan's S3 "Done when": `imp_lang --next -b RD example/src/simple.imp` fails. Clap rejects it with "invalid value 'RD' for '--break'", because the `ValueEnum` is case-sensitive. That behaviour is pre-existing, and `scripts/run.sh` lowercases the phase, which hides it. Two things are wrong as a result:
   - The log claims "`imp_lang --next -b RD …` prints the source unchanged", which is not true as written.
   - The new diagnostic text "use -b RD" tells the user to pass a value the CLI rejects.
   Fix: add `ignore_case = true` to the `-b`/`-d` args in main.rs, or change the message to `-b rd`. Correct the log line either way.
3. [design] imp_lang/src/driver.rs:150 (`leave`): the validator runs before the breakpoint, which is the Design's order. As a result, `-b X` on a phase that produces a malformed representation panics before anything is shown. That is exactly the case where you most need `-b` to see the output. Suggest that when `breakpoint == Some(phase)`, the driver shows first and then validates, or catches the panic and appends the `show` text. A Design-level question for the user, not an S3 bug.
4. [nit] imp_lang/src/main.rs:20-29: the legacy path accepts `--debug-print` and `--validate` and silently ignores them. The help text does say "new pipeline only". Rejecting them without `--next` would be clearer, but this is temporary until S21.
5. [nit] imp_lang/src/driver.rs: no test covers `impl Repr for String` or `compile_next`'s RD breakpoint. Only the manual run checks them. A short test calling `compile_next` with `-b RD` on a tiny string would protect the S3 Done-when criterion until S6 lands.

### F1 2026-12-08

Verdict: pass

Tests: `scripts/test.sh` passes 34 unit tests with 0 failures. The `example` build fails with the C errors in `IMPsimple.c` (dispatch wrappers, `ImpArrayRaw` type mismatches). That failure is pre-existing and already in TODO.md. The legacy dead-code and unused-variable warnings are pre-existing too.

What I checked by hand:
- `imp_lang --next -b RD example/src/simple.imp` prints the source byte-for-byte; I compared it with `diff`.
- `--next -d ti,CF -b Rd` is accepted.
- The legacy `-b RD` works.
- `--next` without `-b` exits 1 with a rendered "use -b RD" diagnostic, and that advice is now valid.
- The S3 log line about `-b RD` is corrected.

All four F1 "Done when" criteria are met:
- `compile_next_stops_at_rd_with_source` in /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs.
- `breakpoint_reports_validator_failure_with_show_text` and `validator_panics_without_breakpoint` in /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs.
- The manual CLI run above.

Only the planned files changed. `leave` follows Q63: `show()` runs first, then `catch_unwind` around `validate`. Both `&str` and `String` panic payloads are handled. Without a breakpoint, the order is unchanged and the panic propagates.

Findings (most severe first):
1. [docs/design] /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs:149-161, with the Implementation log F1 "Deviations": a validator failure at the breakpoint goes into `Stop::Breakpoint`'s text, and `main.rs` exits 0.
   - Why it matters: `scripts/run.sh -b X` and any later test or script that only checks the exit status cannot tell a malformed IR from a clean stop. The `validator failed after …` line is on stdout, mixed into the `show` text.
   - Q63 says the failure is "reported together with the show() text" but says nothing about the exit status. So this deviation has no matching answered question.
   - Fix: record it as a question for the user. If they want a nonzero exit, a variant such as `Stop::Breakpoint { text, validator_failed: Option<String> }` would let `main.rs` exit 1 and print the failure to stderr.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs:151: the default panic hook still prints the validator panic to stderr, so the message appears twice, once in stderr and once in the breakpoint text. The log notes this. It is acceptable, and arguably useful because it gives the location. Swapping the panic hook would cost more than it gains.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs:151: `catch_unwind` only works with `panic = "unwind"`. No Cargo profile sets `abort` today. Worth one sentence in the `leave` doc comment, so that nobody later adds `panic = "abort"` to a profile without knowing it breaks this.

### F2 2026-12-08

Verdict: pass
Tests: scripts/test.sh: 34 unit tests passed, 0 failed. The `example` build fails with the same C type errors in IMPsimple.c as before; that failure is older than this step and the step does not touch it. The CLI checks also behave as planned: `imp_lang --next -b rd example/src/simple.imp` exits 0, and `--next` without `-b` prints the "ends after RD" diagnostic and exits 1.

Every F2 "Done when" item is met and it matches Q64:
- `Stop::Breakpoint { text, validator_failed: Option<String> }` is in place (/home/jordy/Documents/imp-lang/imp_lang/src/driver.rs).
- When the validator fails, the test checks that `show()` comes back unchanged and that the failure sits in its own field.
- The clean breakpoints in `run`, `emit` and `compile_next` are checked to have `None`.
- main.rs prints the text to stdout and the failure to stderr, then exits 1.
- The `leave` doc comment and the `//!` header are updated, and the header names Q64.
- The implementation log says there are no deviations, which is accurate.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs, in `leave`: `catch_unwind` leaves the default panic hook in place, so a validator failure at a breakpoint still writes "thread 'main' panicked at ..." to stderr. The failure then appears on stderr twice, once from the hook and once from main.rs as `error: validator failed after X: ...`. It does no harm, but it is noisy. Fix: swap in a silent hook around the `catch_unwind` with `panic::take_hook`/`set_hook`, or accept the noise and say so in the doc comment.
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/main.rs, `compile_next`: no test covers the path that prints the failure to stderr and exits 1. Today no representation reachable from the CLI can fail validation, so it cannot be tested yet. Once a real validator exists (S9 or later), add a CLI or integration check for the nonzero exit.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs, `Driver::emit`: at a breakpoint `validator_failed` is always `None`. That is right because emit output has no `Repr` to validate, but a single sentence in the doc comment would save readers from wondering.

### S4 2026-12-08

Verdict: changes needed. The code is correct; what needs fixing is the process and one open design point.

Tests: `scripts/test.sh` gives 57 unit tests passed, 0 failed. The `example` build fails with the same C type errors in IMPsimple.c as before this step, so that failure is pre-existing. The new modules add no compiler warnings.

The port is faithful. I checked `get_vector`, `is_scalar`/`is_array`, `min_rank`, `shape`, `shape_knowledge` and `Display` against the legacy `typ.rs`/`type_pattern.rs` case by case, and the old-to-new variant mapping matches the Plan. `map_vars` is built on `try_map_vars` through `Never`, and `Prf::map` on `try_map` through `Infallible`. Both are exhaustive, keep operand order, and stop at the first error. All "Done when" criteria are met: the ported `ShapeKnowledge` cases pass, and there are tests for `map_vars`, `try_map_vars` and `Prf::map`.

Findings (most severe first):
1. [design] imp_lang/src/common/ty.rs:48-51, 362-378: The Design, the Plan and the test plan write wildcards as `.` and `*` (`i32[.] y = x;`, `i32[*] z = v;`, the LOWER header says "becomes `.`"). The legacy parser and this `Display` use `_` and `_:_`. No step (S5, S7, or the S6 parser port) says which surface syntax wins. S7's test `i32[.] y = x;` would need a lexer and parser change that no step lists. Nor does the plan say whether `-b` output shows `.` or `_`. S4 now quietly fixes the printed form. Fix: add a question (is `.`/`*` the new syntax, replacing `_`/`_:_`?), make S6 or S7 own the change, and then align `Display` and the doc comments on `AxisPattern`.
2. [docs] doc/design/ast-refactor.md, S4 log (around line 1884): it lists six deviations but none has a matching answered question. Most are harmless: `FnMut` instead of `Fn`, `Display` instead of `ToString`, extra `PartialEq`/`Eq` derives, dropping `Type::default()`. Two do affect later steps:
   - `BaseType::Udf(Symbol)` instead of `String`. S6 to S8 and `c_names` (S18) depend on this.
   - The `_` display syntax (finding 1).
   Fix: record those two as questions, or have the user confirm them.
3. [nit] imp_lang/src/common/ty.rs:38-39: `BaseType::Udf` means "user-defined type". The glossary and Plan already use UDF for "user-defined function" (`Callee::Udf`, "UDF wrapper"). Once the IR exists, `Udf` will mean two different things in one match. This dates from legacy, but the port was the cheap moment to rename it, for example to `BaseType::User` or `BaseType::Named`.
4. [nit] imp_lang/src/common/prf.rs: `operands_mut` and `split` repeat the same 15-arm grouping of unary and binary variants. A new primitive must be added in four places (`nameof`, `try_map`, `split`, `operands_mut`), though exhaustive matching catches every omission. Acceptable as is.
5. [test] imp_lang/src/common/ty.rs tests: there is no case for `Display` of an unnamed bounded segment (`Rank::Var{name: None, min: 2}`, shown as `_>2:_`). There is also none for `shape_knowledge` of a constant-rank segment, where `5:shp` gives AKD and never AKS. Both behave as in legacy; the tests would only guard the port.

### F3 2026-12-08

Verdict: pass
Tests: `scripts/test.sh` gives 60 unit tests passed, 0 failed. `common::ty` has 23 tests and all pass, including the 3 new ones. `example` fails with the same legacy C type errors in IMPsimple.c as in earlier steps, so that failure is pre-existing.

F3 meets the Plan. `BaseType::Udt(Symbol)` replaces `Udf`, and there is no `Udf` left in `imp_lang/src/common/`. The doc comments use only `_`/`_:_` (`AxisPattern` at ty.rs:48-50, `TypePattern::aud` at ty.rs:190). The two requested tests exist and check the right thing: `display_unnamed_bounded_segment` expects `_>2:_`, and `constant_rank_segment_is_akd_not_aks` expects `AKD(5)`. `doc/glossary.md` does not name the base-type variant, so leaving it alone is correct. No other files were touched for this step.

The log lists three deviations. None needs a question: the `*` sat on `aud` and not on `AxisPattern`/`Rank`/`Display`, the glossary was "if it names the type", and there is one extra UDT display test.

Findings (most severe first):
1. [design] /home/jordy/Documents/imp-lang/imp_lang/src/common/ty.rs:66 and :231: nothing says what `Rank::Var { min }` means, and `min_rank()` ignores it.
   - `min_rank()` uses `axis.rank().unwrap_or(0)`, so `d>1:shp` adds 0 to the minimum rank. Because of that, `is_scalar`/`is_array` on `_>0:_` return `None` and not `Some(false)`/`Some(true)`, and `shape_knowledge` returns `AUD` where it should return `AUDGN`.
   - The legacy parser (`/home/jordy/Documents/imp-lang/imp_lang/src/legacy/parse/parser.rs:559`) maps both `>` and `>=` to the same `min_dim`, while `Display` always prints `>`. So whether the bound is strict is ambiguous at the source.
   - The existing test `rank_and_shape_queries` (ty.rs:479) asserts `min_rank() == 5` for `i32[5,n,d>1:shp,_,2:_]`, which locks in this behaviour.
   - This is a faithful port of legacy, not something F3 introduced. It matters before S14, though, because `can_match` and `satisfies` need "rank ≥ fixed axes" to be right.
   - Fix: record a question (is `>` strict, and should `>=` be its own form or be rejected?). Then document `min` on `Rank::Var`, make `min_rank` count it, and fix the test. If the fix is deferred, add it to TODO.md.
2. [docs] /home/jordy/Documents/imp-lang/doc/glossary.md: Q66 settles that UDF means user-defined function and UDT means user-defined type. The glossary defines UDF (line 123) but has no UDT entry. Fix: add a one-line UDT entry so the distinction is recorded where the CLAUDE.md "use its terms exactly" rule points.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/common/ty.rs:332-381: the step asked for `Display` comments to use only `_`/`_:_`, but none of the `Display` impls has a doc comment at all, so that part was vacuously met. Fix (optional): add a one-line `///` on `impl Display for AxisPattern` giving the IMP syntax it prints, including `_>k:_`.

### F4 2026-12-08

Verdict: pass
Tests: scripts/test.sh: 63 unit tests passed, 0 failed. `example` fails with the same C type errors as before (dispatch wrappers, already listed in TODO.md). F4 does not touch this code.

F4 meets all its "Done when" criteria:
- `Rank::Var.min` is documented as the minimum number of axes: k+1 for `d>k`, 0 for no bound (imp_lang/src/common/ty.rs:66).
- `min_rank` adds `min` for a variable-rank segment (ty.rs:232-243).
- `Display` prints `d:shp` when `min == 0` and `d>{min-1}:shp` otherwise. Arm order guarantees `min > 0` in the `min - 1` arm (ty.rs:381-388).
- New tests check that `d>0:shp` gives `min_rank` 1, `is_scalar` `Some(false)` and `AUDGN(1)`; that an unbounded `d:shp` gives `min_rank` 0 and `is_scalar` `None`; and that `Display` prints `_>0:_` and `d>2:shp`. `rank_and_shape_queries` now expects 7 for `i32[5,n,d>1:shp,_,2:_]`: 1+1+2+1+2 = 7, which is correct.
- The tests would fail under the old meaning (min as k): `d>0` would give `min_rank` 0 and `is_scalar` `None`.
- TODO.md has no `min_rank` entry left. The only TODO.md difference from HEAD is the release-mode entry, which the log says an earlier step (S2) added.
- No other non-legacy code reads `Rank::Var.min`, so nothing else depends on the change.

Findings:
1. [nit] doc/design/ast-refactor.md, F4 log: the log lists two deviations with no matching question. One rewords the `AUDGN` doc comment to "at least N axes". The other tests "round-trips" only through `Display`, because there is no parser before S6. Both are harmless and follow Q68. The second should be picked up by S6: its unit tests should parse `_>0:_` and `d>2:shp` back and compare with `Display`, so the round trip is actually tested.
2. [nit] doc/glossary.md:93: the glossary says "a variable with an optional lower bound, such as `d>0:shp`" without saying the bound is strict. Q68 makes it strict on purpose (`>` always rules out a scalar), so one clause there would stop `d>0` being read as "rank ≥ 0". This is optional: the glossary is not one of F4's files.

### S5 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 66 unit tests passed, 0 failed (3 of them new in S5). The `example` build fails with the same C type errors in IMPsimple.c as before; that failure comes from the legacy pipeline and was already there.

The AST in /home/jordy/Documents/imp-lang/imp_lang/src/ast.rs matches the Design's "The AST" section node for node: `Fundef::ret: Vec<Type>`, `Block::ret: Vec<Expr>`, `Assign::lhs: Vec<(Symbol, Option<Type>)>`, `Prf<Box<Expr>>`, `FoldFun` with `Option<Expr>` placeholders, and spans where the Design puts them. `type Type = ty::Type<Symbol>` and `Repr` with an empty `validate` are as planned. The "Done when" test `show_sample` in /home/jordy/Documents/imp-lang/imp_lang/src/ast/show.rs builds a tuple result, an annotated lhs (`i32[_] w, b = g(v);`), a comprehension with a lower bound and statements, a fold, a conditional with an empty then-branch, a rank-0 type, a debug_print and a prelude, and checks the whole text exactly. Indentation of nested blocks is correct. The printed syntax (`if c { } else { }`, `{ body | lb <= iv < ub }`, `fold(n, f(_, _), {..})`, `@prf(..)`, unsuffixed numbers read back as usize) matches what the legacy lexer and parser accept, so S6 can round-trip it. The prelude prints as `n = @selVxA([0], @shapeA(v));`, the form S8 expects.

Findings (most severe first):
1. [docs] doc/design/ast-refactor.md, Implementation log S5: the log lists deviations with no matching answered question: `show` format choices (constant suffixes, `// body` marker, multi-line block layout, bare fold printed as `f(_, _)`) and the `lib.rs` edit outside the step's file list. All are small and reasonable presentation choices, and `mod ast` cannot be avoided. The process does expect a question for each deviation, though. Fix: add one short answered question covering the `show` format choices, or have the user acknowledge them.
2. [nit] imp_lang/src/ast/show.rs:224 `constant`: the printed text does not always lex back as the same constant. A negative `I32(-3)` prints `-3i32`, which parses as a unary negation call rather than a constant. Float `NaN` and `inf` print text the lexer rejects. The parser never produces these, so nothing breaks today. The fn doc's claim "as the lexer reads it back" is slightly too strong; reword it or note the exception.
3. [nit] imp_lang/src/ast.rs:31,48,60: nothing says `Fundef::ret`, `Block::ret` and `Assign::lhs` are non-empty, and `Repr::validate` does not check it. An empty `ret` would print as `()`, which is not valid syntax. Fix: state "at least one" in the `///` docs. Optionally assert it in `validate`, which costs almost nothing and catches parser bugs in S6/S7.
4. [test nit] imp_lang/src/ast/show.rs:392: `show_constants_with_suffix` skips `F32`, `U32` and `I32`. U32 and I32 are covered by `show_sample`, so only F32 is missing. Add an F32 row to the table.

### F5 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 70 unit tests passed, 0 failed (66 before plus 4 new). The `example` build fails with C type errors in IMPsimple.c. That failure is pre-existing: it comes from the legacy pipeline, which this step does not touch.

Every F5 "Done when" item is met:
- The `///` docs on `Fundef::ret`, `Block::ret` and `Assign::lhs` say "At least one", and the `//!` header names Q70.
- `impl Repr for Program::validate` walks every fundef, its prelude, every block and statement, and all nested expressions: Cond, Call, Array, Prf (through `operands()`, which covers unary and binary), Tensor (lb, ub, body) and Fold (neutral, fun args, selection). It panics with the rule each time.
- The `constant` doc no longer claims every constant lexes back as itself (Q69).
- `show_constants_with_suffix` has an `F32` row.
- The new tests check that validate passes on the sample program and panics on an empty `Fundef::ret`, an empty `Block::ret` (comprehension body) and an empty `Assign::lhs` (inside a conditional branch). They match on the panic message, so they would fail if one of the checks were removed or reworded.
- No unplanned files are changed. The one deviation in the log (the tests live in show.rs) stays inside the planned files, so it needs no question.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast.rs:134,139: only the fundef check puts the function's name in its panic message. The block and assignment messages give the rule but not where it broke, so a parser or ATP bug is harder to find in a large program. Suggested fix: pass the fundef name (or a span) down to `validate_block` and `validate_assign` and add it to their messages.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/show.rs:413-452: no test covers the `shape_prelude` path of validate (`fundef.shape_prelude.iter().for_each(validate_assign)`). Clearing the prelude assignment's `lhs` would cover it. This is low risk because the code is a single line.

### S6 2026-12-09

Verdict: changes needed (one small span bug; everything else matches S6)

Tests: `scripts/test.sh` ran 100 unit tests and all pass. The `example` build fails with the same C errors in `IMPsimple.c` (`we_could_statically_figure_this_error_out`, `add__usize_d0_shp`). That failure is pre-existing and comes from the legacy pipeline.

"Done when" status:
- `scripts/run.sh --next <file> SCP` prints both `example/src/simple.imp` and `stdlib/src/stdlib.imp` and exits 0.
- A round-trip test covers each construct.
- A syntax error renders with a span (`t.imp:2:9`).
- `d>k` is stored as `min: k+1`, `>=` is rejected with a diagnostic, and `_>0:_` and `d>2:shp` display back unchanged.

The ports of `lexer.rs` and `operator.rs` are faithful apart from the intended changes: byte offsets, `Symbol`, and `NonAssociative`.

Findings (most severe first):

1. [bug] `imp_lang/src/parse/parser.rs:318-321` (the `Token::LParen` arm of `parse_binary`): a grouped expression keeps the inner expression's span, without the parentheses. Any binary operator or selection built on it gets a span that starts inside the `(`. I reproduced it: `fold(0, add, (a) + b)` underlines `a) + b`, and `(x)[0]` would underline `x)[0]`. This matters because spans are the point of W4, and later phases' diagnostics will inherit these ranges. Fix: in that arm, set `inner.span = lparen_span.to(rparen_span)`, and add a `(a + b) * c` case to `expression_spans_cover_the_source` (`imp_lang/src/parse.rs`).

2. [docs] `imp_lang/src/parse.rs` Limitations lists two inherited lexer bugs that have no `TODO.md` entry, which CLAUDE.md asks for:
   - Keywords are matched as prefixes, so `iffy`, `fnord`, `fold_sum` and a UDT `boolean` are mis-lexed.
   - An integer literal that is too large panics (`lexer.rs:255`, `parse().unwrap()`). I reproduced it with `99999999999i32`. It breaks the doc/conventions.md rule that panics are only for internal invariants, because this is user input.

   Fix: add both to `TODO.md`. The overflow is cheap to fix with an error token like the existing `NotANaturalNumber`.

3. [nit] Implementation log, S6: a few deviations have no recorded question. These are the fold-function fix (`f(_, _)` never parsed in legacy), the change of primitive-function folding from a panic to a diagnostic, and the edit to `phase.rs` (not in the step's file list). Each is well justified and small, so a one-line note is enough. `test_util.rs` is covered by the Testing decision in the Plan.

4. [nit] `imp_lang/src/parse/parser.rs:26-28`: user-facing messages print token `Debug` names, for example `found RBrace` or `found NotANaturalNumber("3.5")`. This is acceptable for a port, but a `Display` for `Token` (`` `}` ``) would read better. It is optional.

### F6 2026-12-09

Verdict: changes needed (small)
Tests: scripts/test.sh: 111 unit tests pass. `example` fails with the legacy C type errors in IMPsimple.c. That failure was there before this step and has nothing to do with it.

All three fixes work. A parenthesised expression's span now starts at `(`: `(a + b) * c`, `(x)[0]` and `(a)` are checked. The lexer reads a whole word first, so `iffy`, `fnord`, `fold_sum` and the UDT `boolean` are names, and `if`, `fold` and `bool` are still keywords. A scratch run of `fn f(boolean b, i32 iffy) -> i32 { fold_sum(iffy) }` at SCP prints it back unchanged. `99999999999i32` and a bare overflowing literal both give a diagnostic spanning the literal. The Limitations list in the header is updated. Nothing outside the planned files was changed.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:601: `min: k + 1` overflows when k is `usize::MAX`. `fn f(i32[d>18446744073709551615:shp] a) -> i32 { 1i32 }` panics with "attempt to add with overflow" in a debug build. This is the same failure F6 set out to remove (a literal panicking instead of giving a diagnostic), reached through the Q68 bound. Fix: use `k.checked_add(1)` and report a diagnostic on the bound's span. Add it to the `syntax_errors` table.
2. [docs] Implementation log, F6 "Deviations": no question records an answer for either deviation. Q71 only says the overflow panic is fixed in F6. The deviations are:
   - an overflowing literal outside an expression gets the generic diagnostic. For example, `i32[99999999999999999999999]` gives `expected an axis pattern, found IntegerOverflow("...")`, which leaks the token's Debug form.
   - a bare `NatValue` literal that overflows is also an error.
   Record them as a question and get them answered. A cheap alternative is a small helper that turns `IntegerOverflow` into the "does not fit its type" message wherever a token is unexpected, starting with `parse_axis`.
3. [design] /home/jordy/Documents/imp-lang/imp_lang/src/parse/lexer.rs:249: `-2147483648i32` is now rejected ("`2147483648i32` does not fit its type"), because unary `-` is a separate `neg` call. So `i32::MIN` and `i64::MIN` cannot be written as literals. Before F6 this panicked, so it is not a regression. The rule should still be decided and written down, for example as a header Limitation or TODO.md entry, or by folding `-` into a literal that follows it directly.
4. [test] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs:145-158: `boolean` is only tested at the lexer. The Plan calls it "a UDT `boolean`", so one round-trip snippet should use it as a parameter type, e.g. `fn f(boolean b) -> boolean { b }`. That would catch a parser regression in `parse_basetype`.
5. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/lexer.rs:254-258: `1e5f32` still lexes as `1` followed by the identifier `e5f32`. Exponent notation is not supported, and `F32Value(digits.parse().unwrap())` is fine only because `digits` holds nothing but digits and `.`. There is nothing to fix in this step. If exponents are ever wanted, they belong in the header's Limitations.

### F7 2026-12-09

Verdict: changes needed (small: docs and wording only; the parser behaviour is correct)
Tests: scripts/test.sh: 126 unit tests pass. The `example` build fails with the same C type errors in IMPsimple.c as before; that failure predates F7.

All F7 "Done when" items are met and tested in /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs:
- `-5i32`, `-2147483648i32` and `-9223372036854775808i64` parse to negative constants, and their spans include the `-`.
- `x - 1i32` and `x - -1i32` parse to `sub`, the second with constant -1.
- `-x`, `-(1i32)`, `-1u32` and `-1` stay `neg` calls.
- Out-of-range literals give a diagnostic.
- The `boolean` parameter/return snippet round-trips.

The fold sits only in prefix position, at the start of `parse_binary`, so binary minus is untouched. Unsigned and `usize` literals keep `neg`, as the Plan says. The lexer now stores the magnitude, and `signed_const` range-checks after the sign is known.

I also ran these through `-b SCP --next`, and they behave correctly:
- `x--1i32` gives `sub(x, -1i32)`.
- `-2147483648i32 * x` gives `mul(-2147483648i32, x)`.
- `-0.0` prints as `-0f32` and lexes back as -0.0.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/ast/show.rs:223-224: the `constant` doc still says "`-3i32` reads as a negation". Since F7 that is false: `-3i32` now lexes back as the constant. Q69's wording is out of date. Fix: drop that example and keep only NaN/infinity (and, if you want, `-1u32`-style values, which cannot occur anyway).
2. [docs] The Implementation log lists two deviations with no answered question:
   - Reals fold too. This one is defensible: the Plan says "numeric literal".
   - A signed literal too large for even `u32`/`u64` is still reported by the lexer, and both the message and the span omit the `-`. For example, `-4294967296i32` reports "integer literal `4294967296i32` does not fit its type" with the span starting after the `-`. For `-2147483649i32` the message and span do include the `-`, so the two cases are inconsistent.
   Fix: either record a question/answer, or make the parser re-anchor a lexer `IntegerOverflow` that follows a prefix `-`, so the span and text include the sign. That is about three lines in the `Token::Sub` arm. A test for that case would be cheap.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:316: the Plan and the parse.rs header say "`-` followed directly by" a literal. The code only checks the next token, so `- 5i32` (with a space) also becomes the constant `-5i32`. Either check that the spans are adjacent (`span_from.hi == span_to.lo`), or reword the header and Plan to say "the next token". There is no semantic harm either way, so this is a wording choice.
4. [nit] parser.rs:316-320: a side effect of making `-1i32` an atom is that `-1i32[0]` now parses as `sel(0, -1i32)` instead of `neg(sel(...))`. It is harmless for scalars and is not mentioned anywhere. A one-line note in the header would make it explicit.

### F8 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 130 unit tests passed, 0 failed. The `example` crate build fails with C type errors in the legacy pipeline (IMPsimple.c `incompatible type ... ImpArrayRaw`). That failure was already there and has nothing to do with F8.

I checked step F8 against the Plan and against Q73. Every "Done when" item is met:
- `-1u32`, `-1`, `- 1usize` and `-7u64` each give exactly one diagnostic. Its span covers both the `-` and the literal.
- `x - 1u32` and `x - 1` are still subtractions.
- `-x` and `-(1i32)` are still `neg` calls.
- The old F7 test that expected `-1u32` to be a `neg` call was updated.
- The `//!` header in /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs (lines 31-36) now describes the new rule. The implementation log lists no deviations, which is consistent with what I found.

I also ran edge cases through the new pipeline with `scripts/run.sh --next <file> SCP`:
- `x - -1`, `x * -1`, `- -1` and `-1u32 + x` are all rejected at the inner `-1`, as Q73 requires.
- A newline between `-` and `1` is still rejected, and the diagnostic spans both lines.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:328: a negated unsigned literal that is too big for its type, such as `-99999999999999999999999u32`, is lexed as `IntegerOverflow`. It therefore goes through the generic unary path and gets "integer literal ... does not fit its type", spanning only the literal, not the `-`. It is still an error, so nothing is wrong, but the message differs from the one for other negated unsigned literals. Leave as is, or add `IntegerOverflow` to the error branch if the message matters.
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs:219: no test covers an unsigned literal negated as the right operand of a binary operator (`x - -1`). It is rejected correctly today, but a test would guard the case where the binary and prefix paths meet. Suggest adding `x - -1` as a diagnostic case, spanning `-1`.

### S7 2026-12-09

Verdict: changes needed (small)
Tests: scripts/test.sh: 148 unit tests pass. The `example` build fails with C type errors from the legacy pipeline. That failure is pre-existing and outside S7.

All S7 "Done when" criteria have tests in /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs: `-> (i32, i32[_])`, a tuple result in a body and in both branches, `a, b = g(x);`, `i32 a, i32[_] b = g(x);`, `i32[_] y = x;`, `myty` annotations, `(x)` as grouping, and `(x, y)` rejected as an operand with its span. I also ran several programs by hand with `--next -b SCP`: mixed lhs, UDT lhs, a tuple-valued cond on an rhs, and lhs errors. All behave as the header says.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:224-237 (`parse_result`): parse time grows exponentially when a result starting with `(` holds nested conditionals. When no `,` follows, everything after the `(` is parsed and then parsed again from the checkpoint. A branch result inside that is also `(...)` doubles again at each level. Measured with `(if c { (if c { ... } else { c }) ...` nested n deep: n=14 takes 0.23 s, n=18 takes 2.8 s, n=22 takes 43 s. Generated code or deep nesting would hang SCP. Fix: do not re-parse. After `(` and the first expression, if no `,` follows, expect `)`, widen the span, then continue the usual postfix/binary-operator loop on that operand. That needs a `parse_binary` entry that takes an already-parsed primary.
2. [design] Implementation log, S7 "Deviations": the log lists four deviations, and no Questions entry covers any of them. Two of them need one:
   (a) `parse_body`'s checkpoint/backtrack loop is replaced by the `at_assign` lookahead scan. The Plan explicitly says that loop "stays". The reason given is sound (annotation errors such as `i32[>] a = x;` would otherwise be hidden), but it contradicts the Plan and needs a recorded answer.
   (b) A tuple at the end of any block, including a comprehension body, is accepted, and rejecting it is "left to TI". No TI step in the Plan lists this case. The Design's TI rule only rejects tuple *operands*, and a comprehension body's result is not an operand. So unless TI's Done-when gets a row for it (a tuple as a comprehension body or fold selection body is an error), this falls through to LOWER/CG. Record the question and add that test row to the TI step (S15).
3. [nit] parser.rs:224-237, parse.rs:289: a tuple result followed by an operator or a selection gives weak messages. `(x, y) + 1` gives "expected RBrace, found Add" and `(x, y)[0]` gives "expected RBrace, found LSquare". The test at parse.rs:289 locks in the weak message. After a tuple result, if the next token is not `}`, report "a tuple can only be the result of a block, not an operand" instead, as `parse_binary` already does.
4. [nit] parser.rs:291-302: `x[0] = 1;` is read as an annotated lhs and reports "expected an identifier, found Assign" at the `=`. That is acceptable, but "indexed assignment is not supported" would help users from other languages. Optional.
5. [nit] Plan step S7 lists only `scp/parser.rs`, but the header and tests are in `parse.rs`. The log notes this, as in earlier steps. Future steps should list `parse.rs` in the Plan.

### F9 2026-12-09

Verdict: pass (minor fixes suggested)
Tests: scripts/test.sh: 159 unit tests pass. `example` fails with the C type errors in IMPsimple.c (incompatible `ImpArrayRaw` vs scalar). These failures are pre-existing. Legacy CGC output for the HEAD (no-`let`) and converted `.imp` files differs only in generated-name numbering and line order. That is expected, because legacy families are `HashMap`s. So the legacy pipeline still reads the converted files as the Plan requires.

I checked every "Done when" criterion of F9, and each has a test in imp_lang/src/parse.rs:
- `let` with and without types, mixed, and with UDT annotations
- missing `let` reported at `y`
- tuple results in a body, both branches and a comprehension body
- `(x)` as grouping
- the four tuple-operand errors, with spans
- both `.imp` files round-trip
- 30-deep nesting parses in under a second

The parser is a real one-pass design: `at_assign` and the checkpoint are gone, and `parse_paren` is shared by `parse_result` and the `(` prefix parselet. Manual runs behaved as intended: a nested tuple/grouping mix in a cond lhs, `letter` as a name, `(x, x) == x`, and `let = 3;`.

Findings (most severe first):
1. [docs] doc/design/ast-refactor.md, Implementation log F9 "Deviations": none of the four deviations has a matching answered question. Q74/Q75 do not cover them. The one that changes behaviour is that the missing-`let` diagnostic only fires before `=`. Fix: add a question, for example Q76, recording that the user accepts these four deviations, or fix finding 2 and drop that deviation.
2. [nit] imp_lang/src/parse/parser.rs:221-233 (`parse_body`): `a, b = g(x);` without `let` gives "expected RBrace, found Comma" at the `,`. `y: i32 = x;` likewise gives "found Colon". These are the likeliest mistakes for users of the old syntax. Fix: in `parse_body`, when a one-element result is followed by `,` or `:`, report the same "an assignment starts with `let`" diagnostic. A result cannot be followed by those tokens legitimately, so this needs no look-ahead or backtracking.
3. [docs] doc/glossary.md:49: the shape-prelude entry still shows `d = @dimA(a)` and `n = @selVxA([0], @shapeA(b))` without `let`. The log says the glossary was updated, and Q74 says the prelude prints as `let n = ...`. Fix: add `let` to both examples.
4. [test] imp_lang/src/parse.rs, `keywords_are_whole_words`: it has no `let` or `letter` row, although `let` is the new keyword this step adds. Fix: add `("let", Token::Let)` and `("letter", Identifier)`.
5. [nit] imp_lang/src/parse.rs, `selection_result_is_not_an_annotation`: its doc comment ("`a[i]` looks like a type") describes the removed prefix-annotation ambiguity. Under Q74 the test guards nothing specific. Fix: reword it as a plain selection-result test, or delete it.

Design-level: none. The Q74 grammar removes the ambiguity cleanly: a block item is a statement iff it starts with `let` or `debug_print`, and one token of look-ahead is enough everywhere.

### F10 2026-12-09

Verdict: pass

Tests: `scripts/test.sh` gives 167 unit tests passed, 0 failed. The `example` build fails with the same legacy C type errors in IMPsimple.c as before F10. That failure is pre-existing and comes from the legacy pipeline, which F10 does not touch.

Step F10 meets all of its "Done when" criteria. The AST matches Q76: `ExprKind::{Tuple, Proj}`, `Block::ret: Box<Expr>`, `Fundef::ret: ValueType<Symbol>`, and a single-name `Assign`. `validate` checks the length of a tuple and of a tuple return type. The `(` handler in the parser still parses in one pass. Postfix `.N` produces `Proj`. A `let` with several names expands to `scp1`, `scp2` and so on, with the right spans. The missing-`let` diagnostic now also fires before `,` and `:`. The `let`/`letter` rows were added and `selection_result_is_not_an_annotation` was deleted. The glossary is updated, and `PhaseId` is new in `phase.rs` while legacy keeps its own. I also ran some programs by hand: nested expansions inside a conditional branch and a comprehension body give `scp1`, `scp2`, `scp3` and print correctly. `let a, = ...` and `(x, x,)` give sensible errors.

Findings (most severe first):
1. [design] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:283: a clash with a user's own `scp1` silently changes what the program means; it is not reported. `let scp1 = x; let a, b = g(x); scp1` now returns the tuple instead of `x`. Q76 accepts clashes for now, but the effect is a silent miscompile, not just an ugly name. Suggested cheap fix: have the parser (or `LOWER`) reject any user name that matches the fresh-name pattern, or record a TODO.md entry that names the miscompile.
2. [docs] Implementation log, F10 deviations: two of the logged deviations have no matching answered question. The first is that `t.0.1` is a parse error and must be written `(t.0).1`. The second is that `show` puts parentheses around some projection operands, for example `([x]).0`. Both are harmless: tuples are flat, so `t.0.1` could never type-check anyway, and arrays already accepted no postfix operator before this step. Suggested fix: add one Q line recording that they are accepted. Separately, Q77 is still marked "to be confirmed" by the user.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:507: a tuple index with a leading zero is accepted silently and normalised, so `x.01` parses and prints as `x.1`. Rust rejects this. Suggested fix: reject the index when its source text has a leading zero, or leave it as is and note it in the header's edge cases.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:221: `fn f() -> i32 { a, b }`, a tuple result written without parentheses, now reports "an assignment starts with `let`". The likelier intent is a missing `(`. The Plan asks for this behaviour; consider adding a hint to the message.
5. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast.rs:8: the header says `validate` checks only that a tuple has at least two elements. It also checks the tuple return type, as the doc on `validate` at line 123 says.

Not raised as findings because they predate F10: `[x].0` and `[x][0]` fail with "expected RBrace, found Dot", since `parse_expr` never calls `parse_operators` after an array, conditional or comprehension.

### F11 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 171 unit tests passed, 0 failed. The `example` build fails with the same legacy IMPsimple.c C type errors as before. That failure was already there and is in the legacy pipeline, which F11 does not touch.

Step F11 meets all three "Done when" criteria:
- (3) `/home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs` `parse_proj` checks the index's source text. `x.01`, `x.00` and `x.007` are rejected at the index span. `x.0` and `x.10` parse and print correctly. `x.0_1` and `x.1usize` were already rejected.
- (4) `parse_body` adds the hint "a tuple result needs parentheses, `(a, b)`" when the result is followed by `,`. I checked it by hand in a body, in a conditional branch, and after a non-name result (`x + 1, y`).
- (5) The `/home/jordy/Documents/imp-lang/imp_lang/src/ast.rs` header now says `validate` checks the length of both tuples and tuple return types.

The parse.rs header edge cases match the code. The new tests in `/home/jordy/Documents/imp-lang/imp_lang/src/parse.rs` (`tuple_index_with_leading_zero_is_a_diagnostic`, `result_before_comma_hints_at_tuple`, and the `t.10` row in `projections`) check both the message and the span, so they would fail if the behaviour broke. I found no unplanned changes in F11's files that I could attribute to this step.

Findings (most severe first):
1. [docs] doc/design/ast-refactor.md, Implementation log, F11: the log says 170 of 171 tests pass and that `let_with_several_names_expands` fails. Today all 171 pass, because the out-of-step `PhaseId` change to `__parse1` now matches the test. Suggested fix: update the test line so it does not describe a failure that no longer exists.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:225: the hint always shows `(a, b)` whatever the user wrote, so `{ x, y }` gets the hint `(a, b)`. It also appears for `a, b = g(x);`, where the real cause is the missing `let` (the logged deviation). The hint is acceptable as a fixed example; the alternative is to word it as "wrap a tuple result in parentheses". The logged deviation has no Q line. It follows the Plan text, though, because the result is followed by `,`, so no question is needed. It does change the exact message that F10's "Done when" quoted for `a, b = g(x);`.

No design-level problems found in this step.

### S8 2026-12-09

Verdict: changes needed (one design-level gap to resolve or record; the port itself is faithful)
Tests: scripts/test.sh reports 180 unit tests passed, 0 failed. The `example` build fails with C type errors from the legacy pipeline, which existed before this step. Running `--next -b ATP` on example/src/simple.imp and stdlib/src/stdlib.imp exits 0. Both CTP header examples are rejected with spans (`foo` at its parameter `i32[d1:shp1,d2:shp2] a`, `bar` at the whole fundef). The ATP header example prints `let n = @selVxA([0], @shapeA(v));`. All "Done when" criteria are met.

Findings (most severe first):
1. [design] imp_lang/src/tp/analyse_tp.rs:87-89 (`var = || ... ExprKind::Var(param.name)`): the prelude now names the parameter by its name. Legacy used `Id::Arg(index)`, so this is a new risk, not one the port inherited. When a pattern variable has the same name as a parameter, a later prelude statement reads the pattern variable instead of the parameter. Reproduced with `--next -b ATP`:
     `fn f(i32[a, n] a)` gives `let a = @selVxA([0], @shapeA(a)); let n = @selVxA([1], @shapeA(a));`
     `fn f(i32[d:s] d)` gives `let d = @dimA(d); let s = @shapeA(d);`
   The S13 plan lowers the prelude "as ordinary statements" with a name-scoped env. So the second `a` and the `d` in `@shapeA(d)` would resolve to the new scalar, not the parameter, and the code is silently wrong. Legacy CTP has a related quirk, ported as is (validate_tp.rs:62): it adds parameter names to `defined`, so in `fn f(i32[d:s] d) -> i32[d:s]` the `d` counts as already bound and is not counted as a capture. Two possible fixes:
   - Have CTP report a diagnostic when a pattern variable has the same name as a parameter. This is simple and also fixes the CTP quirk.
   - Have LOWER resolve the parameter reference in the prelude by index.
   Either way, add a question to the design doc (or a TODO.md entry) so S13 does not inherit this.
2. [docs] doc/design/ast-refactor.md, Implementation log S8: two of the three deviations have no answered question. The other is covered by the Plan's "`ShapeFacts` dropped":
   - CTP reports an unconstrained return rank at the whole fundef span.
   - Prelude assignments carry no `usize` annotation.
   Both choices are reasonable (shape variables are not scalars, and types have no spans), but under the workflow each needs a recorded Q.
3. [nit] imp_lang/src/tp/validate_tp.rs:106-119: an unconstrained return rank is reported at `fundef.span`, which covers the whole body. For a long function the diagnostic marks every line. A cheaper alternative is to point at the last parameter, or at the span from the fundef's start to its body. The best option is a span on `Fundef::ret` when the AST next changes.
4. [test] imp_lang/src/tp.rs tests: no test has a pattern variable with the same name as a parameter. Add one when finding 1 is resolved. Coverage is otherwise good: ordering, repeats, wildcards, constant ranks, the tuple return type, and the multi-capture span all have tests.

No other issues found. Both headers follow doc/conventions.md and match the code, the ported logic matches legacy case by case, no state is kept between fundefs (each fundef gets fresh locals), and lib.rs changes only what the Plan names.

Files reviewed: /home/jordy/Documents/imp-lang/imp_lang/src/tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp/analyse_tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs

### F12 2026-12-09

Verdict: pass

Tests: scripts/test.sh gives 187 unit tests passed, 0 failed. The `example` build fails with the same legacy C type errors in IMPsimple.c as before. That failure is pre-existing and not caused by F12.

Every "Done when" criterion is met and covered by a unit test:
- `fn f(i32[a, n] a)` and `fn f(i32[d:s] d)` are rejected by CTP with the Q79 message at the parameter's span.
- `fn f(i32[n] a, i32[n] b)` is still accepted.
- The `bar` return-rank error points at `i32[d:shp]`.
- `ret_span` covers `(i32, i32[_])` (parse.rs test).

I also ran some extra cases through `--next` to ATP. `fn f(i32[a] b, i32[a] a)` gives two diagnostics, one at each parameter, as the header documents. A tuple return with two bad ranks gives two diagnostics, both on the whole tuple. A parameter name no longer binds a rank: `fn f(i32 d) -> i32[d:s]` is rejected, and a test covers it.

Findings (most severe first):
1. [docs/design] imp_lang/src/tp/validate_tp.rs:8-9, 127-149: the header says CTP establishes "no pattern variable has the same name as a parameter", but only parameter types are checked. Both of these pass CTP and ATP:
   - `fn f(i32[n] x) -> i32[x] { x }`
   - `fn f(i32[d:s] x) -> i32[d:x] { x }`

   Q79's reason applies here too: `x` is an array but is used as a scalar in a pattern. Under S13's rule "unknown signature names become `_`", LOWER would silently turn `i32[x]` into `i32[_]`. It could also resolve the name to the parameter's VarId, depending on how S13 does the lookup.

   Fix: either run the same name check on the return type (report at `ret_span`), or reword "Establishes" to say "in parameter types" and record the return-type case as an open question for S13.
2. [docs] imp_lang/src/tp/analyse_tp.rs:7-9: ATP's prelude refers to parameters by name, and it is only correct because CTP now rejects the Q79 collision. The header's "Runs: after CTP" does not state that it depends on this. Suggest adding "Requires: no pattern variable is named like a parameter (CTP, Q79)", so the invariant it assumes is written down.
3. [nit] validate_tp.rs:139-146: an error inside a tuple return type always points at the whole tuple, and there is one duplicate diagnostic per bad element. This is acceptable because types have no spans, but per-element spans would be a cheap improvement when `Type` gets them.
4. [nit] Implementation log F12: the two listed deviations have no matching question. Both are trivial file placements:
   - the edge cases are in the validate_tp.rs header instead of tp.rs;
   - the `ret_span` test is in parse.rs.

   Both are reasonable, and I see no need for a question.

Files reviewed: imp_lang/src/tp/validate_tp.rs, imp_lang/src/tp.rs, imp_lang/src/ast.rs (`Fundef::ret_span`), imp_lang/src/parse/parser.rs (`parse_fundef`, `parse_ret`), imp_lang/src/parse.rs (`ret_span_covers_the_return_type`), imp_lang/src/ast/show.rs (fixtures).

Scratch programs are in /tmp/claude-1000/s/156290792230/scratchpad/f12/.

### F13 2026-12-09

Verdict: pass, provided the user confirms Q81. The code faithfully implements Q81 (b). The open points are the decision itself and a few small gaps.
Tests: scripts/test.sh: 194 unit tests passed, 0 failed. The `example` crate fails with C type errors in IMPsimple.c. That failure is pre-existing: legacy codegen, which this step does not touch.

Findings (most severe first):
1. [design] doc/design/ast-refactor.md Q81: the step's text ("the Q79 name check also on the return type") was replaced by a new language rule: dependent return extents (`-> usize[n]` with `usize n`, `-> i32[o:sv]`). The fixer chose this rule, marked "to be reviewed by the user". CLAUDE.md says language-level decisions go to the user. The rule has real consequences: it treats a parameter's value as a shape, while LOWER then turns it into `_` (TODO.md records this). The deviation is logged and matched by Q81, but the user should confirm (b) before S13 builds on it.
2. [design/nit] imp_lang/src/tp/validate_tp.rs:147: the return-type error reuses the Q79 text "pattern variable `x` has the same name as a parameter". That text contradicts the rule: having the same name is allowed (`-> usize[n]` passes), and only the use is wrong. The user cannot tell what to fix. Example: `fn f(usize[o] sv, ...) -> (i32[o:sv], usize[sv])` reports "`sv` has the same name as a parameter", though `o:sv` in the same signature is accepted. Suggested fix: a dedicated message, e.g. "parameter `x` is used as an extent but is not a scalar" / "... as a shape but is not a vector" / "... as a rank". The tests at tp.rs:96 would need the new text.
3. [bug, minor] validate_tp.rs:197: "rank-1 parameter" is checked as exactly one `Extent` axis. A vector written as a constant-rank segment is rejected: `fn f(usize[1:s] sv, i32[1:q] a) -> i32[1:sv]` gives the error, even though `sv` has rank 1. Either also accept `Segment { rank: Rank::Const(1), .. }`, or document this in the header's edge cases.
4. [docs] validate_tp.rs:31-38: the header lists "Element types are not checked" (`fn f(bool b) -> i32[b]` is accepted, as I checked). It does not mention that a shape vector's length is not checked against the segment rank: `fn f(usize[2] sv, i32[3:q] a) -> i32[3:sv]` is accepted. Add this to Limitations, or note it in TODO.md together with the dependent-extent item.
5. [test] tp.rs:85-109: there is no test for a parameter used as a segment's rank on its own, without the second error. The header lists this as rejected, but it is covered only indirectly by `fn f(i32 d) -> i32[d:s]`, which expects two errors. A case like `fn f(usize n, i32[d:s] a) -> i32[n:s]` would check that branch (validate_tp.rs:190-194). Optional: a case with a misused name inside a tuple element where the other element uses the name validly.

Everything else checks out:
- All "Done when" criteria are met: both rejections give the Q79 message at `ret_span`, and `fn f(i32[n] x) -> i32[n] { x }` is accepted.
- The analyse_tp.rs "Requires" header is present.
- "Establishes" covers both the parameter rule and the return-type rule.
- The rejection is reported once per name.
- No unplanned files were changed, apart from the TODO.md entry that Q81 calls for.

Files: /home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp/analyse_tp.rs, /home/jordy/Documents/imp-lang/TODO.md

### F14 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 198 unit tests passed, 0 failed. The `example` crate fails to build with C type errors in IMPsimple.c. That comes from the legacy pipeline, which this step does not touch, so it was failing before this change.

F14 meets its plan and every "Done when" criterion:
- **(2) Three messages:** `Misuse` has the three messages, each reported at `ret_span`. The parameter-side Q79 message is unchanged.
- **(3) Rank-1 parameters:** `is_vector` accepts exactly one extent axis, or exactly one segment with `Rank::Const(1)`.
- **(4) Limitation:** the shape-vector length limitation is in the header.
- **Tests:** `/home/jordy/Documents/imp-lang/imp_lang/src/tp.rs` covers each message at `ret_span`, `-> i32[n:s]` giving only the rank message, the `usize[1:s] sv` case being accepted, and a tuple return with one bad and one valid use giving one diagnostic. `error_at` requires exactly one diagnostic, so these tests would fail if a duplicate error came back.

The implementation log lists one deviation: a parameter used as a return rank no longer also gets the "unconstrained return rank" error. No answered question covers it, but the plan's own "Done when" ("`-> i32[n:s]` alone giving the rank message") requires it, so it is in scope.

Findings (most severe first):
1. [design] `/home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs:218`: a scalar parameter of any element type is accepted as an extent. `fn f(f32 n) -> i32[n] { [1i32] }` passes `CTP` (I ran it). The header documents this ("Element types are not checked"), and `LOWER` turns the extent into `_` anyway, so nothing breaks today. But an `f32` or `bool` extent is meaningless. Add a TODO.md entry so type checking catches it once dependent return shapes are kept, or require `usize` here, which is cheap.
2. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs:147`: one mistake can produce two diagnostics, one at the parameter and one at the return type. Example: `fn f(i32[n] n) -> i32[n]` gives the Q79 error at the parameter and then "used as an extent but is not a scalar" at the return type. Both are true, so this is acceptable. If one diagnostic per user error is the goal (as for `TI`), skip return-type misuse checks for names that already failed Q79.
3. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs:148`: results are deduplicated per name, not per (name, misuse). In `fn f(i32[2,3] x) -> i32[x, d:x]`, only the extent misuse of `x` is reported, not the shape misuse. This matches the header's "once per name" and is acceptable; listed only so it is a deliberate choice.

The source of my extra trial programs is in `/tmp/claude-1000/s/156290792230/scratchpad/`.

### F15 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 201 unit tests pass. The `example` build fails with C type errors in IMPsimple.c. That failure is pre-existing: `example` is still built by the legacy pipeline, which this step does not touch.

Step F15 matches its plan and Q82. The plan named two files, `imp_lang/src/tp/validate_tp.rs` and `imp_lang/src/tp.rs`, and the diff touches nothing else in this step.

What I checked:
- **All "Done when" criteria are met.**
  - `fn f(f32 n) -> i32[n]` and `fn f(i32[o] sv, i32[o:s] a) -> i32[o:sv]` are rejected at `ret_span` with the new messages.
  - `fn f(usize n) -> usize[n]` and `fn f(usize[o] sv, i32[o:s] a) -> i32[o:sv]` are still accepted.
  - `imp_files_pass_atp` covers `simple.imp` and `stdlib.imp`.
- **The order of checks is right.** In `misused_params`, the rank check comes before the base-type check in both the extent and the shape branch. So a parameter that has both the wrong rank and the wrong base type gets only the rank message. The new test row `fn f(i32[o, p] sv, ...)` pins this.
- **Ad hoc runs with `scripts/run.sh --next <file> CTP`:**
  - `fn f(f32 n, bool m) -> (i32[n], i32[m], i32[2:n])` gives one diagnostic per name across the tuple elements, with the base-type message for `bool m` as well.
  - `fn f(u32[_] sv, i32[1:s] a) -> i32[1:sv]` is rejected with the shape/`usize` message at the return type.
- **The `//!` header is accurate.** "Establishes" now says "a rank-0 `usize` parameter … a rank-1 `usize` parameter". "Element types are not checked" is gone, and the new edge-case bullet matches the code and the tests.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md, Implementation log F15: the one deviation listed (the rank message wins over the base-type message) has no question of its own. The answer to Q82 covers it only indirectly, through the accepted "once per name" rule from F14. Add a sentence to Q82 saying the rank message wins, so a later reader does not have to infer it.
2. [design, pre-existing from F14] /home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs, `misused_params`: a segment of constant rank 0 (`usize[0:s] n`) is in fact a scalar. Used as an extent, it still gets "is not a scalar", because the check is purely syntactic. The same applies to `usize[0:s, 3] sv` used as a shape. This is unlikely to matter in practice; it could be listed under Limitations.

### S9 2026-12-09

Verdict: changes needed

Tests: `scripts/test.sh` passes all 205 unit tests (4 of them new in S9). The `example` crate fails to build with C type errors from the legacy pipeline. That failure was there before S9 and is outside this step.

S9 meets its "Done when" criterion. `ir/show.rs::tests::show_after_each_fundef_mut` builds a hand-made `IR<Untyped>` with a comprehension, resolved, unresolved and wrapper calls, a fold, a cond, a tuple, a projection, a debug print and an annotation. It runs `each_fundef_mut` and checks the exact `show` text. The node types in `ir/{inv,program,vars,fundef_mut}.rs` match the Design and Plan field for field. `Vars::fresh` exists only for `Untyped` and `fresh_typed` only for `Typed`, as planned.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/ir/show.rs:110, :70, :72: `show` panics on an out-of-range id.
   - Where: `Names::get` indexes `self.0[v.index()]`, `resolved_callee` indexes `p.fundefs[*udf]`, and it calls `.expect` on the family lookup.
   - Why it matters: at a breakpoint the driver calls `p.show()` before the validator and outside `catch_unwind` (/home/jordy/Documents/imp-lang/imp_lang/src/driver.rs:159). Q63 exists so that `-b` can still show a malformed result. With this code, a stray `VarId` from another fundef, or a bad `FundefId`/`FamilyId`, gives a bare panic: no show text and no validator message. The IR is the first representation with ids, so this is where Q63 starts to matter.
   - Fix: print out-of-range ids as placeholders (`?v12`, `?fundef7`, `?family3`). In debug builds, a `VarId` whose `owner` differs from the fundef could print with a marker. Add a test that shows a broken fixture.
2. [docs] Implementation log, S9 "Deviations": there are four deviations and none has an answered question in Questions:
   - the new public trait `ShowInv`;
   - the show format choices: `fn f@0`, the `// annotation:` lines, `<error>`, and a resolved `CallTarget` printed as its `Callee`;
   - the visibility changes in `ast.rs` and `ast/show.rs`, which are outside the step's file list;
   - `sample()` exported as `pub(crate)`.
   They look reasonable, but the process requires a recorded answer. Add one Q entry, or get the user's sign-off.
3. [test] /home/jordy/Documents/imp-lang/imp_lang/src/ir/show.rs:456-459: the fixture's `add` family has no UDFs (`vec![]`), yet `sum@1`'s fold calls `add@wrapper`. S12 must pass this same fixture through the validator. If the validator checks that a family is non-empty, or that a `Callee::Wrapper` family has UDFs, then S12 has to weaken the rule or change the fixture. Give `add` a real UDF now so the fixture is valid IR.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ir/show.rs:166-168: the header lists the pattern variables by their `VarId` names, not by their `pattern_vars` keys (`Symbol`). Two keys bound to one `VarId`, or a key whose variable has a different name, cannot be seen. `n=n#2` style would show the map itself.
5. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ir/show.rs:188-192: types are printed only on `Let` lhs. The inferred types of parameters (`VarInfo::ty`, which can differ from the declared `Param::ty`) and of comprehension `iv`s never appear in either invariant. `-b TI`/`-b DR` will want them.
6. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ir/show.rs:95: temporaries print as `_<idx>`. A source name that looks like `_7` would print the same. This is harmless as long as the lexer rejects such names, but nothing checks that.
7. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ir/vars.rs:90-100: `Index<VarId> for Vars` does not compare `v.owner()` with `self.owner` in debug builds. A `debug_assert_eq!` there would catch an id from another fundef at the point of misuse, not only in the validator. This is cheap and in the spirit of the Design's owner field.

### F16 2026-12-09

Verdict: changes needed (docs/process only; the code meets F16)
Tests: scripts/test.sh: 210 unit tests pass. `example` fails with C type errors from the legacy pipeline. That failure is pre-existing and outside this step. I tried `cargo test --release --lib ir::` to check the release-build paths, but it does not compile because of a pre-existing legacy error: `imp_lang/src/legacy/cg/rename_fundefs.rs:105` reads `self.used_names`, which does not exist in release builds. So I checked the `#[cfg(not(debug_assertions))]` branches by reading them only. They look correct.

All five items and every "Done when" criterion are met:
- (1) A bad `VarId`, `FundefId` or `FamilyId` prints as `?v12`, `?fundef7` or `?family3`. `show` has no unguarded indexing left: it reads types through `Vars::get`, and `p.fundefs[udf]` is behind a range check.
- (3) `sample()` now has `add@2` in the `add` family.
- (4) The header prints the map, for example `n=n#2, m=n#2`.
- (5) Parameter and index-vector types are printed and tested with a `Typed` fixture.
- (7) `Index` and `IndexMut` assert the owner, with a `#[should_panic]` test.

The `//!` header in show.rs matches the code.

Findings:
1. [docs] doc/design/ast-refactor.md, Implementation log F16: three logged deviations have no matching answered question. Q83 only covers S9's deviations.
   (a) The new public API `Vars::get(v) -> Option<&VarInfo>`. It returns `None` for a foreign `VarId` only in debug builds; in release it silently returns another fundef's variable. S12's validator will probably use it, so this difference between builds should be accepted on purpose.
   (b) A foreign `VarId` prints as `?v0@fundef1` instead of "its name plus a marker", which is what the Plan says.
   (c) The format chosen for parameter and index-vector types.
   All three choices look sound to me; (b) is better than the Plan's wording. Suggested fix: record a question (or add the three to an existing one) and get the user's answer.
2. [test] imp_lang/src/ir/show.rs:448-461: in `sample()`, `sum@1`'s comprehension uses `_1 = 0i32` (an i32 scalar) as its lower bound, while the upper bound `_2 = @shapeA(x)` is a usize vector. The Design's validator rules (Design section "Validators") are structural, so S12 will accept this. But `sample()` is meant to be the valid fixture for later steps, and later typed checks would reject it. Suggested fix: use a separate `usize` vector `[0]` for `lb`, or drop `lb`.
3. [test] imp_lang/src/ir/vars.rs:110-116: the owner assert in `IndexMut` has no test; only `Index` is covered. It is trivial, but a one-line `#[should_panic]` test would cover it.
4. [nit] imp_lang/src/ir/vars.rs:102,113: the `#[cfg(debug_assertions)]` around `debug_assert_eq!` is needed, because `VarId::owner()` only exists in debug builds. A short comment saying why would stop someone from removing it as redundant.

Files reviewed: /home/jordy/Documents/imp-lang/imp_lang/src/ir/show.rs, /home/jordy/Documents/imp-lang/imp_lang/src/ir/vars.rs

### F17 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 211 unit tests pass. All 10 `ir::` tests pass in debug, including the new `index_mut_with_another_fundefs_var_panics` (should panic). The `example` build fails with C type errors from the legacy pipeline (IMPsimple.c). That failure was there before this step and is outside it.

F17 meets every "Done when" criterion. The implementation log lists no deviations, which matches the diff.
- (2) In `sample()`, `sum@1` now builds its lower bound from `Const::Usize(0)` wrapped in an `Expr::Array`, giving `_3 = [_2]`. The expected text has been renumbered to match: `_1 = 0i32; _2 = 0; _3 = [_2]; _4 = @shapeA(x); ... { x | _3 <= iv < _4 }`.
- (3) The `#[should_panic]` test at /home/jordy/Documents/imp-lang/imp_lang/src/ir/vars.rs:159-167 writes through `vars[foreign].kind = ...`, so it really goes through `IndexMut`. It is gated on `cfg(debug_assertions)`.
- (4) Each `#[cfg(debug_assertions)]` around an owner check has the comment "`VarId::owner()` exists only in debug builds." This holds in `get` (line 63), `Index` (line 102) and `IndexMut` (line 113). The cfg is required, not redundant: without it `debug_assert_eq!` would not compile in release builds, because the method does not exist there.

Findings:
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/ir/show.rs:463: `sum@1`'s fold is still badly typed. The selection body returns the whole parameter `x` (`i32[_]`) instead of an element (`x[iv]`), and `iv` is never used. The family being folded is `add(i32, i32)`. F17's stated aim was to keep the fixture "valid for later typed checks", and this is the same kind of defect as the lower bound it just fixed. It will show up once S12 or S14 type-check the fixture. Suggested fix: in the body, add `e = @selVxA(iv, x)` and return `e`. This could be deferred to S12, where the fixture first has to pass the validator.

### S10 2026-12-09

Verdict: pass

Tests: scripts/test.sh: 216 unit tests pass. `example` fails with the same C type errors in IMPsimple.c as before. That failure is pre-existing and comes from the legacy pipeline.

S10 matches the Design and the Plan. All three "Done when" criteria have tests:
- A recording `Visit` checks the exact use/def sequence for both fixture fundefs, plus bound `FoldFun` args.
- `rewrite_stmt` inserts and deletes statements, also in a nested comprehension.
- `defs` maps each `Let` lhs to its rhs.

The use/def lists in `walk_*` and `walk_*_mut` match the Design's list exactly. Every node is destructured without `..`, `Prf` operands go through the exhaustive `operands()`/`operands_mut()`, and parameters are correctly not visited. Nothing unplanned was changed: only the `ir/visit.rs`, `ir/visit_mut.rs` and `ir/clone.rs` modules are new, plus their wiring in `ir.rs`.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:30-44, tests at :70: the `Cond` and `Fold` arms of `defs_in_expr` are never exercised. In `sample()`, the `Cond` branches in `sum@1` and the fold's selection body contain no `Let`s; only `f@0`'s comprehension body does. Deleting either arm would not fail a test, and both arms are exactly the nested cases `defs` exists for. Fix: add a `Let` inside a `Cond` branch and inside the fold body (in a local fixture, so the S9 show text is unchanged), and assert `defs` finds both.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:43: `defs_in_expr` matches `Expr::Call { .. }` and `Expr::Proj { .. }` with `..`. This breaks the Q10 rule ("walks destructure every node without `..`"). If a field holding a `Block` were ever added to `Call`, `defs` would miss it silently instead of failing to compile. Fix: write out the fields (`Expr::Call { callee: _, args: _ }`, `Expr::Proj { tuple: _, index: _ }`).
3. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/ir/visit.rs:10-11: the header states the walk order for `Let`, comprehension and block, but not for a fold: `neutral`, then bound args, then the selection. The Implementation log does give the fold order. Fix: add it to the header.
4. [docs] Implementation log, S10: the "Deviations" entry (walk order, and `defs` hand-written instead of a `Visit`) has no matching question. Neither is really a deviation. The Design leaves the order open, and the chosen order (rhs before lhs, iv before body) is the one the Design's CF and TI examples assume. Fix: record both as choices, not deviations, or add a short answered question so the order becomes a documented contract that later phases (CF, TI, DCR) can rely on.
5. [design, minor] /home/jordy/Documents/imp-lang/imp_lang/src/ir/visit.rs:44 and /home/jordy/Documents/imp-lang/imp_lang/src/ir/visit_mut.rs:46: `Visit` and `VisitMut` both define `visit_def(VarId)`. A struct that implements both traits gets an ambiguous `self.visit_def` call, and must write e.g. `VisitMut::<Typed>::visit_def(self, v)` instead. The Design's DCR avoids this by using a separate `HasPrint` struct, so nothing breaks today. Consider naming it `visit_def_mut` in `VisitMut`, for symmetry with `visit_use_mut`.

### F18 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 217 unit tests passed, 0 failed. The `example` build fails with C type errors in IMPsimple.c. That failure is pre-existing: `example` is still built by the legacy pipeline, which this step does not touch.

All four parts of F18 are done and match Q85:
- (1) `/home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs` has a new test, `defs_finds_lets_in_cond_branches_and_fold_bodies`. It builds its own fixture with a `Let` in a `Cond` branch (`a`) and one in a fold's selection body (`b`), so `sample()` and its show text are unchanged. It meets "Done when": if the `Cond` arm is folded into the no-op arm, `map[a]` becomes `None` and the test fails. If the `Fold` arm is, `map[b]` becomes `None` and it fails too. Both variables are inside the map's range because later variables are written. I checked this by reasoning through the code, not by running the mutation; the implementer reports running it by hand.
- (2) `defs_in_expr` now writes out every field of `Call { callee: _, args: _ }` and `Proj { tuple: _, index: _ }`. No `..` is left in clone.rs.
- (3) The header of `/home/jordy/Documents/imp-lang/imp_lang/src/ir/visit.rs` now gives the full walk order of Q85, including the fold (neutral, then bound args, then selection). The walk functions follow that order.
- (5) `VisitMut::visit_def` is renamed to `visit_def_mut` in `/home/jordy/Documents/imp-lang/imp_lang/src/ir/visit_mut.rs`, along with its two call sites in `walk_stmt_mut` and `walk_tensor_mut`. No other code uses the old name, and the Design's `VisitMut` sketch already uses `visit_def_mut`.

No unplanned files were changed. The Implementation log lists no deviations, and I found none.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md:697: the Design's `Visit` sketch describes `visit_def` as "a Let lhs, a param, or an iv". The code and the bullet list below the sketch (around line 734) both say parameters are not visited. The bullet also names only `visit_def`, not `visit_def_mut`. This text was already there before F18. Fix: change the comment to "a Let lhs or an iv" and mention `visit_def_mut` in the bullet.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:1: the `//!` header says "Reading and copying definitions", but nothing in the module copies yet. `clone_block_fresh` comes in S11, so this resolves itself then. No action needed now.

### S11 2026-12-09

Verdict: pass. Two small follow-ups are worth doing: findings 1 and 2.
Tests: `scripts/test.sh` ran 221 unit tests, all passing. The `example` build fails on C type errors in `IMPsimple.c`. That failure was already there: it comes from the legacy pipeline, which this step does not touch.

Findings (most severe first):
1. [test] `/home/jordy/Documents/imp-lang/imp_lang/src/ir/rebuild.rs:219` `identity_rebuild_keeps_the_show_text` cannot catch a default walk that loses or mangles nodes. Its "before" text comes from `ToTyped`, which uses the same default walk. So if `rebuild_block` dropped statements, swapped `then` and `els`, or turned a `Tuple` into an `Array`, both texts would be wrong in the same way and the test would still pass. The sites test only catches lost `Call`/`Fold` nodes. Suggested fix: also compare against a text the walk did not produce. Either add an identity `Rebuild<Untyped, Untyped>` and check `show(sample())` against `show(rebuilt)`, or compare the `ToTyped` output with an expected text written out by hand.
2. [docs] Implementation log, S11 "Deviations". It lists five changes outside the planned files: `Inv::map_var_type`, `ValueType::map_vars`, `Vars::push` made `pub(super)`, `Vars::map_types`, and `IntoIterator for IndexVec`. None of them has an answered question in Questions. Each is small and justified by the planned signatures. Still, `Inv::map_var_type` adds a required method to the core invariant trait, so it is a design-surface change. Suggested fix: record one question covering these and get it answered.
3. [design] `/home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:74` For inlining, the Design says the callee's pattern variables map to the caller's values (Q25). `clone_block_fresh` takes no starting map, so outer variables come back unchanged as callee-owned `VarId`s. That covers parameters, and since F15 those can be pattern variables (`fn f(usize n) -> i32[n]`). These ids appear both in the copied block and in the types of the fresh `VarInfo`s in `dst`. The header says the caller handles this, but the caller then needs a second pass over the block (`VisitMut::visit_use_mut`) and over every fresh variable's type, and no helper exists for the type part. In debug builds, any `dst[v]` lookup on a missed id panics. Suggested fix: let the function take a starting `VarMap<Option<VarId>>` for outer variables (empty when unrolling), so one call renames both uses and types. Alternatively, record the reason for leaving it to the caller in the Design.
4. [test] nit, `/home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:321`: in `sample()`, the `Cond` branches and the fold's selection body contain no `Let`. So no test copies a `Let` that sits inside a branch or a fold body. The local fixture in `defs_finds_lets_in_cond_branches_and_fold_bodies` has exactly those cases. Running `clone_block_fresh` on it as well would close the gap cheaply.

Everything else matches the Design and the Plan:
- `Rebuild` has the three required methods, rebuilds `vars` before the body, keeps `FundefId`s and `VarId`s, uses the enclosing `Let`'s lhs as the call site for both `Call` and `Fold`, and destructures every node without `..`.
- `clone_block_fresh` copies each def's `VarInfo`, renames types once the whole copy is made (so order does not matter), and leaves outer uses alone because the `VarMap` read defaults to `None`.
- The `//!` headers match the code.
- The extra overridable methods (`rebuild_block`, `rebuild_stmt`, `rebuild_tensor`, `rebuild_fold`) fill in the Design's `// ...` and are fine.

### F19 2026-12-09

Verdict: pass
Tests: `scripts/test.sh` ran 224 unit tests, all passing. The `example` build fails on C type errors in `IMPsimple.c`. That failure was already there before this step: it comes from the legacy pipeline, which F19 does not touch.

All three "Done when" criteria are met:
- An inlining-style copy with `outer` mapping the parameter `v` renames every use of `v` and the type `i32[v]` of a fresh variable. The returned map includes `outer`.
- An identity `Rebuild<Untyped, Untyped>` of `sample()` gives `show(sample())`. The expected text is not produced by the default walk, so a walk that drops or mangles nodes would fail this test.
- The `Let`s inside the `Cond` branch and inside the fold body each get their own fresh id, and the copy's fields equal the original's renamed through the map.

The signature matches the Design's "Copying code" section. All existing callers now pass an empty map. The `//!` header matches the code. The log says "Deviations: none", and I found no changes to unplanned files. `VarMap: FromIterator`, which the new test uses, was added back in S2.

Findings (most severe first):
1. [design/docs] `/home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:9-10` (header) and the Design's "Copying code" section: both say the inlining caller puts the callee's *pattern variables* into `outer`. But in the IR, a pattern variable that is not a parameter is defined by a prelude `Let` in the body. In `sample()`, `n` is a `SelVxA` `Let`. So it is a def of `src`, and `CloneFresh::def` (line 114) silently overwrites the caller's `outer` entry with a fresh copy.
   - The result is still correct, because the copied prelude recomputes `n` from the renamed argument.
   - But the caller's intent is dropped without notice, and the doc describes a mechanism that does not apply to these variables.
   - Suggested fix: reword the header and the Design to say that only parameters (including parameter pattern variables such as `fn f(usize n)`) belong in `outer`, and that prelude-defined pattern variables are copied as defs. Also add `debug_assert!(self.map[v].is_none(), ...)` in `def()`, so an `outer` key that is also a def of `src` is caught.
2. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:407`: the comment "Into a fresh fundef's `Vars`, as inlining would" no longer fits, because the test passes an empty `outer`. That leaves `v`, owned by fundef 0, in `w`'s type inside `dst`, which is owned by fundef 5. Real inlining would map `v` through `outer`. Suggested fix: reword the comment to "a different fundef's `Vars`; `v` is deliberately not in `outer`", or point to the new `renames_outer_variables` test.

### F20 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 225 unit tests passed, 0 failed. `example` fails to build because of C type errors in IMPsimple.c. That failure comes from the legacy pipeline and was there before this step.

F20 meets the Plan. In /home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:
- The `//!` header (lines 5-14) and the `clone_block_fresh` doc (lines 75-80) now say that only parameters, including parameter pattern variables, belong in `outer`. Prelude-defined pattern variables are defs of the block and are copied fresh. This matches the Design's "Copying code" text.
- `CloneFresh::def` has the new `debug_assert!(self.map[v].is_none(), ...)` (line 113). `Let` lhs and the comprehension `iv` both go through `def`, so both are covered.
- The new test `clone_block_fresh_rejects_a_def_in_outer` (lines 495-507) is `#[cfg(debug_assertions)]` and `#[should_panic(expected = "must not be in `outer`")]`. It puts the prelude-defined `n` of `f@0` in `outer`. Without the assert nothing panics and the test fails, so it really tests the assert.
- The test comment at lines 414-415 now says `v` is deliberately not in `outer`.
- The Implementation log says "Deviations: none", and I found none. No unplanned files are changed.

Findings:
1. [nit] clone.rs:113: the assert also fires when `src` defines the same variable twice, which is broken SSA and not a caller bug. The message would then wrongly blame `outer`. Suggested fix: word it as "is already mapped: a key of `outer`, or defined twice in the copied block". Optional, since the S12 validator will catch duplicate defs anyway.
2. [nit] clone.rs:460-463: running `rustfmt --check` on this file reports a diff. A `.into_iter().map(...).collect()` chain in an F19 test fits on one line under max_width 120. This is from F19, not this step. The format hook skips the file because it is untracked, so it needs a manual `cargo fmt` at some point.

### S12 2026-12-09

Verdict: pass. Two small changes are suggested below. None of them blocks S13.
Tests: scripts/test.sh gives 245 unit tests passed, 0 failed. `example` fails with C type errors in IMPsimple.c. That failure is pre-existing: it comes from the legacy pipeline, which S12 does not touch.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/ir/validate.rs:176-184: the rule "pattern variable defined" checks `self.defined[v]`. That map covers the whole fundef and is never reset when a scope closes. So a `pattern_vars` entry defined only inside a `Cond` branch or a comprehension body passes. It is then out of scope at the top level, where types use it, and where `CF` may turn it into an operand (Design, "Types in the IR": "a phase may turn it into an operand"). A `DCR` or rewrite bug that moves a prelude `Let` into a nested block would go unnoticed. Fix: in `fundef()`, walk the body's top level by hand (open; visit the statements and `ret`; check that each `pattern_vars` entry is `in_scope`, meaning a parameter or a top-level `Let`; close). Add a `#[should_panic]` test that moves `n`'s definition into the comprehension body.
2. [design] /home/jordy/Documents/imp-lang/imp_lang/src/ir/validate.rs:63-68: for `Untyped` nothing about callees is checked. Yet `TI` fills `CallTarget::resolved` in `IR<Untyped>`, so a bad `FamilyId` or `FundefId` written by `TI` is only caught after `DR`, one phase late, and the report names `DR` instead of `TI`. The Design's list only asks for this on `Typed`, so the code is faithful to it. Still, checking the existence part (not the argument count) when `resolved` is `Some` is cheap and catches the bug at the right phase. Decide this now or in S15.
3. [process] Implementation log, S12: deviations (1)–(4) have no matching answered question. (1) `main.rs` `report_breakpoint`, outside the step's files. (2) Two more rules from "Types in the IR"/Q28. (3) "callee exists" also checks UDF membership. (4) No check for "Call/Fold is a Let rhs". Each looks reasonable to me. (4) is correct: an `Expr` occurs only as a `Let` rhs. Each still needs a Qnn recorded with the user's answer, as Q83/Q86 were for earlier steps.
4. [test] /home/jordy/Documents/imp-lang/imp_lang/src/ir/validate.rs:434-491: the argument-count rule for `Typed` is tested only on a `Call`. No test covers the `Fold` path, where placeholders count toward the arguments. Add a `Typed` fold whose `fun.args` has the wrong length.
5. [test] /home/jordy/Documents/imp-lang/imp_lang/src/main.rs (tests): the "CLI exits 1" criterion is split into two tests. One feeds `report_breakpoint` a hand-written message. The other is the driver test in validate.rs. No IR is reachable from the CLI yet, so I accept the split. S13 should add an end-to-end check: run the binary at `-b LOWER --next` on a malformed result and expect exit 1.
6. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/driver.rs:162: this is from F2, not S12. `catch_unwind` leaves the default panic hook in place, so on a validator failure at a breakpoint stderr shows the panic message ("thread 'main' panicked at ...") and then "error: validator failed after ...". The duplicate is harmless. A temporary `panic::set_hook` would keep stderr to one line.

Everything else matches the Design and the Plan:
- Each rule is checked: range; owner, for both `Vars` and `VarId`, the latter in debug builds only; defined at most once; use in scope, including an `iv` used outside its comprehension and `x = f(x)` caught by the rhs-before-lhs walk order; types name only `pattern_vars`; annotation variable defined; callee and argument count for `Typed`.
- Validator state is created fresh for each fundef.
- The overrides are minimal (`visit_block`, `visit_tensor`, `visit_expr`, `visit_use`, `visit_def`).
- The S9 fixture now reads `e = @selVxA(iv, x)`, and it passes the validator.
- The `//!` header matches the code.

### F21 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 250 unit tests passed, 0 failed. The `example` build fails with C type errors in IMPsimple.c. This is a pre-existing failure in the legacy pipeline, not caused by this step.

All three parts of F21 are met in /home/jordy/Documents/imp-lang/imp_lang/src/ir/validate.rs:
- (1) "pattern variable defined" is now a scope check. `fundef` opens the body's scope itself, walks the body, and checks every `pattern_vars` entry against `in_scope` before closing. Parameters are defined before that scope opens, so they stay in scope. The new `#[should_panic]` test moves `n`'s `Let` into the comprehension body and rewrites `ub` so that no use goes out of scope first.
- (2) For `Untyped`, `check_callee` calls the shared `callee_exists` only when `resolved` is `Some`, and does not check the argument count. There are tests for a call resolved to a missing family, a call resolved to a UDF outside its family, and a fold resolved to a missing family. `sample()` already contains resolved callees (`sum@1`, `add@wrapper`) next to an unresolved one (`inc?`), so validating it also covers the valid case.
- (4) A `Typed` fold whose `fun.args` has the wrong length panics with the `argument count` rule.
- The `//!` header matches the code. "Deviations: none" in the implementation log is accurate.

Findings (most severe first):
1. [test] imp_lang/src/ir/validate.rs:322 (tests): nothing tests a pattern variable that is a parameter itself (`fn f(usize n)`). The code accepts it correctly today, because parameters are defined before `open()`. But if a later refactor moves parameter definition into the body's scope frame, `fundef` closes that scope only after the pattern check, so the bug would show only where something checks scope after the body closes. No test would catch that. Suggested fix: a positive test in which `pattern_vars` maps a name to `params[0].var` and the fundef validates.
2. [docs] doc/design/ast-refactor.md, Design "Validators" list: it still says "for `Typed`: every callee exists". It does not list the `Untyped` resolved-callee check, "pattern variable defined (in scope at the end of the body's top level)", or "types name only pattern variables", all of which Q87 accepted. Suggested fix: add them so the Design's list matches the validator.
3. [nit] imp_lang/src/ir/validate.rs:614 and :650: the tests find the fold by its position (`sum@1`'s `stmts[4]`). If the fixture changes, the tests fail with a "fifth statement" panic message, which is clear, so this is only brittle. Searching for the first `Expr::Fold` would be sturdier.

### F22 2026-12-09

Verdict: pass
Tests: all 251 `imp_lang` tests pass (249 lib, 2 integration), including all 24 in `ir::validate`. `scripts/test.sh` fails while building `example`, with C type errors in IMPsimple.c. That failure was already there: `example` still builds through the legacy pipeline.

Findings: none blocking. Both parts of step F22 are met in /home/jordy/Documents/imp-lang/imp_lang/src/ir/validate.rs, and only the tests changed.
- (1) The new test `pattern_variable_is_a_parameter` (line 421) builds `fn f(usize n) -> usize { n }` with `pattern_vars` mapping `n` to `params[0].var`, and it validates. The parameter passes because `fundef()` defines parameters before it opens the body's scope.
- (2) A new helper `sum_fold` (line 636) finds the first `Expr::Fold` among `sum@1`'s top-level statements. Both fold tests on the shared fixture use it, and both still behave as before: `untyped_fold_resolved_to_a_missing_family` panics with "callee exists", and `untyped_argument_count_is_not_checked` passes.
- `typed_fold_wrong_argument_count` still uses `stmts[0]`. That is fine, because it replaces the only statement of a fixture it builds itself. The implementation log states this.
- The implementation log reports no deviations, and I found none.
- 1. [nit] validate.rs:635: the plan asks for "the first `Expr::Fold`", but `sum_fold` searches only top-level `Let`s, as its doc comment says. That is enough for the current fixture, but it would miss a fold if the fixture later nests one inside a block. No change needed now.

### S13 2026-12-09

Verdict: pass. A few small issues below; none of them blocks S13.
Tests: `scripts/test.sh` gives 264 unit tests passed, 0 failed. `example` fails with C type errors (`IMP_add__usize_d0_shp...` argument and return mismatches). That failure was there before S13 and comes from the legacy pipeline, which S13 does not touch.

Also checked by hand: `imp_lang --next --validate -b lower` exits 0 on `simple.imp` and `stdlib.imp`. I tried these edge cases:
- pattern variables and segment patterns (`sel`/`take` style)
- a local shadowing a pattern variable at the top level
- annotations moved onto `let a, b = f()` projections
- `[]`
- an unbound name in a dropped `debug_print`
- a name that is a parameter and also a pattern variable (`CTP` rejects it, as it should)

Lowering is correct in all of them, and SSA renaming (`n#2`) and scopes behave as the Design says.

Findings (most severe first):
1. [design] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:108-114: `fn f(i32 x, i32 x) -> i32 { x }` is accepted with no diagnostic. The second `x` silently shadows the first, so the first parameter can never be used. No phase reports duplicate parameter names: `CTP` only checks a pattern variable against a parameter. `LOWER` is the name-resolution phase, so this is the natural place to catch it. Fix: report a duplicate in the parameter loop, or add the gap to TODO.md if it belongs to `CTP`.
2. [nit] lower.rs:224-226: the check "is this name a local?" compares the resolved `VarId`, not the name. So `let m = n; let z: i32[m] = a;`, where `n` is a pattern variable, reports "pattern variable `m` in a body annotation: not supported yet", but `m` is an ordinary local. The Design (Annotations, Lowering) says the message for a local should be "extents must be constants or wildcards". Fix: treat a name as a pattern variable only when `pattern_vars.get(name) == find(name)`.
3. [docs] lower.rs:18: the header example shows `_4 = mul(b, c);`, but the test of that same example (`flattens_and_names_nested_expressions`) gives `_3`. This is harmless, but the header could use `_3` to match. (The Plan's header text has the same `_4`.)
4. [docs/process] Implementation log, S13 deviations (2) and (4) are semantic choices, and neither has an answered question in Questions:
   - (2): parameters, prelude and the body's top level share one scope.
   - (4): an unbound name in a dropped `debug_print` is still an error.
   Both choices look right to me, and (4) is documented in the header. The workflow still asks for a recorded Q for each. (1), (3) and (5) are within what the Plan left open. Deviation (6), the unplanned `imp_lang/tests/cli.rs` and the dropped "malformed" end-to-end test, is covered by Q88 (b).
5. [nit] lower.rs:208: a named temporary keeps the span of the rhs expression, while its annotation gets the span of the whole `let`. This is consistent with the log, but a diagnostic about a variable named `y` will point at the rhs, not at `y`. Leave it unless `TI`'s messages read badly in S15.

Done-when checklist: every unit-test item is covered (flattening and naming, copies, scoping in `if` branches and comprehensions, fold arguments in the outer scope, `pattern_vars` and signature types, unknown names becoming `_`, unknown rank name, tuples, the annotation rows, `debug_print` with and without the flag, unbound names, families). Both `.imp` files lower with validation on. The changes to `lib.rs` are limited to `mod lower` and `compile_next` ending after `LOWER`. The `//!` header matches the Plan text plus one added edge case, and matches the code.

Relevant files: /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs, /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs, /home/jordy/Documents/imp-lang/imp_lang/tests/cli.rs

### F23 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 266 unit tests passed, 0 failed. The `example` build fails with C type errors (`IMP_add__usize_d0_shp...` and others). That failure was there before F23 and comes from the legacy pipeline, which this step does not touch.

All three S13 check findings are fixed in /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:
- (1) Duplicate parameters are reported. I checked this by hand: `fn f(i32 x, i32 y, i32 x)` gives the diagnostic at the third parameter (the repeated `x`), which is the right span.
- (2) Annotation names are checked against the pattern variable they resolve to. With `run.sh --next ... LOWER` I tried three cases, and each gives the message the Design asks for:
  - `let n = 1i32; let z: i32[n] = a;` gives the "extents must be constants" message.
  - `let n = n; let z: i32[n] = a;` gives "pattern variable ... not supported yet". Here `n` is still the same variable, so this is right.
  - `fn k(i32[n] a, i32[m] b) { let m = n; let z: i32[m] = a; }` gives the "extents must be constants" message.
- (3) The header example and the Plan's header text both use `_3`, which matches `flattens_and_names_nested_expressions`.

The Implementation log says "Deviations: none". That fits: keeping the second parameter bound so that lowering can continue is an implementation detail, not a semantic choice.

Findings (most severe first):
1. [test] lower.rs:538-541: `duplicate_parameters_are_reported` checks only the message, not that the span is the second parameter, although the Plan and the header both promise that span. If the check were moved to report at the first parameter or at the fundef, the test would still pass. Suggested fix: also assert the diagnostic's span, for example that it starts at the offset of the second `i32 x`.
2. [docs] lower.rs:29-30: the edge-case bullet ("pattern variables ... not supported yet (Q43); locals are never allowed (Q35)") does not say how the two messages are told apart. A name counts as a pattern variable only if it still resolves to that pattern variable, so a shadowing local or a copy gets the "local" message. This is documented on `annotate`, but not in the header. Suggested fix: add half a sentence to the bullet.
3. [nit] doc/design/ast-refactor.md, around lines 1295-1340 (the Plan's `LOWER` header text): the text now uses `_3`, but it still lacks the edge cases the code's header has: the duplicate-parameter bullet added in F23, plus the `debug_print` bullet and the "share the outermost one" sentence from S13. It is harmless, since the code is the source of truth, but the Plan text no longer matches the actual header.

### F24 2026-12-09

Verdict: pass
Tests: `cargo test -p imp_lang` passes 266 tests (263 + 2 + 1), including `lower::tests::duplicate_parameters_are_reported`. `scripts/test.sh` fails while building `example`, because the old (legacy) pipeline generates C that does not compile (`IMPsimple.c` type errors). That failure was there before this step and is outside it.

Both "Done when" criteria are met, and the step changes only `imp_lang/src/lower.rs`.
- (1) `/home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:546-547`: the test now checks the exact span. It must cover `i32 x` at `src.rfind(..)`, so it would fail if the error pointed at the first parameter (a different start) or at the fundef (a different start and end).
- (2) `lower.rs:29-32`: the header bullet says how the two messages are told apart, and that matches `annotate` (`lower.rs:231-234`). `copy_of_a_pattern_variable_is_a_local_in_annotations` (from F23) tests it.
- The Implementation log says "Deviations: none", and I found none.

Findings:
1. [severity: nit] `lower.rs:29-32` (doc text) and `lower.rs:226` (`///` doc): the header bullet says only a pattern variable gets the "pattern variable" message. But a name that is not bound at all also gets it: `nope` in `named_annotations_are_reported` produces "pattern variable `nope` in a body annotation: not supported yet". The bullet's opening words, "names any variable", also do not cover an unbound name. This is F23 behaviour, not new in F24, but the new bullet now describes the split inexactly. The bullet itself also does not mention the "unknown variable" case. Suggested fix, either one:
   - Document it: "a name that resolves to nothing, or to its own pattern variable, gets the pattern-variable message."
   - Better: give unbound names their own "unknown name" diagnostic, which the S13 unbound-names rule seems to call for. That may need a question in the design doc.

### S14 2026-12-09

Verdict: changes needed
Tests: scripts/test.sh: 284 unit tests pass, 0 fail (19 new in tc::rules). `example` fails with the C type errors in IMPsimple.c. That failure is pre-existing: it comes from the legacy pipeline, which this step does not touch.

Findings (most severe first):
1. [bug] imp_lang/src/tc/rules.rs:712-714 (`proven_equal`): two occurrences count as equal when their `Origin`s match, even when one is an extent binding and the other a rank binding of the same variable. I confirmed this with a probe in a scratch copy of the repo: `fn foo(i32[n] a, i32[n:s] b)` called as `foo(x, x)` with `x: i32[_]` binds `n` once as `Extent(Any)` and once as `Rank(Some(1))`. Both have the origin (x, Front(0)..Front(1)), so `surely_matches()` returns true and `resolve` returns a static `Callee::Udf`. That UDF only matches when `x`'s extent is 1. This breaks Q34: a call is static only when the match is proven, and here the generated code would call the wrong UDF with no runtime check. Fix: compare origins only between occurrences of the same `Binding` kind, or compare by value (extent against extent, rank against rank, shape against shape). Add this case as a regression test next to `repeated_variable_on_different_axes_of_one_argument_is_not_proven`.
2. [docs] Design-doc Implementation log, S14 deviations (1)-(8): none of them has a matching answered question in the Questions section. Most are harmless tightenings, but two change observable behaviour and need a decision:
   - (3) Array literals change type: `[1, 2]` was a scalar before and is now `i32[2]`.
   - (5) Comprehensions lose precision against legacy: `{ .. | iv < [n] }` is now `[_]`, where legacy's `extract_ub_axes` gave `[n]`. With annotations as static assertions (Q32), that loss can make programs that passed before fail to compile.
   Record each deviation as a question and get the user's answer. For (5), consider whether `type_of` should get a def-lookup hook, or whether `TI` should get the leading axes from the bound's defining `Array`.
3. [nit] rules.rs:784-791 (`substitute_type`): a segment whose rank becomes known but whose shape stays unknown is kept as `Segment { Const(k), shp: None }`, shown as `i32[2:_,7]` in the `take` test. Expanding it to `k` `_` axes (`i32[_,_,7]`) would give one normal form. Then `join`'s "identical patterns stay" check and later re-typing would not have to treat two spellings of the same type as different.
4. [test] No test checks `can_match`/`surely_matches` when two occurrences of one variable have different kinds and the same origin; that is the gap behind finding 1. The other Done-when items are covered: `type_of` for every kind including `[]`, `sel`/`take`, a rank variable used as an extent, the dispatch rows of the test plan, the Q25 substitution, the `join` cases and the `satisfies` rows.

Everything else in the step matches the Plan: `resolve`'s selectable-set rule, the `join` rules, `satisfies`, the segment splitting once `o` is bound, Q52 (the caller's segment variables are not carried into the result), and the `//!` header with its Limitations.

The changes are in /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tc/signatures.rs and /home/jordy/Documents/imp-lang/imp_lang/src/tc.rs. The probe ran in a copy at /tmp/claude-1000/s/156290792230/scratchpad/imp; the repository itself was not modified.

### F25 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 286 unit tests passed, 0 failed (2 of them new in F25). The `example` build fails with C type errors in IMPsimple.c. That failure was already there: it comes from the legacy pipeline, which F25 does not touch.

F25 meets all its "Done when" criteria. All changes are in /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs:
- (1) `proven_equal` (around line 749) now accepts equal origins only when both bindings are the same kind. Equal numbers still count as proven, so an extent of 1 and a rank of 1 are still equal. I traced the S14 probe case: `n` is bound as `Extent(Any)` and as `Rank(Some(1))`. Neither clause applies, so the match is not proven and `resolve` gives `Wrapper`. No legitimate proof is lost: mixed kinds with the same origin are only equal when the extent is 1, and the number clause covers that case when it is known.
- (4) The regression test `repeated_variable_as_extent_and_rank_of_one_axis_is_not_proven` checks `can_match`, `!surely_matches` and `resolve == Wrapper`. Without the `same_kind` guard it would fail.
- (3) `substitute_type` expands a known rank with an unknown shape into `_` axes, both for `Rank::Const` and for a rank variable that was bound. The `take` test now expects `i32[_,_,7]`.
- (Q90 (5)) `Defs { defs, pattern_vars }` is passed as `Option<&Defs<I>>` to `type_of` and `tensor_type`. The test `type_of_tensor_reads_an_array_upper_bound` checks `[n,3,m]`, which types as `[v5,3,_]` with the lookup and as `[_,_,_]` without it, and a bound that is not defined by an `Array`, which keeps `_`. The test would fail if the pattern-variable check were removed. Reading `VarMap` out of range returns the default, so a lookup on a parameter or pattern-variable id cannot panic.
- The `//!` header (Binding and Comprehensions) and the `///` docs on `type_of`, `tensor_type` and `proven_equal` match the code.

Findings (most severe first):
1. [docs] doc/design/ast-refactor.md, Implementation log F25: neither deviation has an answered question. (1) The lookup is a `Defs` struct that also carries `pattern_vars`, and only a pattern variable becomes `Extent::Var`. (2) A pattern's own `Rank::Const` segment is expanded too. Q90 allowed "a closure, as fits", so (1) is mostly covered. Rule (1) still matters, though, because it decides which elements stay `_`, for example a copy `m = n` gives `_`. Fix: add one line to Q90's answer, or ask the user to acknowledge both deviations.
2. [nit] rules.rs:1029-1033: the test comment calls `m` (v7) "a local", but v7 is defined as `Const::I32(3)`. So the test covers "a constant that is not `usize`" and not a real local, such as a `usize` defined by a `Prf`. Both go through the same `_` arm, so coverage is the same. Fix: reword the comment, or define v7 by a `Prf`.
3. [nit] rules.rs:27-28: the header says "a type has one normal form", but only `substitute_type` produces it. Body annotations can still contain `Segment { Const(k), None }` (`i32[2:_]`), and so can comprehension bodies typed from them. Fix: say "a substituted type", or have `Type::new` or `join` normalise as well (for example in S15, where `join`'s "identical patterns stay" check meets annotated types).

### S15 2026-12-09

Verdict: changes needed
Tests: scripts/test.sh reports 302 unit tests passed, 0 failed. The `example` build fails with C type errors in the legacy pipeline. That failure predates this step.

Findings (most severe first):
1. [bug] imp_lang/src/tc/type_infer.rs:188-201: `fold` checks the selection body's type before the bounds. If `ub` is a tuple, `visit_tensor_mut` sets `iv` to `Error`, so the body becomes `Error` silently. `fold` then returns `FromErrorOperand` before `tensor_type` gets to report the tuple `ub`. As a result `TI` returns `Ok` with `<error>` types and an unresolved `add?`. That breaks the header's "Establishes" (every type `Known`, every call resolved), which `DR` relies on. Reproduce with `let t = ([3],[3]); fold(0i32, add, { @selVxA(iv, x) | iv < t })` and `-b TI --next`: no diagnostics. Fix: call `tensor_type` (or at least `array(ty(ub))`) before reading the body, as `tensor_type` itself does. As a safety net, `type_infer` could assert after each fundef that no `Error` remains when no diagnostic was pushed. Add this case to `tuple_misuse_is_reported`.
2. [bug/design] type_infer.rs:188-216: the accumulator gets the neutral element's type, and nothing checks that the fold function's result (or the element) has that type. doc/fold.md requires neutral, element, fun result and fold result all to be `T[d:shp]`. Counterexample: with `foo(i32[5] a, i32 b) -> i32[6]` and `foo(i32[n] a, i32 b) -> i32[n]`, `fold(x, foo, {1i32 | iv < [3]})` with `x: i32[5]` is resolved statically to `foo@0` and typed `i32[6]`. But in the second iteration the accumulator is `i32[6]`, which `foo@0` does not accept, so the static dispatch is wrong. Fix: after `self.call`, require that the result's base type and rank equal the neutral's, and that `join` with the neutral type is still precise enough for the `Udf` choice. Otherwise report the error, or fall back to `Wrapper` with the join as the accumulator type (a fixpoint). This needs a recorded decision.
3. [design] type_infer.rs:51: "A body's type is not checked against the declared return type" is a new limitation the Design does not mention. `fn f(i32 x) -> bool { x }` passes `TI`, and codegen will use the declared `ret`, so a wrong declaration turns into wrong C or FFI without any error. It needs an answered question (accept and add to TODO.md, or check with `satisfies`/`join` per tuple element). It is not in TODO.md yet.
4. [docs] ast-refactor.md, Implementation log S15: none of the 7 deviations has a matching answered question (the last one is Q90, which is about S14). Deviation (4) changes the test plan's expected messages ("extent 5 not proven" / "rank 1 not proven" became one generic "cannot prove the annotation" message). Deviation (6) goes against the Design rule that a mutating phase records definitions in a `VarMap` as it passes each `Let`. Instead it clones every fundef body to call `defs()`, which costs a full body copy per fundef. Deviations (1)-(3) add fold rules. Each needs a Q entry. For (6), recording `Array` definitions in a `VarMap` in `visit_stmt_mut` would follow the Design and avoid the clone.
5. [test] type_infer.rs:380-398: `fold_fills_the_placeholders` only checks `contains("fold(_")` and that there is no `?`. It would still pass if the accumulator or element were bound to the wrong placeholder, or if the callee were the wrong UDF. Assert the resolved callee and the fold's type. Also missing: a test that an annotation on a tuple variable gives the "value is a tuple" message (it works by hand), and a test for an annotation on a variable whose typing failed (no second diagnostic).
6. [nit] rules.rs:120-128: when a branch's type is `Error`, the `Cond` returns before the "condition must be a `bool` scalar" check, so a bad condition is not reported in that case. This is acceptable, but the order is arbitrary; check the condition first.

What checks out: VO and SO are generic over `I`, the ported parameterized test passes, the headers match conventions, `TypeInfer` is rebuilt for each fundef, normal form is applied to parameters and annotations, `stdlib.imp` is fully typed and resolved, and `simple.imp` gives exactly the Q53 diagnostic (verified by tests). I also ran the annotation, tuple-misuse and rank-0 cases by hand, and they behave as the Design says.
Repro files: /tmp/claude-1000/s/156290792230/scratchpad/a.imp (finding 1), /tmp/claude-1000/s/156290792230/scratchpad/b.imp (finding 2), /tmp/claude-1000/s/156290792230/scratchpad/c.imp (finding 3).

### F26 2026-12-09

Verdict: changes needed
Tests: scripts/test.sh reports 309 unit tests passed, 0 failed. The `example` build fails with C type errors from the legacy pipeline. That failure predates this step and this step does not touch it.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:122-126: a return-type mismatch is reported at `f.vars[ret].span`. When the body's result is a parameter, or a copy of one (LOWER drops `let y = x;`, so `y` is `x`), the error points at the parameter declaration. I checked this with `scripts/run.sh --next`: both `fn g(i32 x) -> bool { x }` and `fn f(i32 x) -> bool { let y = x; y }` underline `i32 x` in the signature. Q91 (B) says "a mismatch is a diagnostic at the body's result". The log lists this as deviation (6), but no question covers it. Fix: give `ir::Block` a `ret_span`, filled in by LOWER from the final expression. If that is too much for now, use the fundef's declared return-type span, which at least points at something relevant. Otherwise record a Q and get the user's answer.
2. [design] type_infer.rs `fold` (lines 233-285), and the tests `fold_function_must_keep_the_accumulator_type` / `a_less_precise_fold_result_widens_the_accumulator`: nothing checks the element (the selection body) against the accumulator type. doc/fold.md requires `expr(iv) :: T[d:shp]`, the same type as the neutral element and the fold result. The new tests even rely on an element of a different type (`i32` element, `i32[5]` accumulator), so they lock in semantics that contradict doc/fold.md. Example: `fold(0i32, add, { [x, x] | iv < [3] })` with `add(i32 a, i32[n] b) -> i32` is accepted (an `i32[2]` element with an `i32` accumulator). This matters for codegen: a fold whose element type differs from its accumulator cannot be reduced in a tree or reordered. Q91 (A) only covers result vs accumulator. Ask the user whether the element must also equal the accumulator type, or whether doc/fold.md changes. If it must, include the element in the `provably_differs`/join fixpoint and change the tests.
3. [docs] /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md, F26 implementation log: deviations (1)-(4) and (6) have no matching answered question; only (5) has one (Q92). (1)-(3) follow directly from Q91 or the Design rule. (4) (a tuple fold result counts as "changes the accumulator's type") and (6) (see finding 1) are semantic choices and each needs a Q entry.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ir/clone.rs:25 (`defs`, re-exported at /home/jordy/Documents/imp-lang/imp_lang/src/ir.rs:28): TI no longer uses it, and only its own tests call it. The `ir.rs` header still describes it. Either remove it, or note which later phase (CF?) needs it.

What checks out:
- S15 check finding 1 is fixed: a fold checks its bounds before its body, there is a test with a tuple `ub`, and a `debug_assert!` catches an `Error` type with no diagnostic.
- Finding 5 is fixed: `fold_fills_the_placeholders` now asserts `add@0` and `mad@1` and the types. The tuple-annotation and failed-annotation tests exist.
- Finding 6 is fixed: a `Cond` checks its condition before its branches.
- Q91 (A) is implemented: "provably differs" (`i32[6]` vs `i32[5]`) is an error, and a join-widening fixpoint that terminates sends a less precise result through the wrapper.
- Q91 (B) is implemented as Q92 (a) decided, and the Q92 gap is recorded in TODO.md and documented by a test.
- Q91 C6 is implemented: definitions are recorded in a `VarMap` as each `Let` is passed, with no body clone.
- The `//!` header and `///` docs match the code.
- `stdlib.imp` types fully, and `simple.imp` still gives exactly the Q53 diagnostic.

Repro files: /tmp/claude-1000/s/156290792230/scratchpad/r1.imp (finding 1), /tmp/claude-1000/s/156290792230/scratchpad/f1.imp (finding 2).

### F27 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 311 unit tests passed, 0 failed. The `example` crate fails to build with C type errors in IMPsimple.c. That build uses the legacy pipeline, which F27 does not touch, so the failure is pre-existing.

F27 meets the plan as revised by Q94:
- (A) In /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs (lines 263-267), a fold whose element provably differs from the accumulator is an error. A less precise element is accepted and does not widen the accumulator. Call results still widen it until stable.
- The two existing tests now fold elements of the accumulator's type. The new test `fold_element_must_have_the_accumulator_type` covers the `{ [x, x] | iv < [3] }` error and also the accepted less-precise case.
- (B) `ret_span` is threaded from the AST through lower.rs into ir/program.rs, fundef_mut.rs and rebuild.rs. `return_type_mismatch_is_reported_at_the_return_type` checks that the span covers `bool`.
- stdlib.imp still types fully, and simple.imp still gives exactly the Q53 diagnostic.
- doc/fold.md has the Q94 note on less precise elements.
- I ran an extra case with `--next -b TI`: a tuple return mismatch is reported at the whole `(i32, bool)` span, and a failing element call gives one diagnostic, not two.
- Implementation log deviation (1) matches Q94.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs:34-37 and 236-238: the element and the function result are checked against different things, and the docs don't say so.
   - The element is checked once against the neutral's type (`provably_differs(neutral, elem)`).
   - Each result is checked against the current accumulator, which may already be widened. So after a widening, a result is checked more loosely than the element. For example, neutral `i32[5]`, a first result `i32[_]`, then a result `i32[6]` passes.
   - That looseness comes from Q91/F26, not F27. But "provably differs from it" in the header and the `fold` doc reads as if both are checked against the same type.
   - Suggested fix: say "the element is checked against the neutral's type, each result against the current accumulator".
2. [nit] Implementation log, deviation (2): threading `ret_span` through ir/fundef_mut.rs, ir/rebuild.rs, ir/validate.rs and the show/validate test fixtures goes beyond the planned files, and no question records it. The change is mechanical and the plan's "if the IR fundef needs a return-type span" implies it, so it is acceptable. Strictly, though, a deviation with no answered question breaks the process rule.
3. [nit] For a tuple return type, the diagnostic spans the whole `(i32, bool)` while the message names only the element `bool`. Q93 (B) accepts this. Per-element spans on the return type can come later if messages need them.

### S16 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 312 unit tests pass. The `example` crate fails with C type errors from the legacy pipeline (for example `IMPsimple.c:154 incompatible types ... ImpArrayRaw`). That failure was already there and is not caused by this step.

S16's "Done when" criteria are met:
- `imp_lang --next --validate -b dr stdlib/src/stdlib.imp` succeeds (exit 0). It prints typed IR with no annotations, and every call is resolved to `name@N` or `name@wrapper`.
- `annotations_are_dropped_and_callees_kept` in `/home/jordy/Documents/imp-lang/imp_lang/src/tc/resolve_dispatch.rs` checks that the annotation is gone, that a `Wrapper` call and a `Udf` call both survive, and that the DR output equals the TI output minus the annotation lines. Because the outputs are compared in full, the test would also catch a changed callee or type.
- `resolve_dispatch.rs` matches the Design's sketch exactly: only the three required `Rebuild` methods, and it cannot fail. Internal violations hit `unreachable!` with messages that name the invariant (TI types every variable, TI resolves every call).

I also ran `-b dr --next --validate --debug-print` on my own programs. They covered `let a, b =` tuple sugar with `Proj`, a fold with a bound UDF, a `Cond` whose result is used, `debug_print`, an annotation that just aliases a parameter (`let w: i32[_] = y;`), an unused `[_:_]` annotation, unused parameters, and pattern variables. All passed the validator, and no variable was left `Unknown`, so the `unreachable!` never fired.

The implementation log says "Deviations: none", which matches the code. `tc.rs` is changed but not named in the step's Files list. The change only adds the module and its re-export and updates the header, which the step needs, so it is not a finding.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/tc/resolve_dispatch.rs:1-22: the `//!` header differs from the shape in doc/conventions.md.
   - It has `## Example` instead of `## Examples`, `**Output:**` instead of `**Establishes:**`, and no `## Edge cases` or `## Limitations` sections.
   - The example's "before" and "after" lines are identical (`r: i32[_] = foo@wrapper(x);`), so it shows nothing except that the annotation disappears.
   - Why it matters: `scripts/phase-docs.sh` presents these headers as the map of the compiler, so they should be uniform.
   - Fix: rename the sections. Write `**Establishes:**` as "every var has a `ValueType`, every callee is a `Callee`, no annotations". Add an `## Edge cases` line saying an unresolved call or a type that is not `Known` panics as a compiler bug. Add `## Limitations: none`.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs (`compile_next`): after DR, the pipeline returns a diagnostic at `Span::new(0, 0)`. That makes a run without `-b` render a code snippet pointing at the first byte of the user's file. This is acceptable while it is temporary (until S17+), but a diagnostic with no span would be clearer if `Diagnostic` supports one.

### S17 2026-12-09

Verdict: pass
Tests: scripts/test.sh: 322 unit tests passed, 0 failed. The `example` build fails with C type errors in IMPsimple.c. That comes from the legacy pipeline and was already failing before this step. `imp_lang --next --validate -b dcr stdlib/src/stdlib.imp` exits 0.

I checked S17 against the Design (the CF/DCR sketches, Tuples "Optimisation", debug_print, Q12, Q22, Q28) and against the plan rows. `CF` and `DCR` follow the Design's sketches closely, are wired into `compile_next` in /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs, and all three "Done when" criteria are met:
- the unit tests cover every CF/DCR test-plan row;
- `shouldbefolded` folds to `9u32`;
- pattern-variable definitions survive `DCR`.

The `//!` headers match the code, the state is a fresh struct for each fundef, and no files outside the plan were changed. The Implementation log says "Deviations: none", which matches the diff. I also ran some programs by hand:
- A projection inside a nested `if` branch, of a tuple defined outside it, is substituted correctly.
- A tuple returned by a call with only one projection used is kept by DCR, along with that projection.

Findings (most severe first):
1. [bug, already in TODO.md:43] /home/jordy/Documents/imp-lang/imp_lang/src/opt/constant_fold.rs:111-113: the compiler panics on valid user code.
   - `fn f() -> u32 { @subSxS(2u32, 3u32) }` panics in `-b CF` with "attempt to subtract with overflow". `@mulSxS(4000000000u32, 4u32)` panics the same way.
   - CF runs before DCR, so the panic happens even when the expression is dead code. That goes against Q22 (dead code that would fail may be removed) and the Design's "TI never panics on user input" stance.
   - This was carried over unchanged from legacy and is listed under Limitations. Suggested fix: use `wrapping_add`/`wrapping_sub`/`wrapping_mul`, which match C `uint32_t` behaviour exactly, so the "does not follow the target's semantics" limitation goes away too.
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/opt/dead_code_removal.rs:120-197: no test covers the header's edge case "a tuple is one value: it is live if any projection of it is live".
   - Example program: `let a, b = f(y); a` with `f` returning a pair. Today it is handled implicitly, and my manual run gave the right result. Without a test, a later change to the liveness logic could silently drop the tuple `Let`.
   - Suggested fix: add a test asserting that both the call `Let` and the `.0` projection are kept, and the `.1` projection is removed.
3. [test] dead_code_removal.rs:196: `pattern_variable_definitions_survive` asserts the exact text `n: usize = @selVxA(_2, _3);`. It depends on how LOWER numbers its temporaries and will break on unrelated changes. Suggested fix: match the line on `n: usize = @selVxA(` only.
4. [nit] dead_code_removal.rs:127-139: the `run` helper copies `test_util::run_to` (/home/jordy/Documents/imp-lang/imp_lang/src/test_util.rs) only to add a `debug_print` flag. Suggested fix: give `test_util` a variant that takes a `Ctx`, and use it here.

### F28 2026-12-09

Verdict: pass
Tests: scripts/test.sh reports 325 unit tests passed and 0 failed. The `example` build fails with legacy C type errors in IMPsimple.c. That failure existed before this step and is outside it.

All three items in F28 are done, and the implementation log matches the diff, with no deviations recorded.
- (1) In /home/jordy/Documents/imp-lang/imp_lang/src/opt/constant_fold.rs:111-113, `add`, `sub` and `mul` now use `wrapping_*`. Division by a constant zero is still not folded. In the header, wrapping moved to Edge cases, and Limitations still says only `u32` is folded. The tests `subtraction_wraps` and `multiplication_wraps` check exact values (4000000000*4 mod 2^32 = 3115098112 is correct) and check that the prf is gone. The TODO.md entry is reworded to "folds only `u32` arithmetic", as the plan asked.
- (2) The test `tuple_is_live_if_one_projection_is` in /home/jordy/Documents/imp-lang/imp_lang/src/opt/dead_code_removal.rs:194 would fail in both directions: if nothing were removed (`.1;` would survive) and if the call were dropped.
- (3) `pattern_variable_definitions_survive` now matches `n: usize = @selVxA(`.

I ran an extra example under $TMPDIR with `--next` to `CF` and `DCR`: `@addSxS(4294967295u32, @mulSxS(65536u32, 65536u32))` folds to `4294967295u32` without a panic. `let a, b = h(y); b` keeps the call and `.1` and drops `.0`.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/TODO.md:43: the overflow part of the old entry was removed, but legacy `CF` (imp_lang/src/legacy/opt/constant_fold.rs:83-93) still uses unchecked `+ - *`. It still runs in the legacy pipeline that `build.rs` uses until S21. Its own header documents the overflow, and `legacy/` is deleted in S21, so no change is needed unless you want TODO.md to say "until S21".

### S18 2026-12-10

Verdict: changes needed
Tests: scripts/test.sh: 337 unit tests pass (all 12 new `cg::` tests pass). `example` fails with the legacy C errors seen before this step, so that failure is pre-existing.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/cg/dispatch_plan.rs:207-208: in the from-the-back loop the guard is `RankGe(arg, back)`, but the `Len` it protects can read an axis that the front loop placed. Example: `fn f(i32[n, d:s, n:t] a)` passes CTP and LOWER (checked with run.sh --next … DR). The plan is `RankGe(0, 0)`, then `RankGe(0, 1+n)`, and that second test reads `shape[0]` on a scalar argument. So the header's rule "every rank test comes before any read of its extents" does not hold here. Fix: guard with `front.add(&back)`, and add an eval test for a scalar `a`.
2. [design] dispatch_plan.rs:45-48 and 244-263: the Limitation "a middle of several items" uses `i32[d:s, d:t]` as its example, but CTP rejects that pattern ("2 unconstrained rank captures"). The case is still reachable: `fn f(i32[d:s, n, n:t] a)` is accepted. Its middle is all three items, the only test is `RankGe(0, 1)`, and `n`, `s`, `t` stay undefined. The plan therefore accepts `[2,3]`, which has no valid binding. A later `i32[n] b` would also define `n` instead of testing it. This is the kind of unsoundness Q95 rejected option (c) for, and no answered question accepts it. Fix: either have CTP reject this pattern, or handle it, and ask the user. Also fix the header example.
3. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/cg/names.rs:99-123: the mangling can give two UDFs of one family the same name. `foo(i32[n_5] a)` and `foo(i32[n, 5] a)` both become `IMP_foo__i32_n_5`, and VO, SO, TI and DR accept the pair (verified). Two more clashes:
   - A rank variable `d1` with no minimum and `d>9:s` both mangle to `d10_…`.
   - `fn tuple(i32[arr] a, i32[arr] b)` mangles to `IMP_tuple__i32_arr__i32_arr`, which is also the name of the tuple struct for `(i32[n], i32[n])`.
   The Design promises that `c_names` gives unique names, so the C generator would emit duplicate definitions. Legacy RNF had the same weakness, but this step owns the function now. Fix: escape `_` in user names (or use a separator that identifiers cannot contain), or add the `FundefId` as a suffix. Add a test.
4. [docs/process] The Implementation log lists deviations with no answered question:
   - (3) the minimum now appears in the mangled name;
   - (4) a zero-parameter family's wrapper and its UDF share the name `IMP_f__void`.
   Only Q95 and Q96 are recorded. (4) is a known name clash that is only harmless because nothing emits both today. `fn use() { z() }` resolves to `z@5` statically, but nothing enforces that, so S19 could emit both. Ask the user, or make wrapper names distinct (for example `IMP_<name>__w_<sig>`).
5. [test] dispatch_plan.rs:377-397: the Plan's row is `foo(i32[_:_])`, but the test uses `foo(i32[d:s])`, and the log does not list this as a deviation. `_:_` passes SO in this family (checked), so the row can be tested as written.
6. [test] The Plan asks for `sel`/`take` "from simple.imp". `take` was changed (an extra `rest` parameter and a different return type). That is reasonable, but nothing tests the real `take(usize[o] sv, i32[o:oshp,i:ishp] arr)`. Add it, since it is a one-line case.
7. [nit] names.rs:175-184: `names_are_deterministic` compares two runs in one process. That catches HashMap ordering but not interner-dependent ordering. Acceptable, but say so in the test.

All else matches the Plan and Q95/Q96: the shapes of `Test`, `Len`, `AxisRef` and `Measure`, `SO` order, `LenGe`, the `Back(Len)` boundary, the shared tuple-layout structs, and the `//!` headers. `mod cg` in lib.rs is logged as deviation (5).
Scratch programs: /tmp/claude-1000/s/156290792230/scratchpad/a.imp, /tmp/claude-1000/s/156290792230/scratchpad/c.imp, /tmp/claude-1000/s/156290792230/scratchpad/d.imp

### F29 2026-12-10

Verdict: pass

All of F29's "Done when" items are met. What I found is process, docs and test gaps, not semantic bugs.

Tests: `scripts/test.sh`: 345 unit tests pass, 0 fail. The `example` build fails with C type errors in IMPsimple.c from the legacy pipeline; that failure was already there and F29 does not touch it. `imp_lang --next --validate -b dcr stdlib/src/stdlib.imp` exits 0.

What I checked:
- **Guard (finding 1):** the guard from the back is `RankGe(arg, front + back)` (dispatch_plan.rs:204). The `eval` helper evaluates tests in order and stops at the first failure, and it would panic on an out-of-range read. So `guard_from_the_back_counts_the_front` does prove that a scalar is rejected without reading an axis.
- **CTP and the plan agree:** `has_unplaceable_middle` and `place` (validate_tp.rs:200-235) place items the same way `Tests::param` does, so the `unreachable!` at dispatch_plan.rs:240 holds. A middle of exactly one item can only be a segment of variable rank, because every other item can be placed.
- **Unique names:** `unique` (names.rs:80) stays unique even when a later name happens to equal an earlier suffixed one (it becomes `_2_2`). The order is fixed, so names are the same on every run.

Findings (most severe first):
1. [docs] doc/design/ast-refactor.md, Q97: the answer attributed to "(user, 2026-12-10)" now holds the rule the implementer rewrote ("Wording corrected in F29: ..."). The implementation log lists this as deviation 1. If the user never confirmed the new wording, an answered user question was edited after the fact. Confirm with the user, or record the correction as a new question that cites the original answer.
2. [docs] Implementation log F29, deviation 2: the error is suppressed when the function already has two unconstrained captures, and no question covers that. The suppression also applies to the whole function, not one parameter. `fn f(i32[d:s] a, i32[e:t] b, i32[x:y, n, n:z] c)` reports only the capture error at `b` and stays silent about `c`. It is harmless because compilation fails anyway. Either add a question or state the per-function scope in the header (validate_tp.rs:36).
3. [test] imp_lang/src/tp.rs:132: only `i32[d:s, n, n:t]` is tested as rejected. The new rule also rejects `i32[d:s, d:t]` and `i32[d>0:s, d:t]` (two segments sharing one unbound rank). Neither was rejected before and neither is tested or mentioned in the header. Add one parameterized case and name the shape in the Edge cases.
4. [design] The capture count runs left to right and is stricter than the Q97 placement. `fn f(i32[d:s, n:t, n] a)` is rejected with "2 unconstrained rank captures", even though placing items from the back resolves it (`n` is the last axis, then `n:t`), and `dispatch_plan` and `bind` would handle it. The header documents this order dependence only across parameters (validate_tp.rs:64). Either list the within-parameter case under Limitations, or count captures only in the middle that `has_unplaceable_middle` leaves.
5. [nit] imp_lang/src/cg/names.rs:57 and :232 are not rustfmt-formatted. `rustfmt --check` gives a diff, and the hook skips the file because it is untracked. validate_tp.rs:58 is a doc line over 100 characters.

Already there, not F29: `ATP` still binds every segment to the whole argument. For `fn f(i32[n, d:s, n:t] a)`, which CTP now explicitly accepts, LOWER produces `d = @dimA(a); s = @shapeA(a); t = @shapeA(a)`. This is documented in ATP's Limitations, but the new accept tests make the wrong prelude easier to reach.

Files: /home/jordy/Documents/imp-lang/imp_lang/src/cg/dispatch_plan.rs, /home/jordy/Documents/imp-lang/imp_lang/src/cg/names.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tp.rs, /home/jordy/Documents/imp-lang/doc/design/ast-refactor.md

### F30 2026-12-10

Verdict: pass
Tests: scripts/test.sh reports 347 unit tests passed and 0 failed. `example` fails with legacy C type errors in IMPsimple.c. That failure was already there and is outside this step.

Findings: none blocking. I checked every part of the step against the Plan:
- (2) The header in /home/jordy/Documents/imp-lang/imp_lang/src/tp/validate_tp.rs, lines 37-38, says the Q97 error is suppressed for the whole function. The code matches: the `else` branch at lines 161-169 drops every unplaceable-middle error once a second capture exists. The existing test `ctp_rejects_ambiguous_split_at_param` checks this, because `error_at` asserts exactly one diagnostic and `i32[d1:shp1,d2:shp2]` also has a middle that cannot be placed.
- (3) `ctp_rejects_unplaceable_middle_at_param` in /home/jordy/Documents/imp-lang/imp_lang/src/tp.rs (lines 132-145) now runs over `i32[d:s, n, n:t]`, `i32[d:s, d:t]` and `i32[d>0:s, d:t]`. Edge cases (lines 36-37) name that shape, including the `d>0:s` form. I ran the new pipeline by hand: `i32[d:s, d:t]` and `i32[d:s, d>0:t]` each give one Q97 error at the parameter. `fn f(i32[d:s] a, i32[d:u, d:v] b)` is correctly accepted, since `d` is already bound by `a`.
- (4) Limitations (lines 72-74) list the left-to-right count inside a parameter. I confirmed the claim: `fn f(i32[d:s, n:t, n] a)` gets "2 unconstrained rank captures", while `has_unplaceable_middle` alone would accept it.
- (5) The `//!` header has no line over 100 characters. The only longer lines in the file are diagnostic string literals and `Misuse::message`, which rustfmt does not wrap and which are outside F30.
- Implementation log: "Deviations: none". The diff matches the step, and only the two planned files were touched.

Optional nit, not required by the Plan: the limitation in (4) has no test pinning its current behaviour. A test like `ctp_rejects_ambiguous_split_at_param` on `i32[d:s, n:t, n]` would flag the change when the limitation is lifted.

### S19 2026-12-10

Verdict: pass. Nothing blocks the step. Five small findings below; finding 1 is a process gap the implementer should record.

Tests: `scripts/test.sh` ran 358 unit tests: 358 passed, 0 failed. The `example` build fails, but that build uses the legacy pipeline and the failures are its known C type errors (pre-existing, already noted in the log).

Done-when check:
- `scripts/run.sh --next stdlib/src/stdlib.imp CGC` prints C with no panic.
- I compiled that C with the matching `CGH` header using `gcc -std=c11 -Wall -c`. It compiles with only unused-variable warnings, which are the shape-prelude pattern variables that `DCR` keeps on purpose.
- Unit tests check that only a family reached through `Wrapper` gets a dispatch wrapper (`bar` gets none), and that the wrapper tests the plan in order and then calls `abort()`.

My own programs compiled cleanly with gcc and looked right: a scalar boxed for a wrapper and unboxed inside it (with a `dim == 0` test first), a `Cond` whose branches differ in scalar/array, constants of every base type, and a fold that resolves statically.

Findings (most severe first):
1. [docs] `doc/design/ast-refactor.md` Implementation log S19: deviations (1)–(3) have no matching answered Question.
   - The three deviations are: box/unbox conversion at every call, result, fold and branch, with the new `imp_box_<T>` helpers; the new `imp_shape_eq`; and the new C variable naming scheme.
   - (1) changes semantics beyond "ported", even though the change is justified (legacy emitted mismatched C).
   - Fix: add an answered Q (fixer or user) that records these choices.
2. [design] `imp_lang/src/cg/codegen_c.rs:422` (`array`): a nested array literal such as `fn nest(i32 x) -> i32[2,2] { [[x,x],[x,x]] }` passes `TI` and emits invalid C (`int32_t *_3__data; _3__data[0] = _1;` where `_1` is an `ImpArrayRaw`). The header lists this as a Limitation, but the failure only appears later, in the C compiler. Fix: `todo!("non-scalar array elements")`, or a diagnostic, whenever an element is not surely scalar; the same for comprehension elements.
3. [test] `codegen_c.rs:181` `Reached::visit_fold`: no test covers a fold function called through `Callee::Wrapper`. If this override were removed, the wrapper would be called but never emitted (a C link error), and every test would still pass. Fix: add a test with an overloaded fold function that is only resolvable at runtime. I could not quickly find a program that `TI` accepts for this.
4. [nit] `codegen_h.rs:74` `c_var`: a source variable named `_` (stdlib `genarray` uses one as its index vector) becomes `__6`, and its helpers become `__6__ub0` and so on. Identifiers that start with `__` are reserved in C. Fix: map `_` to a non-reserved stem, e.g. `w_6`.
5. [nit] `codegen_h.rs:70`: zero-parameter prototypes are written `IMP_cst__void()` rather than `(void)`, the same as legacy. In C before C23, `()` leaves the parameters unspecified. One-line fix.

Files changed by the step beyond its file list: `imp_lang/src/cg.rs` (module declarations and `pub use`) and `TODO.md` (the comprehension loop-count item). The log names both; they are fine.

My test programs are in `/tmp/claude-1000/s/156290792230/scratchpad/` (`t1.imp` to `t5.imp`, plus `stdlib.c` and `IMPstdlib.h`).

### F31 2026-12-10

Verdict: pass. The code meets F31. The one real gap is process: none of the log's three deviations has an answered question.

Tests: `cargo test -p imp_lang -p imp_core` passes 363 tests with 0 failures. `scripts/test.sh` reports FAILED only for the `example` build. Its errors are the known C type errors from the legacy pipeline (IMPsimple.c), which existed before this step.

Done-when check:
- I compiled `stdlib.imp` to C with `--next ... CGH/CGC` and built it with `gcc -std=c11 -Wall -c`. It compiles with only unused-variable warnings.
- Finding (2) works: `nest` gives two diagnostics at `[x,x]`, and comprehension elements are reported too. `codegen_c` returns `Err`, so no invalid C goes out and nothing panics.
- Finding (3) works: `wrapper_for_a_fold_function` reaches `Callee::Wrapper` through a fold. It would fail without the `Reached::visit_fold` override, because nothing else marks `add` and the wrapper definition is asserted.
- Finding (4) works: `_` now becomes `_<index>`. I found no identifier starting with `__` in the stdlib C.
- Finding (5) works: zero-parameter UDF prototypes and definitions are written `(void)`, for example `IMP_zero__void(void)` in my test program.

Findings (most severe first):
1. [docs] doc/design/ast-refactor.md, Implementation log F31, Deviations (1) to (3): there is no answered Question for any of them, and the newest question is Q99.
   - (1) Mapping `_` to `_<index>` instead of `w_<index>` is harmless.
   - (2) The old comprehension special case is removed: when the body returned the index vector itself, it used to write `iv[0]`. That changes what a program means, since `{ iv | iv < [n] }` used to compile and is now rejected.
   - (3) The Plan says the diagnostic goes "at the element's span". For a bare variable it now points at the variable's definition.
   - Fix: record a fixer- or user-answered Q for these. (2) is the one that matters.
2. [nit] imp_lang/src/cg/codegen_c.rs:325 `require_scalar`: one diagnostic is emitted per occurrence, so it repeats when the same variable appears more than once.
   - `fn f(i32[n] a) -> i32[2,n] { [a, a] }` reports the same error twice, both at the parameter `i32[n] a` (1:6). That is Deviation (3) in action, and it reads oddly.
   - Fix: dedupe by `VarId` within one literal, or accept as is.
3. [nit] imp_lang/src/cg/codegen_c.rs:679 `wildcard_index_vector_is_not_a_reserved_c_name`: `!c.contains(" __")` only catches a `__` name after a space.
   - A regression such as `(__2` or `[__2` would pass.
   - Fix: assert `!c.contains("__2 ")` / `"__2."`, or check with a regex at an identifier boundary.
4. [nit] imp_lang/src/cg/codegen_c.rs:211 `wrapper_prototype` still writes `()` when a family has no parameters.
   - This is probably unreachable, since a family without parameters cannot need runtime dispatch. Still, it is out of step with (5).
   - Fix: reuse the `void` rule, or add a comment explaining why it cannot happen.

Scratch files are in /tmp/claude-1000/s/156290792230/scratchpad/f31/: t1.imp, t2.imp, and the generated stdlib.c / IMPstdlib.h.

### S20 2026-12-10

Verdict: changes needed (small)
Tests: scripts/test.sh: 367 unit tests pass. The `example` build fails with legacy C type errors in IMPsimple.c. That failure was already there and S20 does not touch it.

Context: the S20 implementation (codegen_ffi.rs, ImpError in imp_core, compile_next emitting CGRS) is already in HEAD 39a8ce0. The working-tree diff adds only the four tests and the doc update, so I reviewed the full files.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:183-196: the generated Rust can produce warnings in the host crate.
   - Every array position gets `let shp<i> = arg<i>.shape();`. When no test of the plan reads it, the variable is unused.
   - This happens for a family whose only UDF is `fn g(i32[_:_] a)`: the plan is just `RankGe(0, 0)`, which deviation (2) filters out, so the condition becomes `if true`.
   - I checked this in a scratch crate (path dependency on imp_core, `cargo check`): "warning: unused variable: `shp0`".
   - So the log's claim that the output compiles "without warnings" holds only for the test program it used. Every host that `include!`s such a module will get this warning.
   - Fix: emit `#[allow(unused_variables)]` on each wrapper (or name unused ones `_shp<i>`), and add a unit test for an AUD-only family.
2. [docs/process] Implementation log S20 "Deviations" (1)-(5) have no matching answered question. Q99 and Q100 show the convention used so far: the check opens a Q for logged deviations. Two of them change the host-visible API:
   - (1) wrapper parameters are `arg<i>`. The legacy direct wrapper used source names, and the Plan says "Arguments as today".
   - (4) a single-UDF family now dispatches and can return `Err`. The legacy direct wrapper had no `Err` path.
   - (3) `_void` and (2) dropping `RankGe(_,0)` are minor but should be recorded too.
   - Fix: add a Q recording these five deviations, with the user's answer.
3. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:40, header "Implementation": "Families in family order, UDFs in FundefId order". That is true only for the `extern "C"` block. Inside each wrapper the UDFs are tested in `dispatch_plan` (SO) order, which the `multi_udf_family` test relies on. Fix: say so in the header.
4. [docs] codegen_ffi.rs header, Edge cases: the deviations are not mentioned there.
   - A single-UDF family also dispatches and can return `Err`.
   - Parameters are `arg<i>`.
   - A plan with no tests yields `if true`.
   These are visible to the host and belong in the header.
5. [test] There is no test for a family whose plan has no tests (`i32[_:_]`, or a zero-parameter `fn z()`). That gap is why finding 1 went unnoticed.
   - The existing tests are substring checks. They would fail if dispatch order, `Err`, or tuple layout broke, so they do cover the Done-when criteria (one UDF, multi UDF, scalar/array position, tuple result with `#[repr(C)]` struct, `extern "C"` declaration and `Result<(ImpArray<i32>, i32), ImpError>`).

Checked and fine:
- `ImpError` matches the Plan (derives, `Display`, `Error`).
- Scalar handling of the Rust types agrees with the C declarations: `scalar()` and `Type::rs_str` (via `is_array`) and `names.rs`'s `is_definitely_scalar` give the same answer for every pattern.
- The `unwrap_scalar` and `ImpArray::scalar` paths are guarded by the plan's rank tests.
- Slice and `len() - k` expressions come after their rank tests (checked `h`, `k`, `sel`), so they cannot panic.
- Moving an argument inside a returning branch borrow-checks.
- Tuple structs are de-duplicated by name.

### F32 2026-12-10

Verdict: pass
Tests: scripts/test.sh gives 369 unit tests passed, 0 failed. The `example` build fails with legacy C type errors in IMPsimple.c. That failure was already there, and F32 does not touch that code.

All five planned items are done. I checked F32 against the Plan (S20 check findings 1, 3, 4 and 5, and Q101):
- **(1) Unread shapes:** `shp<i>` is now bound only when some test reads it, after the always-true `RankGe(_, 0)` tests are filtered out. I wrote a scratch program with `h(i32[n] a, i32[_:_] b)`, `g(i32[_:_] a)`, `z()`, `k(i32 a, i32[_:_] b)` and `m(i32[d:s] a, i32[d:s] b)`. I generated its Rust with `--next -b CGRS`, together with the Rust for `stdlib.imp` (17 functions). Both pass `cargo check` against `imp_core` with no warnings. In `h` only `shp0` is bound; `g` and `z` bind none.
- **(3) and (4) Header:** it now says UDFs are declared in `FundefId` order but tested in `dispatch_plan` order. Its Edge cases list single-UDF dispatch with `Err`, the `arg<i>` parameters, and `if true` for a plan with no tests. This matches the code.
- **(5) Tests:** `any_rank_binds_no_shape` and `zero_parameters` would fail if an unused `shp` came back, since they assert that the whole output has no `shp`.
- **Scope:** only `codegen_ffi.rs` changed, plus a TODO.md entry about Rust-side name clashes, which is fine. The log lists no deviations, which matches the diff.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_ffi.rs:302-348: `test_reads`, `len_reads`, `axis_reads` and `measure_reads` copy by hand which arguments `test`, `len`, `pos` and `num` read. They agree today; I checked every `Test`, `Measure` and `AxisRef` arm. If a future `Test` variant updates only one side, the host gets "cannot find value `shpN`", and no unit test checks that the generated code compiles. Suggested fix: a comment on `test` saying the two must stay in step, or one function that renders the condition and records what it reads.
2. [nit] Implementation log F32: it says "366 `imp_lang` unit tests pass (2 new)". The run gives 369, and S20 logged 367, so 367 + 2 = 369. Fix the count.
3. [nit] Outside the scope of this step: a position that is a scalar in every UDF still gets `let shp0: &[usize] = &[]; if shp0.len() == 0`, a test that always holds (see `k` above). rustc does not warn about it, so this is cosmetic only.

My scratch files are in /tmp/claude-1000/s/156290792230/scratchpad/f32/: t.imp, gen.rs, std.rs and the crate/ directory.

### S21 2026-12-10

Verdict: pass. Only small follow-ups, none blocking.

Tests: `scripts/test.sh` gives 353 unit tests passed, 0 failed. `example` fails to build with "no matching instance of `add` for (usize[4], usize[5])". That is the `we_could_statically_figure_this_error_out` diagnostic that Q53 intends, and the step allows it. `cargo check -p imp_lang -p imp_core` passes with 1 warning: `PhaseId::next_s` is unused, and the log says it was unused before too. `cargo test -p stdlib` builds through the new pipeline and all 18 tests pass. `scripts/phases.sh` lists every phase with its header.

The rest of S21 is met: `compile` now runs the new pipeline, `--next` is gone, `FLT`/`SSA`/`RNF` are removed, `legacy/` is deleted, and `id-arena`/`typed-arena` are dropped. Both `build.rs` files set `--debug-print` when `PROFILE` is `debug` (Q16) and handle the `Result`.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/example/src/main.rs:45,52: the step added `.unwrap()` everywhere but kept the old name `overload_demo_usize_usize` (twice). The new CGRS emits `pub fn overload_demo(...)`; I checked with `simple.imp` minus the Q53 function. So `main.rs` still fails to compile even if `simple.imp` were fixed, and the port looks finished when it isn't. Fix: rename to `overload_demo`, or note in TODO.md that `main.rs` is not up to date.
2. [docs] /home/jordy/Documents/imp-lang/TODO.md:99: "`example/` does not build (dispatch wrappers)" gives the wrong reason now. The example fails on purpose because of Q53's `we_could_statically_figure_this_error_out`. That function means `cargo run -p example`, and so `scripts/test.sh`, can never succeed while it stays in `simple.imp`. The user should decide whether that is acceptable; options are moving the function to a unit-test fixture or making `test.sh` expect the failure. Fix: reword the item, or hand it to S22, which closes TODO items anyway.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs:4,8: the comments "used by the new pipeline from S3 on" and "from S12 on" are stale now that there is only one pipeline. The blanket `#[allow(dead_code, unused_imports)]` on `common` and `ir` can now hide dead code that is really dead. Fix: drop the attributes, or narrow them and update the comments, then remove whatever turns out to be dead.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/phase.rs:119: `PhaseId::next_s` has no caller now that legacy is gone. S21 is the cleanup step, so it could be removed here.
5. [nit] The S21 log lists two deviations: `scripts/lib.sh`/`scripts/phases.sh`, and the test callers plus `tests/cli.rs` following the rename. Neither has a matching answered question. Both changes are forced by the step itself, and the scripts work, so this is only about the process.

Pre-existing, not part of S21: CLAUDE.md still describes the `legacy/` layout. S22 covers that.

### F33 2026-12-10

Verdict: pass

Tests: `scripts/test.sh` gives 354 unit tests passed, 0 failed, and "example: ok". `cargo run -p example` runs to the end. `cargo check --workspace --all-targets` (debug) gives no Rust warnings. No failures, pre-existing or new.

All five F33 items are done:
- The Q53 function is moved into `known_shape_mismatch_is_no_matching_instance` in `/home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs`. The test checks the message and the span, so it would fail if the diagnostic broke.
- `main.rs` now calls `overload_demo` and adds `.unwrap()` to every call.
- The `#[allow]`s on `common` and `ir` are gone. The dead code they hid is deleted, or kept under a narrow allow that states its reason (as the Plan permits).
- `next_s` is deleted.
- The TODO item is reworded.

The log lists four deviations. (4), disabling `sumlast`, matches the answered Q104. (1) is within the Plan's "or narrow them with a current reason". (2) and (3) are small consequences of (1) that the step forced. None of them needs a question of its own.

Findings (most severe first):
1. [docs] "Done when `cargo check` gives no warnings" does not hold as written. Now that `example` and `stdlib` build, their `build.rs` passes on dozens of gcc `-Wunused-variable` warnings in the generated C (for example `IMPsimple.c:106 shp_2`, `d_1`, `n_5`). These are unused shape-prelude variables that `CGC` emits. The log says "no Rust warnings", which narrows the criterion without saying so. F33 did not cause this, but nothing records it either: TODO.md has no item for it. Suggested fix: add a TODO.md item ("`CGC` emits unused shape-prelude variables, gcc `-Wunused-variable`"), or have `DCR` drop unused prelude statements later.
2. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/ir/vars.rs:144`: `cargo check --release -p imp_lang --tests` warns about the unused imports `BaseType` and `Type`. They are used only by `#[cfg(debug_assertions)]` tests. This appeared before F33, but F33 promised a warning-free check. Suggested fix: move the imports into the cfg'd tests, or put `#[cfg(debug_assertions)]` on the import.
3. [nit] `/home/jordy/Documents/imp-lang/TODO.md`: the item "Release-mode tests do not compile: `legacy/cg/rename_fundefs.rs` ..." is stale, because `legacy/` is gone and release tests now compile. S22's list of TODO items to close does not include it. Close it in S22.
4. [nit, not a regression] The example prints `sum2d = 3` and `sum2d = 6` for a 2x3 array whose sum is 21. The assert is already commented out in HEAD, and the probable cause is the same `ATP` segment-binding bug. The new TODO line covers only `sumlast`. Mention `sum2d` there too, so S22's "end-to-end examples with asserted results" re-enables both.

Remaining `#[allow]`s on `cg` and `tc` in `/home/jordy/Documents/imp-lang/imp_lang/src/lib.rs` are outside this step's scope and each states a current reason.

### F34 2026-12-10

Verdict: changes needed
Tests: scripts/test.sh passes (356 unit tests, example ok). `cargo run -p example` prints sum2d = 21 twice with the asserts enabled. `cargo test -p stdlib` passes. No pre-existing failures.

I also ran the generated C for my own cases by linking a small C main against it (files in /tmp/claude-1000/s/156290792230/scratchpad). Correct results:
- Rank-3 fold with a lower bound, [1,0,2] <= iv < [3,2,5]: counts 12 indices.
- `iv < []`: runs once.
- `iv < [3,0]`: never runs.
- Rank-3 comprehension with a lower bound: shape and data are right.

Findings (most severe first):
1. [severity: bug] imp_lang/src/cg/codegen_c.rs, `flat_extent` and `bounds`: if `lb > ub` on some axis, the extent `ub[k] - lb[k]` wraps around as `size_t`. `__count` becomes about 2^64.
   - A fold then hangs: `fn cnt(usize[k] lb, usize[k] ub) -> usize { fold(0, +, { 1 | lb <= iv < ub }) }` with lb=[5], ub=[2] timed out.
   - The same fold through the static path (`usize[1]` parameters) returns 0, because `for (i = lb; i < ub; ...)` never runs. So the flat path changes behaviour depending only on whether the length is statically known.
   - A flat comprehension would also write past its allocation.
   - Fix: clamp the extent in `flat_extent`, as `(ub > lb ? ub - lb : 0)`, and add a unit test. Also document the `lb > ub` case under Edge cases in the header. Today the header covers only `[]` and zero extents.
   - The static comprehension path has a related older problem: `__len = ub - lb` wraps too, so the malloc size is huge, though the loop never runs. It could share the clamp.
2. [severity: design, pre-existing] doc/glossary.md:150 says that with `lb`, "elements below it are zero", so the result would have shape `ub`. Both paths (the static one before this step, and F34's flat one) build an array of shape `ub - lb` instead. F34 copies the static path, so this is not a regression. But the Design and the code disagree. Either fix the glossary or add a TODO.md item.
3. [severity: docs] The Implementation log's deviation (3), "iv data allocated once before the loop", has no matching question. It is low-stakes, and the header documents it.
   - It does create aliasing: any value that keeps `iv` past an iteration (for example a fold accumulator that is an array and returns its element) silently sees later indices.
   - The static path's iv was a stack array scoped to the loop, which is no better (a dangling pointer).
   - Suggest one line in Limitations: "`iv` must not outlive its iteration".
4. [severity: test] No unit test or run-time check covers the edge cases the header claims: `iv < []` running once, and a zero extent never running.
   - I confirmed both by running the generated C, but nothing in the suite would catch a regression.
   - The `sum2d` asserts in example/src/main.rs cover only rank 2 without a lower bound.
   - Consider a stdlib or example assert for rank 3 or rank 0, such as `sum` of a scalar.

Plan coverage is otherwise complete:
- Both required unit tests exist (the flat loop, and `comprehension_fills_a_new_array` unchanged for static rank 1).
- The asserts are re-enabled.
- The TODO "one loop per axis" item is removed, and the header Limitations entry is gone.
- `bounds` and `open_loops` treat AKD and AUD index vector types alike, as the flat case.

### F35 2026-12-10

Verdict: changes needed
Tests: scripts/test.sh: 360 unit tests passed, example ok. Nothing fails, so nothing to mark as pre-existing.

Findings (most severe first):
1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs:503-529 (static path of `tensor`): a comprehension over an empty bound produces C that does not compile. Example: `fn g() -> usize { { 7 | iv < [] } }`. TI types the result as the scalar `usize` (`_3: usize = {... | iv: usize[0] < _0}`). CGC instead builds `ImpArrayRaw _3 = IMP_MK_ARRAY(_3__len, 0, ...)` and emits `return _3;` in a `size_t` function. gcc gives: "incompatible types when returning type 'ImpArrayRaw' but 'size_t' was expected". The bug is older than F35 (HEAD's static path does the same), but F35 explicitly covers the `iv < []` edge case and the new "shape `ub`" rule, which for `ub = []` means a scalar. `empty_index_vector_runs_the_body_once` only tests a fold, so the comprehension case is untested. Fix: when the static length is 0, emit the body once and assign the scalar. Otherwise report it as not yet supported, and add a test and a header Edge-cases line.
2. [design] lb and ub may have different lengths, and nothing checks it. TI does not unify their lengths: `fn h(usize[2] lb, usize[_] ub)` gives `iv: usize[_]`, which ignores lb's known length. Neither the wrapper nor the C checks them at run time. The flat path F35 extends (`flat_extent`, `open_loops`, the `<iv>__pos` loop) reads `iv__lb[k]` for every `k < ub.len`. If lb is shorter, that read is out of bounds, which is silent memory corruption, not an `Err` returned to the host. The static path trusts iv's static length in the same way. This is not caused by this step, but F35's clamping work assumes the lengths are equal. Fix: TI should require (or unify) equal lengths and reject a mismatch, or the C should check `lb.len == ub.len`. At minimum, add an item to TODO.md (grep finds none).
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs:89-95 and the static path: the C for an empty index vector is `size_t iv__data[0] = {  };`. Both the zero-size array and the empty initializer are GNU/C23 extensions (gcc -std=c11 -pedantic warns about each). The build accepts them today, but the code is not portable. A one-element dummy array, or `NULL` data, would avoid it.
4. [nit] Implementation log F35, Deviations 1-3: none has a recorded question. Deviation 1 (no explicit clamp in the static path, although the Plan says "clamped ... in the flat and the static path") behaves the same as the Plan and the header explains it. Deviations 2 and 3 are internal choices. Acceptable, but the Plan wording no longer matches the code.

Otherwise the step meets the Plan:
- The flat path clamps each extent.
- Both paths give a comprehension the shape `ub`, zero-filled with calloc, and write at `iv`'s position.
- The header's Edge cases and Limitations lines are updated to match the code.
- The glossary wording is sharpened.
- All four requested unit tests exist and would fail if their feature broke.
- The rank-3 `sum` assert (300) runs end to end in /home/jordy/Documents/imp-lang/example/src/main.rs.

### F36 2026-12-10

Verdict: pass (minor follow-ups)
Tests: scripts/test.sh: 364 unit tests pass, including the 4 new ones. The `example` stage fails with "package `example` not found in workspace". That failure was already there before this step: the HEAD "adjust example structure" commits removed `example` from the workspace, and the implementation log records the same thing.

I checked F36 against Q109 and the Plan's "Done when" criteria, and all three parts are met:
- `TI` gives an error when the bounds are two different constants. This works in both comprehensions and folds, through `rules::bounds`.
- `CGC` adds the run-time `lb.len != ub.len` check (prints to `stderr`, then calls `abort()`). It is skipped when both lengths are the same constant or the same pattern variable.
- `iv < []` now evaluates the body once. This also works when the body is an array: I tried `{ [1,2,3] | lb <= iv < ub }` with `usize[0]` bounds and the generated C is correct.
- The TODO.md entry and the header Edge cases were added.

Skipping the check for a shared pattern variable (`usize[k] lb, usize[k] ub`) is safe. The Rust wrapper already tests `shp0[0] == shp1[0]` before calling the C.

Findings (most severe first):
1. [design] `imp_lang/src/tc/rules.rs:269` (`bounds`): the doc says it checks "that both bounds are arrays", but `array()` only rejects tuples. Scalars and higher-rank bounds get through:
   - A scalar lower bound passes `TI` and then produces C that does not compile. `fn f(usize lb, usize[_] ub) -> usize { fold(0, add, { 1 | lb <= iv < ub }) }` emits `if (lb_0.len != ub_1.len)` on a `size_t lb_0`. The `.data` read had the same problem before F36, so it is not new, but F36's check now emits it on the static path too.
   - A matrix bound is accepted silently. `usize[2,2] lb` with `usize[4] ub` gives a 4-axis `iv`, because `.len` counts elements, not axes.
   - Fix: have `bounds` require rank-1 vectors (`get_vector().is_some()`, or rank not provably ≠ 1). Then "provably differ" covers rank mismatches as well. If this is out of scope for F36, add it to TODO.md.
2. [docs] Implementation log, F36 "Deviations" (`doc/design/ast-refactor.md`, near line 3222):
   - Deviation (1), the check on the static path, is not really a deviation. Q109 says "when they are not statically known equal", which already covers it.
   - Deviation (2) has no matching answered question. The new `run_c` tests need `cc` on `PATH`, and `cargo test` now panics without a C compiler. Either ask and record a question, or mark these tests `#[ignore]` / skip them when `cc` is missing.
3. [nit] `imp_lang/src/cg/codegen_c.rs:613-625`: when `lb` and `ub` are the same variable (`lb <= iv < lb`), `CGC` emits an always-false `if (lb_0.len != lb_0.len)`. Fix: also skip the check when `lb == t.ub`.
4. [nit] `imp_lang/src/cg/codegen_c.rs:620`: the abort message prints the IMP base name (`self.f.name`). For an overloaded family it does not say which instance failed. Consider the mangled C name or the signature.
5. [nit] `imp_lang/src/cg/codegen_c.rs` test `empty_static_index_vector_gives_the_body_once`: it asserts on SSA names (`size_t _3 = _2;`), so it breaks whenever variable numbering changes. The run test already covers the behaviour, so the exact-string assert could be loosened.

The changes are in the working tree under /home/jordy/Documents/imp-lang: `imp_lang/src/tc/rules.rs`, `imp_lang/src/tc/type_infer.rs`, `imp_lang/src/cg/codegen_c.rs`, `TODO.md`, `doc/design/ast-refactor.md`.

### F37 2026-12-10

Verdict: changes needed (small: one doc sentence plus a decision on the run-time gap)
Tests: scripts/test.sh: 365 unit tests passed, 0 failed. `example` FAILED because "package `example` not found in workspace". That failure was already there before this step (recent "adjust example structure" commits; the log records it since F36). stdlib/src/stdlib.imp still compiles through CGC.

F37's changes are the rank check in `bounds`, its doc comment, one header line and one test. The rest of the diff is F36. The check does what the Plan asks. A scalar `lb`, a `usize[2,2]` `lb` and a `usize[d>1:s]` `ub` (fold path) are rejected. `usize[d:s]` is still accepted. The lower bound is checked before the upper bound, and the comprehension and fold paths share `bounds`.

Findings (most severe first):
1. [design] imp_lang/src/tc/rules.rs:269-287 and cg/codegen_c.rs: a bound whose rank is not provably 1 (`usize[_:_] ub`, `usize[d:s]`) passes TI, and nothing checks its rank at run time. I tried `fn f(usize[_:_] ub) -> usize { fold(0, add, { 1 | iv < ub }) }`. CGC emits `iv__n = ub_0.len; iv__ub = ub_0.data`, so a rank-2 `ub` such as [[2,2],[2,2]] is silently read as a length-4 vector. A scalar `ub` is read as `[n]`. This is the same "not statically known" case that Q109 covers with a run-time `lb.len == ub.len` check, but rank has no matching `dim == 1` check. Under Q32, an internal failure should abort rather than give a wrong result. Fix: have CGC emit `if (b.dim != 1) abort` with a message when a bound's rank is not known to be 1, or ask the user and add it to TODO.md. Today neither the header nor TODO.md mentions this.
2. [docs] imp_lang/src/tc/type_infer.rs:34-36: the header says "Lengths not known equal are checked at run time by `CGC`. So is a bound whose rank provably differs from 1". "So is" refers back to "checked at run time by CGC", so the sentence says the rank error is a CGC run-time check. It is actually a TI compile error. Rewrite it as, for example: "A bound whose rank provably differs from 1 (…) is an error." If finding 1 is not fixed, also state that an unknown rank is not checked at run time.
3. [docs] The Implementation log for F37 lists two deviations with no answered question: (1) the test is in type_infer.rs, not with `bounds` in rules.rs, and (2) the message gives the rank, not the bound's type. Both are minor and reasonable, but the workflow needs a matching question or a Plan annotation for each.
4. [nit] imp_lang/src/tc/rules.rs:280: the minimum-rank check uses `min_rank() > 1`. A segment with a constant rank is already handled by `rank()`, so this branch only covers variable-rank segments, which is correct. The doc comment says "a minimum rank above 1", which matches the code. No change needed; I am noting that I checked it against `TypePattern::min_rank` in imp_lang/src/common/ty.rs:233.

Files reviewed: /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs. The repro is in /tmp/claude-1000/s/156290792230/scratchpad/a.imp.

### F38 2026-12-10

Verdict: pass
Tests: scripts/test.sh: 367 unit tests passed, 0 failed. `cargo run -p example` fails because the package is not in the workspace. That failure is pre-existing and known (F36).

F38 meets its plan entry:
- `vector_check` in `/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs` emits `if (b.dim != 1)` with a `stderr` message and `abort()`. It is skipped when the type has rank `Some(1)`.
- The rank check comes before the Q109 length check, which matters: for a rank-2 array `.len` is the element count, not a vector length.
- The header Edge cases are updated, and so is the `type_infer.rs` header.
- There is a test on the generated C, and a `run_c` test with a rank-2 `ub` that expects the abort and the exact `stderr` text. Both would fail if the check were removed.
- The log lists no deviations, and I found none that need a question.

I also ran `usize[d>0:s]` bounds, and a fold nested inside a rank-generic comprehension. Both produce correct C. TI accepts min-rank 1 and CGC adds the run-time check.

Findings:
1. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs` (`bounds` / `vector_check`): the check is emitted every time a tensor uses a bound, so the same variable can be checked more than once.
   - With `{ fold(0, add, { 1 | iv < ub }) | jv < ub }` and `usize[d:s] ub`, the `ub_0.dim != 1` check is emitted once outside the outer loop and again inside it, where it runs on every iteration.
   - With `lb <= iv < lb`, the same variable gets both a "lower" and an "upper" rank check. This is like the existing TODO.md item about the always-false length check.
   - It is harmless but wasteful. Suggested fix: add it to the TODO.md entry about the `lb == ub` length check, for example "skip a rank/length check on a variable already checked in an enclosing scope, or when `lb == ub`". It is not worth fixing in this step.
2. [nit] The `run_c` test calls the mangled name `IMP_count__usize_X0_X`, so it breaks if the mangling changes. This is the same kind of brittleness TODO.md already records for the F36 test. Optional: mention it in that same TODO.md item.

### S22 2026-12-10

Verdict: changes needed (small, docs only)
Tests: scripts/test.sh: 367 unit tests passed, 0 failed; example: ok. `cargo run -p example` prints sum2d = 21 (twice) and sum3d = 300, and all asserts pass. scripts/phases.sh and scripts/phase-docs.sh list all 13 phase modules with their new headers (RD is inline in lib.rs).

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/TODO.md (Infrastructure, the new "End-to-end examples" item): this item is wrong. It says to "Re-enable ... the `sum2d` asserts" and that "`sum2d` prints 3 and 6 for a 2x3 array whose sum is 21". F34 already fixed that (Q105), and the asserts are enabled in example/src/main.rs:20-27 and pass. As written, the item sends a future reader after a bug that no longer exists. Fix: drop the sum2d text and keep only the `sumlast`/ATP segment-binding part.
2. [docs] /home/jordy/Documents/imp-lang/doc/design/_template.md:26 still says "which trav_* methods change", and /home/jordy/Documents/imp-lang/scripts/fn-doc.sh:5 uses `trav_tensor` as its usage example. Neither method exists any more. The Done-when says no doc should mention `Traverse` as current, and the template is a doc that seeds every new design. The implementation log names only the `.claude/` files as left unchanged, not these two. Fix: say `visit_*`/`rebuild_*` and use a current method name in the example. The `.claude/agents/{checker,implementer}.md` and `.claude/skills/{refine,quick}/SKILL.md` files also still say `trav_*`, `Traverse` and `Invariant`, so reviewers and implementers keep getting outdated instructions. The log calls these out of scope; they need a short-track follow-up or a TODO.md entry.
3. [docs] /home/jordy/Documents/imp-lang/doc/glossary.md:37: **Phase driver** is still marked *(proposed)*, but driver.rs exists and the same entry now points to it. Drop the marker.
4. [process] Implementation log, S22 Deviations (1)–(3): there is no matching answered question for any of them. (1) TODO.md closes the ShapeFacts item and the glossary drops its "Shape facts" entry. (2) CLAUDE.md's Conventions line was changed. (3) The release-mode-tests TODO item was closed. I checked the substance and each is fine: no `ShapeFacts` or `used_names` is left in imp_lang/src, and the edits match the code. But the rule says every deviation needs an answered question, so record them as questions.
5. [nit] /home/jordy/Documents/imp-lang/Cargo.toml and /home/jordy/Documents/imp-lang/Cargo.lock: `example` was added as a workspace member, uncommitted. No step's log covers this (F36's log still calls example "not a workspace member"). It is outside S22's files. If the user made this change, ignore this; otherwise it should be logged.

Checked and accurate: architecture.md against driver.rs (show before validate, catch_unwind, the validate rule `cfg!(debug_assertions) || ctx.validate`, the Ctx fields), the Rebuild required methods, VisitMut's `rewrite_stmt`/`visit_use_mut`, `each_fundef_mut`/`FundefMut`, `defs`/`clone_block_fresh`, the rules.rs function names, `dispatch_plan`/`c_names`, and the RD phase. Also checked: conventions.md against the `test_util` helpers, the glossary's `AxisPattern::Extent`/`Segment` (the `_` wildcard exists), and overloading.md's Families section against VO's header and code. Every TODO close and add listed in the Plan is present, and DCR has `outer_use_in_comprehension_is_kept`. The diffs in codegen_c.rs, rules.rs and type_infer.rs belong to F36–F38, which were already reviewed, so I did not review them here.

### F39 2026-12-10

Verdict: pass. The one fix needed is a one-line contradiction in the glossary (finding 1).
Tests: `scripts/test.sh` reported 367 unit tests passed, 0 failed, and `example: ok`. No failures, so nothing pre-existing to mark.

The Done-when grep over `.claude/`, `doc/` (without ast-refactor.md) and `scripts/` finds only two hits: the glossary's **Invariant** entry and architecture.md's "### Invariants". Both describe the current `I: Inv` IR, as the log says. CLAUDE.md has no `legacy/` or `trav` left either.

I checked the new names against the code and they exist: `Visit`/`VisitMut`/`Rebuild`, `rewrite_stmt`, `visit_*_mut`, `rebuild_*`, `Inv`, `Untyped`/`Typed`. `scripts/fn-doc.sh rebuild_callee imp_lang/src/tc` works and finds `resolve_dispatch.rs:66`. The `sum2d` asserts are active in `/home/jordy/Documents/imp-lang/example/src/main.rs:21,26`, so the TODO entry that now keeps only the `sumlast` part is correct.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/glossary.md:81-85: the plan did not include this edit and the F39 log does not mention it. It expands the AKV/AKS/AKD/AUDGN/AUD abbreviations. The AUDGN line now contradicts itself: "rank unknown but at least N (Array of Unknown Dimensionality Greater than N)". `AUDGN(1)` means rank ≥ 1 (`d>0:shp`), and an earlier F4 deviation deliberately reworded the `ShapeKnowledge::AUDGN` doc to "at least N". The glossary is the terminology authority, so this off-by-one will spread. Fix: either drop the expansion or make the two halves agree (for example "rank unknown but at least N"). Then either record the change in the F39 log or leave it out of this step.
2. [nit] doc/design/ast-refactor.md, F39 log: the deviation that replaces "aliased `ExprCell`s" with the SSA check in `checker.md` cites no question. It is harmless and well reasoned, but it should cite one, or the plan text should cover it.
3. [nit] /home/jordy/Documents/imp-lang/.claude/skills/design/SKILL.md:27-28 and /home/jordy/Documents/imp-lang/.claude/skills/refine/SKILL.md:22: the rewrapped lines are uneven, some long and some short. Rewrap them to the file's line width.

### Feature 2026-12-10

Verdict: changes needed (small; the feature as a whole matches the Design)

Tests: scripts/test.sh: 367 unit tests passed, 0 failed; `example: ok`. No pre-existing failures.

I ran the Design's examples. They behave as specified:
- Body annotations: `i32[_]`/`i32[_:_]` are accepted. `i32[5]` and rank 1 are rejected with "cannot prove". A pattern variable gives the Q43 message. An annotation on a tuple is rejected.
- `let p, q, r = pair(..)` is rejected at `r`'s projection.
- `foo(x, x)` against `foo(i32[n], i32[n])` dispatches statically. `i32[3]` with `i32[_]` goes through `foo@wrapper`. `i32[3]` with `i32[4]` gives "no matching instance".
- CF folds `Proj` of a `Tuple`. DCR drops dead code and the unused projection, and keeps pattern-variable definitions (Q28).
- The Rust and C wrappers test ranks the same way: rank 0, `[n]`, `d>1`, and the repeated-extent test.
- Tuple results hit the documented Q47 `todo!` in CGH.

Every question Q1–Q114 is answered.

Findings (most severe first):
1. [bug] imp_lang/src/tc/rules.rs:201-224 (`prf_type`): TI does not check the operands of primitive functions, so it accepts ill-typed programs and CGC emits C that does not compile. This breaks Q13's rule that user errors are diagnostics and panics are only for compiler bugs. Three cases:
   - `fn f(i32[3] a) -> i32 { @addSxS(a, a) }` reaches C as `int32_t _1 = a_0 + a_0;`, adding two structs.
   - `fn f(i32[3] a, i32 i) -> i32 { @selVxA(i, a) }` passes a scalar where `imp_flat_index` expects an index vector.
   - `@addSxS(i32, u32)` and `@ltSxS(i32, f64)` type without error; the result takes the left operand's base type.
   This is ported from the legacy rule, but it is not in TODO.md or in the TI/rules Limitations. Fix: `SxS`/`S` operands must be scalars with equal base types, and `SelVxA` needs a `usize` rank-1 index. Add `type_infer` error-row tests for these. At minimum, record the gap in TODO.md and the header.
2. [test] imp_core/src/lib.rs:129, example/src/main.rs: the `Err(ImpError::NoMatchingUdf)` path is checked only as generated text (codegen_ffi.rs:405, 438). Q32/Q48 make it the only way a failure reaches the host, but no host program calls an exported function with non-matching arguments and checks the `Err`. Fix: add one such call to `example/src/main.rs` or `stdlib/src/lib.rs`, for example a rank-2 array passed to a rank-1 UDF, asserting `matches!(.., Err(ImpError::NoMatchingUdf { .. }))`.
3. [design] imp_lang/src/tc/sort_overloads.rs:72-80: SO does not use repeated pattern variables when it orders UDFs. The family `foo(i32[n] a, i32[n] b)` plus `foo(i32[_] a, i32[_] b)` panics with "No clear ordering", although the first is strictly more precise. This sits beside the TODO.md:21/26 items, which do not name this case. The Design (Q34) makes repeated variables part of the static-match proof, so SO and `resolve` disagree on what "more precise" means. Fix: add this example to the TODO.md SO item.
4. [docs] doc/design/ast-refactor.md, Implementation log F39: its deviation (1), which replaced checker.md's `ExprCell` question with the SSA question, has no answered question. Q114 is the last one. Fix: add Q115, or note that the change was accepted.
5. [nit] b.imp, c.imp (repo root): deleted in the working tree, but no step or log entry mentions them. They look like committed scratch files, and b.imp now correctly gives the fold element-type error. Fix: record the deletion in the F39 log line, or leave it to the user.
6. [nit] codegen_ffi output for a family whose only UDF has no tests (`pub fn t` in my probe) emits `if true { ...; return Ok(r); } Err(..)`, which leaves unreachable code in the host crate. This is harmless if warnings are allowed there. Otherwise emit the call directly when the plan's first test is trivially true.
