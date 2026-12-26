//! The AST: every node, in both its forms.
//!
//! The **parse form** (`ParseProgram`, `ParseExpr`, ...) is produced by `parse`, checked and
//! extended by `typepattern::validate` and `typepattern::analyse`, and lowered by `lower`. Operands
//! are nested `ParseExpr`s and names are `Ustr`s. The **flat form** (`Program<I>`, `Expr<I>`, ...)
//! runs from `lower` to code generation. It is generic over an invariant `I: Inv` (`ast/inv.rs`):
//! `Program<Untyped>` up to `typecheck::type_infer`, `Program<Typed>` from
//! `typecheck::resolve_dispatch` to the last optimisation, `Program<Counted>` from `refcount` on.
//! Its operands are `VarId`s into the fundef's `Vars`, so flatness is structural; single assignment
//! and scoping are checked by the validator.
//!
//! `ast/node/` holds one file per node with every form of it and everything that depends only
//! on that node: walks, rebuild, fresh clone, printing, and node-local checks. `ast/` holds what
//! spans all nodes: the node traits (`node.rs`), the traversals (`visit.rs`, `visit_mut.rs`,
//! `rebuild.rs`, with the walk-order contract in `visit.rs`), the printers (`show.rs`), the
//! validator (`validate.rs`), the balance check of reference counting (`balance.rs`), `defs` and
//! `clone_block_fresh` (`clone.rs`), and `Vars`.
//!
//! Adding an `Expr` node: a variant in `Expr` and `ParseExprKind`, a node file, one arm per
//! operation in `node/expr.rs` for both forms (each missing arm is then a compile error), one
//! hook in each of `visit.rs`, `visit_mut.rs` and `rebuild.rs`, and a `mod` line and re-export
//! in `node.rs`. After that, only the phases that treat it specially.

mod balance;
#[allow(dead_code)] // no phase copies a body or reads `defs` yet; the flat-form tests do
mod clone;
mod inv;
mod node;
mod rebuild;
mod show;
mod validate;
mod vars;
mod visit;
mod visit_mut;

pub use inv::{
    Annotation, AnnotationKind, CallTarget, Callee, Counted, Inv, Ownership, TypeState, Typed,
    Untyped,
};
pub use node::*;
pub use rebuild::Rebuild;
pub use vars::{VarKind, Vars};
pub use visit::Visit;
pub use visit_mut::VisitMut;
