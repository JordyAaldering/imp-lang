//! `@addSxS(a, b)`: a primitive function, generic over the operand: `Prf<Box<ParseExpr>>` in
//! the parse form, `Prf<VarId>` in the flat form.

use super::{Block, Node, ParseExpr, ParseNode, RebuildExprNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::index_vec::VarId,
};

/// Primitive function call
///
/// TODO: it might turn out that we only ever need the scalar cases.
/// (So not, for example, @addVxV for vector-vector addition.)
/// If that's the case, the SxS components could be removed
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prf<Op> {
    //
    // Type conversions
    //
    /// @tobool
    ///
    /// Convert the operand to a boolean.
    ToBool(Op),
    /// @tousize
    ///
    /// Convert the operand to a usize.
    ToUsize(Op),
    /// @tou32
    ///
    /// Convert the operand to an u32.
    ToU32(Op),
    /// @tou64
    ///
    /// Convert the operand to an u64.
    ToU64(Op),
    /// @toi32
    ///
    /// Convert the operand to an i32.
    ToI32(Op),
    /// @toi64
    ///
    /// Convert the operand to an i64.
    ToI64(Op),
    /// @tof32
    ///
    /// Convert the operand to an f32.
    ToF32(Op),
    /// @tof64
    ///
    /// Convert the operand to an f64.
    ToF64(Op),

    //
    // Array operations
    //
    /// @dimA
    ///
    /// Rank (dimension count) of an array.
    DimA(Op),
    /// @shapeA
    ///
    /// Shape vector of an array.
    ShapeA(Op),
    /// @selVxA
    ///
    /// Selection of a vector in an array, where the
    /// length of the vector must match the array's rank.
    /// I.e., the result is a scalar.
    /// An index of another length or outside the shape aborts in debug builds
    /// (`--checks`) and is undefined behaviour otherwise.
    ///
    /// `A[V]`
    SelVxA(Op, Op),
    /// @reshapeVxA
    ///
    /// Changes the shape of an array to a new shape, given as a vector.
    /// Only changes the internal shape representation, does not move any data.
    /// The number of elements must remain the same ($prod(shape) == prod(shape(arr))$);
    /// a different count aborts in debug builds (`--checks`) and is undefined behaviour
    /// otherwise.
    ReshapeVxA(Op, Op),
    /// @takeSxV
    ///
    /// The first `n` elements of the vector `v`, as a new vector: `@takeSxV(n, v)`, with `n`
    /// a `usize` scalar. A constant count above a constant length is a type error; otherwise
    /// a count above the length aborts in debug builds (`--checks`) and is undefined
    /// behaviour. The length is the element count of `v`, so a `v` of unknown rank that is
    /// not a vector at run time is not caught.
    TakeSxV(Op, Op),
    /// @dropSxV
    ///
    /// All but the first `n` elements of the vector `v`, as a new vector: `@dropSxV(n, v)`,
    /// with `n` a `usize` scalar. A constant count above a constant length is a type error;
    /// otherwise a count above the length aborts in debug builds (`--checks`) and is
    /// undefined behaviour. The length is the element count of `v`, so a `v` of unknown rank
    /// that is not a vector at run time is not caught.
    DropSxV(Op, Op),

    //
    // Arithmetic
    //
    /// @negS
    ///
    /// Unary negation
    ///
    /// `-S`
    NegS(Op),
    /// @addSxS
    ///
    /// `S + S`
    AddSxS(Op, Op),
    /// @subSxS
    ///
    /// `S - S`
    SubSxS(Op, Op),
    /// @mulSxS
    ///
    /// `S * S`
    MulSxS(Op, Op),
    /// @divSxS
    ///
    /// Division. Integer division truncates toward zero, so `@divSxS(-7, 2)` is `-3`. An
    /// integer zero divisor, signed `MIN / -1` and signed `MIN % -1` (`@modSxS`) are
    /// undefined behaviour of the whole program.
    ///
    /// `S / S`
    DivSxS(Op, Op),
    /// @modSxS
    ///
    /// Remainder of integers, truncating like `@divSxS` (whose undefined cases apply): the
    /// result has the sign of the dividend (or is zero), so `@modSxS(-7, 2)` is `-1` and
    /// `@modSxS(7, -2)` is `1`, and `a == (a / b) * b + a % b`.
    ///
    /// `S % S`
    ModSxS(Op, Op),

    //
    // Logical
    //
    /// @andSxS
    ///
    /// `S && S`
    AndSxS(Op, Op),
    /// @orSxS
    ///
    /// `S || S`
    OrSxS(Op, Op),

    //
    // Comparison
    //
    /// @notS
    ///
    /// Logical negation
    ///
    /// `!S`
    NotS(Op),
    /// @ltSxS
    ///
    /// `S < S`
    LtSxS(Op, Op),
    /// @leSxS
    ///
    /// `S <= S`
    LeSxS(Op, Op),
    /// @gtSxS
    ///
    /// `S > S`
    GtSxS(Op, Op),
    /// @geSxS
    ///
    /// `S >= S`
    GeSxS(Op, Op),
    /// @eqSxS
    ///
    /// `S == S`
    EqSxS(Op, Op),
    /// @neSxS
    ///
    /// `S != S`
    NeSxS(Op, Op),
}

