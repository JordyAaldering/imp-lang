//! The IR: the flat, SSA representation used from `LOWER` to code generation.
//!
//! Generic over an invariant `I: Inv` (`ir/inv.rs`): `IR<Untyped>` from `LOWER` to `TI`, where
//! types are `TypeState`s and callees `CallTarget`s, and `IR<Typed>` from `DR` on. Operands are
//! `VarId`s into the fundef's `Vars`, so a nested operand cannot be written. Every `Let` defines
//! one variable, which may hold a flat tuple (Q24). Types name only the fundef's
//! `pattern_vars` (Q28). The rules the types cannot express (single assignment, scoping,
//! argument counts) are checked by the validator (`ir/validate.rs`), which also implements
//! `Repr` for both invariants.
//!
//! Per-fundef phases use `each_fundef_mut` (`ir/fundef_mut.rs`) and walk a body with `Visit`
//! (`ir/visit.rs`) or `VisitMut` (`ir/visit_mut.rs`). A phase that changes the invariant
//! consumes the program with a `Rebuild` (`ir/rebuild.rs`). `defs` (`ir/clone.rs`) maps
//! variables to their definitions for read-only phases, and `clone_block_fresh` copies a block
//! with fresh variables. `show` (`ir/show.rs`) prints a program for `-b`.

#[allow(dead_code)] // no phase copies a body or reads `defs` yet; the IR tests do
mod clone;
mod fundef_mut;
mod inv;
mod program;
mod rebuild;
mod show;
mod validate;
mod vars;
mod visit;
mod visit_mut;

pub use fundef_mut::each_fundef_mut;
pub use inv::{Annotation, CallTarget, Callee, Inv, TypeState, Typed, Untyped};
pub use program::{BaseSignature, Block, Expr, Fold, FoldFun, Fundef, Param, Program, Stmt, Tensor};
pub use rebuild::Rebuild;
pub use vars::{VarKind, Vars};
pub use visit::{Visit, walk_expr, walk_fold, walk_stmt};
pub use visit_mut::{VisitMut, walk_expr_mut, walk_stmt_mut, walk_tensor_mut};
