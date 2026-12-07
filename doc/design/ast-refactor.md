# ast-refactor

**Stage:** design

## Summary

Redesign the AST and the traversal mechanism before more features are built on them. The
current structure is described in [../architecture.md](../architecture.md). This doc collects
its strengths and weaknesses and the alternatives to discuss, ending in the questions to settle
in the design stage.

This is a compiler-internal feature: the "design" is the Rust API of the AST and of
traversals, not language syntax.

**Priorities, in order (from the user):**

1. **Convenience for phase implementers.** A phase implements only the nodes it needs, with
   little boilerplate.
2. **Type safety.** Catch mistakes in the AST as early as possible, preferably at compile time.
3. **Performance** matters, but it is not the main goal.

A more complicated internal implementation of the AST or the traversal machinery is acceptable
if it serves the first two priorities.

## Questions

- Q1 [answered] Should the pipeline's invariants stay enforced by the type system (`Invariant`), or are debug-mode validators between phases enough? (asked in: design) → Both. Types for every property that changes the representation (names → ids, nested → flat operands, call names → `FundefId`, optional → known types). Debug-build validators for what types cannot express (single assignment, scoping, argument counts). No gap like today's `FLT`→`SSA`.
- Q2 [answered] Do we keep one tree-shaped AST all the way to codegen, or move to a separate flat IR after `SSA`, built for optimisation (with-loop folding, scalarisation) and for an LLVM backend later? (asked in: design) → Separate IR. Claude recommended one AST for now (the post-SSA AST is already IR-shaped, and two node sets cost more `show`/walk code); the user chose the split. Where exactly to split: Q6.
- Q3 [answered] References into typed arenas (`&'ast` + `RefCell`), or index handles (`VarId`, `ExprId`) with side tables? (asked in: design) → `VarId` handles into a per-fundef `IndexVec<VarId, VarInfo>`. Expressions are owned inline by their statement, with no `ExprId`. Per-variable data that only some phases need goes in side tables keyed by `VarId`. An SSA def link is a def-map lookup, not a pointer.
- Q4 [answered] Should we add snapshot tests of the `show` output per phase before refactoring, as a safety net? (Claude recommends yes.) (asked in: design) → No. The current compiler is broken or partly implemented, so preserving its output is not a goal. The goal is a smart, safe, scalable AST. Deterministic output (weakness 3) remains a design goal.
- Q5 [answered] Is `Printf` a permanent debugging statement, or will it go once the host can inspect values? (asked in: design) → Permanent, but not part of the semantics. Likely renamed `debug_print` (after Rust's debug-only helpers). It is only available in debug builds. There is no guarantee of when a print runs: it may be moved, and inside a (parallel) tensor comprehension the order is unspecified. It is a deliberate exception in an effect-free language, purely for debugging.
- Q6 [answered] Where is the tree AST lowered to the IR? (asked in: design) → At `SSA`. `FLT` and `SSA` merge into one lowering, AST → IR. `SCP`, `CTP`, `ATP` run on the AST. `VO`, `SO`, `TI`, `DR` and everything after run on the IR. IR invariants: `Untyped` → `Typed` (via `DR`).
- Q7 [answered] Do traversals still need per-node return values (`ExprOut`/`DeclOut`)? (asked in: design) → No. In the style of `syn`: `Visit` (`&`), `VisitMut` (`&mut`, may replace a node in place), and `Fold` (by value, changes the invariant). Results go in the traversal struct or in side tables keyed by `VarId`.
- Q8 [answered] Should function arguments become ordinary variables? (asked in: design) → Yes. Parameters are `VarId`s, and an operand is always a `VarId`. `Id::Arg`/`Id::Var` go away.
- Q9 [answered] Should the AST drop the `Invariant` parameter? (asked in: design) → Yes, the AST is not generic. The user expects up to three representations eventually: a name-based AST after parsing, the IR for type checking and optimisation, and possibly a codegen-ready representation for C/LLVM. The third is out of scope here; the design only keeps another lowering cheap.
- Q10 [answered] How are the walks written? (asked in: design) → Hand-written `walk_*` functions that destructure every node without `..` and match exhaustively, so a new field or variant is a compile error in every walk that misses it.
- Q11 [answered] Where does the shape prelude live after lowering? (asked in: design) → As ordinary leading statements of the IR body, plus `Fundef::pattern_vars: Symbol → VarId`. The AST keeps a separate `shape_prelude`, because `ATP` produces it.
- Q12 [answered] May `DCR` delete a `debug_print` together with otherwise dead code? (asked in: design) → No. A print is a root: it keeps its operand and enclosing region alive (debug builds only, since release builds drop prints at lowering).
- Q13 [answered] Spans and diagnostics: spans on every AST `Expr` and on IR `Stmt`/`VarInfo`, and one `Diagnostic` type, with panics only for compiler bugs. Agreed? (asked in: design) → Yes, as drafted.
- Q14 [answered] Adopt the proposed glossary names in this refactor (extent/segment patterns for `FixedDim`/`VarDim`/`FixedShape`/`VarShape`, `debug_print` for `Printf`, instance), and add the new terms AST, IR, lowering, side table? (asked in: design) → Yes, all of them. The glossary is updated. The code keeps the old names until the refactor renames them.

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
| Two representations: a tree **AST** (parse to `ATP`) and a flat SSA **IR** (`VO` to codegen), connected by one **lowering** that replaces `FLT` and `SSA`. | Q2, Q6 | W1 |
| The AST is not generic. The IR is generic over `Untyped` / `Typed`. | Q9, Q1 | W1, W2 |
| Debug-build validators check what the types cannot. | Q1 | |
| Variables are `VarId`s into a per-fundef `IndexVec`. Parameters are variables too. Expressions are owned by their statement. | Q3, Q8 | W5, W7, W9 |
| Traits `Visit`, `VisitMut`, `Fold`, all returning `()` or the rebuilt node. Walks are hand-written and destructure every node. | Q7, Q10 | W1, W6, W8 |
| The shape prelude becomes ordinary IR statements, plus a pattern-variable map. | Q11 | W2, W10 |
| Ordered collections (`IndexVec`, `IndexMap`) everywhere. | Q4 | W3 |
| Spans on AST nodes and IR statements, and one diagnostic type. | Q13 | W4 |

Kept: strengths 1, 2, 3 (a node has one owner, so an in-place replacement is the only copy),
and 5. Strength 4 is kept by `IndexVec` storage.

**Future (not this feature):** a third, codegen-ready representation, for example with explicit
reference counting and memory reuse, lowered from `IR<Typed>`. The design only has to make
adding another lowering cheap, which it does: a lowering is one translation function plus its
own `Visit`/`VisitMut`.

### Pipeline

```
source ─SCP→ ast::Program ─CTP, ATP→ ─LOWER→ ir::Program<Untyped> ─VO, SO, TI→
       ─DR→ ir::Program<Typed> ─CF, DCR, RNF→ ─CGH, CGC, CGRS→ .h, .c, .rs
```

`LOWER` does name resolution, flattening, and SSA renaming at once, because in IMP all three
are the same walk: there are no loops, only nested regions, so a stack of environments mapping
`Symbol` → `VarId` is enough (as `to_ssa` already does). In release builds it also drops
`debug_print`.

### Shared leaves

Used by both the AST and the IR:

```rust
pub struct Symbol(u32);                   // interned name; Copy, cheap Eq/Hash
pub struct Span { lo: u32, hi: u32 }      // byte offsets in the source file

pub struct Type { pub base: BaseType, pub shape: TypePattern }  // names inside are Symbols
pub enum Const { Bool(bool), Usize(usize), U32(u32), /* ... */ }

/// Primitive functions, generic over the operand:
/// `Prf<Box<ast::Expr>>` in the AST, `Prf<VarId>` in the IR.
pub enum Prf<Op> { DimA(Op), ShapeA(Op), SelVxA(Op, Op), AddSxS(Op, Op), /* ... */ }
```

### The AST (not generic)

```rust
pub struct Program { pub fundefs: Vec<Fundef> }

pub struct Fundef {
    pub name: Symbol,
    pub params: Vec<Param>,               // Param { name: Symbol, ty: Type, span }
    pub ret: Type,
    pub shape_prelude: Vec<Assign>,       // generated by ATP, still names
    pub body: Block,
    pub span: Span,
}

pub struct Block  { pub stmts: Vec<Stmt>, pub ret: Expr }
pub enum   Stmt   { Assign(Assign), DebugPrint { var: Symbol, span: Span } }
pub struct Assign { pub lhs: Symbol, pub ty: Option<Type>, pub rhs: Expr, pub span: Span }

pub struct Expr { pub kind: ExprKind, pub span: Span }
pub enum ExprKind {
    Cond   { cond: Box<Expr>, then: Block, els: Block },
    Call   { name: Symbol, args: Vec<Expr> },
    Prf(Prf<Box<Expr>>),
    Tensor(Tensor),                       // { iv: Symbol, lb: Option<Box<Expr>>, ub: Box<Expr>, body: Block }
    Fold(Fold),
    Array(Vec<Expr>),
    Var(Symbol),
    Const(Const),
}
```

Operands are nested `Expr`s. There are no ids and no invariant parameter.

### The IR (generic over the invariant)

```rust
pub trait Inv {
    type VarType: Clone + Debug;          // Untyped: Option<Type>; Typed: Type
    type Callee:  Clone + Debug;          // Untyped: Symbol;       Typed: FundefId
}
pub struct Untyped;
pub struct Typed;

pub struct Program<I: Inv> {
    pub fundefs:  IndexVec<FundefId, Fundef<I>>,
    pub families: IndexMap<Symbol, IndexMap<BaseSignature, Vec<FundefId>>>,
}

pub struct Fundef<I: Inv> {
    pub name: Symbol,
    pub params: Vec<VarId>,
    pub ret: Type,
    pub vars: IndexVec<VarId, VarInfo<I>>,       // every variable of this function
    pub pattern_vars: IndexMap<Symbol, VarId>,   // n, d, shp → their variable (W10)
    pub body: Block<I>,                          // starts with the former shape prelude
    pub span: Span,
}

pub struct VarInfo<I: Inv> {
    pub name: Symbol,                     // source name; show prints it as `x#2` when renamed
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
}
```

Notes:

- **Flatness is structural.** An operand is a `VarId`, so a nested operand cannot be written.
- **Each variable is defined exactly once** (a parameter, a `Let`, or a comprehension's `iv`).
  The types cannot express this, so the validator checks it.
- **Definitions are an analysis.** `defs(&fundef) -> IndexVec<VarId, Option<&Expr<I>>>`
  replaces today's SSA link. A phase that rewrites based on definitions (later: with-loop
  folding) first collects, then rewrites.
- **Per-variable data** that only one phase needs goes in a side table
  (`IndexVec<VarId, T>`, made by `fundef.var_table()`), not on `VarInfo`. `VarInfo` holds only
  what every phase after lowering needs.
- **No copy expression** (`y = x`): the lowering binds the name `y` to `x`'s `VarId`.
- **Shape facts** (`ShapeFacts`) are not carried over. Their replacement belongs to the
  pattern-variable resolution work, which is a separate feature.
- **Remaining type-safety gaps.** `VarId`s are not tied to their fundef, and a `FundefId` is not
  tied to an invariant. `Fold` keeps `FundefId`s stable (new fundefs are appended), and the
  validator checks that every `VarId` is in range. Branding ids with a lifetime or a phantom
  type would close these gaps, but it brings back most of the lifetime noise (W9).

### Traversal traits

The same three traits exist in the `ast` module (for `ast::*`) and in the `ir` module
(generic over `I`):

```rust
pub trait Visit<I: Inv> {                 // read-only
    fn visit_fundef(&mut self, f: &Fundef<I>)  { walk_fundef(self, f) }
    fn visit_block(&mut self, b: &Block<I>)    { walk_block(self, b) }
    fn visit_stmt(&mut self, s: &Stmt<I>)      { walk_stmt(self, s) }
    fn visit_expr(&mut self, e: &Expr<I>)      { walk_expr(self, e) }
    fn visit_tensor(&mut self, t: &Tensor<I>)  { walk_tensor(self, t) }
    fn visit_fold(&mut self, f: &Fold<I>)      { walk_fold(self, f) }
    fn visit_use(&mut self, v: VarId) {}       // an operand
    fn visit_def(&mut self, v: VarId) {}       // a Let lhs, a param, or an iv
}

