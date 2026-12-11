# Per-node files: one AST module, one file per node

## Context

Today the code is grouped by concern. Parse-time nodes are in `ast.rs`, IR nodes in
`ir/program.rs` (the user left a TODO there asking for this change), all walks in
`ir/visit.rs`, all printing in `ir/show.rs`, and so on. Adding a node is the most common change,
and it touches about 9 infrastructure files: `Proj` appears in 13 files. The goal is to group by
node, so that a new node is one file plus the phases that treat it differently.

Decided in this conversation:
- **"AST" means all node types**, at every stage. The parse-time/IR naming in the glossary is
  dropped. The glossary is direction, not truth, and is updated as part of this refactor.
- **Both versions of a node live in one file.** The node form used after `LOWER` (used most)
  keeps the plain name (`Expr<I>`, `Proj`), and the parse-time form gets a `Parse` prefix
  (`ParseExpr`, `ParseProj`). The two forms stay distinct types (nested `Symbol` operands vs flat
  `VarId` operands), so the type-level flatness guarantee (Q1, Q2) is kept. Only the module
  split goes.
- **Every `Expr` variant with its own fields becomes a struct** (`Expr::Proj(Proj { .. })`).
- **`ir/` disappears.** `src/ast/` holds the logic that spans every node (traits, invariants,
  traversal state), and `src/ast/node/` holds one file per node.
- **Full track.** This sketch is input for `/design ast-per-node`, which writes
  `doc/design/ast-per-node.md` and gets a `reviewer` pass. It is not implemented from here.

## Placement rule

A **node file** holds both forms of a node and everything that depends only on that node: its
walks (`Visit`, `VisitMut`), its `Rebuild`, its fresh clone, how it prints, and its node-local
validator checks (e.g. tuple arity). Everything else stays in `src/ast/`: trait declarations,
the state a traversal carries (scopes, indentation, rename maps), invariants, and contracts that
span every node (the Q85 walk order).

## Layout

```
ast.rs             overview, mod decls, re-exports
ast/
  inv.rs           Untyped/Typed invariants                     (← ir/inv.rs)
  node.rs          `trait Node<I>` (walk, walk_mut, clone_fresh, show, validate) and
                   `trait RebuildNode<F, T>`; `trait ParseNode` (show, validate). A node that
                   lacks one fails to compile: the per-node version of Q10's exhaustiveness.
  visit.rs         `Visit` trait + Q85 order contract              (← ir/visit.rs, minus walks)
  visit_mut.rs     `VisitMut` trait                                (← ir/visit_mut.rs, minus walks)
  rebuild.rs       `Rebuild` trait                                 (← ir/rebuild.rs, minus walks)
  show.rs          both Printers, `Names`, `ShowInv`               (← ir/show.rs + ast/show.rs)
  validate.rs      `Validator`, `ValidateInv`, both `Repr` impls  (← ir/validate.rs + ast.rs)
  clone.rs         `CloneFresh`, `defs`, `clone_block_fresh`       (← ir/clone.rs)
  vars.rs          `Vars`: fundef context, not a node              (← ir/vars.rs)
  node/
    program.rs     ParseProgram, Program, BaseSignature
    fundef.rs      ParseFundef, ParseParam, Fundef, Param, FundefMut, each_fundef_mut
                   (← ir/fundef_mut.rs, as the user suggested)
    block.rs       ParseBlock, Block
    stmt.rs        ParseStmt, ParseAssign, Stmt (Let, DebugPrint)
    expr.rs        ParseExpr/ParseExprKind, Expr<I>, one-line dispatch per trait method
    cond.rs call.rs prf.rs tensor.rs fold.rs array.rs tuple.rs proj.rs
```

- **`Prf`** moves from `common/` to `ast/node/prf.rs`. Its form is already generic over the
  operand (`Prf<Box<ParseExpr>>`, `Prf<VarId>`), so one type covers both stages.
- **`common/`** keeps leaves that are not nodes: `Symbol`, `Span`, `IndexVec`, `Type<N>`,
  `ValueType`, and `Const` (open question 3).
- **`lower.rs`** stays a phase, like `TI` and `CGC` (open question 1).
- **Phases** keep their own logic (`tc/rules`, `constant_fold`, `codegen_c`, parser). Imports
  change from `crate::ir::X` to `crate::ast::X` and from `ast::X` to `ast::ParseX`. The 22
  `walk_*` call sites become `node.walk(self)`, or the `walk_*` functions stay as thin wrappers.
  Decide in design.

## Open questions for `/design`

1. Should a node's lowering (`lower_proj`) move into its node file? Recommendation: no.
   `LOWER` carries state (scopes, renaming, `Vars`), like the other phases, which stay per
   phase.
2. The names for the two stages, now that "AST" means all nodes: "parse form" and what else?
   This affects the glossary, `architecture.md`, `Phase` docs, and terms like `IR<Untyped>`.
3. Is `Const` a node (`node/constant.rs`; `const` is a keyword) or a leaf value that stays in
   `common/`?
4. Should `Printer`, `Validator` and `CloneFresh` expose their fields with `pub(super)`, or offer
   a small API for node files to use?
5. Each node's `walk` documents its own order, and `visit.rs` keeps the Q85 summary. Is that
   enough to stop the two drifting apart, or do we need a test?
6. Should tiny nodes (`Array`, `Tuple`) get a file each, or share one?
7. Should `show.rs`/`validate.rs` keep one file for both forms, or split into `parse_show.rs`
   etc.?

## Docs to update (in implement)

- `CLAUDE.md`: Layout section.
- `doc/glossary.md`: AST, IR and the stage names.
- `doc/architecture.md`: pipeline table, Traversals, and the "adding a node" checklist.
- `doc/conventions.md`.
- Module headers.
- Remove the TODO in `ir/program.rs`.

## Verification

This is a refactor that keeps behaviour unchanged:
- Take a `scripts/test.sh` baseline first, since unrelated failures are expected. After the
  change, the results must match it.
- `-b <phase>` output for `examples/` and `stdlib/` must be byte-identical before and after, for
  every phase (`scripts/run.sh`).
- The existing tests (`clone`, `rebuild`, `show`, `validate`, `visit_mut`, `vars`) are moved,
  not rewritten.
- Acceptance: adding a dummy `Expr` variant fails to compile until its node file implements
  the node traits. After that, only phases need edits.
