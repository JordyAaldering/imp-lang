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
//! When every parameter is equally precise by shape knowledge, a repeated pattern variable
//! decides: `k(i32[n] a, i32[n] b)` is an instance of `k(i32[n] a, i32[m] b)`, so it goes
//! first. Two UDFs that neither way are an instance of each other but accept some arguments in
//! common are an error:
//!
//! ```imp
//! fn f(i32[n, n, m] a) -> i32 { ... }
//! fn f(i32[n, m, m] a) -> i32 { ... }   // error: `i32[1, 1, 1]` matches both
//! fn g(i32[n] a) -> i32 { ... }
//! fn g(i32[_] a) -> i32 { ... }         // error: each accepts what the other does
//! ```
//!
//! ## Implementation
//!
//! A topological sort per family (`topological_order`): compare every pair of UDFs by their
//! parameters' `ShapeKnowledge` (`compare_args`), then repeatedly take the earliest UDF in
//! source order that no remaining UDF is more precise than. Deterministic, and does not need
//! the comparison to be a total order.
//!
//! A tie in shape knowledge goes to `tie_order`, which unifies the parameter types of the two
//! UDFs position by position (`Unifier`): extents, segment ranks and segment shapes are terms,
//! a pattern variable is a variable, `_` a fresh one, and a value occurrence (`usize n,
//! i32[n] a`) is the parameter at its position, shared by both UDFs. `a` is an instance of `b`
//! if the unification succeeds with `a`'s variables held rigid (they stand for any value, and
//! only `b`'s may be bound); the two are disjoint if it fails with none rigid. The error is at
//! the later UDF of a pair, with a label at the earlier one.
//!
//! ## Limitations
//!
//! - Shape knowledge is compared per parameter, so a constant extent and a repeated variable
//!   in different parameters can still order two overlapping UDFs, and disjoint AKS shapes are
//!   ordered lexicographically.
//! - `tie_order` only unifies parameters whose axis patterns line up one to one (same length,
//!   extent against extent, segment against segment). Otherwise, and when a parameter has two
//!   segments (whose split is not fixed), two tied UDFs are reported as unordered even when
//!   one is an instance of the other or they are disjoint.

use std::cmp::Ordering;

use crate::prelude::*;