pub trait VisitMut<I: Inv> {              // in place; may replace any node through `&mut`
    fn visit_expr_mut(&mut self, e: &mut Expr<I>) { walk_expr_mut(self, e) }
    // ... same set as Visit
}

/// Rebuilds a program in another invariant. Required methods are exactly the leaves whose
/// type changes, so the compiler forces every invariant change to be handled.
pub trait Fold<F: Inv, T: Inv> {
    fn fold_var_type(&mut self, var: VarId, ty: F::VarType) -> T::VarType;
    fn fold_callee(&mut self, callee: F::Callee, args: &[VarId]) -> T::Callee;

    fn fold_program(&mut self, p: Program<F>) -> Program<T> { fold_program(self, p) }
    fn fold_fundef(&mut self, f: Fundef<F>) -> Fundef<T>    { fold_fundef(self, f) }
    fn fold_expr(&mut self, e: Expr<F>) -> Expr<T>          { fold_expr(self, e) }
    // ...
}
```

- Every `walk_*` is a free function, so an override can do work before or after it, or
  instead of it.
- **Walks destructure every node without `..` and match exhaustively** (Q10). Adding a variant
  or a field is a compile error in every walk, `show`, and code generator that misses it.
- `fold_fundef` folds `vars` before `body`, so `fold_callee` can look up argument types that
  have already been folded.
- `Phase` stays an associated constant, for logging and `-d`: `trait Phase { const PHASE: Phase; }`,
  implemented next to the traversal.
- The `ast` module has no `Fold`. Its only representation change is the lowering, which is a
  hand-written translation.

### Example phases

**`CF` (`VisitMut` on `IR<Typed>`)**: compare with today's 108 lines:

```rust
struct ConstantFold { known: IndexVec<VarId, Option<Const>> }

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