impl<Op> Prf<Op> {
    pub fn nameof(&self) -> &'static str {
        use Prf::*;
        match self {
            //
            // Type conversions
            //
            ToBool(_) => "@tobool",
            ToUsize(_) => "@tousize",
            ToU32(_) => "@tou32",
            ToU64(_) => "@tou64",
            ToI32(_) => "@toi32",
            ToI64(_) => "@toi64",
            ToF32(_) => "@tof32",
            ToF64(_) => "@tof64",
            //
            // Array operations
            //
            DimA(_) => "@dimA",
            ShapeA(_) => "@shapeA",
            SelVxA(_, _) => "@selVxA",
            ReshapeVxA(_, _) => "@reshapeVxA",
            TakeSxV(_, _) => "@takeSxV",
            DropSxV(_, _) => "@dropSxV",
            //
            // Arithmetic
            //
            NegS(_) => "@negS",
            AddSxS(_, _) => "@addSxS",
            SubSxS(_, _) => "@subSxS",
            MulSxS(_, _) => "@mulSxS",
            DivSxS(_, _) => "@divSxS",
            ModSxS(_, _) => "@modSxS",
            //
            // Logical
            //
            AndSxS(_, _) => "@andSxS",
            OrSxS(_, _) => "@orSxS",
            //
            // Comparison
            //
            NotS(_) => "@notS",
            LtSxS(_, _) => "@ltSxS",
            LeSxS(_, _) => "@leSxS",
            GtSxS(_, _) => "@gtSxS",
            GeSxS(_, _) => "@geSxS",
            EqSxS(_, _) => "@eqSxS",
            NeSxS(_, _) => "@neSxS",
        }
    }

    /// The same primitive with every operand converted by `f`, in operand order.
    pub fn map<M>(self, mut f: impl FnMut(Op) -> M) -> Prf<M> {
        match self.try_map(|op| Ok::<M, std::convert::Infallible>(f(op))) {
            Ok(prf) => prf,
            Err(never) => match never {},
        }
    }

    /// The same primitive with every operand converted by `f`, in operand order, stopping at
    /// the first error.
    pub fn try_map<M, E>(self, mut f: impl FnMut(Op) -> Result<M, E>) -> Result<Prf<M>, E> {
        use Prf::*;
        Ok(match self {
            //
            // Type conversions
            //
            ToBool(a) => ToBool(f(a)?),
            ToUsize(a) => ToUsize(f(a)?),
            ToU32(a) => ToU32(f(a)?),
            ToU64(a) => ToU64(f(a)?),
            ToI32(a) => ToI32(f(a)?),
            ToI64(a) => ToI64(f(a)?),
            ToF32(a) => ToF32(f(a)?),
            ToF64(a) => ToF64(f(a)?),
            //
            // Array operations
            //
            DimA(a) => DimA(f(a)?),
            ShapeA(a) => ShapeA(f(a)?),
            SelVxA(a, b) => SelVxA(f(a)?, f(b)?),
            ReshapeVxA(a, b) => ReshapeVxA(f(a)?, f(b)?),
            TakeSxV(a, b) => TakeSxV(f(a)?, f(b)?),
            DropSxV(a, b) => DropSxV(f(a)?, f(b)?),
            //
            // Arithmetic
            //
            NegS(a) => NegS(f(a)?),
            AddSxS(a, b) => AddSxS(f(a)?, f(b)?),
            SubSxS(a, b) => SubSxS(f(a)?, f(b)?),
            MulSxS(a, b) => MulSxS(f(a)?, f(b)?),
            DivSxS(a, b) => DivSxS(f(a)?, f(b)?),
            ModSxS(a, b) => ModSxS(f(a)?, f(b)?),
            //
            // Logical
            //
            AndSxS(a, b) => AndSxS(f(a)?, f(b)?),
            OrSxS(a, b) => OrSxS(f(a)?, f(b)?),
            //
            // Comparison
            //
            NotS(a) => NotS(f(a)?),
            LtSxS(a, b) => LtSxS(f(a)?, f(b)?),
            LeSxS(a, b) => LeSxS(f(a)?, f(b)?),
            GtSxS(a, b) => GtSxS(f(a)?, f(b)?),
            GeSxS(a, b) => GeSxS(f(a)?, f(b)?),
            EqSxS(a, b) => EqSxS(f(a)?, f(b)?),
            NeSxS(a, b) => NeSxS(f(a)?, f(b)?),
        })
    }

    /// The operands, in order.
    pub fn operands(&self) -> impl Iterator<Item = &Op> {
        let (a, b) = self.split();
        std::iter::once(a).chain(b)
    }

    /// The operands, in order, mutably.
    pub fn operands_mut(&mut self) -> impl Iterator<Item = &mut Op> {
        use Prf::*;
        let (a, b) = match self {
            ToBool(a) | ToUsize(a) | ToU32(a) | ToU64(a) | ToI32(a) | ToI64(a) | ToF32(a)
            | ToF64(a) | DimA(a) | ShapeA(a) | NegS(a) | NotS(a) => (a, None),
            SelVxA(a, b)
            | ReshapeVxA(a, b)
            | TakeSxV(a, b)
            | DropSxV(a, b)
            | AddSxS(a, b)
            | SubSxS(a, b)
            | MulSxS(a, b)
            | DivSxS(a, b)
            | ModSxS(a, b)
            | AndSxS(a, b)
            | OrSxS(a, b)
            | LtSxS(a, b)
            | LeSxS(a, b)
            | GtSxS(a, b)
            | GeSxS(a, b)
            | EqSxS(a, b)
            | NeSxS(a, b) => (a, Some(b)),
        };
        std::iter::once(a).chain(b)
    }

    /// The first operand, and the second one for binary primitives.
    fn split(&self) -> (&Op, Option<&Op>) {
        use Prf::*;
        match self {
            ToBool(a) | ToUsize(a) | ToU32(a) | ToU64(a) | ToI32(a) | ToI64(a) | ToF32(a)
            | ToF64(a) | DimA(a) | ShapeA(a) | NegS(a) | NotS(a) => (a, None),
            SelVxA(a, b)
            | ReshapeVxA(a, b)
            | TakeSxV(a, b)
            | DropSxV(a, b)
            | AddSxS(a, b)
            | SubSxS(a, b)
            | MulSxS(a, b)
            | DivSxS(a, b)
            | ModSxS(a, b)
            | AndSxS(a, b)
            | OrSxS(a, b)
            | LtSxS(a, b)
            | LeSxS(a, b)
            | GtSxS(a, b)
            | GeSxS(a, b)
            | EqSxS(a, b)
            | NeSxS(a, b) => (a, Some(b)),
        }
    }
}

