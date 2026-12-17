//! Leaf types shared by both forms of the AST that are not nodes: interned names, source spans,
//! index types, types, and the derivation rules of type patterns.

pub mod derivation;
pub mod index_vec;
pub mod llvm_op;
pub mod span;
pub mod symbol;
pub mod ty;
