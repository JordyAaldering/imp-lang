//! # Analyse type patterns (`ATP`)
//!
//! Makes pattern variables usable in function bodies. For each pattern variable in the
//! parameter types, generates an assignment in the fundef's shape prelude that computes its
//! value from the parameters, using `common::derivation`.
//!
//! **Runs:** after `CTP`, before `LOWER`. **Input:** `ast::ParseProgram`.
//! **Requires:** every signature derives (`CTP`).
//! **Establishes:** every pattern variable of the parameters that is not itself a parameter is
//! assigned in `shape_prelude`, in derivation order, from its defining occurrence; a shape
//! variable has rank 1.
//!
//! ## Example
//!
//! ```imp
//! fn sel(usize[o] idx, i32[o:oshp, i:ishp] arr) -> i32[i:ishp] { ... }
//! // shape prelude after ATP:
//! let o = @selVxA([0], @shapeA(idx));
//! let oshp = @takeSxV(o, @dropSxV(0, @shapeA(arr)));
//! let i = @subSxS(@dimA(arr), o);
//! let ishp = @takeSxV(i, @dropSxV(o, @shapeA(arr)));
//! ```
//!
//! ## Edge cases
//!
//! - Checking occurrences (`i32[n,n]`) are not in the prelude: dispatch checks them before
//!   the body runs.
//! - Wildcards (`_`, `_:_`) and constant extents define nothing.
//! - A parameter used in a pattern (a value occurrence, D7) defines nothing: it is in scope
//!   already. `t(usize[k] shp, i32[k:shp, _:_] a)` assigns only `k`. A count read from a
//!   parameter is the parameter, or `@selVxA([0], @shapeA(p))` for the length of a vector.
//! - A measure equal to the definition of a number variable assigned earlier is read from
//!   that variable, so a slice's count is `o`, not its computation. The length of a vector
//!   parameter `v` equals its first extent, so in `u(usize[k] v, i32[_:v, m] a)` the index
//!   of `m` reads `k`. Likewise, two boundaries cancel in a segment's length when one holds
//!   `Elems(v)` and the other `Extent(v, Front(0))`.
//! - A segment spanning the whole argument is `@dimA`/`@shapeA` of it, not a slice.
//! - The prelude's assignments carry no annotation and have the span of the parameter they
//!   read.
//!
//! ## Implementation
//!
//! Per fundef, `derive` gives each variable's defining measure in `defs`, in an order where
//! each reads only earlier ones. `Prelude` turns a measure into an expression (D6): a number
//! (`@dimA`, an extent of `@shapeA`, or a segment's length) or, for a variable used as a
//! segment's shape, a slice `@takeSxV(count, @dropSxV(start, @shapeA(a)))`. A `Back(l)`
//! boundary is `@subSxS(@dimA(a), l)`. Return types are not inspected. Never reports an
//! error.

use std::collections::HashSet;

use crate::{
    ast::{
        Const, ParseArray, ParseBinder, ParseExpr, ParseExprKind, ParseFundef, ParseLet,
        ParseParam, ParsePattern, ParseProgram, Prf,
    },
    common::{
        derivation::{AxisRef, Len, Measure, derive},
        symbol::Symbol,
        ty::AxisPattern,
    },
    diag::Diagnostic,
    driver::Ctx,
    phase::phase_log,
};

pub fn analyse_tp(program: &mut ParseProgram, _ctx: &Ctx) -> Result<(), Vec<Diagnostic>> {
    for fundef in &mut program.fundefs {
        analyse_fundef(fundef);
    }
    Ok(())
}

