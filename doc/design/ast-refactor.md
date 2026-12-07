# ast-refactor

**Stage:** design

## Summary

Redesign the AST and the traversal mechanism before more features are built on them. The
current structure is described in [../architecture.md](../architecture.md). This doc collects
its strengths and weaknesses and the alternatives to discuss, ending in the questions to settle
in the design stage.

## Questions

- Q1 [open] Should the pipeline's invariants stay enforced by the type system (`Invariant`), or are debug-mode validators between phases enough? (asked in: design)
- Q2 [open] Do we keep one tree-shaped AST all the way to codegen, or move to a separate flat IR after `SSA`, built for optimisation (with-loop folding, scalarisation) and for an LLVM backend later? (asked in: design)
- Q3 [open] References into typed arenas (`&'ast` + `RefCell`), or index handles (`VarId`, `ExprId`) with side tables? (asked in: design)
- Q4 [open] Should we add snapshot tests of the `show` output per phase before refactoring, as a safety net? (Claude recommends yes.) (asked in: design)
- Q5 [open] Is `Printf` a permanent debugging statement, or will it go once the host can inspect values? (asked in: design)

## Design

### Strengths of the current approach

1. **Invariants are encoded in the types.** A traversal states which AST it accepts, and
   `Operand` changes from `&ExprCell` to `Id`, so "flat after SSA" and "calls are resolved
   after DR" are checked by the compiler, not by convention.
2. **Override only what you need.** Default methods walk the children, so a phase such as `CF`
   is about 80 lines. `DeclOut`/`ExprOut` let a traversal compute bottom-up results (`TI`
   returns the `Type`) without extra state.
3. **In-place replacement through shared cells.** Because expressions live in `ExprCell`s,
   a rewrite is seen through every alias (for example SSA links). There is no stale copy.
4. **Cheap allocation.** Arenas give stable addresses and free everything at once.
5. **The pipeline is visible.** `lib.rs` lists every phase, and each can be stopped at (`-b`) or
   traced (`-d`).

### Weaknesses

Structural:

1. **Invariant-changing phases cannot use `Traverse`.** `to_ssa` (~300 lines) and
   `resolve_dispatch` (~360 lines) repeat a full walk by hand. Adding a node type means
   touching `trav.rs`, `show.rs`, both of those walks, and every code generator. This cost grows
   with every invariant we add.
2. **Phase-specific data sits on shared nodes.** `Fundef` carries `shape_prelude` and
   `shape_facts` in every invariant, and `Program` keeps the families map and the arena in sync
   by hand.
3. **Nondeterministic output.** Families are `HashMap`s. `to_ssa` and `resolve_dispatch`
   rebuild the arena in hash order, and the FFI codegen iterates the map. The generated C and
   Rust can change order between runs, which makes diffs and snapshot tests noisy.
4. **No source locations after parsing.** Spans exist only in the parser, so type and dispatch
   errors cannot point at code. Errors are a mix of `String`s, typed enums, and panics.

Type level:

5. **`RefCell` plus a placeholder.** `trav_expr` swaps in `Const::Bool(false)` while it
   traverses. A traversal that follows an SSA link into a cell it is currently traversing
   silently reads `false`. Borrow conflicts panic at runtime.
6. **`Default` is forced on outputs.** `ExprOut: Default` made `Type` implement `Default` with
   an `unreachable!()`.
7. **Identity by pointer.** `CF` and `DCR` key their maps on `*const ()`. That works, but nothing
   ties those keys to the arena they came from.
8. **Uneven method signatures.** Some `trav_*` methods return `ExprOut`, some `DeclOut`, and some
   `()`. `trav_body` returns the `ExprOut` of its return operand, and `trav_type` returns
   `ExprOut`. This is hard to predict without reading `trav.rs`.
9. **`'ast` lifetime everywhere**, including in phases that never hold references.
10. **Pattern variables are strings.** Type patterns name `d`, `shp`, `n` by `String`, with no
    link to the `VarInfo` the shape prelude creates.