pub fn sort_overloads<I: Inv>(p: &mut Program<I>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let Program {
        fundefs, families, ..
    } = p;
    let mut diags = Vec::new();
    for ((name, signature), udfs) in families.iter_mut() {
        if udfs.len() <= 1 {
            continue;
        }
        phase_log!("sorting the UDFs of `{name}` with base signature {signature:?}");
        let mut unordered = Vec::new();
        let order = topological_order(udfs, |&a, &b| {
            compare(&fundefs[a], &fundefs[b]).unwrap_or_else(|| {
                unordered.push((a, b));
                Ordering::Equal
            })
        });
        if !unordered.is_empty() {
            diags.extend(unordered.into_iter().map(|(first, later)| {
                Diagnostic::error(
                    fundefs[later].span,
                    format!(
                        "two members of the overload family `{name}({})` have no order: neither \
                         is more precise than the other, but some arguments match both",
                        BaseType::join(signature),
                    ),
                )
                .with_label(fundefs[first].span, "no order with this member")
            }));
            continue;
        }
        *udfs = order;
        phase_log!(
            "sorted:\n{}",
            udfs.iter()
                .map(|udf| show_params(&fundefs[*udf]))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

/// A linear extension of the "more precise than" relation given by `cmp` (`Less`: the first is
/// more precise; `Equal`: unordered). Among the items that no remaining item is more precise
/// than, the earliest in `items` goes first, so unordered items keep their relative order.
///
/// Compares every pair once, the earlier item first. Panics if the relation has a cycle, which a
/// per-parameter product order cannot.
fn topological_order<T: Copy>(items: &[T], mut cmp: impl FnMut(&T, &T) -> Ordering) -> Vec<T> {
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

/// The order of two UDFs: `compare_args`, and `tie_order` when every parameter is equally
/// precise. `None` if they have no order but overlap.
fn compare<I: Inv>(a: &Fundef<I>, b: &Fundef<I>) -> Option<Ordering> {
    compare_args(&a.params, &b.params).or_else(|| tie_order(a, b))
}

/// The order of two UDFs whose parameters are equally precise by shape knowledge: `Less` if `a`
/// is an instance of `b` and not the other way round, `Equal` if they are disjoint, `None` if
/// neither (also when each is an instance of the other) or if their axis patterns do not line
/// up.
fn tie_order<I: Inv>(a: &Fundef<I>, b: &Fundef<I>) -> Option<Ordering> {
    let unify = |rigid| Unifier::unify(a, b, rigid);
    // With two segments in one parameter, a failed unification does not prove disjointness:
    // the segments may split a shape differently.
    let one_segment = |f: &Fundef<I>| {
        (f.params.iter()).all(|p| {
            let segments = p.ty.shape.0.iter();
            segments
                .filter(|axis| matches!(axis, AxisPattern::Segment { .. }))
                .count()
                <= 1
        })
    };
    if one_segment(a) && one_segment(b) && !unify(None)? {
        return Some(Ordering::Equal);
    }
    match (unify(Some(Side::A))?, unify(Some(Side::B))?) {
        (true, false) => Some(Ordering::Less),
        (false, true) => Some(Ordering::Greater),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    A,
    B,
}

/// A term of `Unifier`: a pattern variable of one side, or the value of a parameter, which both
/// sides share. Constants and `_` are unnamed terms.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Var(Side, VarId),
    Param(usize),
}

/// Union-find over the terms of two signatures. A class has at most one value and at most one
/// rigid term (which stands for any value, so it takes neither a value nor another rigid term),
/// and every value in it must reach the largest `min` (from `d>k`) of its members.
#[derive(Default)]
struct Unifier {
    keys: std::collections::HashMap<Key, usize>,
    parent: Vec<usize>,
    /// Per root.
    value: Vec<Option<usize>>,
    /// Per root: the `min` of its rigid term, if it has one.
    rigid: Vec<Option<usize>>,
    /// Per root: the largest `min` of its members.
    need: Vec<usize>,
}

impl Unifier {
    /// Whether the parameter types of `a` and `b` unify with the variables of side `rigid` held
    /// rigid; `None` if their axis patterns do not line up.
    fn unify<I: Inv>(a: &Fundef<I>, b: &Fundef<I>, rigid: Option<Side>) -> Option<bool> {
        let mut u = Unifier::default();
        let side = |s, f: &Fundef<I>| Term {
            rigid: rigid == Some(s),
            shared: rigid.is_some(),
            side: s,
            params: f.params.iter().map(|p| p.var).collect(),
        };
        let (ta, tb) = (side(Side::A, a), side(Side::B, b));
        for (pa, pb) in a.params.iter().zip(&b.params) {
            let (xa, xb) = (&pa.ty.shape.0, &pb.ty.shape.0);
            if xa.len() != xb.len() {
                return None;
            }
            for (x, y) in xa.iter().zip(xb) {
                let unified = match (x, y) {
                    (AxisPattern::Extent(x), AxisPattern::Extent(y)) => {
                        let (x, y) = (u.extent(&ta, x), u.extent(&tb, y));
                        u.union(x, y)
                    }
                    (
                        AxisPattern::Segment { rank: rx, shp: sx },
                        AxisPattern::Segment { rank: ry, shp: sy },
                    ) => {
                        let (x, y) = (u.rank(&ta, rx), u.rank(&tb, ry));
                        let (sx, sy) = (u.named(&ta, sx.as_ref(), 0), u.named(&tb, sy.as_ref(), 0));
                        u.union(x, y) && u.union(sx, sy)
                    }
                    _ => return None,
                };
                if !unified {
                    return Some(false);
                }
            }
        }
        Some(true)
    }

    fn fresh(&mut self, value: Option<usize>, rigid: bool, min: usize) -> usize {
        let id = self.parent.len();
        self.parent.push(id);
        self.value.push(value);
        self.rigid.push(rigid.then_some(min));
        self.need.push(min);
        id
    }

    fn constant(&mut self, c: usize) -> usize {
        self.fresh(Some(c), false, 0)
    }

    /// The term of an extent pattern.
    fn extent(&mut self, t: &Term, e: &Extent<VarId>) -> usize {
        match e {
            Extent::Const(c) => self.constant(*c),
            Extent::Var(v) => self.named(t, Some(v), 0),
            Extent::Any => self.named(t, None, 0),
        }
    }

    /// The term of a segment rank.
    fn rank(&mut self, t: &Term, r: &Rank<VarId>) -> usize {
        match r {
            Rank::Const(c) => self.constant(*c),
            Rank::Var { name, min } => self.named(t, name.as_ref(), *min),
        }
    }

    /// The term of variable `v` (fresh for `None`, an unnamed `_`), with at least `min`.
    fn named(&mut self, t: &Term, v: Option<&VarId>, min: usize) -> usize {
        let Some(&v) = v else {
            return self.fresh(None, t.rigid, min);
        };
        let (key, rigid) = match t.params.iter().position(|&p| p == v) {
            Some(i) => (Key::Param(i), t.shared),
            None => (Key::Var(t.side, v), t.rigid),
        };
        match self.keys.get(&key) {
            Some(&id) => {
                let root = self.find(id);
                self.need[root] = self.need[root].max(min);
                if let (true, Some(m)) = (rigid, &mut self.rigid[root]) {
                    *m = (*m).max(min);
                }
                id
            }
            None => {
                let id = self.fresh(None, rigid, min);
                self.keys.insert(key, id);
                id
            }
        }
    }

    fn find(&mut self, x: usize) -> usize {
        let mut root = x;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        self.parent[x] = root;
        root
    }

    /// Merges the classes of `x` and `y`; `false` if the merged class breaks a rule.
    fn union(&mut self, x: usize, y: usize) -> bool {
        let (x, y) = (self.find(x), self.find(y));
        if x == y {
            return true;
        }
        let value = match (self.value[x], self.value[y]) {
            (Some(v), Some(w)) if v != w => return false,
            (v, w) => v.or(w),
        };
        let rigid = match (self.rigid[x], self.rigid[y]) {
            (Some(_), Some(_)) => return false,
            (r, s) => r.or(s),
        };
        let need = self.need[x].max(self.need[y]);
        self.parent[y] = x;
        (self.value[x], self.rigid[x], self.need[x]) = (value, rigid, need);
        match (value, rigid) {
            (Some(_), Some(_)) => false,
            (Some(v), None) => v >= need,
            (None, Some(m)) => m >= need,
            (None, None) => true,
        }
    }
}

/// How `Unifier` reads the variables of one side.
struct Term {
    /// The pattern variables of this side are rigid.
    rigid: bool,
    /// The parameter values are rigid: either side is.
    shared: bool,
    side: Side,
    /// The parameter variables, for value occurrences.
    params: Vec<VarId>,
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
    for (a, b) in a_params.iter().zip(b_params) {
        let here = (a.ty.shape.shape_knowledge()).cmp(&b.ty.shape.shape_knowledge());
        ord = match (ord, here) {
            // Equally precise: the ordering does not change.
            (_, Ordering::Equal) => ord,
            (None, _) => Some(here),
            // More precise in the other direction than a previous parameter: disjoint.
            (Some(prev), _) if prev != here => Some(Ordering::Equal),
            _ => ord,
        };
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

    /// The UDFs of the first family of `src` after sorting, by source index.
    fn sorted(src: &str) -> Vec<usize> {
        let ctx = Ctx::new("IMPtest");
        let ast = crate::parse::scanparse(src, &ctx).unwrap();
        let mut p = crate::lower::lower(ast, &ctx).unwrap();
        crate::typepattern::validate(&mut p, &ctx).unwrap();
        crate::typepattern::analyse(&mut p, &ctx).unwrap();
        sort_overloads(&mut p, &ctx).unwrap();
        p.families[0].iter().map(|f| f.index()).collect()
    }

    #[rstest]
    #[case::by_shape_knowledge(
        "fn f(i32[d:s] a) -> i32 { 0i32 }
         fn f(i32[n] a) -> i32 { 0i32 }
         fn f(i32[5] a) -> i32 { 0i32 }",
        [2, 1, 0]
    )]
    #[case::repeated_pattern_variable(
        "fn k(i32[n] a, i32[m] b) -> i32 { 1i32 }
         fn k(i32[n] a, i32[n] b) -> i32 { 0i32 }",
        [1, 0]
    )]
    #[case::in_source_order(
        "fn k(i32[n] a, i32[n] b) -> i32 { 0i32 }
         fn k(i32[n] a, i32[m] b) -> i32 { 1i32 }",
        [0, 1]
    )]
    #[case::value_occurrence(
        "fn f(usize n, i32[m] a) -> i32 { 1i32 }
         fn f(usize n, i32[n] a) -> i32 { 0i32 }",
        [1, 0]
    )]
    #[case::repeated_segment(
        "fn f(i32[d:s] a, i32[e:t] b) -> i32 { 1i32 }
         fn f(i32[d:s] a, i32[d:s] b) -> i32 { 0i32 }",
        [1, 0]
    )]
    #[case::disjoint_keep_source_order(
        "fn f(i32[n, 2] a) -> i32 { 1i32 }
         fn f(i32[n, 1] a) -> i32 { 0i32 }",
        [0, 1]
    )]
    fn families_are_sorted_most_precise_first<const N: usize>(
        #[case] src: &str,
        #[case] expected: [usize; N],
    ) {
        assert_eq!(sorted(src), expected);
    }
}