**`DCR` (`VisitMut` + `Visit` on `IR<Typed>`)**: `VarId`s are unique per function, so one
`used` table serves all nested regions, which removes today's comprehension bug:

```rust
struct DeadCode { used: IndexVec<VarId, bool> }

impl VisitMut<Typed> for DeadCode {
    fn visit_block_mut(&mut self, b: &mut Block<Typed>) {
        self.used[b.ret] = true;
        let mut kept = Vec::new();
        for mut s in mem::take(&mut b.stmts).into_iter().rev() {
            let live = match &s {
                Stmt::Let { lhs, .. } => self.used[*lhs],
                Stmt::DebugPrint { .. } => true,      // prints are roots (Q12)
            };
            if live { walk_stmt_mut(self, &mut s); kept.push(s); }
        }
        kept.reverse();
        b.stmts = kept;
    }
    fn visit_use(&mut self, v: VarId) { self.used[v] = true; }
}
```

**`TI` (`VisitMut` on `IR<Untyped>`)**: no `ExprOut`. Operands are variables, so an
expression's type is a lookup plus a rule:

```rust
impl VisitMut<Untyped> for TypeInfer<'_> {
    fn visit_stmt_mut(&mut self, s: &mut Stmt<Untyped>) {
        walk_stmt_mut(self, s);                       // nested blocks first
        if let Stmt::Let { lhs, rhs, span } = s {
            match self.type_of(rhs) {                 // reads self.vars[..].ty
                Ok(ty) => self.vars[*lhs].ty = Some(ty),
                Err(e) => self.diags.push(e.at(*span)),
            }
        }
    }
}
```

