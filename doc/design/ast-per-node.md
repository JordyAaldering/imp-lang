# ast-per-node

**Stage:** refine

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

## Implementation log

## Check report
