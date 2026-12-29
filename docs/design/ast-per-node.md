# ast-per-node

**Stage:** done

> **Finished, historical.** This doc describes a change to the compiler as it was planned, with the
> names and paths of that time (see [_index.md](_index.md)). For the current state, see [Architecture](../develop/architecture.md).

## Summary

A compiler-internal refactor: organise node code by node instead of by concern. Today the
parse-time nodes are in `ast.rs`, the IR nodes in `ir/program.rs`, all walks in `ir/visit.rs`,
all printing in `ir/show.rs`, and so on. Adding a node is the most common change, and it touches
about 9 infrastructure files (`Proj` appears in 13 files). After this change, a node's
infrastructure lives in one file under `src/ast/node/`, and `src/ast/` holds only what spans every
node. "AST" comes to mean every node type at every stage, and `ir/` disappears. Behaviour does
not change. The design here *is* the compiler's internal API, so Rust sketches play the role of
`imp` examples.

## Questions

- Q1 [answered] Should a node's lowering (`lower_proj`) move into its node file? (asked in: design, from the sketch) → No. `LOWER` stays a phase. It carries state (scopes, renaming, `Vars`, families), like `TI` and `CGC`.
- Q2 [answered] Now that "AST" means every node, what are the names of the two stages? "parse form" and what else? This affects the glossary, `architecture.md`, `Phase` docs, and terms like `IR<Untyped>`. (asked in: design, from the sketch) → **parse form** and **flat form**. "Flat" names the defining property: every operand is a `VarId`. In code, `IR<Untyped>` becomes `Program<Untyped>`, and in prose "the flat form".
- Q3 [answered] Is `Const` a node (`node/constant.rs`, since `const` is a keyword), or a leaf value that stays in `common/`? (asked in: design, from the sketch) → A node, in `node/constant.rs`. Claude had recommended keeping it as a leaf. The user chose uniformity: every `Expr` variant has a node file. One type serves both forms, as with `Prf`, and `ast::show::constant` moves there.
- Q4 [answered] Should `Printer`, `Validator` and `CloneFresh` expose their fields to node files with `pub(super)`, or offer them a small API? (asked in: design, from the sketch) → A small method API. The fields stay private to their module, so layout and naming rules stay in one place.
- Q5 [answered] Each node's `walk` documents its own order, and `visit.rs` keeps the Q85 summary. Is that enough to keep the two in sync, or do we need a test? (asked in: design, from the sketch) → Docs only. Each walk's `///` states its order, and `visit.rs` keeps the summary. The existing `Recorder` test moves along unchanged. Claude had proposed a test that `sample()` covers every variant. Without it, a new node's order is untested until someone adds it to the sample.
- Q6 [answered] Does each tiny node (`Array`, `Tuple`) get its own file, or do they share one? (asked in: design, from the sketch) → A file each. The rule is node = file, with no judgement calls. This includes `Let` and `DebugPrint` (Q11).
- Q7 [answered] Do `show.rs`/`validate.rs` keep one file for both forms, or split into `parse_show.rs` and so on? (asked in: design, from the sketch) → One file per concern, holding both forms, mirroring the node files.
- Q8 [answered] Do the free `walk_*` functions stay as thin wrappers, or do the 22 call sites become `node.walk(self)`? (asked in: design) → Methods only. Call sites become `e.walk_mut(self)`, and the free functions go.
- Q9 [answered] Which nodes get a hook in `Visit`/`VisitMut` (`visit_tensor`, `visit_fold` today)? Every node, or only the ones a phase needs? (asked in: design) → Every node. Claude had recommended keeping today's hooks so that a new leaf node does not touch `visit.rs`. The user chose uniform hooks: phases override `visit_proj` instead of matching in `visit_expr`. The cost is one hook per node in `visit.rs` and `visit_mut.rs`.
- Q10 [answered] How does `Expr` dispatch to its nodes: a hand-written `match` arm per node and operation, or a macro that generates the enum and every arm from one list? (asked in: design) → Hand-written arms, one per node per operation. A missing arm is a compile error in the right place, consistent with ast-refactor Q10.
- Q11 [answered] Do `Stmt` variants with fields also become structs (`Stmt::Let(Let { .. })`), matching the rule for `Expr`? (asked in: design) → Yes, the same rule as `Expr`: `Stmt::Let(Let { .. })`, `Stmt::DebugPrint(DebugPrint { .. })`, each with its hooks (Q9).
- Q12 [answered] The planned codegen representation (ast-refactor Q2): will its nodes also live in these node files as a third form, or separately? (asked in: design) → Deferred to the codegen representation's own design. The user expects a third form per file, so this design must not rule that out: the placement rule speaks of "every form of a node", not "both".
- Q13 [answered] Should `validate` be a required method of the node trait (most bodies empty), or a default method that does nothing? (asked in: design) → Required. Every node states that it has no local checks, so whoever adds a node has to decide.
- Q14 [answered] (follow-up to Q9) Does `Rebuild` also get a hook per node? (asked in: design) → Yes, the same rule as `Visit`/`VisitMut`: every node has a hook in all three traversals.
- Q15 [answered] The statement node names: the parse form is `ParseAssign` today, the flat form `Let`. (asked in: design) → `ParseLet` / `Let`, in `node/let_.rs` (`let` is a keyword; `use_` is the precedent). It matches the source syntax `let a = e;`.
- Q16 [answered] Is the parse form's `Var(Symbol)` a node with its own file? (asked in: design) → No. `ParseExprKind::Var(Symbol)` stays an inline variant in `expr.rs`. This is the one exception to "every variant with fields is a struct" and to node = file (Q6).
- Q17 [answered] What counts as a node, with the `Node` trait and hooks? Claude's proposal, accepted: everything reachable from a `Block` (`Block`, `Stmt` and its nodes, `Expr` and its nodes, `Tensor`). `Program` and `Fundef` get node files but no `Node` impl, because traversals start at `Block` (ast-refactor Q20); they keep their `rebuild_program`/`rebuild_fundef` hooks. Parts without their own variant (`FoldFun`, `Param`) live in their parent's file, with no hook, and are walked by the parent. (asked in: design)
- Q18 [answered] (design review, finding 2) `defs` (each variable → the expression of the `Let` defining it, across nested blocks) has its own match over every `Expr` variant, so a new node still means editing clone.rs, and it cannot become a `Visit` (Q85). How do we avoid that? (asked in: design) → A node method `blocks()` that returns the directly nested blocks. `defs` stays in clone.rs and recurses through `rhs.blocks()`. The user first suggested putting defs on `Block`/`Fundef`. Claude pushed back that a block still has to know which expressions hold blocks, and that is the per-node knowledge `blocks()` gives.
- Q19 [answered] (design review, reviewer's question) Do we name the node traits now so that a later codegen form (Q12) fits? (asked in: design) → No, that is left to the codegen representation's design. The pattern already extends: `ParseNode`, `Node<I>`, and later a trait of its own.

## Design

> **Note (fold-array, implemented first, Q10 there):** a fold now takes any array:
> `ast::Fold { neutral, fun, arr: Box<Expr> }` and `ir::Fold<I> { neutral: VarId, fun:
> FoldFun<I>, arr: VarId }`, with no `selection` and no nested block. A comprehension in fold
> position is lowered to its own `Let` before the fold. So `Fold::blocks()` is empty, and
> `defs`, `clone_block_fresh` and `DCR` have no fold case. Walk order: `neutral`, the bound
> `FoldFun` args, then `arr`. The rest of this doc is not re-planned for it.

### What is already decided

- **"AST" means every node type, at every stage.** The parse-time/IR naming in the glossary
  is dropped. The glossary is a direction, not the truth, and is updated as part of this
  refactor.
- **Both forms of a node live in one file.** The form used after `LOWER` (the more common one)
  keeps the plain name (`Expr<I>`, `Proj`). The parse-time form gets a `Parse` prefix
  (`ParseExpr`, `ParseProj`). The two forms stay distinct types (nested `Symbol` operands vs
  flat `VarId` operands), so the type-level flatness guarantee (ast-refactor Q1, Q2) is kept.
  Only the module split goes away.
- **Every `Expr` variant with its own fields becomes a struct** (`Expr::Proj(Proj { .. })`).
- **`ir/` disappears.** `src/ast/` holds the logic that spans every node (traits, invariants,
  traversal state), and `src/ast/node/` holds one file per node.
- **Full track.**

### Placement rule

A **node file** holds every form of a node (today the parse form and the flat form; possibly a codegen form later, Q12) and everything that depends only on that node: its
walks (`Visit`, `VisitMut`), its `Rebuild`, its fresh clone, how it prints, and its node-local
validator checks (e.g. tuple arity). Everything else stays in `src/ast/`: trait declarations,
the state a traversal carries (scopes, indentation, rename maps), invariants, and contracts that
apply to every node (the Q85 walk order).

Phases keep their own logic (`tc/rules`, `constant_fold`, `codegen_c`, the parser). A phase is
organised by what it does, not by node.

### Layout

```
ast.rs             overview, mod decls, re-exports
ast/
  inv.rs           Untyped/Typed invariants                     (← ir/inv.rs)
  node.rs          `trait Node<I>`, `trait RebuildNode<F, T>`, `trait ParseNode`
  visit.rs         `Visit` trait + Q85 order contract              (← ir/visit.rs, minus walks)
  visit_mut.rs     `VisitMut` trait                                (← ir/visit_mut.rs, minus walks)
  rebuild.rs       `Rebuild` trait                                 (← ir/rebuild.rs, minus walks)
  show.rs          both Printers, `Names`, `ShowInv`               (← ir/show.rs + ast/show.rs)
  validate.rs      `Validator`, `ValidateInv`, both `Repr` impls  (← ir/validate.rs + ast.rs)
                   (the `Repr` impls only call into `Program`; checks live in node files)
  clone.rs         `CloneFresh`, `defs`, `clone_block_fresh`       (← ir/clone.rs)
  vars.rs          `Vars`: fundef context, not a node              (← ir/vars.rs)
  node/
    program.rs     ParseProgram, Program, BaseSignature
    fundef.rs      ParseFundef, ParseParam, Fundef, Param, FundefMut, each_fundef_mut
                   (← ir/fundef_mut.rs)
    block.rs       ParseBlock, Block
    stmt.rs        ParseStmt, Stmt<I>: the enums and their dispatch
    let_.rs        ParseLet, Let<I>                                (Q15)
    debug_print.rs ParseDebugPrint, DebugPrint
    expr.rs        ParseExpr/ParseExprKind, Expr<I>, one-line dispatch per trait method
    cond.rs call.rs prf.rs tensor.rs fold.rs array.rs constant.rs tuple.rs proj.rs
```

- **`Prf`** moves from `common/` to `ast/node/prf.rs`. It is already generic over the operand
  (`Prf<Box<ParseExpr>>`, `Prf<VarId>`), so one type covers both stages.
- **`Const`** moves from `common/` to `ast/node/constant.rs` (Q3). It is the same type in both
  forms, like `Prf`.
- **`common/`** keeps the leaves that are not nodes: `Symbol`, `Span`, `IndexVec`, `Type<N>`,
  and `ValueType`.
- **`lower.rs`** stays a phase, like `TI` and `CGC` (Q1).
- Imports change from `crate::ir::X` to `crate::ast::X`, and from `ast::X` to `ast::ParseX`.

### What is a node

A **node** is everything reachable from a `Block`: `Block`, `Stmt` with `Let` and `DebugPrint`,
`Expr` with its nine nodes (Q17; `Tensor` is one of them now that a fold takes an array). Each node implements `Node<I>`,
`RebuildNode<F, T>` or `RebuildExprNode<F, T>`, and `ParseNode` in the parse form, has a hook in all three traversals
(Q9, Q14), and has its own file (Q6).

- `Program` and `Fundef` have files too, but no `Node` impl, because traversals start at
  `Block` (ast-refactor Q20). They keep their `rebuild_program`/`rebuild_fundef` hooks and hold
  their part of printing and validation.
- Parts without their own variant (`FoldFun`, `Param`) live in their parent's file, with no
  hook, and are walked by the parent.
- The parse form's `Var(Symbol)` stays an inline variant of `ParseExprKind` (Q16).
- `Prf` and `Const` are one type serving both forms.

### The node traits (sketch)

The flat form has one trait that bundles every operation, so a node cannot implement only some
of them. Rebuilding has its own trait because it changes the type (`Cond<F>` to `Cond<T>`). The
parse form gets only what it has today, `show` and `validate`. It has no traversals yet
(architecture.md).

```rust
// ast/node.rs
pub trait Node<I: Inv>: Sized {
    /// Visits every `VarId` field once, in the Q85 order.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V);
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V);
    /// A copy with fresh defs; uses are renamed through `c`.
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self;
    fn show(&self, p: &mut Printer<'_, I>);
    /// Checks of this node alone; never recurses. Panics on failure (a compiler bug).
    /// Scoping and SSA are checked by the `Validator`'s walk.
    fn validate(&self, v: &mut Validator<'_, I>);
    /// The blocks directly nested in this node (`Cond`: `then`, `els`; `Tensor`: its body);
    /// empty for most nodes, `Fold` included. Used by `defs` (Q18).
    fn blocks(&self) -> impl Iterator<Item = &Block<I>>;
}

/// `Block`, `Stmt`, `Let`, `DebugPrint`: no site.
pub trait RebuildNode<F: Inv, T: Inv> {
    type Out;
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Self::Out;
}

/// `Expr` and its nodes. `site`: the lhs of the `Let` whose rhs holds this expression, passed
/// on to `rebuild_callee` by `Call` and `Fold`; the others ignore it.
pub trait RebuildExprNode<F: Inv, T: Inv> {
    type Out;
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R, site: VarId) -> Self::Out;
}

pub trait ParseNode {
    fn show(&self, p: &mut ParsePrinter);
    /// Checks of this node alone, recursing into its children's `validate`. Panics on
    /// failure (a compiler bug), as `Repr::validate` does today.
    fn validate(&self);
}
```

The parse form has no traversal, so its `validate` recurses by itself. The flat form's does not,
because the `Validator` walks the tree.

**Who calls the flat `validate`.** The `Validator` (validate.rs) is a `Visit`. It overrides
`visit_block`, `visit_stmt` and `visit_expr` to call `n.validate(self)` and then `n.walk(self)`;
`visit_block` and `visit_tensor` also open and close a scope around that (`visit_tensor` only
scopes: `Expr::validate` already ran `Tensor::validate`). Each node is reached through exactly one
of these hooks, so each node's check runs exactly once, and a new node cannot be skipped, because `Expr::validate` must dispatch to it.
Today's checks move to node files: the callee checks to `Call` and `Fold`; the parse form's
tuple arity to `ParseTuple`, and the tuple return type check to `ParseFundef`.

**`Rebuild` hooks** (Q14) follow the two traits. Nodes outside `Expr` take no site, and `Expr`
nodes all take one:

```rust
fn rebuild_block(&mut self, n: Block<F>) -> Block<T>;
fn rebuild_stmt(&mut self, n: Stmt<F>) -> Stmt<T>;
fn rebuild_let(&mut self, n: Let<F>) -> Let<T>;
fn rebuild_debug_print(&mut self, n: DebugPrint) -> DebugPrint;
fn rebuild_expr(&mut self, site: VarId, n: Expr<F>) -> Expr<T>;
fn rebuild_call(&mut self, site: VarId, n: Call<F>) -> Call<T>;
fn rebuild_tensor(&mut self, site: VarId, n: Tensor<F>) -> Tensor<T>;
fn rebuild_proj(&mut self, site: VarId, n: Proj) -> Proj;
// ... one per Expr node; plus rebuild_program, rebuild_fundef, and the three slot methods
```

**`defs`** (Q18) stays a short function in clone.rs: for each `Let` in a block, record
`lhs → rhs`, then recurse into `rhs.blocks()`. It never names an `Expr` variant.

`Printer` needs `I: ShowInv` and `Validator` needs `I: ValidateInv`. Both invariants implement
both, so refine decides whether these become supertraits of `Inv` or bounds on `Node`.

Node files use a small method API on the traversal state (Q4), never its fields. For example,
`Printer` offers `write`, `indent`, `var`, `typed_var`, `vars` and `close_block`;
`ParsePrinter` offers `write`, `indent` and `operand` (which parenthesises a nested operand, as
`ast/show.rs` does today); `CloneFresh` offers `use_` and `def`; `Validator` offers `fail` and
access to the program for callee checks. Refine fixes the exact list.

`Block::show` owns block printing: the inside of `{ .. }`, meaning the statements on indented
lines and the `ret` line (today's `Printer::block`). The parent prints the braces around it,
because they differ (`Tensor` closes with `| iv < ub }`). For a plain `}` the parent uses
`close_block`, which puts it on its own line when the block had statements.

### A node file (sketch): `node/proj.rs`

```rust
//! `t.0`: element `index` of a tuple (Q76).

pub struct ParseProj { pub tuple: Box<ParseExpr>, pub index: usize }
pub struct Proj { pub tuple: VarId, pub index: usize }

impl ParseNode for ParseProj {
    fn show(&self, p: &mut ParsePrinter) {
        p.operand(&self.tuple);
        p.write(&format!(".{}", self.index));
    }
    fn validate(&self) { self.tuple.validate() }
}

impl<I: Inv> Node<I> for Proj {
    /// Uses `tuple`.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Proj { tuple, index: _ } = self;
        v.visit_use(*tuple);
    }
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Proj { tuple, index: _ } = self;
        v.visit_use_mut(tuple);
    }
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Proj { tuple, index } = self;
        Proj { tuple: c.use_(*tuple), index: *index }
    }
    fn show(&self, p: &mut Printer<'_, I>) {
        p.write(&format!("{}.{}", p.var(self.tuple), self.index));
    }
    fn validate(&self, _: &mut Validator<'_, I>) {}
    fn blocks(&self) -> impl Iterator<Item = &Block<I>> { std::iter::empty() }
}

/// No invariant slot: rebuilt unchanged.
impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Proj {
    type Out = Proj;
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, _: &mut R, _: VarId) -> Proj { self }
}
```

A node that does not depend on the invariant (`Proj`, `Array`, `Tuple`, `Prf`) is not generic,
and its rebuild is the identity. Generic nodes are `Cond<I>`, `Call<I>`, `Tensor<I>`, `Fold<I>`.

### `Expr` dispatch (sketch): `node/expr.rs`

```rust
pub enum Expr<I: Inv> {
    Cond(Cond<I>), Call(Call<I>), Prf(Prf<VarId>), Tensor(Tensor<I>), Fold(Fold<I>),
    Array(Array), Const(Const), Tuple(Tuple), Proj(Proj),
}

impl<I: Inv> Node<I> for Expr<I> {
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        match self {
            Expr::Cond(n) => v.visit_cond(n),
            Expr::Call(n) => v.visit_call(n),
            Expr::Prf(n) => v.visit_prf(n),
            Expr::Tensor(n) => v.visit_tensor(n),
            Expr::Fold(n) => v.visit_fold(n),
            Expr::Array(n) => v.visit_array(n),
            Expr::Const(n) => v.visit_const(n),
            Expr::Tuple(n) => v.visit_tuple(n),
            Expr::Proj(n) => v.visit_proj(n),
        }
    }
    // walk_mut, clone_fresh, show, validate, rebuild: the same, one arm per node (Q10)
}
```

Every node has a hook (Q9), whose default calls the node's walk:

```rust
// ast/visit.rs
pub trait Visit<I: Inv> {
    fn visit_block(&mut self, b: &Block<I>) { b.walk(self) }
    fn visit_stmt(&mut self, s: &Stmt<I>) { s.walk(self) }
    fn visit_expr(&mut self, e: &Expr<I>) { e.walk(self) }
    fn visit_cond(&mut self, n: &Cond<I>) { n.walk(self) }
    fn visit_proj(&mut self, n: &Proj) { n.walk(self) }
    // ... one per node
    fn visit_use(&mut self, _v: VarId) {}
    fn visit_def(&mut self, _v: VarId) {}
}
```

`VisitMut` and `Rebuild` get the same set of hooks (Q14), such as `visit_proj_mut` and
`rebuild_proj`. The free `walk_*` and `rebuild_*` functions disappear (Q8): an override that
wants the default walk calls `n.walk(self)`, `n.walk_mut(self)` or `n.rebuild(self, site)`.
`Stmt` follows the same rule as `Expr` (Q11): `Stmt::Let(Let { .. })` and
`Stmt::DebugPrint(DebugPrint { .. })`, each with hooks.

### A phase against the new API (sketch): `CF`

Only the patterns and the walk call change (Q8, Q11):

```rust
fn rewrite_stmt(&mut self, mut s: Stmt<Typed>, out: &mut Vec<Stmt<Typed>>) {
    self.visit_stmt_mut(&mut s);
    if let Stmt::Let(Let { lhs, rhs, .. }) = &s {
        match rhs {
            Expr::Const(c) => self.known[*lhs] = Some(*c),
            Expr::Tuple(Tuple { elems }) => self.tuples[*lhs] = Some(elems.clone()),
            Expr::Proj(Proj { tuple, index }) => { /* unchanged */ }
            _ => {}
        }
    }
    out.push(s);
}

fn visit_expr_mut(&mut self, e: &mut Expr<Typed>) {
    e.walk_mut(self); // was: walk_expr_mut(self, e)
    // unchanged
}
```

### What adding a node costs afterwards

The claim "one file" holds only for infrastructure. Adding an `Expr` node then means:

1. a node file (every form, all trait impls);
2. one arm per operation in `expr.rs`, for both `ParseExpr` and `Expr` (about 8 arms; each is a
   compile error until written, Q10);
3. one hook each in `visit.rs`, `visit_mut.rs` and `rebuild.rs` (Q9, Q14). Not a compile error when forgotten:
   the `expr.rs` arm calling the hook is;
4. a `mod` line and a re-export;
5. the phases that treat it specially: parser, `LOWER`, typing rules, `CGC`, and any
   optimisation that cares.

Today it is about 9 infrastructure files plus the same phases. The acceptance test (below) checks
item 2's compile errors.

### Docs to update (in implement)

- `CLAUDE.md`: the Layout section.
- `doc/glossary.md`: AST, IR, and the stage names (Q2).
- `doc/architecture.md`: the pipeline table, Traversals, and the "adding a node" checklist.
- `doc/conventions.md`.
- Module headers.
- Remove the TODO in `ir/program.rs`.

### Verification

This refactor keeps behaviour unchanged:
- Take a `scripts/test.sh` baseline first, since unrelated failures are expected. After the
  change, the results must match it.
- `-b <phase>` output for `stdlib/`, `example/` and the programs under `examples/` must be
  byte-identical before and after, for every phase (`scripts/run.sh`). `-b` prints through
  `Repr::show`, never through `Debug`, so the renamed types do not change it.
- The existing tests (`clone`, `rebuild`, `show`, `validate`, `visit_mut`, `vars`) are moved,
  not rewritten.
- Accepted gap (Q5): a new node's walk order is documented, not tested, until someone adds the
  node to the test `sample()`.
- Acceptance: adding a dummy `Expr` variant fails to compile until its node file implements
  the node traits and `expr.rs` dispatches to it. After that, only phases need edits.

### Alternatives considered

- **One generic node type for both stages** (`Proj<S: Stage>`, with `S::Operand` =
  `Box<ParseExpr>` or `VarId`, like `Prf<Op>`): would also keep flatness in the types, and
  halve the structs. Not chosen: the forms differ in more than the operand (`Var(Symbol)` and
  per-expression spans exist only in the parse form, callees only in the flat form, blocks
  differ), so `Stage` would need several associated types, some uninhabited. `Prf` stays generic
  because it already is and its forms differ only in the operand.
- **Keep grouping by concern** (today): an operation is easy to read as a whole (the full
  printer in one file), but a new node touches about 9 files.

## Plan

No new phase and no change to the pipeline, the runtime, generated C or the FFI. Every step
keeps `-b` output byte-identical and the `scripts/test.sh` result equal to the baseline.

### Decisions

1. **Order: rename, then reshape, then move, then one trait method at a time.** Renames (S1)
   and struct variants (S2, S3) happen in today's files, so their diffs are only pattern edits.
   The move (S4) then only moves code. Each later step adds one `Node` method to every node file
   and deletes the old code for that concern, so the reviewer sees one concern per diff.
   *Reason:* each step is reviewable on its own, and a mistake shows up in the step that made it.
2. **Bounds: where-clauses on methods** (user's choice). `trait Node<I: Inv>` declares
   `fn show(&self, p: &mut Printer<'_, I>) where I: ShowInv;` and
   `fn validate(&self, v: &mut Validator<'_, I>) where I: ValidateInv;`. `Visit`, `VisitMut` and
   `Rebuild` keep `I: Inv`. *Reason:* the bounds stay where they are needed and do not spread
   to every traversal and phase.
3. **`blocks()` returns `Vec<&Block<I>>`** (user's choice). *Reason:* `Expr::blocks` matches on
   its variants, and each arm would return a different iterator type. Only `defs` calls it.
   `Cond` returns `then`, `els`, and `Tensor` returns `body`. `Stmt` and `Let` forward to their
   rhs's `blocks()`. `Block`, `DebugPrint` and the other `Expr` nodes return an empty vec. The
   `///` on `Node::blocks` reads "the blocks directly nested in this node's expression". `defs`
   recurses itself, through `Let::rhs`.
4. **Validator hooks.** Now that `Fold` takes `arr: VarId` (fold-array), a `Tensor` is reached
   only as an `Expr`. The Validator overrides `visit_block` (open, `b.validate`, `b.walk`,
   close), `visit_stmt` and `visit_expr` (`n.validate`, `n.walk`), and `visit_tensor` (open,
   `t.walk`, close, no `validate`). `Validator::fundef` calls `body.validate(self)` before
   `body.walk(self)`. Each node is reached through one of these hooks only, so its checks run
   once. (Design text updated.)
5. **`Tensor` is an ordinary `Expr` node.** It implements `RebuildExprNode`, and its hook is
   `rebuild_tensor(&mut self, site, n)`. It was only an exception because a fold's selection
   used to be a `Tensor`. (Design text updated.)
6. **`Program` and `Fundef` implement `RebuildNode<F, T>`** in their node files (user's choice),
   but not `Node<I>` and not `ParseNode`. The defaults of `rebuild_program`/`rebuild_fundef`
   become `RebuildNode::<F, T>::rebuild(p, self)` (Decision 10). Their printing and parse-form validation are inherent methods
   (`Fundef::show(&self, id, p)`, `ParseFundef::validate(&self)`, and so on).
7. **The fundef body prints itself.** Today a fundef body always puts its `ret` on its own line,
   which differs from a nested block (` x` when empty). So `Fundef::show` and `ParseFundef::show`
   loop over their statements, calling `Stmt::show`/`ParseStmt::show`, and print the `ret`
   line. They do not call `Block::show`. This keeps `-b` identical.
8. **The flat validator's fundef checks stay in validate.rs** (`Validator::fundef`: owner, types
   name only pattern variables, pattern variable defined, annotations). Each one reads the
   validator's scope state, and the placement rule keeps traversal state in `src/ast/`.
   `Fundef` has no flat `validate`.
9. **Traversal-state APIs (Q4), fixed list.** Fields stay private, and each method is
   `pub(crate)`:
   - `Printer<'_, I>`: `write`, `indent`, `nested(f)` (runs `f` one level deeper), `var`,
     `typed_var`, `vars`, `value_type`, `callee(&I::Callee) -> String`, `close_block`.
   - `ParsePrinter`: `write`, `indent`, `nested(f)`, `exprs(&[ParseExpr])` (comma-separated),
     `operand(&ParseExpr)` (today's `Proj` parenthesisation rule), `value_type`, `close_block`.
   - `CloneFresh<'_, I>`: `use_`, `uses`, `def`.
   - `Validator<'_, I>`: `fail(rule, detail) -> !`, and `check_call(&I::Callee, nargs)`, which
     wraps `ValidateInv::check_callee` and calls `fail` on `Err`. `check_call` replaces "access
     to the program": `Call` and `Fold` need nothing else.
10. **Default hooks use fully qualified calls**, e.g. `Node::<I>::walk(n, self)` and
    `RebuildExprNode::<F, T>::rebuild(n, self, site)`. *Reason:* the non-generic nodes (`Proj`,
    `Prf<VarId>`, `Const`, ...) implement `Node<I>` for every `I`, and a phase such as `Recorder`
    implements `Visit<I>` for every `I`, so `n.walk(self)` may not infer `I`. Phases may use
    method syntax where it compiles.
11. **`ast::Type` becomes `ParseType`**, and lives in `node/fundef.rs` next to `ParseParam`.
    *Reason:* the `Parse` prefix rule, and no clash with `common::ty::Type` once both forms
    share the `ast` namespace.
12. **Phases change only patterns, imports and walk calls**, as in the `CF` sketch. Moving a
    phase's `match` in `visit_expr` to the new per-node hooks is out of scope and goes into
    TODO.md (S12). *Reason:* the refactor must not change behaviour, and each such move is a
    small change of its own.
13. **Variant structs** (S2, S3): flat `Cond<I> { cond, then, els }`, `Call<I> { callee, args }`,
    `Array { elems }`, `Tuple { elems }`, `Proj { tuple, index }`, `Let<I> { lhs, rhs, span }`,
    `DebugPrint { var, span }`. The parse form uses the same field names with `Parse`
    names: `ParseCond`, `ParseCall { name, args }`, `ParseArray`, `ParseTuple`, `ParseProj`,
    `ParseDebugPrint { var, span }`. `ParseLet` is today's `Assign`. `ParseExpr { kind, span }`
    keeps its span. `Tensor`, `Fold`, `FoldFun`, `Prf` and `Const` keep their fields.
14. **Verification tooling** (S0): `scripts/snapshot.sh <dir>` writes the `-b` output, stderr
    and exit code of every program (`stdlib/`, `example/`, `examples/`) for every phase into
    `<dir>`. The baseline lives in `target/ast-per-node/baseline/`, along with
    `target/ast-per-node/test-baseline.txt`, so that every implementer and checker context can
    compare against it with `diff -r`. `target/` is ignored by git.

### Module headers

New `ast.rs` header (replaces both `ast.rs` and `ir.rs`):

```rust
//! The AST: every node, in both its forms.
//!
//! The **parse form** (`ParseProgram`, `ParseExpr`, ...) is produced by `SCP`, checked and
//! extended by `CTP` and `ATP`, and lowered by `LOWER`. Operands are nested `ParseExpr`s and
//! names are `Symbol`s. The **flat form** (`Program<I>`, `Expr<I>`, ...) runs from `LOWER` to
//! code generation. It is generic over an invariant `I: Inv` (`ast/inv.rs`): `Program<Untyped>`
//! up to `TI`, `Program<Typed>` from `DR` on. Its operands are `VarId`s into the fundef's
//! `Vars`, so flatness is structural; single assignment and scoping are checked by the
//! validator.
//!
//! `ast/node/` holds one file per node with every form of it and everything that depends only
//! on that node: walks, rebuild, fresh clone, printing, and node-local checks. `ast/` holds what
//! spans all nodes: the node traits (`node.rs`), the traversals (`visit.rs`, `visit_mut.rs`,
//! `rebuild.rs`, with the Q85 order contract in `visit.rs`), the printers (`show.rs`), the
//! validator (`validate.rs`), `defs` and `clone_block_fresh` (`clone.rs`), and `Vars`.
//!
//! Adding an `Expr` node: a node file, one arm per operation in `node/expr.rs` (each missing
//! arm is a compile error), one hook in each of `visit.rs`, `visit_mut.rs` and `rebuild.rs`, and
//! a `mod` line and re-export in `node.rs`. After that, only the phases that treat it specially.
```

New `ast/node.rs` header:

```rust
//! The node traits. `Node<I>`: every operation on a flat-form node (walks, fresh clone,
//! printing, node-local checks, nested blocks). `RebuildNode`/`RebuildExprNode`: conversion to
//! another invariant, without and with the `site` of the enclosing `Let`. `ParseNode`: printing
//! and checks of the parse form. Also declares the node files (`node/*.rs`) and re-exports their
//! types.
```

Every node file starts with a one-line `//!` naming the node and its source syntax, as in the
`proj.rs` sketch. Phase headers keep their content. Only their terms change (`IR<Untyped>` to
`Program<Untyped>` or "the flat form", "the AST" to "the parse form" where that is meant),
in S12.

### Test plan

- Each step: `scripts/test.sh` matches `target/ast-per-node/test-baseline.txt`, and
  `scripts/snapshot.sh target/ast-per-node/after && diff -r target/ast-per-node/{baseline,after}`
  prints nothing.
- Existing unit tests move with their code and change only patterns and imports:
  `visit` (`Recorder`, walk order), `visit_mut`, `rebuild`, `clone` (`defs`, `clone_block_fresh`),
  `show` (both forms, `sample()`), `validate`, `vars`. A test that is deleted or weakened is a
  finding.
- No new `.imp` examples: the Design adds no syntax. The programs in the snapshot are the
  examples.
- Accepted gap (Q5): no test checks that a node's `walk` order matches the `visit.rs` summary.
- Acceptance (S13): add a dummy variant `Expr::Dummy(Dummy)`. Record the compile errors: they
  must point at the missing trait impls and at every missing arm in `node/expr.rs`, and at
  nothing in a phase except exhaustive matches. Then revert it.

### Steps

- [x] S0: Snapshot script and baseline. Files: `scripts/snapshot.sh`, `scripts/README.md`.
  Done when: `scripts/snapshot.sh <dir>` writes one file per program and phase, run twice gives
  no diff, and the baselines in `target/ast-per-node/` are taken at HEAD.
- [x] F1: Fix S0 check findings. In `scripts/snapshot.sh`: (1) also run every program with
  `--debug-print` (files `<name>.dp.<phase>`); (3) refuse a non-empty `<dir>`; (4) `die` when
  no phases are found or 0 files are written. (2) Add one small fixture program outside the
  work-in-progress `example/`/`examples/` (e.g. `imp_lang/tests/snapshot/codegen.imp`) that
  reaches the last phase and uses `Cond`, `fold`, a tensor and `debug_print`; snapshot.sh picks
  it up. Then retake both baselines. Files: `scripts/snapshot.sh`, `scripts/README.md`, the
  fixture. Not in scope: finding 5. The `example` package is out of the workspace on purpose
  (user, 2026-12-11), so its test failure is expected and not a TODO item.
  Done when: two runs into empty dirs give no diff, the baseline contains `.dp.` files with a
  flat-form `DebugPrint`, and the fixture's snapshot reaches the last phase with exit 0.
- [x] S1: Parse-form renames in place: `Program`→`ParseProgram`, `Fundef`, `Param`, `Block`,
  `Stmt`, `Expr`, `ExprKind`, `Tensor`, `Fold`, `FoldFun` likewise, `Assign`→`ParseLet`,
  `Stmt::Assign`→`ParseStmt::Let`, `Type`→`ParseType`, and in `ast/show.rs` `Printer`→`ParsePrinter`,
  `show`→`show_parse`, `mod tests`→`mod parse_tests` (Plan review finding 1). Files: `ast.rs`, `ast/show.rs`, `parse.rs`,
  `scp/parser.rs`, `tp/*.rs`, `lower.rs`. Done when: no parse-form type is named without `Parse`,
  and tests and snapshot match.
- [x] F2: Rename the remaining "assign" names to "let" (user, 2026-12-11): `validate_assign`→
  `validate_let`, `ParsePrinter::assign`, `Lower::assign` and the `show.rs` test helper
  `assign`→`let_` (`let` is a Rust keyword), bindings `assign`→`l` or `let_`, and
  `tuple_assign`→`tuple_let`. Files: `ast.rs`, `ast/show.rs`, `lower.rs`, `parse.rs`. Names only.
  Done when: `grep -rn 'assign' imp_lang/src/{ast.rs,ast/show.rs,lower.rs,parse.rs}` finds only
  unrelated uses, tests match the test baseline, and the snapshot has no diff.
- [x] S2: Flat-form variant structs (Decision 13): `Expr::Cond(Cond)`, `Call`, `Array`, `Tuple`,
  `Proj`, `Stmt::Let(Let)`, `Stmt::DebugPrint(DebugPrint)`. Files: `ir/program.rs`, `ir.rs`, `ir/*.rs`,
  `lower.rs`, `tc/*.rs`, `opt/*.rs`, `cg/codegen_c.rs`. Done when: every flat `Expr`/`Stmt`
  variant is a tuple variant holding a struct, and tests and snapshot match.
- [x] S3: Parse-form variant structs: `ParseExprKind::Cond(ParseCond)`, `Call`, `Array`,
  `Tuple`, `Proj`, `ParseStmt::DebugPrint(ParseDebugPrint)`. `Var(Symbol)` stays inline (Q16).
  Files: `ast.rs`, `ast/show.rs`, `scp*.rs`, `tp/*.rs`, `lower.rs`. Done when: as S2, for the
  parse form.
- [x] S4: Move to the final layout, without changing any logic. `ir/*` → `ast/*`, both forms' types →
  `ast/node/<node>.rs` (types and derives only), `common/prf.rs` → `node/prf.rs`,
  `common/constval.rs` → `node/constant.rs`, `ir/fundef_mut.rs` → `node/fundef.rs`,
  `ir/show.rs` + `ast/show.rs` → `ast/show.rs` (side by side; S1 removed the name clashes, and
  `sample()` is now at `ast::show::tests::sample`), `ast.rs`'s `Repr`/validation → `ast/validate.rs`.
  Delete `ir.rs` and the TODO in `ir/program.rs`. Rewrite imports to `crate::ast::…`. `ast.rs`
  gets the new header and `node.rs` the mod declarations and re-exports (the traits come later).
  Files: all of `ast/`, `ir/`, `common/`, and imports in every phase. Done when: `src/ir/` is
  gone, the only non-import changes are visibility (`pub(crate)`), `git diff -M --stat` shows the
  moves, and tests and snapshot match. A large diff, but mechanical.
- [x] F3: Fix S4 check findings 2-4. `ast/validate.rs`: rewrite the parse-form paragraph
  (line 37) so it says the parse form has one check, `impl Repr for ParseProgram`, and what it
  checks. `ast/node.rs`: make the `FundefMut` re-export `#[cfg(test)]` and drop the
  `#[allow(unused_imports)]`. In the S4 log entry, mark the four deviations as accepted
  (user, 2026-12-11). Files: `ast/validate.rs`, `ast/node.rs`. Done when: tests match the test
  baseline, no new warnings, and the snapshot has no diff.
- [x] S5: `Node<I>` with `walk`, a `Visit` hook for every node (Q9), and the free `walk_*`
  functions removed (Q8). Walk docs per node (Q5); `visit.rs` keeps the Q85 summary. Files:
  `ast/node.rs`, `ast/visit.rs` (with its `Recorder` test), `ast/node/*.rs`, `ast/validate.rs`,
  `ast/clone.rs` (the `Fields` test impl), `opt/dead_code_removal.rs`. Done when: `grep 'fn walk_'`
  finds no free `Visit` walk, `Recorder` tests pass unchanged, and snapshot matches.
- [x] S6: `walk_mut` and a `VisitMut` hook for every node. `rewrite_stmt` stays in
  `visit_mut.rs`, called by `Block::walk_mut`. Files: `ast/node.rs`, `ast/visit_mut.rs`,
  `ast/node/*.rs`, `opt/constant_fold.rs`, `opt/dead_code_removal.rs`, `tc/type_infer.rs`
  (`walk_stmt_mut`, `walk_tensor_mut`). Done when: as S5 for `VisitMut`, and `src/` has no free
  `walk_*` function left.
- [x] S7: `clone_fresh` and `blocks` (Decision 3). `CloneFresh` gets its API (Decision 9), and its
  `block`/`stmt`/`expr`/`tensor` methods go. `defs` recurses through `rhs.blocks()` without
  naming an `Expr` variant (Q18). Files: `ast/node.rs`, `ast/clone.rs`, `ast/node/*.rs`. Done when:
  `clone.rs` names no `Expr` variant outside tests, and the clone tests pass.
- [x] S8: Flat `show`. Add the `Printer` API, `Block::show` (the inside of `{ .. }`),
  `Fundef::show` (Decision 7), and `show()` in `show.rs` building one `Printer` per fundef.
  `constant()` moves to `node/constant.rs`. Files: `ast/node.rs`, `ast/show.rs`,
  `ast/node/*.rs`. Done when: `Printer` has no per-node method, and the show tests and snapshot
  match.
- [x] S9: Flat `validate` (Decision 4). Add the `Validator` API, move the callee checks into
  `Call::validate` and `Fold::validate`, and make the other nodes' `validate` empty with a
  `///` saying so (Q13). Add a test: a bad callee inside a `Cond` branch and inside a `Tensor`
  body each fails the validator with the `callee exists` rule. Files: `ast/node.rs`,
  `ast/validate.rs`, `ast/node/*.rs`. Done when: the validate tests pass, `validate.rs` names no
  `Expr` variant outside tests, and `Validator::visit_tensor` only scopes and walks (no
  `validate`).
- [x] S10: `RebuildNode`/`RebuildExprNode`, a `Rebuild` hook for every node (Q14), `Program`
  and `Fundef` impls (Decision 6), and the free `rebuild_*` functions removed. Files:
  `ast/node.rs`, `ast/rebuild.rs`, `ast/node/*.rs`, `tc/resolve_dispatch.rs`. Done when: the
  rebuild tests pass (sites `[8, 10, 8]`, as in HEAD since fold-array; vars in order), and snapshot matches.
- [x] S11: `ParseNode` (`show`, `validate`). Add the `ParsePrinter` API, `ParseFundef::show`
  and `ParseFundef::validate` (tuple return type), and `ParseTuple::validate` (arity).
  `Repr for ParseProgram` goes in `validate.rs` and only calls into `ParseProgram`. Files:
  `ast/node.rs`, `ast/show.rs`, `ast/validate.rs`, `ast/node/*.rs`. Done when: `show.rs` and
  `validate.rs` name no parse-form variant outside tests, and the parse show tests and snapshot
  match.
- [x] S12: Docs. Update `CLAUDE.md` Layout, `doc/glossary.md` (AST, parse form, flat form,
  node), `doc/architecture.md` (pipeline table, Traversals, the adding-a-node checklist from
  the `ast.rs` header), `doc/conventions.md` (Traversals: `ast/`, hooks, `n.walk(self)`), the
  phase headers and `phase.rs` docs (terms only), `scripts/README.md` if needed, TODO.md
  (Decision 12), and the "IR" wording in `.claude/agents/checker.md`,
  `.claude/skills/refine/SKILL.md` and `.claude/skills/quick/SKILL.md`. The validator's panic
  text "IR validator" (`ast/validate.rs`) becomes "AST validator", and the test in `main.rs`
  that matches it is updated (user, 2026-12-11, S9 check). Done when:
  `grep -rn '\bIR\b\|\bir/\|crate::ir\|ast::\(Program\|Fundef\|Expr\)\b' imp_lang/src doc CLAUDE.md .claude` finds only intended
  uses.
- [x] S13: Acceptance, verification only, nothing kept: the dummy-variant experiment from the
  test plan, a final snapshot diff, and a test comparison. Files: none. Done when: the
  implementation log records the compile errors and an empty diff.

## Reviews

### Design review 2026-12-11

Verdict: revise

Findings (most important first):

1. [ambiguity] "The node traits", `RebuildNode::rebuild(self, r, site)`: every node takes `site`, but only `Call` and `Fold` (and the `Expr` that contains them) have one. Today `rebuild_block`, `rebuild_stmt` and `rebuild_tensor` take no site. The design does not say what site a `Block`, `Stmt`, `Let`, `DebugPrint` or `Tensor` receives, for example the `Block` inside a `Cond`. It also does not give the signatures of the new `Rebuild` hooks: does `rebuild_proj` take a site? Suggested change: put `site` only on `Expr` and its nodes (or split the trait in two), and write out the hook signatures, e.g. `rebuild_let(&mut self, n: Let<F>) -> Let<T>` and `rebuild_call(&mut self, site, n)`.
2. [gap] Layout / "What adding a node costs": `clone.rs::defs` (`defs_in_expr`, ir/clone.rs:55-61) is its own whole-tree `match` over `Expr` variants, and it is not covered by any node trait. Adding a node still means editing it, so the acceptance claim "after that, only phases need edits" is false. Suggested change: rewrite `defs` as a `Visit`, or list it in the cost list.
3. [ambiguity] `Node::validate` versus the walk: today `Validator` is a `Visit` that overrides `visit_block`, `visit_tensor` and `visit_expr`, and runs the callee checks inside `visit_expr`. The design does not say who calls `n.validate(v)`. It could be the `Validator`'s per-node hooks (`visit_call` calls `n.validate(self); n.walk(self)`), or `Expr::validate` dispatching before the walk. Run both ways, checks run twice or not at all. Suggested change: name the caller, and say where the scope opening for `Block`/`Tensor` lives (stays in validate.rs as hook overrides).
4. [ambiguity] Printer API versus `Block: Node::show`: the API lists `block` and `close_block`, but `Block` has its own `show`. Say which one owns block printing (indentation, the `ret` line). Do the same for `ParsePrinter::operand` (the parenthesisation rule from ast/show.rs:7), which the sketch uses but the API list leaves out.
5. [gap] `ParseNode::validate(&self)` has no state and no failure mode. Today `Repr::validate` asserts. Say that it panics (a compiler bug), and that the parse tuple-arity check moves from `Repr for Program` into `ParseTuple::validate` / `ParseFundef`. The current text says "both `Repr` impls" stay in validate.rs, which contradicts the placement rule.
6. [risk] Verification: "`-b` output byte-identical for every phase" holds only if `-b` prints through `show` and never through `{:?}`. Renaming `Expr::Proj { .. }` to `Expr::Proj(Proj { .. })` and `Expr` to `ParseExpr` changes `Debug` output. State which printer `-b` uses, or allow `Debug` diffs. Also, both `example/` and `examples/` exist; name the directory you mean.
7. [nit] Glossary diff: the "Node" entry says every node "has its own file", but `Program`/`Fundef` have files and are not nodes. The entry also omits the `Var(Symbol)` exception (Q16). Reword it as "type reachable from a `Block` with its own variant".
8. [nit] Q5 accepts that a new node's walk order goes untested until it is added to `sample()`. The verification section should say so explicitly, so the checker does not treat it as a gap.

Questions for the user:
- Q12 expects a codegen form in each node file. Should `Node<I>` be named or scoped now so that a third form does not need a third trait family (e.g. `Node` for the flat form only, `ParseNode`, later `CgNode`)? Or is that explicitly left to the later design?

Resolution (2026-12-11):
1. Fixed. `site` only on `Expr` nodes: `RebuildNode` (no site) and `RebuildExprNode` (site), and the hook signatures are written out.
2. Fixed differently (Q18). `defs` cannot be a `Visit` (Q85), so a node method `blocks()` returns nested blocks, and `defs` recurses through it.
3. Fixed. Flat `validate` is node-local and never recurses; the `Validator` calls it from `visit_stmt`/`visit_expr`/`visit_tensor` before walking; scopes stay as hook overrides in validate.rs.
4. Fixed. `Block::show` owns the inside of a block; the parent prints braces; `close_block` and `ParsePrinter::operand` are in the API.
5. Fixed. `ParseNode::validate` recurses and panics; the checks move to `ParseTuple`/`ParseFundef`; the `Repr` impls only call into `Program`.
6. No risk: `-b` uses `Repr::show`, not `Debug`. Stated, and directories named.
7. Fixed in the glossary.
8. Added to Verification.
Reviewer's question: left to the codegen design (Q19).

### Plan review 2026-12-11

Verdict: revise (small edits; nothing in the structure needs rethinking)

Findings (most important first):
1. [gap] S4, "ir/show.rs + ast/show.rs → ast/show.rs": the two files can't simply be concatenated. Both define `pub fn show`, `struct Printer` and a `mod tests`, and the test helpers clash too (`sym`, `call`, `block`, `sample`). Other test modules also import `ir::show::tests::sample` (it is `pub(crate)`). So S4 needs renames, which breaks its "only non-import changes are visibility" Done-when. Suggested change: decide the renames in the plan. For example, rename today's AST `Printer` to `ParsePrinter` already in S1, rename the parse-form `show` to `show_parse` (or similar), split the tests into `tests`/`parse_tests`, and give the new path of `sample()`. Then add these renames to S4's allowed changes.
2. [inconsistency] Decision 6 says the defaults become `p.rebuild(self)`. Decision 10 says default hooks use fully qualified calls. `Program<F>`/`Fundef<F>` implement `RebuildNode<F, T>` for every `T`, so method syntax may not infer `T`. Suggested change: write Decision 6 as `RebuildNode::<F, T>::rebuild(p, self)`.
3. [risk] Decision 3: `Block`, `Stmt` and `Let` return an empty `blocks()`, even when a `Let`'s rhs is a `Cond`. A later caller of `stmt.blocks()` would quietly miss the nested blocks. Suggested change: either have `Let::blocks` and `Stmt::blocks` forward to `rhs.blocks()`, or state in the `///` of `Node::blocks` that only `Expr` nodes report blocks, and why.
4. [gap] S12 leaves out `.claude/agents/checker.md:47`, `.claude/skills/refine/SKILL.md:34` and `.claude/skills/quick/SKILL.md:21`, which say "IR" and "IR invariant". The grep in S12's Done-when doesn't search `.claude/`. Add them, or extend the grep.
5. [nit] The step file lists are off:
   - S5 (`Visit`) lists `tc/type_infer.rs`, but TI only uses `walk_stmt_mut`/`walk_tensor_mut`, which belong to S6.
   - S5 lists `cg/codegen_c.rs`, but CGC only overrides `visit_expr`/`visit_fold` and calls no free walk.
   - S5 also needs `ast/visit.rs`'s own `Recorder` test and `ast/clone.rs`'s `Fields` test impl.
   - S6 needs `opt/dead_code_removal.rs` (`walk_stmt_mut`) and `opt/constant_fold.rs` (`walk_expr_mut`). These are covered by `opt/*.rs`, which is fine.
6. [nit] Decision 9: `Validator::check_callee(&I::Callee, nargs)` has the same name as `ValidateInv::check_callee(callee, nargs, p)`. Either name it differently (e.g. `callee`) or note that it wraps the trait function and calls `fail` on `Err`.
7. [nit] Decision 4: S9's Done-when should also say that `Validator::visit_tensor` doesn't call `validate`. A test should also show a callee check inside a `Cond`/`Tensor` body still fires exactly once. Today's tests only use a top-level `Call`.

Otherwise the plan covers the whole design:
- The order (rename, reshape, move, then one concern per step) keeps every step compilable and reviewable.
- The snapshot baseline is a sound behaviour check. Its corpus (stdlib, simple, blur, mandelbrot, matmul) covers cond, fold, tuples and debug print.
- The module headers are drafted.

Questions for the user:
- What should the parse-form `show` entry point and test module be called once they share `ast/show.rs` with the flat form (finding 1)?
- Should `blocks()` stay on `Node` for every node, or move to the `Expr` nodes only (finding 3)?

Files reviewed: /home/jordy/Documents/imp-lang/doc/design/ast-per-node.md, /home/jordy/Documents/imp-lang/imp_lang/src/ir/{show,validate,visit,visit_mut,rebuild,program}.rs, /home/jordy/Documents/imp-lang/imp_lang/src/ast.rs, /home/jordy/Documents/imp-lang/imp_lang/src/ast/show.rs.

Resolution (2026-12-11, approved by the user):
1. Fixed. S1 also renames the parse printer: `Printer`→`ParsePrinter`, `show`→`show_parse`, its test module → `parse_tests`. S4 may therefore move code verbatim. `sample()` stays at `ast::show::tests::sample`.
2. Fixed. Decision 6 uses `RebuildNode::<F, T>::rebuild(p, self)`.
3. Fixed by forwarding: `Stmt::blocks` and `Let::blocks` return `rhs.blocks()`, and `DebugPrint` and `Block` return an empty vec. `Node::blocks`'s `///` says "the blocks directly nested in this node's expression". `defs` still recurses itself.
4. Fixed. S12 includes `.claude/` and its grep searches it.
5. Fixed. S5/S6 file lists corrected.
6. Fixed. The Validator method is `check_call(callee, nargs)`, which wraps `ValidateInv::check_callee` and calls `fail` on `Err`.
7. Fixed. S9 adds a test with a bad callee nested in a `Cond` branch and a `Tensor` body, and its Done-when names `visit_tensor`.

## Implementation log

### S0
Files: `scripts/snapshot.sh`, `scripts/README.md`. Tests: 379 passed, 0 failed; `example`
FAILED (pre-existing: the `example` package is not in the workspace). Baselines in
`target/ast-per-node/baseline/` (75 files: 5 programs x 15 phases, two runs identical) and
`target/ast-per-node/test-baseline.txt`, taken with only doc changes in the working tree. The
mandelbrot snapshots record a pre-existing parse error (exit 1) from SCP on.
Deviations: none. Snapshot file names are the program path with `/` as `__` plus `.<phase>`;
the phase list is read from `Phase::name` in `phase.rs`.

### F1
Files: `scripts/snapshot.sh`, `scripts/README.md`, `imp_lang/tests/snapshot/codegen.imp` (new).
Tests: 379 passed, 0 failed; `example` FAILED (expected: not in the workspace), identical to
the old test baseline. snapshot.sh now also runs each program with `--debug-print`
(`<name>.dp.<phase>`), refuses a non-empty `<dir>`, and dies when no phases are found or no
file is written. The fixture (`add`, `sum` with `debug_print` and `fold`, `clamp` with a tensor
holding a `Cond`, `clamped_sum`) reaches `show` with exit 0 in both modes. Baselines retaken:
180 files (6 programs x 15 phases x 2 modes); two runs into empty dirs give no diff; the `.dp.`
files from `lower` on contain flat-form `debug_print` (fixture and simple.imp).
Deviations: the fixture uses `@selVxA(iv, arr)` instead of `arr[iv]`, since it has no `sel`
overload and does not include the stdlib.

### S1
Files: `ast.rs`, `ast/show.rs`, `parse.rs`, `scp/parser.rs`, `tp/analyse_tp.rs`,
`tp/validate_tp.rs`, `lower.rs`, `common/prf.rs` (one doc comment). Tests: 379 passed, 0 failed;
`example` FAILED (expected: not in the workspace), identical to the test baseline. Snapshot
(180 files) identical to the baseline. Every parse-form type now carries `Parse`; the variant
names (`ParseExprKind::Tensor(ParseTensor)`, `ParseStmt::Let(ParseLet)`) do not. Doc comments
naming these types were updated with them.
Deviations: `common/prf.rs` is not in the step's file list; its `//!` header names
`Prf<Box<ast::Expr>>`, now `ast::ParseExpr`.

### F2
Files: `ast.rs`, `ast/show.rs`, `lower.rs`, `parse.rs`. Tests: 379 passed, 0 failed; `example`
FAILED (expected: not in the workspace), identical to the test baseline. Snapshot (180 files)
identical to the baseline. Renamed `validate_assign`→`validate_let`, `ParsePrinter::assign`,
`Lower::assign` and the show test helper to `let_`, bindings `assign`→`l`, and
`tuple_assign`→`tuple_let`. The remaining `assign` hits are prose ("assignment") in docs, a
test panic message and the SCP diagnostic text, left as is since they describe the source
construct and the diagnostic is user-visible.
Deviations: none.

### S2
Files: `ir/program.rs`, `ir.rs` (re-exports), `ir/clone.rs`, `ir/rebuild.rs`, `ir/show.rs`,
`ir/validate.rs`, `ir/visit.rs`, `ir/visit_mut.rs`, `lower.rs`, `tc/rules.rs`,
`tc/type_infer.rs`, `opt/constant_fold.rs`, `opt/dead_code_removal.rs`, `cg/codegen_c.rs`.
Tests: 379 passed, 0 failed; `example` FAILED (expected: not in the workspace), identical to the
test baseline. Snapshot (180 files) identical to the baseline. `Stmt::Let(Let)`,
`Stmt::DebugPrint(DebugPrint)`, `Expr::Cond(Cond)`, `Call`, `Array { elems }`, `Tuple { elems }`
and `Proj` are structs in `ir/program.rs`, each with a one-line `///`; the old `Tuple`/`Proj`
variant docs moved onto the structs. Only patterns, constructors and imports changed; wildcard
patterns `Expr::Proj { .. }`/`Stmt::Let { .. }` became `Expr::Proj(_)`/`Stmt::Let(_)`.
Deviations: `ir.rs` is not in the step's file list; it re-exports the new structs. Names used
only by tests are imported in the test modules (`ir/validate.rs`, `tc/rules.rs`).

### S3
Files: `ast.rs`, `ast/show.rs`, `parse.rs`, `scp/parser.rs`, `tp/analyse_tp.rs`, `lower.rs`.
Tests: 379 passed, 0 failed; `example` FAILED (expected: not in the workspace), identical to the
test baseline. Snapshot (180 files) identical to the baseline. `ParseExprKind::Cond(ParseCond)`,
`Call(ParseCall { name, args })`, `Array(ParseArray { elems })`, `Tuple(ParseTuple { elems })`,
`Proj(ParseProj)` and `ParseStmt::DebugPrint(ParseDebugPrint { var, span })` are structs in
`ast.rs`, each with a one-line `///`; the old `Tuple`/`Proj` variant docs moved onto the
structs. `Var(Symbol)` stays inline (Q16). Only patterns, constructors and imports changed.
Deviations: none.

### S4
Files: moved `ir/{clone,inv,rebuild,validate,vars,visit,visit_mut}.rs` → `ast/`, `ir/show.rs`
(+ the old `ast/show.rs` appended after it) → `ast/show.rs`, `ir/fundef_mut.rs` →
`ast/node/fundef.rs`, `common/prf.rs` → `ast/node/prf.rs`, `common/constval.rs` →
`ast/node/constant.rs`; new `ast/node.rs` and `ast/node/{program,block,stmt,let_,debug_print,
expr,cond,call,array,tuple,proj,tensor,fold}.rs`; deleted `ir.rs`, `ir/program.rs` (with its
TODO); `ast.rs` has the new header and only `mod`/`pub use` lines; `Repr for ParseProgram` and
its `validate_*` functions moved to `ast/validate.rs`. Imports rewritten in `lib.rs`,
`common.rs`, `cg.rs`, `cg/*.rs`, `tc/*.rs`, `opt/*.rs`, `parse.rs`, `scp/parser.rs`,
`tp/analyse_tp.rs`, `lower.rs`. Tests: 379 passed, 0 failed; `example` FAILED (expected),
identical to the test baseline. Snapshot (180 files) identical to the baseline.
Deviations (all four accepted, user, 2026-12-11; (2) revised by F3): (1) `node.rs` gets a header for what it holds now (node files and re-exports); the
planned header naming the traits comes with them (S5). (2) `FundefMut` is re-exported on its own
line with `#[allow(unused_imports)]`: only the show tests name it, which used the private path
`ir::fundef_mut::FundefMut`; since F3: `#[cfg(test)]`, no allow. (3) Headers: `common.rs` no longer lists primitive functions and
constants; `show.rs` merges both headers (flat paragraph, then `show_parse` paragraph; "as in the
AST `show`" became "as in `show_parse`"); `validate.rs` gains a paragraph on the parse form's
check (from the old `ast.rs` header); doc paths `ir::Program` in `lower.rs` and
`common/index_vec.rs` became `ast::Program`. Other "IR" wording is left for S12. (4) `ParseType`
lives in `node/fundef.rs` (Decision 11), `BaseSignature` in `node/program.rs`.
Note for review: the moved files are untracked, so the moves show in `git diff -M --stat` only
once they are added to the index (intent-to-add); the old `ast/show.rs` shows as modified,
since `ir/show.rs` took its path.

### F3
Files: `ast/validate.rs`, `ast/node.rs`. Tests: 379 passed, 0 failed; `example` FAILED
(expected), identical to the test baseline; no warnings. Snapshot (180 files) identical to the
baseline. The parse-form paragraph of the `validate.rs` header now says the parse form has only
one check, `impl Repr for ParseProgram`, and what it checks. `FundefMut` is re-exported under
`#[cfg(test)]` without the `allow`. The S4 deviations are marked accepted. Line 1 of
`validate.rs` ("The IR validator") is left for S12's "IR" wording pass.
Deviations: none.

### S5
Files: `ast/node.rs` (`trait Node<I>` with `walk`, header), `ast/visit.rs` (a hook per node,
defaults call `Node::<I>::walk`; free `walk_*` removed; header sentence on hooks), every flat
node file in `ast/node/` (`Node` impl with a `///` stating its walk order), `ast.rs`
(re-export), `ast/validate.rs`, `opt/dead_code_removal.rs`, `cg/codegen_c.rs` (walk calls,
imports). Tests: 381 passed, 0 failed (379 + 2 new in `visit.rs`: `every_hook_is_reached`,
`hooks_nest_stmt_let_expr_node`); `example` FAILED (expected), as in the test baseline.
`Recorder` tests unchanged and passing. Snapshot: every file present in both is identical; the
only difference is the program set, from the working tree (`examples/blur/` deleted,
`examples/stencil/` added, neither by this step). `grep 'fn walk_'` finds only the `VisitMut`
walks (S6).
Deviations (all three accepted, user, 2026-12-11): (1) `cg/codegen_c.rs` (`Reached`) also called `walk_expr`/`walk_fold`, so it changed
too, though the step did not list it. (2) `ast/clone.rs` needed no change: its `Fields` test impl
only overrides `visit_use`/`visit_def`. (3) `node.rs` header names only `Node<I>` and `walk` so
far; the full planned header comes with the remaining traits.

### S6
Files: `ast/node.rs` (`Node::walk_mut`, header), `ast/visit_mut.rs` (a hook per node, defaults
call `Node::<I>::walk_mut`; free `walk_*_mut` removed; header), every flat node file in
`ast/node/` (`walk_mut` with its `///` order), `ast.rs` (re-export), `opt/constant_fold.rs`,
`opt/dead_code_removal.rs`, `tc/type_infer.rs` (walk calls, imports). `Block::walk_mut` calls
`rewrite_stmt`. Tests: 383 passed, 0 failed (381 + 2 new in `visit_mut.rs`:
`every_hook_is_reached`, `hooks_nest_stmt_let_expr_node`); `example` FAILED (expected), as in
the test baseline. Snapshot (180 files) identical to the baseline. `grep 'fn walk_' src/`
finds only the `Node` methods `walk` and `walk_mut`.
Deviations (accepted, with the `ast.rs` re-export edit, user, 2026-12-11): (1) The `visit_mut.rs` header pointed at `ir/visit.rs`; it now says `visit.rs`
and describes the hooks, as the `visit.rs` header does. The "IR" wording is left for S12.

### S7
Files: `ast/node.rs` (`Node::clone_fresh`, `Node::blocks`, header), `ast/clone.rs` (`CloneFresh`
is `pub(crate)` with the `def`/`use_`/`uses` API of Decision 9; its `block`/`stmt`/`expr`/`tensor`
methods and `defs_in_expr`/`defs_in_tensor` removed; `defs` recurses through `rhs.blocks()`;
header sentence; test imports), every flat node file in `ast/node/` (`clone_fresh` and
`blocks`). Copy order is unchanged: `Let` copies `rhs` before the def `lhs`, `Tensor` copies
`lb`, `ub`, the def `iv`, then `body`. Tests: 384 passed, 0 failed (383 + 1 new in `clone.rs`:
`blocks_are_the_directly_nested_ones`); `example` FAILED (expected, not in the workspace). The
clone tests pass unchanged. Snapshot (180 files) identical to the baseline. `clone.rs` names an
`Expr` variant only in tests.
Deviations: none. `///` docs are on the trait methods, and on impls only where they add
something (copy order of `Let`/`Tensor`, which blocks `Cond`/`Tensor`/`Fold`/`Block`/`Let`/`Stmt`/
`Expr` report); the trivial impls have none.

### S8
Files: `ast/node.rs` (`Node::show` with `where I: ShowInv`, `constant` re-export, header),
`ast/show.rs` (`Printer` is `pub(crate)` with the Decision 9 API: `write`, `indent`, `nested`,
`var`, `typed_var`, `vars`, `value_type`, `callee`, `close_block`; its `fundef`/`stmt`/`block`/
`expr`/`tensor` methods removed; `show` calls `Fundef::show`; `constant` moved out; header
paragraph; test imports), `ast/node/constant.rs` (`constant` and its test
`show_constants_with_suffix`, moved from `show.rs`'s `parse_tests`), `ast/node/fundef.rs`
(inherent `Fundef::show(id, p)`, Decision 7), every flat node file in `ast/node/` (`show`).
`Let` and `DebugPrint` print their whole line (indent and newline); `Stmt` only dispatches.
Tests: 386 passed, 0 failed (384 + 2 new in `show.rs`: `show_empty_fundef_body`,
`show_nested_blocks_indent_per_level`); `example` FAILED (expected, not in the workspace). The
show tests pass unchanged. Snapshot (180 files): identical to the baseline except the 28
`examples__stencil__src__stencil.imp.*` files, whose source `examples/stencil/src/stencil.imp`
was edited outside this step during it (15:15, it now has a `sel` fundef); the parse-form
`.atp` output differs too, which this step does not touch. Every other program is identical.
Deviations: none.

### S9
Files: `ast/node.rs` (`Node::validate` with `where I: ValidateInv`, header), `ast/validate.rs`
(`Validator` is `pub(crate)` with the Decision 9 API: `fail` and the new `check_call`;
`visit_block` calls `b.validate` inside its scope, new `visit_stmt`, `visit_expr` calls
`e.validate` instead of matching on `Call`/`Fold`; `visit_tensor` only scopes; `fundef` calls
`body.validate` before `body.walk`; header paragraph; two new tests), every flat node file in
`ast/node/` (`validate`). `Call::validate` and `Fold::validate` call `check_call`; `Expr` and
`Stmt` dispatch; every other node's is empty with a `///` saying so (Q13).
Tests: 388 passed, 0 failed (386 + 2 new in `validate.rs`: `bad_callee_in_a_cond_branch`,
`bad_callee_in_a_tensor_body`); `example` FAILED (expected, not in the workspace). Snapshot:
identical to the baseline. Build: 0 warnings.
Deviations: none.

### S10
Files: `ast/node.rs` (`RebuildNode` and `RebuildExprNode` with `type Out`, header rewrapped),
`ast/rebuild.rs` (a hook per node, defaults call `RebuildNode::<F, T>::rebuild` or
`RebuildExprNode::<F, T>::rebuild`; free `rebuild_*` functions removed; header paragraph; three
new tests), every flat node file in `ast/node/` (`RebuildExprNode` for the `Expr` nodes,
`RebuildNode` for `Block`, `Stmt`, `Let`, `DebugPrint`), `node/program.rs` and `node/fundef.rs`
(`RebuildNode`, Decision 6). `rebuild_tensor` now takes a `site` (Decision 5); `Array`,
`Tuple`, `Proj`, `Const`, `Prf<VarId>` and `DebugPrint` rebuild to themselves.
Tests: 391 passed, 0 failed (388 + 3 new in `rebuild.rs`: `every_hook_is_reached`,
`hooks_nest_stmt_let_expr_node`, `tensor_hook_gets_the_site_of_its_let`); `example` FAILED
(expected, not in the workspace). The rebuild tests pass unchanged. Snapshot (180 files):
identical to the baseline. Build: 0 warnings.
Deviations (both accepted, user, 2026-12-11; (2) fixed in the Plan): (1) `tc/resolve_dispatch.rs` needed no change: it overrides only the three slot
methods. (2) The Plan's "Done when" says sites `[8, 10, 7]`; the unchanged test asserts
`[8, 10, 8]` (sum@1's fold defines `r`, 8), and passes as before.

### S11
Files: `ast/node.rs` (`trait ParseNode` with `show` and `validate`, header), `ast/show.rs`
(`ParsePrinter` is `pub(crate)` with the Decision 9 API: `write`, `indent`, `nested`, `exprs`,
`operand`, `value_type`, `close_block`; its `fundef`/`stmt`/`let_`/`block`/`expr`/`tensor`
methods removed; `show_parse` calls `ParseFundef::show`; header paragraph; one new test),
`ast/validate.rs` (`Repr for ParseProgram` calls `ParseProgram::validate`; the free
`validate_block`/`validate_let`/`validate_expr`/`validate_tensor` removed; header paragraph),
`node/fundef.rs` (inherent `ParseFundef::show`, Decision 7, and `ParseFundef::validate`, the
tuple return type), `node/program.rs` (inherent `ParseProgram::validate`), every other parse node
file (`ParseNode`; `ParseTuple::validate` checks the arity), `node/prf.rs` and
`node/constant.rs` (`ParseNode` for `Prf<Box<ParseExpr>>` and `Const`), `node/expr.rs`
(`ParseNode for ParseExpr`, `ParseExpr::is_bare_operand`). Print and check order are unchanged.
Tests: 392 passed, 0 failed (391 + 1 new in `show.rs`:
`validate_one_element_tuple_in_a_tensor_body`); `example` FAILED (expected, not in the
workspace). The parse show tests pass unchanged except `show_projection_operands`, which calls
`expr.show(&mut p)` instead of `p.expr(&expr)`. Snapshot (180 files): identical to the
baseline. Build: 0 warnings. `show.rs` and `validate.rs` name no parse-form variant outside tests.
Deviations (all three accepted, user, 2026-12-11): (1) The projection rule (which operands stay bare) is `ParseExpr::is_bare_operand`
in `node/expr.rs`; `ParsePrinter::operand` calls it. Otherwise `show.rs` would name
`ParseExprKind` variants, against the Done-when. (2) `Const` implements both `Node<I>` and
`ParseNode`, so `node/expr.rs` calls its `show`/`validate` fully qualified in both dispatches
(Decision 10); the two flat `Expr::Const` arms changed for this. (3) The `constant` re-export
in `node.rs` is removed: only `node/constant.rs` uses it now.

### S12
Files: `CLAUDE.md` (Layout: one `ast/` entry for both forms), `doc/glossary.md` (AST, parse
form, flat form, node; "IR" removed from the other entries), `doc/architecture.md` (title,
pipeline and forms table, new Layout section with the node traits, parse form and flat form
sections, Traversals with per-node hooks and fully qualified defaults, the adding-an-`Expr`-node
checklist from the `ast.rs` header, `ir/` paths), `doc/conventions.md` (Traversals: `ast/`,
hooks, `n.walk(self)`, per-node logic in `ast/node/`), TODO.md (Decision 12 item; one "IR"
in an existing item), `.claude/agents/checker.md`, `.claude/skills/{refine,quick,design}/SKILL.md`,
`doc/design/_template.md`, `ast/validate.rs` (panic text "AST validator", header) and
`main.rs` (its test), and the terms in the headers and docs of `phase.rs`, `driver.rs`, `parse.rs`,
`tp.rs`, `lower.rs`, `tc.rs`, `tc/*.rs`, `opt.rs`, `opt/*.rs`, `cg/codegen_{c,h,ffi}.rs`,
`ast.rs`, `ast/{inv,show,vars,visit,visit_mut}.rs`, `common/ty.rs` (`IR<X>` → `Program<X>`,
"the AST"/"the IR" → "the parse form"/"the flat form"). `scripts/README.md` needed no change.
Tests: 392 passed, 0 failed; `example` FAILED (expected, not in the workspace). Snapshot (180
files): identical to the baseline. Build: 0 warnings. The Done-when grep finds only intended
uses: "LLVM IR" in `CLAUDE.md`, "Formerly called the IR" in the glossary, and `ast::Program`
meaning the flat-form `Program` in `lower.rs` and `common/index_vec.rs`. Design docs of
earlier features (`doc/design/*.md`) keep their "IR" wording as history.
Deviations (both accepted, user, 2026-12-14): (1) Also updated `.claude/skills/design/SKILL.md` and `doc/design/_template.md`,
which the grep finds but the step does not list (same "IR" wording). (2) Rewrapped the comment
lines that the renames pushed past 100 columns.

### S13
Files: none kept. Experiment: `node/dummy.rs` (`pub struct Dummy;`), `mod dummy` and its
re-export in `node.rs`, and `Expr::Dummy(Dummy)` in `node/expr.rs`; then reverted by restoring
both files and deleting `dummy.rs` (`grep -rn Dummy imp_lang/src` finds only the unrelated test
type in `driver.rs`). `cargo build --lib`, in two stages:
(a) Variant only: 9 errors, all E0004 (non-exhaustive match on `Expr::Dummy`). Seven in
`node/expr.rs`, one per operation (`walk`, `walk_mut`, `clone_fresh`, `show`, `validate`,
`blocks`, `rebuild`: lines 104, 119, 133, 151, 169, 184, 203), and two exhaustive matches in
phases: `cg/codegen_c.rs:417` and `tc/rules.rs:156`. Phases with a `_` arm compile unchanged.
(b) With the seven arms written like the `Proj` arms: 9 errors. E0599 in `node/expr.rs` for
the missing hooks `visit_dummy`, `visit_dummy_mut` and `rebuild_dummy` (`visit.rs`,
`visit_mut.rs`, `rebuild.rs`), and for the missing `Node` methods `clone_fresh`, `show`,
`validate` and `blocks` on `&Dummy` (the missing `impl Node<I> for Dummy`). The two phase
E0004s stay. Nothing else in a phase.
Snapshot (210 files): the 180 files of the baseline are identical; the 30 extra files are
`examples/conway`, added after the baseline was taken (commit 76e869a). Tests: 392 passed,
0 failed (baseline 384; the extra 8 were added by earlier steps); `example` FAILED (expected,
not in the workspace), as in the test baseline.
Deviations: none. Stage (b) is an addition to the test plan, so that the missing hooks and
trait impls show up (with only the variant, `rustc` reports the missing arms only).

## Check report

### S0 2026-12-11

Verdict: pass. Three things should be fixed before S2.
Tests: scripts/test.sh gives 379 unit tests passed, 0 failed. The `example` package fails because it is not in the workspace; that was already the case before this step. I ran snapshot.sh twice into the scratchpad: the two runs are identical and both match target/ast-per-node/baseline (75 files). test-baseline.txt matches the current test run.

The step meets its "Done when": one file per program and phase, no diff between runs, and baselines taken with only doc changes in the tree. The README row is added and the script's usage comment is correct. The log has no deviations, so no answered question is needed for any.

Findings (most severe first):
1. [test] scripts/snapshot.sh:26: the snapshot never runs with `--debug-print`. Without that flag no flat-form `DebugPrint` appears in any baseline file; simple.imp's `debug_print(arr)` shows up only in rd, scp, ctp and atp. S2 reshapes `Stmt::DebugPrint` into a struct, and S8 and S10 move its show and rebuild code, so a bug in any of them would go unnoticed by the snapshot. Suggested fix: run every program a second time with `--debug-print` (output files named e.g. `.dp.<phase>`), or at least example/src/simple.imp.
2. [test] baseline coverage is thinner than the Verification section assumes:
   - mandelbrot.imp fails in SCP (`&&` is not parsed), so it adds nothing after rd.
   - simple.imp fails at cgc, cgrs and show ("comprehension elements that are not surely scalars"), so its fold, Cond and Tensor code generation is not covered.
   - Flat-form and codegen coverage therefore rests on blur, matmul and stdlib only.
   This is not a bug in S0, but the "-b byte-identical" guarantee is weaker than the doc suggests. Suggested fix: record this in the log or Verification section as an accepted gap. Optionally add a small `.imp` under $TMPDIR-style fixtures that reaches cgc with Cond, fold and debug_print.
3. [nit] scripts/snapshot.sh:9: `mkdir -p` reuses an existing directory and does not clear it. A later run into the same `after` dir keeps files for programs or phases that no longer run. Then `diff -r baseline after` cannot report them as missing, which is exactly the regression it should catch. Suggested fix: refuse a non-empty `<dir>`, or delete only `*.<phase>` files the script itself wrote.
4. [nit] scripts/snapshot.sh:17: if the grep over phase.rs stops matching (for example after a reformat), `phases` comes out empty. The script then prints "snapshot: 0 files" and exits 0. diff -r would still catch it against the baseline, but the script should fail with `die` when `phases` is empty or `n` is 0.
5. [nit] TODO.md: the log names the problems that already existed (the mandelbrot `&&` parse error, simple.imp's non-scalar comprehension, the `example` package not in the workspace), but none of them is in TODO.md. CLAUDE.md asks for unrelated problems to be added there. This could be done in S12.

### F1 2026-12-11

Verdict: pass
Tests: scripts/test.sh: 379 unit tests passed, 0 failed. `example` FAILED because the package is not in the workspace. That was already the case before this step, and the result matches target/ast-per-node/test-baseline.txt exactly.

What I checked:
- **Two runs agree.** I ran snapshot.sh twice into empty scratchpad dirs. Each run wrote 180 files (6 programs x 15 phases x 2 modes). The two runs are identical, and both match target/ast-per-node/baseline byte for byte.
- **Non-empty dir is refused.** A third run into an existing, non-empty dir stops with "is not empty" and rc=1.
- **`.dp.` files cover flat-form `DebugPrint`.** From `lower` on they contain `debug_print(arr)` and `debug_print(c)`, and the non-dp files do not. In cgc, the dp run adds the two `printf` lines, so codegen of `DebugPrint` is covered as well.
- **The fixture reaches the last phase.** /home/jordy/Documents/imp-lang/imp_lang/tests/snapshot/codegen.imp exits 0 in all 15 phases in both modes, including cgc, cgrs and show. It uses `Cond` (inside a tensor), `fold(0i32, +, arr)`, a tensor and `debug_print`, as F1 asks.
- **Points (1), (3) and (4) of F1 are in the script.** /home/jordy/Documents/imp-lang/scripts/snapshot.sh has the `--debug-print` mode, the non-empty refusal, and `die` when no phases are found or 0 files are written. The usage comment matches the behaviour, and the scripts/README.md row is accurate.
- **The only logged deviation is not a plan deviation.** The fixture calls `@selVxA` instead of `arr[iv]`, but the Plan gives the fixture only as an example, so no answered question is needed.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/Cargo.toml and Cargo.lock: the working tree comments out all `examples/*` workspace members, and Cargo.lock drops their dependencies. This is not in F1's file list, and the Plan's note covers only the `example` package, which HEAD's workspace does not list either. It looks like a change by the user rather than by this step, so I did not review it as part of F1. Please confirm it is intended.
2. [nit] Coverage note, not a defect: mandelbrot.imp exits non-zero in 28 of its 30 snapshot files, and simple.imp in 6. The fixture closes the codegen gap that the S0 check reported, so this is only worth keeping in mind when reading diffs from later steps.

### S1 2026-12-11

Verdict: pass
Tests: scripts/test.sh gives 379 unit tests passed and 0 failed. The `example` failure is pre-existing and expected (the package is not in the workspace), and the result matches target/ast-per-node/test-baseline.txt exactly. A fresh scripts/snapshot.sh run (180 files) is identical to target/ast-per-node/baseline.

The diff is purely mechanical. Every parse-form type now has the `Parse` prefix (`ParseProgram`, `ParseFundef`, `ParseParam`, `ParseBlock`, `ParseStmt`, `ParseLet`, `ParseExpr`, `ParseExprKind`, `ParseTensor`, `ParseFold`, `ParseFoldFun`, `ParseType`). `Stmt::Assign` became `ParseStmt::Let`. In ast/show.rs, `Printer` became `ParsePrinter`, `show` became `show_parse`, and `mod tests` became `mod parse_tests`. Imports in parse.rs, scp/parser.rs, tp/*.rs and lower.rs were updated. A grep of the touched files finds no parse-form type left without `Parse`, in code or in backticked doc text. No test was deleted or weakened. `rustfmt --check` passes on ast.rs and ast/show.rs.

Findings (most severe first):
1. [nit] doc/design/ast-per-node.md (S1 implementation log): it lists a deviation, the edit to the `//!` header of imp_lang/src/common/prf.rs (a file outside the step's file list), but no answered question matches it. The edit is harmless (one doc line, needed so the header does not name a type that no longer exists). Still, either add a one-line Question/answer, or add `common/prf.rs` to S1's Files in the Plan.
2. [nit] imp_lang/src/ast.rs:158-165, imp_lang/src/ast/show.rs:78-86 and 271, imp_lang/src/lower.rs:211: helper functions and bindings still say "assign" (`validate_assign`, `ParsePrinter::assign`, the test helper `assign`, `Lower::assign`, `ParseStmt::Let(assign)`), while the type is now `ParseLet`. The Plan only renames types, so this is not a violation. Consider renaming them in S3 or S11, when these functions move into node files anyway.
3. [nit] The ast.rs `//!` header ("lowered into the IR"), the prf.rs header ("in the AST … in the IR"), doc/architecture.md:11,63 and doc/glossary.md:57 still use the old `ast::Program`/`ast::Fundef`/IR terms. This is expected: the Plan schedules it for S12. Noting it only so S12's grep also covers `ast::(Program|Fundef)` in doc/, which its current pattern (`\bIR\b|\bir/|crate::ir`) does not catch.

### F2 2026-12-11

Verdict: pass
Tests: `scripts/test.sh` gave 379 passed, 0 failed, and `example` FAILED. That failure was there before: the `example` package is not in the workspace. The output is identical to `target/ast-per-node/test-baseline.txt`. A fresh `scripts/snapshot.sh` into an empty scratch dir gave no `diff -r` against `target/ast-per-node/baseline`.

F2's "Done when" is met. `grep -rn assign` over `imp_lang/src/{ast.rs,ast/show.rs,lower.rs,parse.rs}` now finds only prose: "assignment" in `//!` and `///` docs, the SCP diagnostic text "an assignment starts with `let`", and one test panic message. All of these describe the source construct. Changing the diagnostic would also change user-visible output, so leaving them is right. All planned renames are done: `validate_let`, `ParsePrinter::let_`, `Lower::let_`, the show test helper `let_`, `tuple_let`, and the `assign`→`l` bindings. Nothing outside the four planned files was touched for F2. The log's "Deviations: none" holds.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/lower.rs:211: `fn let_(&mut self, a: ast::ParseLet, ...)` still names its parameter `a`, a leftover from "assign". The other renamed bindings use `l`. Rename it to `l` for consistency; this is optional.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs:272: the test panic message "expected an assignment, got {stmt:?}" is internal, not user-visible. It could say "expected a `let`" to match the new name. Optional.
3. [note, not F2] /home/jordy/Documents/imp-lang/imp_lang/src/common/prf.rs: the uncommitted diff adds about 40 lines of commented-out conversion prfs (`ToBool`…`ToF64`) and section comments. The S1 log says only "one doc comment" changed in this file. This may be the user's own work in progress rather than S1's. If it is not, it is an unplanned change and should be removed before S4 moves the file.

### S2 2026-12-11

Verdict: pass
Tests: `scripts/test.sh` gives 379 passed, 0 failed. The `example` FAILED result was there before: the package is not in the workspace. The output is identical to `target/ast-per-node/test-baseline.txt`. A fresh `scripts/snapshot.sh` into an empty scratch dir (180 files) shows no `diff -r` against `target/ast-per-node/baseline`.

S2 is a purely mechanical change and meets its "Done when":
- Every flat `Expr`/`Stmt` variant with fields is now a tuple variant holding a struct: `Cond<I>`, `Call<I>`, `Array { elems }`, `Tuple { elems }`, `Proj`, `Let<I>`, `DebugPrint`.
- `Prf` and `Const` keep their own types, as Decision 13 says.
- The field names match Decision 13.
- I checked the diff in all 14 listed files. Only patterns, constructors and imports changed.
- Walks still list every field rather than using `..` (the ast-refactor Q10 rule is kept).
- Where a pattern used to be `{ .. }`, it is now `(_)`, which means the same thing.
- No test was deleted or weakened. Tests that only changed how expressions are built still assert the same things.
- No `Expr::Cond {`/`Stmt::Let {`-style flat patterns remain in `imp_lang/src`, `doc/` (outside design history) or `tutorial/`.

Findings (most severe first):
1. [nit] `doc/design/ast-per-node.md` (S2 log): the listed deviation is `ir.rs`, which is not in the step's file list. It re-exports the new structs, but no answered question matches it. The deviation is unavoidable and harmless. To make the record consistent, add `ir.rs` to S2's Files in the Plan, or add a one-line Question.
2. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/ir/program.rs` (`Let` doc): the `///` reads "`let lhs = rhs;`", but the flat form prints as `lhs = rhs;` without `let`. This doc text will become the node file's `//!` source-syntax line in S4/S5, so decide now whether it names the source syntax (fine as is) or the flat-form print.
3. [note, not S2] `/home/jordy/Documents/imp-lang/imp_lang/src/common/prf.rs` still has the unexplained reordering of `NegS`/`NotS`, about 40 lines of commented-out `To*` prfs, and section comments. `cargo fmt --all --check` also flags it (lines 44, 70, 117). The F2 review already raised this. It should be settled (user's own work in progress, or reverted) before S4 moves the file to `node/prf.rs`, or the move diff will mix it in. The fmt diff in `cg/codegen_c.rs:1405-1412` is in test code that S2 did not touch, so it was already there before this step.

### S3 2026-12-11

Verdict: pass
Tests: scripts/test.sh: 379 unit tests passed, 0 failed. `example` FAILED because the package is not in the workspace. This was already failing, is expected per F1, and matches /home/jordy/Documents/imp-lang/target/ast-per-node/test-baseline.txt. A fresh scripts/snapshot.sh run into an empty scratch dir gave 180 files, and `diff -r` against target/ast-per-node/baseline found no differences.

What I checked:
- S3 turns the parse-form variants into structs, as Decision 13 says:
  - `ParseExprKind::Cond(ParseCond { cond, then, els })`
  - `Call(ParseCall { name, args })`
  - `Array(ParseArray { elems })`
  - `Tuple(ParseTuple { elems })`
  - `Proj(ParseProj { tuple, index })`
  - `ParseStmt::DebugPrint(ParseDebugPrint { var, span })`
  `Var(Symbol)` stays inline, as Q16 says. Prf, Tensor, Fold and Const are unchanged, as Decision 13 says.
- Only patterns, constructors, imports and docs change, in /home/jordy/Documents/imp-lang/imp_lang/src/ast.rs, ast/show.rs, parse.rs, scp/parser.rs, tp/analyse_tp.rs and lower.rs. The Proj parenthesisation rule in show.rs is kept. Parse validation, including the tuple arity assert, is unchanged.
- Each new struct has a one-line `///`, and the old Tuple/Proj variant docs moved onto the structs. `cargo fmt --check` is clean.
- `imp_lang/src` has no brace-style or `vec!`-style parse-form variant left.
- The implementation log's "Deviations: none" is accurate for S3.

Findings: none for S3.

For later steps, not findings: /home/jordy/Documents/imp-lang/doc/architecture.md:67 still says `ExprKind::Tuple`/`ExprKind::Proj`. Updating that doc is S12's job.

### S4 2026-12-11

Verdict: pass

Tests: `scripts/test.sh` gives 379 unit tests passed and 0 failed. `example` FAILED, but that was already the case: the package is not in the workspace on purpose, and the result matches `target/ast-per-node/test-baseline.txt` exactly. A fresh `scripts/snapshot.sh` run wrote 180 files, and `diff -r` against `target/ast-per-node/baseline` shows no difference. The number of `#[test]` functions is still 244, the same as HEAD, so no test was lost.

What I checked: the moved files (`clone`, `inv`, `rebuild`, `vars`, `visit`, `visit_mut`, `validate`, the flat half of `show`), `common/constval.rs` and the struct types now in `ast/node/*.rs`. I diffed each against its HEAD source. The only differences are the S2/S3 pattern changes and new imports. `Repr for ParseProgram` and its `validate_*` helpers were moved to `ast/validate.rs` unchanged. `src/ir/` is gone, its TODO went with `ir/program.rs`, and nothing in the tree still names `crate::ir`, `constval` or `common::prf`. The `ast.rs` header matches the Plan text.

Findings (most severe first):
1. [docs] Some changes in the working tree are not logged under any step, S4 or earlier:
   - `/home/jordy/Documents/imp-lang/imp_lang/src/ast/node/prf.rs` changed in more than its header. `NegS` and `NotS` moved to a new position, and a block of commented-out `To*` conversion variants plus section comments was added. The S1 log mentions only one doc comment in `prf.rs`.
   - `/home/jordy/Documents/imp-lang/imp_lang/src/common/ty.rs` has a new TODO (rename usize to idx).
   - `/home/jordy/Documents/imp-lang/doc/fold.md` has a new lambda TODO.
   - `/home/jordy/Documents/imp-lang/imp_lang/src/cg/codegen_c.rs` had its two long fold-test lines reformatted by rustfmt.
   These look like the user's own edits. They do not change behaviour: the snapshot is identical, and `Prf` derives only Clone, Debug, PartialEq and Eq. But someone should confirm they are intended and keep them out of this step's review. One consequence: `codegen_c.rs` now passes rustfmt, so the TODO.md entry added in S2 (`codegen_c.rs` "is not rustfmt-clean ... keep those lines as they are") is out of date and should be removed.
2. [docs] `/home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs:37` contradicts itself. It opens with "The parse form has no validator:" and then describes the check that `Repr for ParseProgram` runs. Suggested wording: "The parse form has only one check: `impl Repr for ParseProgram` checks that ...". Line 1 still calls the file "The IR validator" and does not mention the parse form. The term "IR" is left for S12, but this paragraph is new in S4.
3. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/ast/node.rs:30` re-exports `FundefMut` with `#[allow(unused_imports)]` only so that the show tests can name it. It would be cleaner as `#[cfg(test)] pub use fundef::FundefMut;`, or kept public with no allow once a phase names it. As written, the allow will hide the re-export if it ever really becomes unused.
4. [nit] process: the four S4 deviations in the implementation log have no answered Questions. They are all minor (the interim `node.rs` header, the `FundefMut` re-export, header merges, `ParseType`/`BaseSignature` placement), and (4) follows Decision 11. Still, the workflow asks for each deviation to have a question, or for the log to stop calling them deviations.
5. [nit] The "Done when" criterion "`git diff -M --stat` shows the moves" cannot hold while the new files are untracked, as the log itself says. I checked the moves with a file-by-file diff against HEAD instead, and the content was preserved.

I found no problems with the design itself in this step.

### F3 2026-12-11

Verdict: pass
Tests: `scripts/test.sh` gives 379 passed, 0 failed. `example` FAILED, which was already the case (the package is not in the workspace). The output is identical to `target/ast-per-node/test-baseline.txt`. A fresh `scripts/snapshot.sh` run wrote 180 files, and `diff -r` against the baseline shows no difference. `cargo build` and `cargo test --no-run` give 0 warnings. Clippy reports 5 capitalized-acronym warnings (AKD, AKS, AKV, AUD, AUDGN). They were there before this step.

F3 meets its "Done when":
- S4 finding 2: `/home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs:37-39` now says the parse form has only one check, `impl Repr for ParseProgram`, and describes it correctly: tuple arity and the tuple return type (Q76), with a plain panic message rather than a named rule. This matches the code at lines 308-370.
- S4 finding 3: in `/home/jordy/Documents/imp-lang/imp_lang/src/ast/node.rs:29-30` the `FundefMut` re-export is now `#[cfg(test)]` and the `allow` is gone. The only user is `ast/show.rs:350` in the tests. The comment about `each_fundef_mut` is accurate.
- S4 finding 4: the S4 log entry marks all four deviations as accepted (user, 2026-12-11).
- Only the two planned files changed. The log lists no deviations, which is correct.

Findings (all nits):
1. [nit] doc/design/ast-per-node.md, S4 log, deviation (2): the text still says `FundefMut` is re-exported "with `#[allow(unused_imports)]`". It is tagged "(2) revised by F3", but the sentence now describes code that no longer exists. Suggested fix: append "; since F3: `#[cfg(test)]`, no allow."
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs:309: the `///` on `Repr for ParseProgram::validate` still says "Every `Tuple`" where the type is now `ParseTuple`. It sits next to the paragraph F3 rewrote. It can be fixed here, or in S11 when the method moves.
3. [note] validate.rs line 1 ("The IR validator") is left for S12. The log says so, and S12's grep covers it.

### S5 2026-12-11

Verdict: pass

Tests: scripts/test.sh reports 381 unit tests passed and 0 failed. That is the baseline's 379 plus 2 new tests in `ast/visit.rs`. The `example` package FAILED, which is pre-existing: it is out of the workspace on purpose, as F1 notes. The build has no warnings. I compared a fresh snapshot with target/ast-per-node/baseline. Every file present in both is identical. The program set differs because the user deleted `examples/blur/` and added `examples/stencil/`; S5 did neither. The blur baseline and the new stencil snapshot differ only in the `#include "IMPblur.h"` / `"IMPstencil.h"` line of `.cgc` and `.dp.cgc`, so behaviour is unchanged.

S5 meets its "Done when" criteria:
- `grep 'fn walk_'` finds only the five `VisitMut` walks in `ast/visit_mut.rs`, which S6 removes.
- The `Recorder` tests match HEAD, apart from S2's pattern edits.
- `Visit` has one hook per node, 14 in all, and each default calls `Node::<I>::walk` (Decision 10).
- Every flat node file has a `Node<I>` impl whose `///` states its walk order. The orders match the Q85 summary that `visit.rs` keeps.
- The new tests `every_hook_is_reached` and `hooks_nest_stmt_let_expr_node` show that the hooks are reached and nest as Stmt → Let → Expr → node. They would catch a hook that is never called.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/ast-per-node.md, S5 log: none of the three deviations has an answered question. The most notable is (1): an unplanned file, `cg/codegen_c.rs` (`Reached`), changed. The change itself is necessary and minimal: two walk calls plus imports. Suggested fix: add a one-line answered question, or note that the user accepted the deviations, as was done for S4 in F3.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/visit.rs:5: the `//!` header line is 141 characters long. The edit appended a sentence without rewrapping. Line 17 (`use ...`, 111 characters) and /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/expr.rs:4 (110 characters) are also longer than the 100-character width the rest of the docs use. Suggested fix: rewrap the comment. rustfmt (`max_width = 120`) accepts the `use` lines.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/visit.rs:14 and /home/jordy/Documents/imp-lang/doc/architecture.md:117: both are stale. The visit.rs header still says "IR body", and architecture.md still says "Default methods call free `walk_*` functions". S12 is planned to update both, so this is only a reminder.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/prf.rs:263: `Prf`'s walk goes through `operands()` rather than destructuring. That is an exception to the "Walks destructure every node without `..`" claim in the `visit.rs` header. This predates S5 and is safe, because `operands()` is an exhaustive match, but the header could name the exception.

Not findings:
- The Validator's `visit_expr` still holds the callee match. Moving it is S9's job.
- `Reached` and `HasPrint` still match inside `visit_expr`/`visit_stmt` instead of using the new per-node hooks. Decision 12 puts that move out of scope (TODO in S12).

After review (2026-12-11, user agreed): S5 deviations accepted; `visit.rs` header rewrapped and
the `Prf` walk exception named (findings 2, 4). Both baselines retaken after S5: the user
replaced `examples/blur` with `examples/stencil`; all files shared with the old baseline were
identical. The test baseline is now 381 passed.

### S6 2026-12-11

Verdict: pass

Tests: `scripts/test.sh` gives 383 unit tests passed and 0 failed. The baseline had 381; S6 adds 2 tests in `visit_mut.rs`. The `example` package fails with "not found in workspace". That failure is in the baseline and expected (out of the workspace on purpose). There are no warnings. A fresh `scripts/snapshot.sh` matches `target/ast-per-node/baseline` with an empty `diff -r`.

Review summary:
- Every node's `walk_mut` does the same as the removed free `walk_*_mut` functions in HEAD `ir/visit_mut.rs`. The order is the same, uses are passed by `&mut`, defs by value, and `Block::walk_mut` still moves the statements out, calls `rewrite_stmt`, then uses `ret`.
- `Stmt::walk_mut` and `Expr::walk_mut` dispatch through the new per-node hooks. Every hook's default is the fully qualified `Node::<I>::walk_mut` (Decision 10). Each node file's `walk_mut` has a `///` stating its order.
- The callers in `constant_fold.rs`, `dead_code_removal.rs` and `type_infer.rs` changed only in patterns, imports and walk calls. Grepping `src/` for free `walk_*` functions finds none.
- The old `visit_mut.rs` tests are kept with only pattern edits. The two new tests (every hook is reached, and the stmt → let → expr → node nesting) would fail if a dispatch arm or a hook default were wrong.

Findings:
1. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/opt/constant_fold.rs:101-103`: the diff adds two comment lines to `fold_prf`, "TODO: other types and primtives." and "TODO: Provide user with a human-readable error for, e.g., zero-division". They are not part of S6 or any step, the S6 log does not mention them, and "primtives" is a typo. If the user wrote them, ignore this. Otherwise they belong in TODO.md rather than in this refactor's diff.
2. [docs] `/home/jordy/Documents/imp-lang/doc/design/ast-per-node.md`, S6 log: deviation (1) rewrote the `visit_mut.rs` header and has no answered question or acceptance note. The edit is harmless and needed, since the old header pointed at the deleted `ir/visit.rs`. The S6 log also lists `ast.rs` as changed (a re-export), which the step's file list does not name. The S5 deviations were marked accepted (user, 2026-12-11); mark these two the same way.
3. [test, minor] `/home/jordy/Documents/imp-lang/imp_lang/src/ast/visit_mut.rs`, the `hooks!` macro test: `ALL_HOOKS` is built from the macro's own list. A new hook left out of the macro is never checked, and nothing compiles against it. This is the same accepted gap as Q5, so no change is needed now; noting it for S12/S13.

Nothing else is wrong.

### S7 2026-12-11

Verdict: pass
Tests: scripts/test.sh reports 384 unit tests passed and 0 failed. The baseline had 381; the extra tests come from S5 to S7, including the new `blocks_are_the_directly_nested_ones`. The `example` failure ("package not found in workspace") is pre-existing and expected, since that package is kept out of the workspace on purpose. I took a fresh snapshot into /tmp/claude-1000/s/895447503951/scratchpad/snap7: 180 files, and `diff -r` against target/ast-per-node/baseline is empty. `cargo build` gives 0 warnings.

Checked against the S7 "Done when" criteria and Decisions 3 and 9:
- /home/jordy/Documents/imp-lang/imp_lang/src/ast/clone.rs names no `Expr` variant outside tests. `defs_in_block` recurses through `rhs.blocks()`. The old `defs_in_expr`/`defs_in_tensor` and the `CloneFresh::block/stmt/expr/tensor` methods are gone. `CloneFresh` is `pub(crate)` with private fields, and its API is exactly `def`, `use_` and `uses`.
- Copy order matches the HEAD version of `ir/clone.rs`. `Let` copies rhs before the lhs def. `Tensor` copies lb, ub, the iv def, then body; Rust evaluates struct fields in source order, so this holds. `Cond` copies cond, then, els. `Fold` copies neutral, the bound FoldFun args, then arr. `Block` copies stmts, then ret. So fresh `VarId`s are numbered as before, which the identical snapshot confirms.
- `blocks()` follows Decision 3: `Cond` returns [then, els] and `Tensor` returns [body]. `Stmt` and `Let` forward to the rhs. `Block`, `DebugPrint`, `Fold` and the leaf nodes return an empty vec. `Expr` and `Stmt` dispatch with one hand-written arm per variant (Q10).
- No clone test was deleted or weakened; only imports and patterns changed. The new `blocks` test checks the per-statement counts and, through `ptr::eq`, that `Cond`'s blocks come back in order. If `Cond` or `Tensor` stopped reporting their blocks, `defs_finds_lets_in_cond_branches_and_comprehension_bodies` would fail.
- The headers of clone.rs and node.rs match the code. The node.rs header is marked as transitional ("so far walks, fresh clone and nested blocks"), which is fine until S8 to S10.
- The implementation log lists no deviations, which matches the diff. No files outside the planned ones were touched for S7.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/clone.rs:39-45: `defs_in_block` still matches on the `Stmt` variants. This is allowed, because the plan only forbids naming `Expr` variants and the match needs `lhs`. The cost is that a future `Stmt` node holding a block would need an edit here. No change needed now.

After review (2026-12-11): test baseline reset to 384 passed.

### S8 2026-12-11

Verdict: pass
Tests: scripts/test.sh: 386 unit tests passed, 0 failed (baseline 384, plus the 2 new show tests). `example` FAILED; that is pre-existing and expected, because the package is outside the workspace. Snapshot: 180 files. Only the 28 `examples__stencil__src__stencil.imp.*` files differ from target/ast-per-node/baseline. The cause is the source file: /home/jordy/Documents/imp-lang/examples/stencil/src/stencil.imp was modified at 15:15, after the baseline was taken at 15:04, and it now has a `sel` fundef. The parse-form `.scp`/`.atp` outputs differ as well, and S8 does not touch those. The log records this correctly. Build has 0 warnings.

Findings: nothing that blocks the step. All "Done when" criteria are met:
- `Printer` keeps only the Decision 9 API (write, indent, nested, var, typed_var, vars, value_type, callee, close_block). Its old fundef/stmt/block/expr/tensor methods are gone.
- `Block::show` prints the inside of the braces and gives the same output as the old `Printer::block`. `Fundef::show` prints its own body (Decision 7).
- `constant()` and its test moved to node/constant.rs.
- Every show test passes unchanged. The two new tests cover the empty fundef body and indentation of nested blocks.
- The `///` docs on each `show` match the code, and the log lists no deviations, which matches what I found.

Nits (no action needed in S8):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/show.rs:3 The header still says "prints an IR program". S12 already plans to fix these terms.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/show.rs:243 The flat-form `mod tests` sits between the flat printer and the parse printer, so `show_parse` starts after a test module. This comes from the S4 layout, not S8. Moving the test module to the end, next to `parse_tests`, would read better; S11 is a natural place to do it.
3. [test] No test has a Tensor whose body has statements nested inside a Cond, which would check the indentation of the `| iv < ub }` line at depth 2 or more. The snapshot programs cover it indirectly. Adding one to `show_nested_blocks_indent_per_level` is optional.

After review (2026-12-11, user committed S0-S8 as 2395f47): snapshot baseline retaken with the
pre-refactor compiler (`e1970b0`, built from `git archive` in the scratchpad) on the current
sources, including the edited `examples/stencil`. The current compiler gives an identical
snapshot (180 files), so S1-S8 keep `-b` output byte-identical on every program.

### S9 2026-12-11

Verdict: pass
Tests: scripts/test.sh gives 388 passed, 0 failed (the baseline had 384; earlier steps added 2 tests and S9 adds 2). The `example` failure is pre-existing and expected, because that package is not in the workspace. A fresh snapshot (/tmp/claude-1000/s/895447503951/scratchpad/snap) matches target/ast-per-node/baseline exactly. The build has 0 warnings.

All "Done when" criteria for S9 are met:
- The validate tests pass, including the two new `should_panic` tests: a bad callee in a `Cond` branch and a bad callee in a `Tensor` body. Both check the exact `callee exists` message.
- Outside tests, /home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs names no flat `Expr` variant. Line 295 only mentions `Expr::validate` in a doc comment.
- `Validator::visit_tensor` only opens a scope, walks and closes it. It does not call `validate`.
- Decision 4 is followed. `visit_block`, `visit_stmt` and `visit_expr` each call `validate` and then `walk`. `Validator::fundef` calls `body.validate` before `body.walk`. Each node is reached through one hook only, so its checks run once.
- Decision 9 is followed. `fail` and `check_call` are `pub(crate)`, and the fields stay private.
- `Call::validate` and `Fold::validate` behave as the old `visit_expr` match did: same callee and same argument count, with a fold's placeholders counted as arguments. Every other node has an empty body with a `///` saying so (Q13).
- `Expr` and `Stmt` have one dispatch arm per variant.
- No files outside the plan were changed. The log says "Deviations: none", and I found no deviation that would need an answered question.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/validate.rs:174: the panic text still says "IR validator", and main.rs:116 tests for that exact string. S12 is about wording only, but renaming this string changes what the user sees on stderr. S12 should decide on purpose whether to keep it.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node.rs:2: the header line is far longer than the others. rustfmt does not wrap comments, so it will stay that way unless someone rewraps it. It is temporary text anyway, since it mentions "later steps of ast-per-node". Rewrap it when S10/S11 finish the header.

### S10 2026-12-11

Verdict: pass
Tests: scripts/test.sh: unit tests 391 passed, 0 failed (384 in the baseline, plus the S9 tests and 3 new ones in rebuild.rs). `example` FAILED, which was already failing and is expected (it is not in the workspace). The snapshot of 180 files is byte-identical to target/ast-per-node/baseline. The build has 0 warnings.

Step S10 is faithful. All 16 hooks are there, and each default calls its node's rebuild by its full trait path (Decision 10). The free `rebuild_*` functions are gone, and `rebuild_tensor` now takes `site` (Decision 5). `Program` and `Fundef` implement `RebuildNode` (Decision 6). Each node's `///` doc matches its code. The traversal order is unchanged: fundefs in order, then vars, annotations and body, then statements in order, and each `Let`'s lhs is the site for its rhs. Nothing outside the step changed. `tc/resolve_dispatch.rs` needed no edit because it only overrides the three slot methods. The new tests would catch a broken dispatch: `every_hook_is_reached` checks that every hook runs, and `tensor_hook_gets_the_site_of_its_let` checks the exact sequence of hooks and sites.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/ast-per-node.md, Plan S10 "Done when": it still says sites `[8, 10, 7]`. The test asserted `[8, 10, 8]` in HEAD too (`git show HEAD:imp_lang/src/ast/rebuild.rs`, line 259), because fold-array changed the sample. The implementation log reports this deviation, but no answered question or Plan edit backs it. Fix: correct the Plan text to `[8, 10, 8]`, citing fold-array.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/rebuild.rs:11-12: the header says "Nodes destructure every field without `..` (Q10)". But `Array`, `Tuple`, `Proj`, `Const`, `Prf<VarId>` and `DebugPrint` rebuild by returning `self`, as the Design's `proj.rs` sketch does. This is harmless: a field that depends on the invariant would force the node to become generic, which is a compile error. Fix: say that nodes which do not depend on the invariant rebuild to themselves.
3. [test, nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/rebuild.rs:204: `ALL_HOOKS` comes from the same macro list as the overrides. So if someone adds a hook to `Rebuild` but not to the macro, the test still passes. This is acceptable under Q5's accepted gap. One line in the test's doc comment would make the limit visible.

After review (2026-12-11, user agreed): Plan S10 sites corrected to `[8, 10, 8]`; `rebuild.rs`
header names the nodes that rebuild to themselves, and the hook test's doc names the Q5 gap.

### S11 2026-12-11

Verdict: pass

Tests: `scripts/test.sh` gives 392 unit tests passed, 0 failed. The baseline had 384; the new tests come from S9 to S11, and S11 adds 1. The `example` failure is pre-existing and expected, since that package is not in the workspace. A fresh `scripts/snapshot.sh` run wrote 180 files, and `diff -r` against `target/ast-per-node/baseline` is empty. `cargo build` gives 0 warnings.

I checked the step against the plan:
- **`ParsePrinter` API:** it matches Decision 9 exactly (`write`, `indent`, `nested`, `exprs`, `operand`, `value_type`, `close_block`, all `pub(crate)`).
- **Node impls:** every parse node implements `ParseNode`, with `validate` required (Q13). `ParseFundef` and `ParseProgram` use inherent methods instead (Decision 6), and `ParseFundef::show` prints its body itself (Decision 7).
- **Behaviour against HEAD:** print and check order are unchanged. The tuple arity check is still asserted before the elements are recursed into, and the order is still ret type, then prelude, then body. `Repr for ParseProgram` only calls into the node files.
- **Done-when:** outside tests, `show.rs` and `validate.rs` name no parse-form variant. The parse show tests are unchanged except for the call syntax.
- **New test:** `validate_one_element_tuple_in_a_tensor_body` would fail if `ParseTensor`/`ParseBlock` stopped recursing.

Findings (most severe first):
1. [docs] `doc/design/ast-per-node.md` (S11 log entry): the log lists three deviations, but none has a matching answered question in Questions, and none is marked accepted the way F3 did for S4. The deviations are:
   - `ParseExpr::is_bare_operand` in `node/expr.rs`.
   - Fully qualified `Const` calls in both dispatches, which also touch the flat `Expr::Const` arms.
   - Removal of the `constant` re-export.

   All three are reasonable. Deviation 1 is in fact needed to meet the Done-when. Fix: record them as answered questions, or mark them accepted.
2. [nit] `imp_lang/src/ast/node/expr.rs:37-40`: the `///` on `is_bare_operand` breaks lines oddly ("... (also of a / primitive or `fold`) or a / tuple."). Rewrap it.
3. [nit] `imp_lang/src/ast/validate.rs:317-319`: `Repr::validate` calls `ParseProgram::validate(self)`, which only works because inherent methods win over trait methods. If the inherent method is ever renamed or removed, this becomes self-recursion; rustc does warn about that. An explicit name such as `check()` would make this robust. It is optional.

After review (2026-12-11, user agreed): S11 deviations accepted; `is_bare_operand` doc rewrapped;
the inherent `ParseProgram::validate` renamed to `check`, so `Repr::validate` calls `self.check()`
(finding 3).

### S12 2026-12-14

Verdict: pass (two small doc fixes and one process gap, listed below)
Tests: scripts/test.sh: unit tests 392 passed, 0 failed. The baseline had 384; the extra tests came from S5 to S7. `example` FAILED with "package(s) `example` not found in workspace". This failure is pre-existing and also in target/ast-per-node/test-baseline.txt.

Note on scope: the working tree is clean. S12 has no separate diff: it is part of commit 340ac57 ("prepare module restructuring") together with S10 and S11. I reviewed only the S12 parts of that commit: the docs, `.claude/`, the `//!` headers and `///` docs, phase.rs, the validator panic text and main.rs.

The step's "Done when" grep is met. Outside doc/design/ it finds only intended uses: "LLVM IR" in CLAUDE.md, "Formerly called the IR" in the glossary, and `ast::Program` meaning the flat form in lower.rs:10 and common/index_vec.rs:38,43.

What I checked and found correct:
- CLAUDE.md Layout, and the glossary entries AST, parse form, flat form and node.
- The architecture.md pipeline, table, Layout, parse-form and flat-form sketches. The types and fields match ast/node/*.rs: ParseLet.ty is `Option<ParseType>`, ParseExprKind has Tuple and Proj, and each_fundef_mut is in node/fundef.rs.
- conventions.md Traversals, and the phase headers changed from `IR<X>` to `Program<X>`.
- The "AST validator" panic text in ast/validate.rs:172, and the main.rs:116 test that matches it.
- The TODO.md Decision 12 entry. Its claims match the code: `Reached::visit_expr`, `HasPrint::visit_stmt`, and the type_infer `visit_stmt_mut` exist, and constant_fold's `visit_expr_mut` stays.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/TODO.md:51 still names "`ir/vars.rs:144`". That path no longer exists, and TODO.md is one of S12's files. The step's grep pattern `\bir/` only scans imp_lang/src, doc, CLAUDE.md and .claude, so it missed this. Fix: change it to `ast/vars.rs:144`. Line 144 still has the `BaseType`/`Type` test import.
2. [docs] /home/jordy/Documents/imp-lang/doc/architecture.md:182-191, the "Adding an `Expr` node" checklist (copied from the ast.rs header):
   - It never says to add the variant to `Expr` and `ParseExprKind`. The "each missing arm is a compile error" in item 2 only holds after that.
   - Items 1-3 cover only the flat form's hooks. They do not mention the parse-form dispatch arms in node/expr.rs (`ParseNode` show/validate).
   - Fix: add item 0, "a variant in `Expr` and `ParseExprKind`", and say that the arms in item 2 are for both forms.
3. [docs] /home/jordy/Documents/imp-lang/doc/architecture.md:194, "Adding a representation", was not updated for this design:
   - It still reads as if a new representation is a separate module with its own walks.
   - Q12/Q19 say a future codegen form becomes a third form in the node files, with a node trait of its own.
   - Fix: one sentence saying "a new form goes into the existing node files (placement rule), with its own node trait".
4. [process] doc/design/ast-per-node.md, Implementation log S12: two deviations have no answered question and are not marked accepted, unlike the S5 deviations ("accepted, user, 2026-12-11"):
   - (1) extra files `.claude/skills/design/SKILL.md` and `doc/design/_template.md`;
   - (2) rewrapped comment lines.
   Both are harmless and in the step's spirit, but they should be recorded as accepted.
5. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/phase.rs:35: `SHOW` is documented as "Print AST structure". This is still accurate under the new meaning of "AST", so no change is needed. Noted only because I checked it.

Pre-existing, not caused by S12: CLAUDE.md refers to `tutorial/`, but that directory does not exist.

After review (2026-12-14, user agreed): S12 deviations accepted; findings 1-3 fixed by hand
(TODO.md path, the architecture.md node checklist and "Adding a form", and the matching
`ast.rs` header lines); the missing `tutorial/` directory added to TODO.md.

### S13 2026-12-14

Verdict: pass
Tests: scripts/test.sh gives 392 unit tests passed and 0 failed. `example` FAILED with "package(s) `example` not found in workspace". That failure is pre-existing: the package is out of the workspace on purpose, and the failure is also in the test baseline.

Done when: met.
- Snapshot: I ran `scripts/snapshot.sh` into a scratch dir. All 180 files of target/ast-per-node/baseline are identical. The 30 extra files are all `examples/conway`, which commit 76e869a added after the baseline was taken.
- Dummy-variant experiment: I ran it again in a scratch copy of the repo (`/tmp/claude-1000/s/895447503951/scratchpad/rep`), not in the working tree.
  - (a) With only `Expr::Dummy`, I got the same 9 E0004 errors the log lists: 7 in node/expr.rs (lines 104, 119, 133, 151, 169, 184, 203), plus cg/codegen_c.rs:417 and tc/rules.rs:156.
  - (b) After adding the arms, the E0599 errors for the missing hooks and the missing `Node` methods match the log.

Findings (most severe first):
1. [test] doc/design/ast-per-node.md, S13 log: the experiment added only the flat variant `Expr::Dummy`. The checklist that S12 just fixed (architecture.md:184, ast.rs header) says to add the variant to `ParseExprKind` as well, and that path was not tested.
   - I added `ParseExprKind::Dummy` too. It gives E0004 at node/expr.rs:57 and :73 (the `ParseNode` show/validate dispatch) and at lower.rs:249.
   - So the design holds: LOWER is a phase with an exhaustive match. But the log does not show it.
   - Fix: add one sentence on the parse form to the S13 log, and none to the code.
2. [design] The acceptance criterion says the errors "point at the missing trait impls". In practice no error names a trait.
   - A missing `impl Node<I>` or `ParseNode` shows up only as E0599 "no method `show`/`validate`/... found for `&Dummy`".
   - A missing `RebuildExprNode` impl is not reported at all until `rebuild_dummy` exists.
   - The errors still land in the right file, so this is acceptable. A newcomer has to infer which trait is missing, though. architecture.md's "Adding an `Expr` node" could say that the E0599 "no method" errors mean the `Node`/`ParseNode` impl is missing.
3. [design] The log says "Phases with a `_` arm compile unchanged". That is the intended limit of Q10, but it means a new node falls through `_` arms without any error. I did not list those arms: the guard hook blocked my grep, apparently a false positive on the pattern. If you want this covered, a TODO entry or a line in the architecture.md checklist ("check `_` arms in TI/CF/DCR") would make it explicit.
4. [nit] Cargo.lock is modified in the working tree (a `conway` package entry was added). S13 says "Files: none kept". This is a side effect of any build since 76e869a added `examples/conway` to the workspace without updating Cargo.lock, so it is harmless. The user should know it is in the diff and is not part of the S12 hand fixes.

The other working-tree changes (TODO.md, doc/architecture.md, imp_lang/src/ast.rs, and the S12 check report / "After review" note) are the S12 hand fixes the log records. They are consistent with the S12 findings, and I did not review them further.

Implementation log: it lists no deviations. Stage (b) adds to the plan, so it is not a deviation, and none needs a question.