/// Replaces `fundef.shape_prelude` with one assignment per pattern variable of the parameters,
/// in `derive`'s definition order.
fn analyse_fundef(fundef: &mut ParseFundef) {
    phase_log!("analysing type patterns of {}", fundef.name);

    let params: Vec<_> = (fundef.params.iter())
        .map(|param| (param.name, &param.ty))
        .collect();
    let d = derive(&params).expect("CTP rejects underivable signatures");
    let shapes = shape_vars(&fundef.params);
    let mut prelude = Prelude {
        params: &fundef.params,
        numbers: Vec::new(),
    };
    let mut lets = Vec::new();
    for (&name, m) in &d.defs {
        let span = prelude.params[arg_of(m)].span;
        if prelude.params.iter().any(|p| p.name == name) {
            // A parameter defines nothing (D7), but a measure equal to it reads the parameter.
            if !shapes.contains(&name) {
                prelude.numbers.push((name, m.clone()));
            }
            continue;
        }
        let rhs = if shapes.contains(&name) {
            prelude.shape(m)
        } else {
            let rhs = prelude.num(m);
            prelude.numbers.push((name, m.clone()));
            rhs
        };
        lets.push(ParseLet {
            pat: ParsePattern::Binder(ParseBinder {
                name,
                ty: None,
                span,
            }),
            rhs,
            span,
        });
    }
    fundef.shape_prelude = lets;
}

/// The names used as a segment's shape in `params`.
fn shape_vars(params: &[ParseParam]) -> HashSet<Symbol> {
    let items = params.iter().flat_map(|p| p.ty.shape.0.iter());
    (items.filter_map(|item| match item {
        AxisPattern::Segment { shp: Some(s), .. } => Some(*s),
        _ => None,
    }))
    .collect()
}

/// The argument that `m` measures.
fn arg_of(m: &Measure) -> usize {
    match m {
        Measure::Rank(a)
        | Measure::Extent(a, _)
        | Measure::Segment { arg: a, .. }
        | Measure::Value(a)
        | Measure::Elems(a) => *a,
    }
}

/// `m` as the measure of the number it reads: a vector parameter's elements, read as a number,
/// are its first extent, so `Elems(p)` and `Extent(p, Front(0))` find the same variable.
fn as_number(m: &Measure) -> Measure {
    match m {
        Measure::Elems(a) => Measure::Extent(*a, AxisRef::Front(Len::default())),
        _ => m.clone(),
    }
}

/// Builds the expressions of the prelude, which refer to the parameters by name.
struct Prelude<'a> {
    params: &'a [ParseParam],
    /// The number variables assigned so far, with their definitions: a measure equal to one
    /// of these is read from the variable.
    numbers: Vec<(Symbol, Measure)>,
}

