# Architecture: AST, IR and the phase driver

This describes the compiler as it is after the AST refactor. The decisions behind it, and the
alternatives that were rejected, are in [design/ast-refactor.md](design/ast-refactor.md).

## Pipeline

`lib.rs::compile` names every phase once, in order (`scripts/phases.sh` lists them):

```
source ─RD→ String ─SCP→ ast::Program ─CTP, ATP→ ─LOWER→ ir::Program<Untyped> ─VO, SO, TI→
       ─DR→ ir::Program<Typed> ─CF, DCR→ ─CGH, CGC, CGRS→ .h, .c, .rs
```

There are two representations, each with its own rules:

| Representation | Module | Used by | Rules |
|---|---|---|---|
| AST | `ast.rs`, `ast/show.rs` | `SCP`, `CTP`, `ATP` | names are `Symbol`s, nested expressions, types optional; not generic |
| IR | `ir.rs`, `ir/` | `VO` … `CGRS` | flat SSA, variables are `VarId`s, generic over an invariant; checked by types plus a validator |

`LOWER` (`lower.rs`) is the one translation between them. It resolves names, flattens and
renames into SSA in a single walk, because IMP has no loops, only nested regions. It also
builds the families and turns `ATP`'s shape prelude into ordinary IR statements.

The code generators read `IR<Typed>` directly. A third **codegen representation** (explicit
memory operations, loop nests) is planned, and gets its nodes with the first feature that
needs it.

Shared leaves live in `common/`: `Symbol` (a global interner), `Span`, `Type<N>` and
`ValueType<N>` (generic over how a pattern variable is named: `Symbol` in the AST, `VarId` in
the IR), `Const`, `Prf<Op>` (generic over the operand), and `IndexVec`/`VarMap`.

## The phase driver

A phase is a plain function, run by the `Driver` (`driver.rs`). It has one of three shapes:

```rust
fn phase(p: &mut R, ctx: &Ctx) -> Result<(), Vec<Diagnostic>>  // in place: d.run
fn phase(p: A, ctx: &Ctx) -> Result<B, Vec<Diagnostic>>        // by value: d.run_into
fn phase(p: &R, ctx: &Ctx) -> Result<String, Vec<Diagnostic>> // emit: d.emit
```

Around each call the driver:

1. sets the current phase, which `phase_log!` and `-d <phase>` read;
2. turns `Err(diagnostics)` into `Stop::Errors`;
3. runs the representation's validator (`trait Repr { fn validate(&self); fn show(&self) -> String; }`)
   in debug builds, or with `Ctx::validate`;
4. if `-b` names this phase, returns `Stop::Breakpoint` with the `show` text. `show` is taken
   before validating, so a malformed result can still be inspected next to the validator's
   message.

`Ctx` is read-only: `--debug-print`, `validate`, the module name, and the current phase.

**Phases communicate only through the program.** Anything a later phase needs (types, call
targets) is stored in the IR, in a field whose type the invariant fixes. A side table
(`VarMap<T>`) lives inside one phase. A phase may run several traversals, or none.

## The AST

```
ast::Program { fundefs: Vec<Fundef> }
Fundef { name, params: Vec<Param>, ret: ValueType<Symbol>, shape_prelude: Vec<Assign>, body: Block, span }
Block  { stmts: Vec<Stmt>, ret: Box<Expr> }
Stmt   = Assign { lhs: Symbol, ty: Option<Type>, rhs: Expr, span } | DebugPrint { var, span }
Expr   { kind: ExprKind, span }    nested; a tuple is ExprKind::Tuple, taken apart by ExprKind::Proj
```

The AST is an owned tree with no ids. `CTP` and `ATP` look only at signatures (`ATP` fills
`shape_prelude`), so the AST has no traversal traits yet. They are added with the first AST
phase that walks bodies.

## The IR

```
ir::Program<I> { fundefs: IndexVec<FundefId, Fundef<I>>,
                 families: IndexMap<(Symbol, BaseSignature), Vec<FundefId>> }  // FamilyId = index
Fundef<I> { name, params: Vec<Param>, ret: ValueType, vars: Vars<I>,
            pattern_vars: IndexMap<Symbol, VarId>, annotations: I::Annotations, body: Block<I>, .. }
Vars<I>   = VarInfo<I> per VarId, owned by one fundef    VarInfo { name: Option<Symbol>, ty: I::VarType, kind, span }
Block<I>  { stmts: Vec<Stmt<I>>, ret: VarId }
Stmt<I>   = Let { lhs: VarId, rhs: Expr<I>, span } | DebugPrint { var, span }
Expr<I>   = Cond | Call | Prf | Tensor | Fold | Array | Const | Tuple | Proj   (operands are VarIds)
```