### Alternatives: overall structure

A. **Keep typed invariants, and generate the walks.** Model it on `syn`, which has three
   traversal traits: `Visit` (read-only), `VisitMut` (in place), and `Fold` (by value; it can
   change the output type). A `Fold<From, To>` gives `SSA` and `DR` default walks, so they
   override only `Id`/`Call` handling. Generate all three from one node list with a
   `macro_rules!` or `build.rs`, so a new node is added in one place. This addresses weaknesses
   1, 8, and 9, and keeps strength 1.

B. **One AST with side tables** (as in rustc). Nodes get ids, and types, dispatch targets, and
   SSA links live in tables indexed by id (`IndexVec<VarId, Type>`). There is one traversal
   trait. Invariants are checked by validators that run between phases in debug builds. This is
   simpler and more flexible, but the type system no longer checks phase order (gives up
   strength 1).

C. **Two levels: AST, then a flat IR.** Keep a tree AST for parsing, type patterns, and type
   checking. Lower it to a flat SSA IR with nested regions (bodies of comprehensions,
   folds, and conds) for optimisation and codegen. After `SSA` the current AST already *is* this
   IR in all but name. Making it explicit lets the optimiser have its own data structures
   (def-use chains for with-loop folding) and maps naturally to MLIR or LLVM later.

D. **Nanopass** (many small IRs, one per pass): very precise, but in Rust it needs heavy code
   generation. Not recommended at this size.

Claude's recommendation: **C with A's traits for the AST part**. Use typed invariants up to type
checking, and an explicit IR afterwards. Q1 to Q3 decide the details.

### Alternatives: algorithms

- **Pattern-variable resolution** as dependency solving: build a graph of pattern variables
  and their occurrences, pick each variable's defining occurrence, and order the shape prelude
  topologically. This implements the intended semantics (see the glossary's defining
  occurrences), which first-occurrence binding in `ATP` does not.
- **Overload precision** is a partial order over whole signatures (doc/overloading.md). It
  must account for pattern variables shared between arguments, so a per-argument comparison
  of shape knowledge is not enough. Deciding it means checking whether one signature's set of
  accepted argument tuples contains the other's. For our pattern language (fixed extents,
  equalities between variables, lower bounds on ranks) that is a small constraint problem.
  `SO` sorts with a comparator that returns `Equal` for unordered instances, which is not a
  total order: since Rust 1.81 `sort_by` may panic on it. Use a topological sort of the
  "more precise than" graph instead. Report overlapping, unordered pairs as ambiguous, unless
  an instance covering exactly their overlap exists.
- **Dispatch wrappers as decision trees** (as in compiling pattern matching, Maranget 2008):
  test rank and extents once, in an order that shares checks between instances, instead of
  checking each instance's conditions separately.
- **SSA construction** with a name environment works because there are no loops, only nested
  regions. Keep it.

### Alternatives: types and crates

| Concern | Today | Options |
|---|---|---|
| Node storage | `typed_arena` + `&'ast` | Index handles: `la-arena`, `index_vec`, or `typed-index-collections` with newtype ids. These remove the lifetime and the `RefCell`, but each access goes through the arena. |
| Function storage | `id_arena` | Fine. Or use the same index crate as above for consistency. |
| Ordered maps | `HashMap` | `indexmap::IndexMap`, for deterministic order (weakness 3). |
| Names | `String` | Interned symbols (`lasso`, or our own `Symbol(u32)`), making compare and hash cheap. |
| Diagnostics | `String`, panics | Spans on nodes, plus `ariadne` or `codespan-reporting` for messages. |
| Walk generation | hand-written | `macro_rules!` over a node list, or `derive-visitor`. |
| Snapshot tests | none | `insta` on `show` output and generated code. |
| Optimisation rewrites | hand-written | `egg` (e-graphs), later and only for algebraic simplification. |

## Plan

## Reviews

## Implementation log

## Check report