(`TI` holds `&mut fundef.vars` and walks `&mut fundef.body`. These are disjoint fields, so the
borrow checker allows it. The traversal is started per fundef rather than through
`visit_fundef`.)

**`DR` (`Fold<Untyped, Typed>`)**: replaces the 360-line hand-written walk:

```rust
impl Fold<Untyped, Typed> for ResolveDispatch<'_> {
    fn fold_var_type(&mut self, v: VarId, ty: Option<Type>) -> Type {
        let ty = ty.expect("TI types every variable");  // compiler bug, not a user error
        self.types.push(ty.clone());
        ty
    }
    fn fold_callee(&mut self, name: Symbol, args: &[VarId]) -> FundefId {
        let arg_types = args.iter().map(|a| &self.types[*a]);
        self.resolve(name, arg_types)                   // a static instance, or the family's wrapper
    }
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
    let lhs = self.fresh(None, e.span);
    out.push(ir::Stmt::Let { lhs, rhs, span: e.span });
    lhs
}
```

### Validators

`ir::validate(&Program<I>)` runs after every IR phase in debug builds (and with a CLI flag in
release builds). It checks:

- every `VarId` is in range and defined exactly once
- every use is in scope: defined earlier in the same block or an enclosing one, and an `iv` is
  used only inside its comprehension
