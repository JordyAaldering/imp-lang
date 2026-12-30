//! # Analyse type patterns (`typepattern::analyse`)
//!
//! Makes pattern variables usable in function bodies. For each pattern variable in the
//! parameter types, generates `Let`s at the start of the body that compute its value from the
//! parameters, using `common::derivation`.
//!
//! **Runs:** after `typepattern::validate`, before `typecheck::validate_intrinsics`. **Input:**
//! `Program<Untyped>`.
//! **Requires:** every signature derives (`typepattern::validate`).
//! **Establishes:** every `VarKind::PatternVar` has a `Let` at the start of the body, in
//! derivation order, computed from its defining occurrence, or is replaced by an equal
//! variable. Both make it a `Local`. A shape variable has rank 1.
//!
//! ## Example
//!
//! ```imp
//! fn sel(usize[o] idx, i32[o:oshp, i:ishp] arr) -> i32[i:ishp] { ... }
//! // the first `Let`s of the body after typepattern::analyse, one per operation:
//! _4 = 0; _5 = [_4]; _6 = @shapeA(idx); o = @selVxA(_5, _6);
//! _8 = 0; _9 = @shapeA(arr); _10 = @dropSxV(_8, _9); oshp = @takeSxV(o, _10);
//! _12 = @dimA(arr); i = @subSxS(_12, o);
//! _14 = @shapeA(arr); _15 = @dropSxV(o, _14); ishp = @takeSxV(i, _15);
//! ```
//!
//! ## Edge cases
//!
//! - Checking occurrences (`i32[n,n]`) get no `Let`: dispatch checks them before the body
//!   runs.
//! - Wildcards (`_`, `_:_`) and constant extents define nothing.
//! - A parameter used in a pattern (a value occurrence) defines nothing: it is in scope
//!   already. `t(usize[k] shp, i32[k:shp, _:_] a)` assigns only `k`. A count read from a
//!   parameter is the parameter, or `@selVxA([0], @shapeA(p))` for the length of a vector.
//! - A measure equal to the definition of a number variable assigned earlier is read from
//!   that variable, so a slice's count is `o`, not its computation. The length of a vector
//!   parameter `v` equals its first extent, so in `u(usize[k] v, i32[_:v, m] a)` the index
//!   of `m` reads `k`. Likewise, two boundaries cancel in a segment's length when one holds
//!   `Elems(v)` and the other `Extent(v, Front(0))`.
//! - A variable whose whole measure equals an earlier one gets no `Let`, because the flat form
//!   has no copies. In `u(usize[k] v, i32[d:v, m] a)`, `d` equals `k`, so `k` replaces `d` in
//!   the body, the parameter types, the return type, `pattern_vars` and the annotations. The
//!   unused `d` stays in `vars` as a `Local` of type `usize`, because every variable needs a
//!   type.
//! - A segment spanning the whole argument is `@dimA`/`@shapeA` of it, not a slice.
//! - The `Let`s carry no annotation and have the span of the parameter they read.
//!
//! ## Implementation
//!
//! Per fundef, `derive` gives each variable's defining measure in `defs`, in an order where
//! each reads only earlier ones. `Prelude` turns a measure into an expression: a number
//! (`@dimA`, an extent of `@shapeA`, or a segment's length) or, for a variable used as a
//! segment's shape, a slice `@takeSxV(count, @dropSxV(start, @shapeA(a)))`. A `Back(l)`
//! boundary is `@subSxS(@dimA(a), l)`. `Substitute` then applies the replaced variables. Never
//! reports an error.

use std::collections::{HashMap, HashSet};

use crate::common::derivation::{AxisRef, Len, Measure, derive};
use crate::prelude::*;

pub fn analyse(program: &mut Program<Untyped>, _ctx: &Ctx) -> Result<(), Vec<Diagnostic>> {
    for fundef in program.fundefs.iter_mut() {
        analyse_fundef(fundef);
    }
    Ok(())
}

