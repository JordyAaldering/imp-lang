//! # Type checking (`tc`)
//!
//! The phases `VO` (`validate_overloads`), `SO` (`sort_overloads`), `TI` (`type_infer`) and `DR`
//! (`resolve_dispatch`) on the flat form, the typing and dispatch rules they share (`rules`), and
//! the signatures those rules read (`signatures`).

mod resolve_dispatch;
pub mod rules;
pub mod signatures;
mod sort_overloads;
mod type_infer;
mod validate_overloads;

pub use resolve_dispatch::resolve_dispatch;
pub use sort_overloads::sort_overloads;
pub use type_infer::type_infer;
pub use validate_overloads::validate_overloads;
