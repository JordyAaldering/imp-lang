//! # Type patterns (`typepattern`)
//!
//! The passes `validate`, which validates the parsed type patterns, and `analyse`, which defines
//! their pattern variables in each fundef's shape prelude, on the parse form.

mod analyse;
mod validate;

pub use analyse::analyse;
pub use validate::validate;