/// Prepends to the body the `Let`s of the pattern variables of the parameters, in `derive`'s
/// definition order, and replaces the variables that equal an earlier one.
fn analyse_fundef(fundef: &mut Fundef<Untyped>) {
    phase_log!("analysing type patterns of {}", fundef.name);

    let params: Vec<_> = (fundef.params.iter())
        .map(|param| (param.var, &param.ty))
        .collect();
    let d = derive(&params).expect("typepattern::validate rejects underivable signatures");
    let shapes = shape_vars(&fundef.params);
    let mut prelude = Prelude {
        params: &fundef.params,
        vars: &mut fundef.vars,
        numbers: Vec::new(),
        lets: Vec::new(),
    };
    let mut replaced = HashMap::new();
    for (&var, m) in &d.defs {
        let arg = arg_of(m);
        if prelude.params.iter().any(|p| p.var == var) {
            // A parameter defines nothing, but a measure equal to it reads the parameter.
            if !shapes.contains(&var) {
                prelude.numbers.push((var, m.clone()));
            }
            continue;
        }
        let is_shape = shapes.contains(&var);
        let term = if is_shape {
            prelude.shape(m)
        } else {
            prelude.num(m)
        };
        prelude.vars[var].kind = VarKind::Local;
        let value = match term {
            Term::Rhs(rhs) => {
                prelude.let_(arg, var, rhs);
                var
            }
            Term::Var(equal) => {
                let usize_scalar = ValueType::Array(Type::scalar(BaseType::Usize));
                prelude.vars[var].ty = TypeState::Known(usize_scalar);
                replaced.insert(var, equal);
                equal
            }
        };
        if !is_shape {
            prelude.numbers.push((value, m.clone()));
        }
    }
    let lets = prelude.lets;
    fundef.body.stmts.splice(0..0, lets);
    Substitute(replaced).fundef(fundef);

    assert!(
        (fundef.vars.iter_enumerated()).all(|(_, info)| info.kind != VarKind::PatternVar),
        "{}: every pattern variable is defined or replaced",
        fundef.name
    );
}

/// The variables used as a segment's shape in `params`.
fn shape_vars(params: &[Param]) -> HashSet<VarId> {
    let items = params.iter().flat_map(|p| p.ty.shape.0.iter());
    (items.filter_map(|item| match item {
        AxisPattern::Segment { shp: Some(s), .. } => Some(*s),
        _ => None,
    }))
    .collect()
}

/// Replaces each variable in the map by the equal variable it maps to.
struct Substitute(HashMap<VarId, VarId>);

impl Substitute {
    fn var(&self, v: VarId) -> VarId {
        self.0.get(&v).copied().unwrap_or(v)
    }

    /// Applies the map to the body, and by hand to everything else that names a variable.
    fn fundef(mut self, f: &mut Fundef<Untyped>) {
        for param in &mut f.params {
            param.ty = param.ty.map_vars(|&v| self.var(v));
        }
        f.ret = f.ret.map_vars(|&v| self.var(v));
        for v in f.pattern_vars.values_mut() {
            *v = self.var(*v);
        }
        for annotation in &mut f.annotations {
            annotation.var = self.var(annotation.var);
        }
        self.visit_block_mut(&mut f.body);
    }
}

impl VisitMut<Untyped> for Substitute {
    /// An operand that is a replaced variable becomes the equal variable.
    fn visit_use_mut(&mut self, v: &mut VarId) {
        *v = self.var(*v);
    }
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

/// The value of a measure: a variable that holds it already, or the expression computing it.
enum Term {
    Var(VarId),
    Rhs(Expr<Untyped>),
}

fn prf(prf: Prf<VarId>) -> Term {
    Term::Rhs(Expr::Prf(prf))
}

/// Builds the `Let`s that define the pattern variables. Operands are emitted left to right.
struct Prelude<'a> {
    params: &'a [Param],
    vars: &'a mut Vars<Untyped>,
    /// The number variables defined so far, with their definitions: a measure equal to one
    /// of these is read from the variable.
    numbers: Vec<(VarId, Measure)>,
    /// The `Let`s so far, in order.
    lets: Vec<Stmt<Untyped>>,
}