- for `Typed`: every callee exists, and the argument count matches the instance

A validator failure is a compiler bug. It reports the phase that ran last.

### Diagnostics

One `Diagnostic { span, message, labels }` type. Phases return
`Result<T, Vec<Diagnostic>>` for user errors. Panics are kept for compiler bugs only. Rendering
is done once, in `compile` (crate choice: refine).

### Naming (Q14)

The new types use the glossary terms: `AxisPattern::Extent { .. }` / `AxisPattern::Segment { .. }`
replace `FixedDim`, `VarDim`, `FixedShape`, `VarShape`. `Stmt::DebugPrint` replaces `Printf`.
An instance is an element of a family (`FundefId`). The exact variant fields are for refine.

### debug_print

- `Printf` is renamed `debug_print` (Q5). It is a statement in both the AST and the IR.
- In release builds `LOWER` drops it, so the IR never contains it.
- In debug builds it is a root for `DCR`: it keeps its operand and its enclosing region alive
  (Q12).
- When it runs is unspecified. Phases may move it, and inside a comprehension the order of
  prints is unspecified. Code generators must not rely on its position for correctness.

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
  preference, rejected by the user in favour of a separate IR (Q2). Reasons for the IR: the
  optimiser and later backends get data structures built for them, and a future codegen-ready
  third representation follows the same pattern.
- **Split after `DR`.** Rejected (Q6). It would keep `TI` and `DR` on a tree, so the AST would
  need 3 to 4 invariants.
- **Validators only** (rustc-style). Rejected (Q1): phase order would no longer be checked at
  compile time, against priority 2.
- **`&'ast` + `RefCell` arenas** (today). Rejected (Q3): it causes W5–W9.
- **Expressions in an arena (`ExprId`).** Rejected (Q3): a mutable walk must take a node out of
  the arena, which brings back the placeholder.
- **Generated walks** (`macro_rules!` or a proc-macro derive). Rejected for now (Q10): there are
  few node kinds, and exhaustive destructuring already gives compile-time completeness. Can be
  revisited if the node set grows.
- **Nanopass.** Too much code generation for this size.

## Plan

## Reviews

## Implementation log

## Check report
