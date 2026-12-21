//! # Sort overloads (`SO`)
//!
//! Sorts the UDFs of every family by how precisely their parameters are defined. For example,
//! `i32[5]` is more precise than `i32[_]`, which is more precise than `i32[_:_]`. `TI` and the
//! dispatch wrappers try a family's UDFs in this order, so the first match is the most precise.
//!
//! **Runs:** after `VO`, before `TI`. **Input:** `Program<I>`, any invariant, so it can run again
//! on `Program<Typed>`.
//! **Establishes:** `Program::families` lists every family's UDFs most precise first.
//!
//! ## Example
//!
//! When a function has several parameters, two UDFs can be disjoint:
//!
//! ```imp
//! fn foo(i32 x, i32[d>0:shp] y) -> i32 { ... }
//! fn foo(i32[d>0:shp] x, i32 y) -> i32 { ... }
//! ```
//!
//! `x` of the first UDF is more precise, but `y` of the second is. Conceptually the order is a
//! directed acyclic graph; it is kept as a flat list with an arbitrary order between disjoint
//! UDFs, because two disjoint UDFs never both match.
//!
//! ## Implementation
//!
//! A `sort_by` per family, comparing the parameters' `ShapeKnowledge` pairwise.
//!
//! ## Limitations
//!
//! - A mock: it only compares the shape knowledge of each parameter, not the actual extents or
//!   repeated pattern variables, and the comparator is not a total order (TODO.md).
//! - Panics when two UDFs have no clear ordering instead of reporting a diagnostic.

use std::cmp::Ordering;

use crate::{
    ast::{Fundef, Inv, Param, Program},
    diag::Diagnostic,
    driver::Ctx,
    phase::phase_log,
};

pub fn sort_overloads<I: Inv>(p: &mut Program<I>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let Program { fundefs, families } = p;
    for ((name, signature), udfs) in families.iter_mut() {
        if udfs.len() <= 1 {
            continue;
        }
        phase_log!("sorting the UDFs of `{name}` with base signature {signature:?}");
        udfs.sort_by(|a, b| compare(&fundefs[*a], &fundefs[*b]));
        phase_log!(
            "sorted:\n{}",
            udfs.iter()
                .map(|udf| show_params(&fundefs[*udf]))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    Ok(())
}

/// `name(i32[n], i32)`, with pattern variables shown as `#<index>`.
fn show_params<I: Inv>(f: &Fundef<I>) -> String {
    let params: Vec<String> = f
        .params
        .iter()
        .map(|p| p.ty.map_vars(|v| format!("#{}", v.index())).to_string())
        .collect();
    format!("{}({})", f.name, params.join(", "))
}

/// The order of two UDFs, see `compare_args`. Panics if there is no clear ordering.
fn compare<I: Inv>(a: &Fundef<I>, b: &Fundef<I>) -> Ordering {
    compare_args(&a.params, &b.params).unwrap_or_else(|| {
        panic!(
            "No clear ordering between `{}` and `{}`",
            show_params(a),
            show_params(b)
        )
    })
}

/// Less if at least one parameter of `a` is more precise than the corresponding parameter of
/// `b`, and no parameter of `b` is more precise than the corresponding one of `a`.
///
/// Greater if at least one parameter of `b` is more precise than the corresponding parameter of
/// `a`, and no parameter of `a` is more precise than the corresponding one of `b`.
///
/// Equal if `a` and `b` are disjoint. `None` if every parameter is equally precise.
fn compare_args(a_params: &[Param], b_params: &[Param]) -> Option<Ordering> {
    debug_assert_eq!(a_params.len(), b_params.len());

    let mut ord = None;

    for (a_param, b_param) in a_params.iter().zip(b_params.iter()) {
        let a_shape = a_param.ty.shape.shape_knowledge();
        let b_shape = b_param.ty.shape.shape_knowledge();

        if a_shape < b_shape {
            // `a` is more precise than `b` in this parameter.
            ord = match ord {
                // A previous parameter was more precise in the other direction: disjoint.
                Some(Ordering::Greater) => Some(Ordering::Equal),
                // Already more precise in this direction, or already disjoint.
                Some(o) => Some(o),
                None => Some(Ordering::Less),
            };
        } else if b_shape < a_shape {
            // `b` is more precise than `a` in this parameter.
            ord = match ord {
                // A previous parameter was more precise in the other direction: disjoint.
                Some(Ordering::Less) => Some(Ordering::Equal),
                // Already more precise in this direction, or already disjoint.
                Some(o) => Some(o),
                None => Some(Ordering::Greater),
            };
        } else {
            // Equally precise: the ordering does not change.
        }
    }

    ord
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{
        index_vec::{FundefId, Idx, VarId},
        span::Span,
        ty::{AxisPattern, BaseType, Extent, Type},
    };
    use parameterized::parameterized;

    fn param(axes: Vec<AxisPattern<VarId>>) -> Param {
        Param {
            var: VarId::new(0, FundefId::new(0)),
            ty: Type::new(BaseType::I32, axes),
            span: Span::new(0, 0),
        }
    }

    #[parameterized(
        p1 = { vec![AxisPattern::Extent(Extent::Const(1))] },
        p2 = { vec![AxisPattern::Extent(Extent::Any)] },
    )]
    fn test_sort_overload(p1: Vec<AxisPattern<VarId>>, p2: Vec<AxisPattern<VarId>>) {
        let a_params = vec![param(p1)];
        let b_params = vec![param(p2)];

        let ord = compare_args(&a_params, &b_params);
        assert_eq!(ord, Some(Ordering::Less));
        let ord = compare_args(&b_params, &a_params);
        assert_eq!(ord, Some(Ordering::Greater));
    }

    #[test]
    fn families_are_sorted_most_precise_first() {
        let src = "\
fn foo(i32[d:s] a) -> i32 { 0i32 }
fn foo(i32[n] a) -> i32 { 0i32 }
fn foo(i32[5] a) -> i32 { 0i32 }";
        let ctx = Ctx::new("IMPtest");
        let mut ast = crate::parse::scanparse(src, &ctx).unwrap();
        crate::tp::validate_tp(&mut ast, &ctx).unwrap();
        crate::tp::analyse_tp(&mut ast, &ctx).unwrap();
        let mut p = crate::lower::lower(ast, &ctx).unwrap();
        sort_overloads(&mut p, &ctx).unwrap();
        let udfs: Vec<usize> = p.families[0].iter().map(|f| f.index()).collect();
        assert_eq!(udfs, [2, 1, 0]);
    }
}
