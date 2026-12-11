//! `1i32`, `true`: a constant scalar value, the same type in both forms.

use std::fmt;

use super::{Block, Node, ParseNode, RebuildExprNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::index_vec::VarId,
};

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Const {
    Bool(bool),
    Usize(usize),
    U32(u32),
    U64(u64),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
}

impl fmt::Display for Const {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(v) => v.fmt(f),
            Self::Usize(v) => v.fmt(f),
            Self::U32(v) => v.fmt(f),
            Self::U64(v) => v.fmt(f),
            Self::I32(v) => v.fmt(f),
            Self::I64(v) => v.fmt(f),
            Self::F32(v) => v.fmt(f),
            Self::F64(v) => v.fmt(f),
        }
    }
}

/// A constant with a type suffix unless the type is `usize` or `bool`. Most constants lex back
/// as themselves (a negative one through Q73), but not all: NaN and infinity do not lex (Q69).
pub(crate) fn constant(c: &Const) -> String {
    match c {
        Const::Bool(_) | Const::Usize(_) => c.to_string(),
        Const::U32(_) => format!("{c}u32"),
        Const::U64(_) => format!("{c}u64"),
        Const::I32(_) => format!("{c}i32"),
        Const::I64(_) => format!("{c}i64"),
        Const::F32(_) => format!("{c}f32"),
        Const::F64(_) => format!("{c}f64"),
    }
}

impl ParseNode for Const {
    /// As in the flat form: `constant`.
    fn show(&self, p: &mut ParsePrinter) {
        p.write(&constant(self));
    }

    /// None: no checks of its own (Q13).
    fn validate(&self) {}
}

impl<I: Inv> Node<I> for Const {
    /// No `VarId` field: visits nothing.
    fn walk<V: Visit<I> + ?Sized>(&self, _: &mut V) {}

    /// No `VarId` field: visits nothing.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, _: &mut V) {}

    fn clone_fresh(&self, _: &mut CloneFresh<'_, I>) -> Self {
        *self
    }

    /// As `constant`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        p.write(&constant(self));
    }

    /// None: no checks of its own (Q13).
    fn validate(&self, _: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
    }

    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}

/// Unchanged: no invariant slot.
impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Const {
    type Out = Const;

    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, _: &mut R, _: VarId) -> Const {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_constants_with_suffix() {
        let cases = [
            (Const::Bool(true), "true"),
            (Const::Usize(3), "3"),
            (Const::U64(3), "3u64"),
            (Const::I64(3), "3i64"),
            (Const::F32(2.5), "2.5f32"),
            (Const::F64(1.5), "1.5f64"),
        ];
        for (c, text) in cases {
            assert_eq!(constant(&c), text);
        }
    }
}
