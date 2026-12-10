//! # Type checking (`tc`)
mod resolve_dispatch;
mod sort_overloads;
mod type_infer;
mod validate_overloads;

pub use resolve_dispatch::resolve_dispatch;
pub use sort_overloads::sort_overloads;
pub use type_infer::type_infer;
pub use validate_overloads::validate_overloads;