impl ParseNode for Prf<Box<ParseExpr>> {
    /// `@addSxS(a, b)`.
    fn show(&self, p: &mut ParsePrinter) {
        p.write(&format!("{}(", self.nameof()));
        for (i, arg) in self.operands().enumerate() {
            if i > 0 {
                p.write(", ");
            }
            arg.show(p);
        }
        p.write(")");
    }

    /// None of its own: each operand.
    fn validate(&self) {
        self.operands().for_each(|op| op.validate());
    }
}

impl<I: Inv> Node<I> for Prf<VarId> {
    /// Uses each operand, in order.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        for a in self.operands() {
            v.visit_use(*a);
        }
    }

    /// Uses each operand, in order.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        for a in self.operands_mut() {
            v.visit_use_mut(a);
        }
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        self.clone().map(|v| c.use_(v))
    }

    /// `@addSxS(a, b)`: the primitive's name and its operands.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let args: Vec<VarId> = self.operands().copied().collect();
        p.write(&format!("{}({})", self.nameof(), p.vars(&args)));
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
impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Prf<VarId> {
    type Out = Prf<VarId>;

    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, _: &mut R, _: VarId) -> Prf<VarId> {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_keeps_the_variant_and_operand_order() {
        let mut seen = Vec::new();
        let prf = Prf::SubSxS(1, 2).map(|x| {
            seen.push(x);
            x * 10
        });
        assert_eq!(prf, Prf::SubSxS(10, 20));
        assert_eq!(seen, [1, 2]);
        assert_eq!(
            Prf::NegS(3).map(|x| x.to_string()),
            Prf::NegS("3".to_string())
        );
    }

    #[test]
    fn try_map_stops_at_the_first_error() {
        let mut calls = 0;
        let result = Prf::AddSxS(1, 2).try_map(|x| {
            calls += 1;
            if x == 1 { Err("bad") } else { Ok(x) }
        });
        assert_eq!(result, Err("bad"));
        assert_eq!(calls, 1);
        assert_eq!(Prf::DimA(4).try_map(Ok::<_, ()>), Ok(Prf::DimA(4)));
    }

    #[test]
    fn operands_in_order() {
        assert_eq!(Prf::SelVxA(1, 2).operands().collect::<Vec<_>>(), [&1, &2]);
        assert_eq!(Prf::NotS(7).operands().collect::<Vec<_>>(), [&7]);

        let mut prf = Prf::LtSxS(1, 2);
        for op in prf.operands_mut() {
            *op += 1;
        }
        assert_eq!(prf, Prf::LtSxS(2, 3));
        assert_eq!(prf.nameof(), "@ltSxS");
    }
}
