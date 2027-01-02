# Architecture

This chapter describes the structure of the IMP compiler: the passes it runs, the two forms of its
AST, and the driver that ties them together. It ends with checklists for extending the compiler.
Paths are relative to `imp_lang/src/`, unless they start with another top-level directory. The
[Glossary](../glossary.md#compiler-structure) defines the terms.

## Pipeline

`lib.rs` names every pass once, in order (`scripts/phases.sh` lists them): the private `typed`
runs the passes up to `typecheck::resolve_dispatch`, and `compile` the rest. Passes are
grouped into phases, one module each (`phase.rs`):

```
source ─read→ String ─parse→ ParseProgram
       ─lower→ Program<Untyped>
       ─typepattern (validate, analyse)→ Program<Untyped>
       ─typecheck (validate_intrinsics, validate_overloads, sort_overloads, type_infer,
                   resolve_dispatch)→ Program<Typed>
       ─optimise (constant_fold, dead_code_removal)→ Program<Typed>
       ─refcount→ Program<Counted>
       ─codegen (llvm→ IR text, object→ object; ffi→ .rs)
```

The output files are the IR (`.ll`), the object (`.o`) and the Rust wrapper (`.rs`).

The AST (`ast.rs`, `ast/`) holds every node in two forms, each with its own rules:

| Form | Types | Used by | Rules |
|---|---|---|---|
| parse form | `ParseProgram`, `ParseExpr`, ... | `parse`, `lower` | names are `Ustr`s, nested expressions, types optional; not generic |
| flat form | `Program<I>`, `Expr<I>`, ... | `lower` … `codegen::ffi` | flat SSA, variables are `VarId`s, generic over an invariant; checked by types plus a validator |

`lower` (`lower.rs`) is the one translation between them. It resolves names, flattens and
renames into SSA in a single walk, because control flow in IMP is structured: there are only
nested regions, no jumps. It also builds the families, and reports undefined names and a second
definition of a name that a signature's type pattern uses. The `typepattern` passes then work on
the flat form: `typepattern::analyse` adds the shape prelude as ordinary `Let`s.

The code generators read `Program<Counted>` directly, in which `refcount` has made reference
counting explicit. A third **codegen representation** (explicit memory operations, loop nests)
is planned, but not designed yet.

Names are `Ustr`s (the `ustr` crate's global interner). Shared leaves live in `common/`: `Span`,
`Type<N>` and `ValueType<N>` (generic over how a pattern variable is named: `Ustr` in the parse form,
`VarId` in the flat form), and `IndexVec`/`VarMap`. `Const` and `Prf<Op>` (generic over the
operand) are nodes that serve both forms, in `ast/node/`.

## The phase driver

A pass is a plain function, run by the `Driver` (`driver.rs`). It has one of three shapes:

```rust
fn pass(p: &mut R, ctx: &Ctx) -> Result<(), Vec<Diagnostic>>  // in place: d.run
fn pass(p: A, ctx: &Ctx) -> Result<B, Vec<Diagnostic>>        // by value: d.run_into
fn pass(p: &R, ctx: &Ctx) -> Result<String, Vec<Diagnostic>>  // emit: d.emit
```

Around each call the driver:

1. sets the current pass, which `phase_log!` and `-d <pass>` read;
2. turns `Err(diagnostics)` into `Stop::Errors`;
3. runs the representation's validator (`trait Repr { fn validate(&self); fn show(&self) -> String; }`)
   in debug builds, or with `Ctx::validate` (an emit pass produces text, which is not validated);
4. if this pass is the `-b` breakpoint (the named pass, or the last pass of the named phase),
   returns `Stop::Breakpoint` with the `show` text. `show` is taken
   before validating, so a malformed result can still be inspected next to the validator's
   message.

`Ctx` holds the CLI options (`--debug-print`, `--checks`, `--stats`, `validate`), whether to
instrument the object for AddressSanitizer (`address_sanitizer`, set by `build_module`; see
[Memory checking](memory-checking.md)), the module name, the target triple, the source data
(`file`, `line_starts`), and the current pass. Passes only read it. Apart from the driver setting
the current pass, `compile` is the only writer: it fills `line_starts` right after `read`.

**Passes communicate only through the program.** Anything a later pass needs (types, call
targets) is stored in the flat form, in a field whose type the invariant fixes. A side table
(`VarMap<T>`) lives inside one pass. A pass may run several traversals, or none.

## Layout

`ast/node/` holds one file per node (`proj.rs`, `let_.rs`, ...) with every form of the node and
everything that depends only on that node: its types, walks, rebuild, fresh clone, printing,
and node-local checks. `Program` and `Fundef` have files too, but are not nodes: traversals
start at a `Block`. `ast/` holds what spans all nodes:

- `node.rs`: the node traits, the `mod` lines and re-exports of the node files.
  - `Node<I>` (flat form): `walk`, `walk_mut`, `clone_fresh`, `show`, `validate` (required,
    empty when the node has no local checks), and `blocks` (the blocks directly nested in its
    expression).
  - `RebuildNode<F, T>` and `RebuildExprNode<F, T>` (flat form): conversion to another
    invariant, the second with the `site` of the enclosing `Let`.
  - `ParseNode` (parse form): `show` and `validate`.
- `visit.rs`, `visit_mut.rs`, `rebuild.rs`: the traversal traits (below).
- `show.rs`: the printers `Printer` (flat form) and `ParsePrinter` (parse form), which offer
  the node files a small API and keep layout in one place.
- `validate.rs`: the validator of both forms (`impl Repr`), and `balance.rs`: its check that
  reference counts are balanced.
- `clone.rs` (`defs`, `clone_block_fresh`), `vars.rs` (`Vars`), `inv.rs` (the invariants).

## The parse form

```
ParseProgram { export: ParseExport, fundefs: Vec<ParseFundef> }
ParseExport = All | Only(names) | AllExcept(names)    (`All` without an export statement)
ParseFundef { name, params: Vec<ParseParam>, ret: ValueType<Ustr>, body: ParseBlock, span, .. }
ParseBlock  { stmts: Vec<ParseStmt>, ret: Box<ParseExpr> }
ParseStmt   = Let(ParseLet { pat: ParsePattern, rhs: ParseExpr, span }) | DebugPrint(ParseDebugPrint)
ParsePattern = Binder(ParseBinder { name: Ustr, ty: Option<ParseType>, span })
             | Tuple { elems: Vec<ParseBinder>, span }    (also the parameters of a ParseClosure)
ParseExpr   { kind: ParseExprKind, span }    nested; a tuple is ParseExprKind::Tuple, taken apart by ParseExprKind::Proj
```

The parse form is an owned tree with no ids. Only `parse` builds it and only `lower` reads it, so
it has no traversal traits.

## The flat form

```
Program<I> { fundefs: IndexVec<FundefId, Fundef<I>>,
             families: IndexMap<(Ustr, BaseSignature), Vec<FundefId>>,  // FamilyId = index
             exports: IndexSet<Ustr> }    // the functions the host can call
Fundef<I> { name, params: Vec<Param>, ret: ValueType, vars: Vars<I>,
            pattern_vars: IndexMap<Ustr, VarId>, annotations: I::Annotations,
            ownership: I::Ownership, body: Block<I>, .. }
Vars<I>   = VarInfo<I> per VarId, owned by one fundef    VarInfo { name: Option<Ustr>, ty: I::VarType, kind, span }
Block<I>  { stmts: Vec<Stmt<I>>, ret: VarId }
Stmt<I>   = Let(Let { lhs: VarId, rhs: Expr<I>, span }) | DebugPrint(DebugPrint { var, span })
          | RefCount(I::RefCount)    (`retain p;` or `release p;`, only in `Counted`)
Expr<I>   = Cond(Cond) | Call(Call) | Prf(Prf) | Intrinsic(Intrinsic) | Tensor(Tensor) | Fold(Fold)
          | While(While) | Array(Array) | Const(Const) | Tuple(Tuple) | Proj(Proj)
          (operands are VarIds)
```

- Variables, including parameters, are `VarId`s into the fundef's `Vars`. Variables are never
  removed, so side tables keyed by `VarId` stay valid. Identity is the `VarId`.
- An expression is owned by the `Let` that defines it. Every `Let` defines one variable, which
  may hold a flat tuple.
- Types in the flat form name only the fundef's `pattern_vars`, except the return type, which also
  names body variables. The shape prelude is ordinary `Let`s at the start of the body. Between
  `lower` and `typepattern::analyse`, a pattern variable that is not a parameter has no `Let` yet
  (`VarKind::PatternVar`).
- Collections are ordered (`IndexVec`, `IndexMap`), so output is deterministic.

### Invariants

`Inv` (`ast/inv.rs`) fixes the slots that change between the three invariants:

| Associated type | `Untyped` (`lower` to `typecheck::type_infer`) | `Typed` (from `typecheck::resolve_dispatch`) | `Counted` (from `refcount`) |
|---|---|---|---|
| `VarType` | `TypeState` (`Unknown`, `Known`, `Error`) | `ValueType` | as `Typed` |
| `Callee` | `CallTarget { name, resolved: Option<Callee> }` | `Callee` (`Udf` or `Wrapper`) | as `Typed` |
| `Annotations` | `Vec<Annotation>` (body annotations) | `()` (proven by `typecheck::type_infer`) | `()` |
| `Ownership` (`Fundef::ownership`) | `()` | `()` | `Vec<Ownership>`, one per parameter |
| `RefCount` (`Stmt::RefCount`) | `Never` | `Never` | `RefCount` (a `retain` or `release` of a place) |

`typecheck::type_infer` fills the `Untyped` slots, and `typecheck::resolve_dispatch` unwraps them
with a `Rebuild`. What the types cannot express (single assignment, scoping, argument counts,
balanced reference counts) is checked by the validator (`ast/validate.rs`, and `ast/balance.rs`
for the counts), whose failure is always a compiler bug.

### Traversals

- **`Visit`** (`ast/visit.rs`): read-only, starting at a `Block`.
- **`VisitMut`** (`ast/visit_mut.rs`): in place. It may replace any node through `&mut`,
  substitute uses (`visit_use_mut`), and insert or delete statements (`rewrite_stmt`).
- **`Rebuild<F, T>`** (`ast/rebuild.rs`): consumes a whole program and converts it to another
  invariant. Its required methods are exactly the slots that change, so every change must be
  handled. `typecheck::resolve_dispatch` is a `Rebuild<Untyped, Typed>`, and `refcount` a
  `Rebuild<Typed, Counted>`.

Every node has a hook in each traversal (`visit_proj`, `visit_proj_mut`, `rebuild_proj`, ...).
Its default calls the node's own method (`Node::walk`, `Node::walk_mut`, `RebuildNode::rebuild`
or `RebuildExprNode::rebuild`), so an override can work before or after the walk
(`n.walk(self)`), or instead of it. The defaults are fully qualified (`Node::<I>::walk(n, self)`),
because a non-generic node such as `Proj` implements `Node<I>` for every `I`. Walks
destructure every node without `..`, so a new variant or field is a compile error in every walk
that misses it. Every `VarId` field is visited exactly once, as a use or a def, in a fixed order
(a `Let`'s rhs before its lhs), summarised in `visit.rs`; each node's `walk` documents its own
order. A use that gives a reference away goes through `visit_consume`, which by default calls
`visit_use`.

Per-fundef passes use `each_fundef_mut` (`ast/node/fundef.rs`), which hands every fundef over as
a `FundefMut` with its borrows split, so a pass can walk `body` while it reads or adds
`vars`. Whole-program data is collected before the loop: `typecheck::signatures` copies every UDF's
signature, so `typecheck::type_infer` can read a callee while it mutates the caller. Whole-program
passes (`typecheck::validate_overloads`, `typecheck::sort_overloads`) take `&mut Program`, and code
generators take `&Program`. The optimisations take `Program<Typed>` and the code generators
`Program<Counted>`, so neither can run on the wrong side of `refcount`.

Helpers: `defs` (`ast/clone.rs`) maps variables to their defining expression for read-only
passes, recursing through each node's `blocks()`, and `clone_block_fresh` copies a block with
fresh variables, for inlining and unrolling, through each node's `clone_fresh`. No pass uses them
yet.

### Typing and dispatch rules

`typecheck/rules.rs` holds the typing rules (`type_of`, `type_of_call`), the pattern matching of a
call against a UDF (`bind`, `can_match`, `surely_matches`, `resolve`) and `join`. They do not
depend on the invariant, so a later pass can apply them again on `Program<Typed>`.

### Code generation

The generators share what they must agree on: `codegen::link_names` names every UDF, dispatch
wrapper and tuple struct, and `codegen::dispatch_plan` lists the runtime tests that select a UDF of
a family, used by both the LLVM dispatch wrappers (`codegen::llvm`) and the Rust host interface
(`codegen::ffi`). `codegen::llvm` builds an LLVM module with inkwell and returns it as IR text,
which keeps inkwell's lifetimes out of the driver; `codegen::object` parses that text, runs LLVM's
O2 pipeline and writes the object. Runtime support (failure messages, `debug_print`) lives in
`imp::rt`.

## Checklists

**Adding a pass**

1. Add a variant to `Pass` (`phase.rs`), or to the pass enum of its phase (such as `Optimise`), and
   add it to `Pass::ALL` and `Pass::name`. A new phase also needs an arm in `Pass::phase`.
2. Add a module with a `//!` header (see [Code conventions](conventions.md#phase-modules)) and an
   entry function of one of the three shapes above.
3. Add one line to `compile`, or to `typed` for a pass up to `typecheck::resolve_dispatch`.

**Adding an `Expr` node**

1. A variant in `Expr` (flat form) and in `ParseExprKind` (parse form), both in
   `node/expr.rs`.
2. A node file `ast/node/<node>.rs` with every form of the node, implementing `Node<I>`,
   `RebuildExprNode<F, T>` and `ParseNode`.
3. One arm per operation in `node/expr.rs`, for both forms: the `Node`/`RebuildExprNode`
   dispatch on `Expr` and the `ParseNode` dispatch on `ParseExpr`. After step 1, each missing
   arm is a compile error.
4. One hook in each of `visit.rs`, `visit_mut.rs` and `rebuild.rs`.
5. A `mod` line and re-export in `node.rs`.

After that, only the passes that treat it specially, and those with an exhaustive `match`:
`lower`, the typing rules and `codegen::llvm`. `codegen::ffi` changes only if the node affects
signatures.

**Adding a form**, such as the planned codegen representation

1. Put the form's types in the existing node files, next to the parse and flat forms, with a node
   trait of its own for its walks, `show` and checks.
2. Add a validator (`impl Repr`) and a lowering pass.
3. Add `Pass` variants for its passes.
