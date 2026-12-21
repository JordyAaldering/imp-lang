//! # Type patterns (`tp`)
//!
//! Validate the parsed type patterns (`CTP`) and define their pattern variables in each
//! fundef's shape prelude (`ATP`), on the parse form.

mod analyse_tp;
mod validate_tp;

pub use analyse_tp::analyse_tp;
pub use validate_tp::validate_tp;
