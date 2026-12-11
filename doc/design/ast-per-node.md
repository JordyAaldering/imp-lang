# ast-per-node

**Stage:** implement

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
- [ ] S1: Parse-form renames in place: `Program`→`ParseProgram`, `Fundef`, `Param`, `Block`,
  `Stmt`, `Expr`, `ExprKind`, `Tensor`, `Fold`, `FoldFun` likewise, `Assign`→`ParseLet`,
  `Stmt::Assign`→`ParseStmt::Let`, `Type`→`ParseType`, and in `ast/show.rs` `Printer`→`ParsePrinter`,
  `show`→`show_parse`, `mod tests`→`mod parse_tests` (Plan review finding 1). Files: `ast.rs`, `ast/show.rs`, `scp.rs`,
  `scp/parser.rs`, `tp/*.rs`, `lower.rs`. Done when: no parse-form type is named without `Parse`,
  and tests and snapshot match.
- [ ] S2: Flat-form variant structs (Decision 13): `Expr::Cond(Cond)`, `Call`, `Array`, `Tuple`,
  `Proj`, `Stmt::Let(Let)`, `Stmt::DebugPrint(DebugPrint)`. Files: `ir/program.rs`, `ir/*.rs`,
  `lower.rs`, `tc/*.rs`, `opt/*.rs`, `cg/codegen_c.rs`. Done when: every flat `Expr`/`Stmt`
  variant is a tuple variant holding a struct, and tests and snapshot match.
- [ ] S3: Parse-form variant structs: `ParseExprKind::Cond(ParseCond)`, `Call`, `Array`,
  `Tuple`, `Proj`, `ParseStmt::DebugPrint(ParseDebugPrint)`. `Var(Symbol)` stays inline (Q16).
  Files: `ast.rs`, `ast/show.rs`, `scp*.rs`, `tp/*.rs`, `lower.rs`. Done when: as S2, for the
  parse form.
- [ ] S4: Move to the final layout, without changing any logic. `ir/*` → `ast/*`, both forms' types →
  `ast/node/<node>.rs` (types and derives only), `common/prf.rs` → `node/prf.rs`,
  `common/constval.rs` → `node/constant.rs`, `ir/fundef_mut.rs` → `node/fundef.rs`,
  `ir/show.rs` + `ast/show.rs` → `ast/show.rs` (side by side; S1 removed the name clashes, and
  `sample()` is now at `ast::show::tests::sample`), `ast.rs`'s `Repr`/validation → `ast/validate.rs`.
  Delete `ir.rs` and the TODO in `ir/program.rs`. Rewrite imports to `crate::ast::…`. `ast.rs`
  gets the new header and `node.rs` the mod declarations and re-exports (the traits come later).
  Files: all of `ast/`, `ir/`, `common/`, and imports in every phase. Done when: `src/ir/` is
  gone, the only non-import changes are visibility (`pub(crate)`), `git diff -M --stat` shows the
  moves, and tests and snapshot match. A large diff, but mechanical.
- [ ] S5: `Node<I>` with `walk`, a `Visit` hook for every node (Q9), and the free `walk_*`
  functions removed (Q8). Walk docs per node (Q5); `visit.rs` keeps the Q85 summary. Files:
  `ast/node.rs`, `ast/visit.rs` (with its `Recorder` test), `ast/node/*.rs`, `ast/validate.rs`,
  `ast/clone.rs` (the `Fields` test impl), `opt/dead_code_removal.rs`. Done when: `grep 'fn walk_'`
  finds no free `Visit` walk, `Recorder` tests pass unchanged, and snapshot matches.
- [ ] S6: `walk_mut` and a `VisitMut` hook for every node. `rewrite_stmt` stays in
  `visit_mut.rs`, called by `Block::walk_mut`. Files: `ast/node.rs`, `ast/visit_mut.rs`,
  `ast/node/*.rs`, `opt/constant_fold.rs`, `opt/dead_code_removal.rs`, `tc/type_infer.rs`
  (`walk_stmt_mut`, `walk_tensor_mut`). Done when: as S5 for `VisitMut`, and `src/` has no free
  `walk_*` function left.
- [ ] S7: `clone_fresh` and `blocks` (Decision 3). `CloneFresh` gets its API (Decision 9), and its
  `block`/`stmt`/`expr`/`tensor` methods go. `defs` recurses through `rhs.blocks()` without
  naming an `Expr` variant (Q18). Files: `ast/node.rs`, `ast/clone.rs`, `ast/node/*.rs`. Done when:
  `clone.rs` names no `Expr` variant outside tests, and the clone tests pass.
- [ ] S8: Flat `show`. Add the `Printer` API, `Block::show` (the inside of `{ .. }`),
  `Fundef::show` (Decision 7), and `show()` in `show.rs` building one `Printer` per fundef.
  `constant()` moves to `node/constant.rs`. Files: `ast/node.rs`, `ast/show.rs`,
  `ast/node/*.rs`. Done when: `Printer` has no per-node method, and the show tests and snapshot
  match.
- [ ] S9: Flat `validate` (Decision 4). Add the `Validator` API, move the callee checks into
  `Call::validate` and `Fold::validate`, and make the other nodes' `validate` empty with a
  `///` saying so (Q13). Add a test: a bad callee inside a `Cond` branch and inside a `Tensor`
  body each fails the validator with the `callee exists` rule. Files: `ast/node.rs`,
  `ast/validate.rs`, `ast/node/*.rs`. Done when: the validate tests pass, `validate.rs` names no
  `Expr` variant outside tests, and `Validator::visit_tensor` only scopes and walks (no
  `validate`).
- [ ] S10: `RebuildNode`/`RebuildExprNode`, a `Rebuild` hook for every node (Q14), `Program`
  and `Fundef` impls (Decision 6), and the free `rebuild_*` functions removed. Files:
  `ast/node.rs`, `ast/rebuild.rs`, `ast/node/*.rs`, `tc/resolve_dispatch.rs`. Done when: the
  rebuild tests pass (sites `[8, 10, 7]`, vars in order), and snapshot matches.
- [ ] S11: `ParseNode` (`show`, `validate`). Add the `ParsePrinter` API, `ParseFundef::show`
  and `ParseFundef::validate` (tuple return type), and `ParseTuple::validate` (arity).
  `Repr for ParseProgram` goes in `validate.rs` and only calls into `ParseProgram`. Files:
  `ast/node.rs`, `ast/show.rs`, `ast/validate.rs`, `ast/node/*.rs`. Done when: `show.rs` and
  `validate.rs` name no parse-form variant outside tests, and the parse show tests and snapshot
  match.
- [ ] S12: Docs. Update `CLAUDE.md` Layout, `doc/glossary.md` (AST, parse form, flat form,
  node), `doc/architecture.md` (pipeline table, Traversals, the adding-a-node checklist from
  the `ast.rs` header), `doc/conventions.md` (Traversals: `ast/`, hooks, `n.walk(self)`), the
  phase headers and `phase.rs` docs (terms only), `scripts/README.md` if needed, TODO.md
  (Decision 12), and the "IR" wording in `.claude/agents/checker.md`,
  `.claude/skills/refine/SKILL.md` and `.claude/skills/quick/SKILL.md`. Done when:
  `grep -rn '\bIR\b\|\bir/\|crate::ir' imp_lang/src doc CLAUDE.md .claude` finds only intended
  uses.
- [ ] S13: Acceptance, verification only, nothing kept: the dummy-variant experiment from the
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
