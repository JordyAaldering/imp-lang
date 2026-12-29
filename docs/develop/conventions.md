# Code conventions

This chapter lists the conventions for the compiler's source code. Paths are relative to
`imp_lang/src/`, unless they start with another top-level directory. The
[Glossary](../glossary.md#compiler-structure) defines the terms.

## Phase modules

A phase is a module (`typecheck`) holding one or more passes. A pass is one entry in `Pass`, one
line in `lib.rs` (`compile`, or the private `typed` it calls for the passes up to
`typecheck::resolve_dispatch`), and one entry function of one of the driver's three shapes (in place,
by value, or emit; see [The phase driver](architecture.md#the-phase-driver)), in its own file named
after the pass (`typecheck/type_infer.rs`). It may run several traversals, or none. Every pass module, and the
module of a phase with one pass, begins with a `//!` header in this shape:

```rust
//! # Constant folding (`optimise::constant_fold`)
//!
//! One paragraph: what the pass does and why it exists.
//!
//! **Runs:** after `typecheck::resolve_dispatch`, before `optimise::dead_code_removal`.
//! **Input:** `Program<Typed>`.
//! **Establishes:** <invariants later passes may rely on>.
//!
//! ## Examples
//!
//! ```imp
//! let a = 1 + 2;  // before
//! let a = 3;      // after
//! ```
//!
//! ## Edge cases
//!
//! - <case>: <what happens and why>.
//!
//! ## Implementation
//!
//! The general approach: which traversal traits it uses (`Visit`, `VisitMut`, `Rebuild`),
//! traversal state, ordering concerns, and how errors are reported. Leave per-node details to
//! the methods.
//!
//! ## Limitations
//!
//! - <known gaps, TODOs with the reason they are not done yet>.
```

Keep the header to what a reader needs before opening the code, around 30 to 80 lines.
`scripts/phase-docs.sh` prints the headers of the passes or phases it is given, so they also serve
as a map of the compiler.

## Imports

Start a module's imports with `use crate::prelude::*;` (`prelude.rs`): the AST of both forms
with its traversal traits, the shared leaves of `common` (`VarId`, `Span`, `Type`, ...),
`Diagnostic`, `Ctx`, `Pass` (with the pass enums of each phase) and `phase_log`. A node file in
`ast/node/` uses `use super::prelude::*;` instead, which adds the node traits and the `ast`
internals that node operations call (`Printer`, `Validator`, `CloneFresh`, ...). Import anything
else by its own path.

## Comments stand alone

Code comments and docs (`//!`, `///`, `//`, also in `.imp` tests and panic messages) describe
the code as it is. They do not cite design documents, their numbered questions and decisions, or
`TODO.md`, and do not tell how a choice was reached. State the rule or the reason itself. A known
gap is stated as a limitation.

## Traversals

- Implement `Visit` (read-only), `VisitMut` (in place) or `Rebuild` (to another invariant),
  all in `ast/`. Every node has a hook in each (`visit_proj`, `visit_proj_mut`,
  `rebuild_proj`, ...). Override only the hooks whose default behaviour is wrong for the
  pass, preferably the hook of the node you treat specially rather than a `match` in
  `visit_expr`.
- An override continues into the node's children with `n.walk(self)` (`n.walk_mut(self)`,
  `n.rebuild(self)`), before or after its own work, or not at all. Where method syntax cannot
  infer the invariant, call it fully qualified: `Node::<I>::walk(n, self)`.
- Per-node logic that does not depend on a pass (walks, printing, node-local checks) lives in
  the node's file in `ast/node/`, not in a traversal.
- Each overridden `visit_*`, `rewrite_stmt` or `rebuild_*` method gets a `///` doc with
  node-level details: what is rewritten, which state is read or written, and any invariant
  that is assumed.
- Per-fundef work goes through `each_fundef_mut`. Traversal state lives in the traversal
  struct, made fresh per fundef. Do not use globals or thread-locals.
- Per-variable data is a side table (`VarMap<T>`) inside the pass. Anything a later pass
  needs is stored in the flat form instead.
- Log with `phase_log!` so `-d <pass>` (or `-d <phase>`) traces it. The driver sets the current
  pass, so the macro needs no pass argument.

## Errors

Passes return `Result<_, Vec<Diagnostic>>` (`diag.rs`). A user-facing error is a
`Diagnostic` with a source span. Where possible, a pass collects all its diagnostics instead
of stopping at the first one. `unwrap`/`panic!` are acceptable only for internal invariant violations, with a
message naming the invariant. The validators panic in the same way.

## Tests

- Unit tests live next to the code in `#[cfg(test)] mod tests`. Use `rstest` for tables.
  Tests of code snippets are golden cases in `imp_lang/tests/`: see
  [Testing](https://github.com/JordyAaldering/imp-lang#testing) in the README.
- For unit tests, `test_util::run_to(src, pass)` runs an IMP snippet through the pipeline with
  validation on and returns the `-b` text of that pass, or the diagnostics. `test_util::typed(src)`
  and `test_util::counted(src)` return the `Program<Typed>` and `Program<Counted>` instead. Expected
  strings are written by hand.
- `examples/` and `stdlib/` compile `.imp` files in `build.rs`. These are the system tests.
