//! # Code generation (`cg`)

mod codegen_c;
mod codegen_ffi;
mod codegen_h;
mod rename_fundefs;

pub use codegen_c::emit_c;
pub use codegen_ffi::emit_ffi;
pub use codegen_h::emit_h;
pub use rename_fundefs::rename_fundefs;