impl Prelude<'_> {
    /// Appends `lhs = rhs`, with the span of parameter `arg`.
    fn let_(&mut self, arg: usize, lhs: VarId, rhs: Expr<Untyped>) {
        let span = self.params[arg].span;
        self.lets.push(Stmt::Let(Let { lhs, rhs, span }));
    }

    /// The variable holding `term`; an expression is assigned to a fresh temporary.
    fn var(&mut self, arg: usize, term: Term) -> VarId {
        match term {
            Term::Var(v) => v,
            Term::Rhs(rhs) => {
                let span = self.params[arg].span;
                let lhs = self.vars.fresh(None, VarKind::Local, span);
                self.let_(arg, lhs, rhs);
                lhs
            }
        }
    }

    fn usize(&self, k: usize) -> Term {
        Term::Rhs(Expr::Const(Const::Usize(k)))
    }

    fn dim(&self, arg: usize) -> Term {
        prf(Prf::DimA(self.params[arg].var))
    }

    fn shape_of(&self, arg: usize) -> Term {
        prf(Prf::ShapeA(self.params[arg].var))
    }

    /// `m` read as a number: the variable it defines if defined already, else computed.
    fn num(&mut self, m: &Measure) -> Term {
        let arg = arg_of(m);
        let key = as_number(m);
        if let Some(&(var, _)) = (self.numbers.iter()).find(|(_, def)| as_number(def) == key) {
            return Term::Var(var);
        }
        match m {
            Measure::Rank(a) => self.dim(*a),
            Measure::Extent(a, axis) => {
                let index = self.index(*a, axis);
                let elems = vec![self.var(arg, index)];
                let idx = self.var(arg, Term::Rhs(Expr::Array(Array { elems })));
                let shp = self.shape_of(*a);
                let shp = self.var(arg, shp);
                prf(Prf::SelVxA(idx, shp))
            }
            Measure::Segment { arg, start, end } => self.length(*arg, start, end),
            Measure::Value(a) => Term::Var(self.params[*a].var),
            // The first extent (`as_number`).
            Measure::Elems(_) => self.num(&key),
        }
    }

    /// Segment `m` as a shape: the whole shape, or a slice of it.
    fn shape(&mut self, m: &Measure) -> Term {
        let Measure::Segment { arg, start, end } = m else {
            unreachable!("a shape variable that is not a parameter is defined by a segment");
        };
        let arg = *arg;
        if start.is_front_zero() && end.is_back_zero() {
            return self.shape_of(arg);
        }
        let count = self.num(m);
        let count = self.var(arg, count);
        let start = self.index(arg, start);
        let start = self.var(arg, start);
        let shp = self.shape_of(arg);
        let shp = self.var(arg, shp);
        let dropped = self.var(arg, prf(Prf::DropSxV(start, shp)));
        prf(Prf::TakeSxV(count, dropped))
    }

    /// The sum of `l`'s constant and its measures read as numbers.
    fn len(&mut self, arg: usize, l: &Len) -> Term {
        let mut measures = l.plus.iter();
        let mut sum = match measures.next() {
            Some(m) if l.axes == 0 => self.num(m),
            _ => {
                measures = l.plus.iter();
                self.usize(l.axes)
            }
        };
        for m in measures {
            let x = self.var(arg, sum);
            let y = self.num(m);
            let y = self.var(arg, y);
            sum = prf(Prf::AddSxS(x, y));
        }
        sum
    }

    /// The absolute index of boundary `axis` of argument `arg`.
    fn index(&mut self, arg: usize, axis: &AxisRef) -> Term {
        match axis {
            AxisRef::Front(l) => self.len(arg, l),
            AxisRef::Back(_) if axis.is_back_zero() => self.dim(arg),
            AxisRef::Back(l) => {
                let dim = self.dim(arg);
                let dim = self.var(arg, dim);
                let len = self.len(arg, l);
                let len = self.var(arg, len);
                prf(Prf::SubSxS(dim, len))
            }
        }
    }

    /// The number of axes between `start` and `end` of argument `arg`, without the common
    /// part of two boundaries on the same side.
    fn length(&mut self, arg: usize, start: &AxisRef, end: &AxisRef) -> Term {
        let diff = match (start, end) {
            (AxisRef::Front(s), AxisRef::Front(e)) => minus(e, s),
            (AxisRef::Back(s), AxisRef::Back(e)) => minus(s, e),
            _ => None,
        };
        if let Some(l) = diff {
            return self.len(arg, &l);
        }
        let end = self.index(arg, end);
        if start.is_front_zero() {
            return end;
        }
        let end = self.var(arg, end);
        let start = self.index(arg, start);
        let start = self.var(arg, start);
        prf(Prf::SubSxS(end, start))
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
