//! # Optimisations (`optimise`)
//!
//! The passes `constant_fold` and `dead_code_removal` on `Program<Typed>`.

mod constant_fold;
mod dead_code_removal;

pub use constant_fold::constant_fold;
pub use dead_code_removal::dead_code_removal;