impl Prelude<'_> {
    /// An expression of `kind` with the span of parameter `arg`.
    fn e(&self, arg: usize, kind: ParseExprKind) -> ParseExpr {
        ParseExpr {
            kind,
            span: self.params[arg].span,
        }
    }

    fn prf(&self, arg: usize, prf: Prf<Box<ParseExpr>>) -> ParseExpr {
        self.e(arg, ParseExprKind::Prf(prf))
    }

    fn usize(&self, arg: usize, k: usize) -> ParseExpr {
        self.e(arg, ParseExprKind::Const(Const::Usize(k)))
    }

    fn dim(&self, arg: usize) -> ParseExpr {
        let var = self.e(arg, ParseExprKind::Var(self.params[arg].name));
        self.prf(arg, Prf::DimA(Box::new(var)))
    }

    fn shape_of(&self, arg: usize) -> ParseExpr {
        let var = self.e(arg, ParseExprKind::Var(self.params[arg].name));
        self.prf(arg, Prf::ShapeA(Box::new(var)))
    }

    fn sub(&self, arg: usize, x: ParseExpr, y: ParseExpr) -> ParseExpr {
        self.prf(arg, Prf::SubSxS(Box::new(x), Box::new(y)))
    }

    /// `m` read as a number: the variable it defines if assigned already, else computed.
    fn num(&self, m: &Measure) -> ParseExpr {
        let arg = arg_of(m);
        let key = as_number(m);
        if let Some((name, _)) = (self.numbers.iter()).find(|(_, def)| as_number(def) == key) {
            return self.e(arg, ParseExprKind::Var(*name));
        }
        match m {
            Measure::Rank(a) => self.dim(*a),
            Measure::Extent(a, axis) => {
                let idx = self.e(
                    arg,
                    ParseExprKind::Array(ParseArray {
                        elems: vec![self.index(*a, axis)],
                    }),
                );
                self.prf(arg, Prf::SelVxA(Box::new(idx), Box::new(self.shape_of(*a))))
            }
            Measure::Segment { arg, start, end } => self.length(*arg, start, end),
            Measure::Value(a) => self.e(arg, ParseExprKind::Var(self.params[*a].name)),
            Measure::Elems(a) => {
                let idx = self.e(
                    arg,
                    ParseExprKind::Array(ParseArray {
                        elems: vec![self.usize(arg, 0)],
                    }),
                );
                self.prf(arg, Prf::SelVxA(Box::new(idx), Box::new(self.shape_of(*a))))
            }
        }
    }

    /// Segment `m` as a shape: the whole shape, or a slice of it.
    fn shape(&self, m: &Measure) -> ParseExpr {
        let Measure::Segment { arg, start, end } = m else {
            unreachable!("a shape variable that is not a parameter is defined by a segment");
        };
        let arg = *arg;
        let zero = Len::default();
        if *start == AxisRef::Front(zero.clone()) && *end == AxisRef::Back(zero) {
            return self.shape_of(arg);
        }
        let dropped = self.prf(
            arg,
            Prf::DropSxV(
                Box::new(self.index(arg, start)),
                Box::new(self.shape_of(arg)),
            ),
        );
        self.prf(arg, Prf::TakeSxV(Box::new(self.num(m)), Box::new(dropped)))
    }

    /// The sum of `l`'s constant and its measures read as numbers.
    fn len(&self, arg: usize, l: &Len) -> ParseExpr {
        let mut terms: Vec<_> = l.plus.iter().map(|m| self.num(m)).collect();
        if l.axes > 0 || terms.is_empty() {
            terms.insert(0, self.usize(arg, l.axes));
        }
        let first = terms.remove(0);
        (terms.into_iter()).fold(first, |x, y| {
            self.prf(arg, Prf::AddSxS(Box::new(x), Box::new(y)))
        })
    }

    /// The absolute index of boundary `axis` of argument `arg`.
    fn index(&self, arg: usize, axis: &AxisRef) -> ParseExpr {
        match axis {
            AxisRef::Front(l) => self.len(arg, l),
            AxisRef::Back(l) if *l == Len::default() => self.dim(arg),
            AxisRef::Back(l) => self.sub(arg, self.dim(arg), self.len(arg, l)),
        }
    }

    /// The number of axes between `start` and `end` of argument `arg`, without the common
    /// part of two boundaries on the same side.
    fn length(&self, arg: usize, start: &AxisRef, end: &AxisRef) -> ParseExpr {
        let diff = match (start, end) {
            (AxisRef::Front(s), AxisRef::Front(e)) => minus(e, s),
            (AxisRef::Back(s), AxisRef::Back(e)) => minus(s, e),
            _ => None,
        };
        if let Some(l) = diff {
            return self.len(arg, &l);
        }
        let end = self.index(arg, end);
        if *start == AxisRef::Front(Len::default()) {
            return end;
        }
        self.sub(arg, end, self.index(arg, start))
    }
}

/// `big - small`, when `small`'s measures are the first of `big`'s, read as numbers
/// (`as_number`).
fn minus(big: &Len, small: &Len) -> Option<Len> {
    let prefix = (big.plus.iter().zip(&small.plus)).all(|(b, s)| as_number(b) == as_number(s));
    if big.axes < small.axes || big.plus.len() < small.plus.len() || !prefix {
        return None;
    }
    Some(Len {
        axes: big.axes - small.axes,
        plus: big.plus[small.plus.len()..].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Elems(v)` and `Extent(v, Front(0))` cancel in a length. No signature derives such a
    /// pair of boundaries today, so this tests `minus` directly.
    #[test]
    fn minus_reads_measures_as_numbers() {
        let elems = Len {
            axes: 2,
            plus: vec![Measure::Elems(0), Measure::Rank(1)],
        };
        let extent = Len {
            axes: 1,
            plus: vec![Measure::Extent(0, AxisRef::Front(Len::default()))],
        };
        let rest = Len {
            axes: 1,
            plus: vec![Measure::Rank(1)],
        };
        assert_eq!(minus(&elems, &extent), Some(rest));
        assert_eq!(minus(&extent, &elems), None);
    }
}
