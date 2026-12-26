mod array;
pub mod desc;
mod error;
pub mod rt;
#[cfg(debug_assertions)]
pub mod stats;

pub use array::*;
pub use error::*;