- Variables, including parameters, are `VarId`s into the fundef's `Vars`. Variables are never
  removed, so side tables keyed by `VarId` stay valid. Identity is the `VarId`.
- An expression is owned by the `Let` that defines it. Every `Let` defines one variable, which
  may hold a flat tuple.
- Types in the IR name only the fundef's `pattern_vars`. The shape prelude is ordinary `Let`s
  at the start of the body.
- Collections are ordered (`IndexVec`, `IndexMap`), so output is deterministic.

### Invariants

`Inv` (`ir/inv.rs`) fixes the slots that change between the two IR invariants:

| Associated type | `Untyped` (`LOWER` to `TI`) | `Typed` (from `DR`) |
|---|---|---|
| `VarType` | `TypeState` (`Unknown`, `Known`, `Error`) | `ValueType` |
| `Callee` | `CallTarget { name, resolved: Option<Callee> }` | `Callee` (`Udf` or `Wrapper`) |
| `Annotations` | `Vec<Annotation>` (body annotations) | `()` (proven by `TI`) |

`TI` fills the `Untyped` slots, and `DR` unwraps them with a `Rebuild`. What the types cannot
express (single assignment, scoping, argument counts) is checked by the validator
(`ir/validate.rs`), whose failure is always a compiler bug.

### Traversals

- **`Visit`** (`ir/visit.rs`): read-only, starting at a `Block`.
- **`VisitMut`** (`ir/visit_mut.rs`): in place. It may replace any node through `&mut`,
  substitute uses (`visit_use_mut`), and insert or delete statements (`rewrite_stmt`).
- **`Rebuild<F, T>`** (`ir/rebuild.rs`): consumes a whole program and converts it to another
  invariant. Its required methods are exactly the slots that change, so every change must be
  handled. `DR` is a `Rebuild<Untyped, Typed>`.

Default methods call free `walk_*` functions, so an override can work before, after, or
instead of the walk. Walks destructure every node without `..`, so a new variant or field is a
compile error in every walk that misses it. Every `VarId` field is visited exactly once, as a
use or a def, in a fixed order (a `Let`'s rhs before its lhs).

Per-fundef phases use `each_fundef_mut` (`ir/fundef_mut.rs`), which hands every fundef over as
a `FundefMut` with its borrows split, so a phase can walk `body` while it reads or adds
`vars`. Whole-program data is collected before the loop: `tc::signatures` copies every UDF's
signature, so `TI` can read a callee while it mutates the caller. Whole-program phases (`VO`,
`SO`) take `&mut Program`, and code generators take `&Program`.

Helpers: `defs` (`ir/clone.rs`) maps variables to their defining expression for read-only
phases, and `clone_block_fresh` copies a block with fresh variables.

### Typing and dispatch rules

`tc/rules.rs` holds the typing rules (`type_of`, `type_of_call`), the pattern matching of a
call against a UDF (`bind`, `can_match`, `surely_matches`, `resolve`) and `join`. They do not
depend on the invariant, so a later phase can apply them again on `IR<Typed>`.

### Code generation

The generators share what they must agree on: `cg::c_names` names every UDF, dispatch wrapper
and tuple struct, and `cg::dispatch_plan` lists the runtime tests that select a UDF of a
family, used by both the C dispatch wrappers and the Rust host interface.

## Checklists

**Adding a phase**

1. Add a variant to `enum Phase`, with its abbreviation.
2. Add a module with a `//!` header (doc/conventions.md) and an entry function of one of the
   three shapes above.
3. Add one line to `compile`.

**Adding a node** (each item is a compile error until it is done): AST `show`, `LOWER`, IR
`walk_*` for `Visit` and `VisitMut`, `Rebuild`'s walk, `clone_block_fresh`, IR `show`, the IR
validator, the typing rules, and the code generators (`CGC`, and `CGH`/`CGRS` if the node
affects signatures).

**Adding a representation**: its types, `Visit`/`VisitMut` with walks if a phase walks it,
`show`, a validator (`impl Repr`), a lowering phase, and `Phase` variants for its phases.
