//! # Sort overloads (`typecheck::sort_overloads`)
//!
//! Sorts the UDFs of every family by how precisely their parameters are defined. For example,
//! `i32[5]` is more precise than `i32[_]`, which is more precise than `i32[_:_]`.
//! `typecheck::type_infer` and the dispatch wrappers try a family's UDFs in this order, so the
//! first match is the most precise.
//!
//! **Runs:** after `typecheck::validate_overloads`, before `typecheck::type_infer`. **Input:**
//! `Program<I>`, any invariant, so it can run again on `Program<Typed>`.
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
//! directed acyclic graph; it is kept as a flat list, a linear extension of that graph. Ties
//! among UDFs that are ready to be placed are broken by source order.
//!
//! ## Implementation
//!
//! A topological sort per family (`topological_order`): compare every pair of UDFs by their
//! parameters' `ShapeKnowledge`, then repeatedly take the earliest UDF in source order that no
//! remaining UDF is more precise than. Deterministic, and does not need the comparison to be a
//! total order.
//!
//! ## Limitations
//!
//! - A mock: it only compares the shape knowledge of each parameter, not the actual extents or
//!   repeated pattern variables.
//! - Panics when two UDFs have no clear ordering instead of reporting a diagnostic.

use std::cmp::Ordering;

use crate::prelude::*;

pub fn sort_overloads<I: Inv>(p: &mut Program<I>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let Program { fundefs, families } = p;
    for ((name, signature), udfs) in families.iter_mut() {
        if udfs.len() <= 1 {
            continue;
        }
        phase_log!("sorting the UDFs of `{name}` with base signature {signature:?}");
        *udfs = topological_order(udfs, |a, b| compare(&fundefs[*a], &fundefs[*b]));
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

/// A linear extension of the "more precise than" relation given by `cmp` (`Less`: the first is
/// more precise; `Equal`: unordered). Among the items that no remaining item is more precise
/// than, the earliest in `items` goes first, so unordered items keep their relative order.
///
/// Compares every pair once, so a `cmp` that panics on a pair with no clear ordering panics for
/// any such pair. Panics if the relation has a cycle, which a per-parameter product order cannot.
fn topological_order<T: Copy>(items: &[T], cmp: impl Fn(&T, &T) -> Ordering) -> Vec<T> {
    let n = items.len();
    // `preds[j]`: how many remaining items are more precise than `items[j]`.
    let mut preds = vec![0usize; n];
    // `succs[i]`: the items that `items[i]` is more precise than.
    let mut succs = vec![Vec::new(); n];
    for i in 0..n {
        for j in i + 1..n {
            match cmp(&items[i], &items[j]) {
                Ordering::Less => {
                    succs[i].push(j);
                    preds[j] += 1;
                }
                Ordering::Greater => {
                    succs[j].push(i);
                    preds[i] += 1;
                }
                Ordering::Equal => {}
            }
        }
    }

    let mut done = vec![false; n];
    let mut order = Vec::with_capacity(n);
    while order.len() < n {
        let next = (0..n)
            .find(|&i| !done[i] && preds[i] == 0)
            .expect("the \"more precise than\" relation has a cycle");
        done[next] = true;
        order.push(items[next]);
        for &j in &succs[next] {
            preds[j] -= 1;
        }
    }
    order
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
    use rstest::*;

    fn param(axes: Vec<AxisPattern<VarId>>) -> Param {
        Param {
            var: VarId::new(0, FundefId::new(0)),
            ty: Type::new(BaseType::I32, axes),
            span: Span::new(0, 0),
        }
    }

    #[rstest]
    #[case(vec![AxisPattern::Extent(Extent::Const(1))], vec![AxisPattern::Extent(Extent::Any)])]
    fn test_sort_overload(
        #[case] p1: Vec<AxisPattern<VarId>>,
        #[case] p2: Vec<AxisPattern<VarId>>,
    ) {
        let a_params = vec![param(p1)];
        let b_params = vec![param(p2)];

        let ord = compare_args(&a_params, &b_params);
        assert_eq!(ord, Some(Ordering::Less));
        let ord = compare_args(&b_params, &a_params);
        assert_eq!(ord, Some(Ordering::Greater));
    }

    /// Lower rank is more precise, equal rank is unordered.
    fn by_rank(a: &(u8, u8), b: &(u8, u8)) -> Ordering {
        a.0.cmp(&b.0)
    }

    #[test]
    fn topological_order_keeps_source_order_between_unordered_items() {
        let items = [(2, 0), (1, 1), (2, 2), (0, 3), (1, 4)];
        let order = topological_order(&items, by_rank);
        assert_eq!(order, [(0, 3), (1, 1), (1, 4), (2, 0), (2, 2)]);
    }

    #[test]
    fn topological_order_is_a_linear_extension_of_a_partial_order() {
        // Pairs ordered componentwise: `(1, 0)` and `(0, 1)` are unordered, both are more
        // precise than `(1, 1)` and less precise than `(0, 0)`.
        fn product(a: &(u8, u8), b: &(u8, u8)) -> Ordering {
            match (a.0.cmp(&b.0), a.1.cmp(&b.1)) {
                (x, y) if x == y => x,
                (Ordering::Equal, y) => y,
                (x, Ordering::Equal) => x,
                _ => Ordering::Equal,
            }
        }
        let items = [(1, 1), (1, 0), (0, 1), (0, 0)];
        let order = topological_order(&items, product);
        assert_eq!(order, [(0, 0), (1, 0), (0, 1), (1, 1)]);
    }

    #[test]
    fn families_are_sorted_most_precise_first() {
        let src = "\
fn foo(i32[d:s] a) -> i32 { 0i32 }
fn foo(i32[n] a) -> i32 { 0i32 }
fn foo(i32[5] a) -> i32 { 0i32 }";
        let ctx = Ctx::new("IMPtest");
        let mut ast = crate::parse::scanparse(src, &ctx).unwrap();
        crate::typepattern::validate(&mut ast, &ctx).unwrap();
        crate::typepattern::analyse(&mut ast, &ctx).unwrap();
        let mut p = crate::lower::lower(ast, &ctx).unwrap();
        sort_overloads(&mut p, &ctx).unwrap();
        let udfs: Vec<usize> = p.families[0].iter().map(|f| f.index()).collect();
        assert_eq!(udfs, [2, 1, 0]);
    }
}
