//! `1i32`, `true`: a constant scalar value, the same type in both forms.

use std::fmt;

use super::prelude::*;

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Const {
    Bool(bool),
    Usize(usize),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    I8(i8),
    I16(i16),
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
            Self::U8(v) => v.fmt(f),
            Self::U16(v) => v.fmt(f),
            Self::U32(v) => v.fmt(f),
            Self::U64(v) => v.fmt(f),
            Self::I8(v) => v.fmt(f),
            Self::I16(v) => v.fmt(f),
            Self::I32(v) => v.fmt(f),
            Self::I64(v) => v.fmt(f),
            Self::F32(v) => v.fmt(f),
            Self::F64(v) => v.fmt(f),
        }
    }
}

impl Const {
    pub fn base(&self) -> BaseType {
        match self {
            Const::Bool(_) => BaseType::Bool,
            Const::Usize(_) => BaseType::Usize,
            Const::U8(_) => BaseType::U8,
            Const::U16(_) => BaseType::U16,
            Const::U32(_) => BaseType::U32,
            Const::U64(_) => BaseType::U64,
            Const::I8(_) => BaseType::I8,
            Const::I16(_) => BaseType::I16,
            Const::I32(_) => BaseType::I32,
            Const::I64(_) => BaseType::I64,
            Const::F32(_) => BaseType::F32,
            Const::F64(_) => BaseType::F64,
        }
    }
}

/// A constant with a type suffix unless the type is `usize` or `bool`. Most constants lex back
/// as themselves (a negative one as a negative literal), but not all: NaN and infinity do not lex.
pub fn constant(c: &Const) -> String {
    match c {
        Const::Bool(_) | Const::Usize(_) => c.to_string(),
        _ => format!("{c}{}", c.base()),
    }
}

impl ParseNode for Const {
    /// As in the flat form: `constant`.
    fn show(&self, p: &mut ParsePrinter) {
        p.write(&constant(self));
    }

    /// None: no checks of its own.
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

    /// None: no checks of its own.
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
            (Const::U8(3), "3u8"),
            (Const::U16(3), "3u16"),
            (Const::U64(3), "3u64"),
            (Const::I8(-3), "-3i8"),
            (Const::I16(3), "3i16"),
            (Const::I64(3), "3i64"),
            (Const::F32(2.5), "2.5f32"),
            (Const::F64(1.5), "1.5f64"),
        ];
        for (c, text) in cases {
            assert_eq!(constant(&c), text);
        }
    }
}
