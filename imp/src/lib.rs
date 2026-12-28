mod array;
pub mod desc;
mod error;
pub mod rt;
#[cfg(feature = "serde")]
mod serde;
#[cfg(debug_assertions)]
pub mod stats;

pub use array::*;
pub use error::*;
