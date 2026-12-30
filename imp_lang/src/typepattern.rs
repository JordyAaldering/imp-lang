//! # Type patterns (`typepattern`)
//!
//! The passes `validate`, which validates the type patterns of the signatures, and `analyse`,
//! which defines their pattern variables at the start of each body, on `Program<Untyped>`.

mod analyse;
mod validate;

pub use analyse::analyse;
pub use validate::validate;
