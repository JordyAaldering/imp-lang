# Code conventions

## Phase modules

A phase is one compiler pass: one entry in `Phase`, one call in `lib.rs::compile`, usually one
struct implementing `Traverse`. Every phase module begins with a `//!` header in this shape:

```rust
//! # Constant folding (`CF`)
//!
//! One paragraph: what the phase does and why it exists.
//!
//! **Runs:** after `DR`, before `DCR`. **Input:** `TypedAst`, flattened, SSA.
//! **Establishes:** <invariants later phases may rely on>.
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
//! The general approach: traversal state, which `trav_*` methods are overridden, ordering
//! concerns, and how errors are reported. Leave per-node details to the methods.
//!
//! ## Limitations
//!
//! - <known gaps, TODOs with the reason they are not done yet>.
```

Keep the header to what a reader needs before opening the code, around 30 to 80 lines.
`scripts/phase-docs.sh` prints all headers, so they are also the agents' map of the compiler.

## Traversal methods

- Override only the `trav_*` methods whose default behaviour is wrong for the phase.
- Each overridden method gets a `///` doc with node-level details: what is rewritten, which
  state is read or written, and any invariant that is assumed.
- Traversal state lives in the phase struct. Do not use globals or thread-locals.
- Log with `phase_log!` so `-d <phase>` traces it.

## Errors

Phases that can fail return `Result<_, E>`. User-facing errors carry a source span when one is
available. `unwrap`/`panic!` are acceptable only for internal invariant violations, with a
message naming the invariant.

## Tests

- Unit tests live next to the code in `#[cfg(test)] mod tests`. Use `parameterized` for tables.
- End-to-end behaviour is exercised through `example/` (and `stdlib/`), which compile `.imp`
  files in `build.rs`.
