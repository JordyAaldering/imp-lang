//! The runtime selection of a UDF in a family, shared by the LLVM dispatch wrappers (`CGL`)
//! and the Rust wrappers (`CGRS`), so the two cannot select differently (Q38).
//!
//! `dispatch_plan` lists a family's UDFs in `SO` order, each with the tests its arguments must
//! pass; the first UDF whose tests all pass is called. It reads only the declared parameter
//! types (`Param::ty`), never `ATP`'s code.
//!
//! ## Examples
//!
//! ```text
//! foo(i32[5] a)      RankEq(a, 1), ExtentEq { a, Front(0), 5 }
//! foo(i32[n] a)      RankEq(a, 1)
//! foo(i32[d:s, 3] a) RankGe(a, 1), ExtentEq { a, Back(1), 3 }
//! foo(i32[n] a, i32[n] b)
//!                    RankEq(a, 1), RankEq(b, 1), Equal(Extent(a, Front(0)), Extent(b, Front(0)))
//! sel(usize[o] idx, i32[o:oshp, i:ishp] arr)
//!                    RankEq(idx, 1), RankGe(arr, 0 + extent(idx, Front(0)))
//! ```
//!
//! ## Semantics
//!
//! - An `AxisRef` is a boundary between axes: `Front(k)` has `k` axes before it, `Back(k)` has
//!   `k` axes after it. An extent is read from the axis that starts at its boundary, so
//!   `Back(1)` is the last axis.
//! - A `Len` is a constant plus the values of measures (Q95). As a number, a `Rank` or `Extent`
//!   measure is its value and a `Segment` its length.
//! - `Equal` of two segments compares their shapes; otherwise it compares numbers.
//! - `LenGe(len, k)`: the value of `len` is at least `k` (Q96).
//! - The tests of one UDF are evaluated in order, as a short-circuit `&&` chain. Every rank
//!   test on an argument comes before any read of its extents or segments, also inside a `Len`.
//!
//! ## Implementation
//!
//! Parameters are walked left to right, and a pattern variable's first occurrence is its
//! definition: an extent, a rank (the argument's rank, or a segment), or a segment's shape.
//! A later occurrence adds an `Equal` test, except a rank variable used as a segment's rank,
//! which instead fixes that segment's length. As in `bind`, a parameter's items are placed
//! from the front while their lengths are known, then from the back; the one item left in the
//! middle is a segment of runtime length, placed between the two; `CTP` rejects patterns that
//! leave more (Q97). Its argument gets `RankGe` over the other items plus the segment's
//! minimum; without a middle it gets `RankEq`. Before placing an item whose length reads its
//! own argument, a `RankGe` guard on the axes placed so far from both ends is emitted
//! (`i32[n, n:s]`, `i32[n, d:s, n:t]`). A segment whose rank variable is already bound and has a
//! minimum gets `LenGe` on its length (`u32[n>0:shp]` after `usize[n]`), before its rank test.

use std::collections::HashMap;

use crate::{
    ast::{Program, Typed},
    common::{
        index_vec::{FamilyId, FundefId, Idx, VarId},
        ty::{AxisPattern, Extent, Rank},
    },
};

/// A family's UDFs in `SO` order, each with its tests.
pub type DispatchPlan = Vec<(FundefId, Vec<Test>)>;

/// A test on the arguments; an argument is its parameter position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Test {
    RankEq(usize, Len),
    RankGe(usize, Len),
    ExtentEq {
        arg: usize,
        axis: AxisRef,
        value: usize,
    },
    Equal(Measure, Measure),
    LenGe(Len, usize),
}

/// `axes` plus the values of `plus` (see the module doc).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Len {
    pub axes: usize,
    pub plus: Vec<Measure>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AxisRef {
    Front(Len),
    Back(Len),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Measure {
    Rank(usize),
    Extent(usize, AxisRef),
    Segment {
        arg: usize,
        start: AxisRef,
        end: AxisRef,
    },
}

impl Len {
    fn axes(axes: usize) -> Self {
        Len {
            axes,
            plus: Vec::new(),
        }
    }

    fn add(&self, other: &Len) -> Len {
        let mut plus = self.plus.clone();
        plus.extend(other.plus.iter().cloned());
        Len {
            axes: self.axes + other.axes,
            plus,
        }
    }

    fn is_zero(&self) -> bool {
        self.axes == 0 && self.plus.is_empty()
    }

    /// Whether evaluating this length reads argument `arg`.
    fn reads(&self, arg: usize) -> bool {
        self.plus.iter().any(|m| m.arg() == arg)
    }
}

impl Measure {
    fn arg(&self) -> usize {
        match self {
            Measure::Rank(arg) | Measure::Extent(arg, _) | Measure::Segment { arg, .. } => *arg,
        }
    }
}

/// The plan for `family`: its UDFs in the order `SO` left them, with their tests.
pub fn dispatch_plan(p: &Program<Typed>, family: FamilyId) -> DispatchPlan {
    let (_, udfs) =
        (p.families.get_index(family.index())).expect("a FamilyId indexes Program::families");
    udfs.iter()
        .map(|&f| {
            let mut tests = Tests::default();
            for (arg, param) in p.fundefs[f].params.iter().enumerate() {
                tests.param(arg, &param.ty.shape.0);
            }
            (f, tests.tests)
        })
        .collect()
}

/// `LenGe` for a segment of length `len` whose rank variable is already bound and has a
/// minimum, as in `n>0:shp` after `usize[n]`.
fn min_test(item: &AxisPattern<VarId>, len: &Len) -> Option<Test> {
    match item {
        AxisPattern::Segment {
            rank: Rank::Var { name: Some(_), min },
            ..
        } if *min > 0 => Some(Test::LenGe(len.clone(), *min)),
        _ => None,
    }
}

/// The tests of one UDF so far, and the definition of each pattern variable seen.
#[derive(Default)]
struct Tests {
    tests: Vec<Test>,
    defs: HashMap<VarId, Measure>,
}

impl Tests {
    /// The number of axes `item` covers, if known before runtime matching of this argument.
    fn len_of(&self, item: &AxisPattern<VarId>) -> Option<Len> {
        match item {
            AxisPattern::Extent(_) => Some(Len::axes(1)),
            AxisPattern::Segment {
                rank: Rank::Const(k),
                ..
            } => Some(Len::axes(*k)),
            AxisPattern::Segment {
                rank: Rank::Var { name, .. },
                ..
            } => {
                let def = self.defs.get(&(*name)?)?;
                Some(Len {
                    axes: 0,
                    plus: vec![def.clone()],
                })
            }
        }
    }

    /// Adds the tests of the parameter at position `arg` with pattern `items`: its rank tests
    /// (guards, then the full rank), then the tests reading its axes.
    fn param(&mut self, arg: usize, items: &[AxisPattern<VarId>]) {
        let mut rank_tests = Vec::new();
        let mut reads = Vec::new();
        let (mut ci, mut cj) = (0, items.len());
        // From the front.
        let mut front = Len::default();
        while ci < cj {
            let Some(len) = self.len_of(&items[ci]) else {
                break;
            };
            if len.reads(arg) {
                rank_tests.push(Test::RankGe(arg, front.clone()));
            }
            rank_tests.extend(min_test(&items[ci], &len));
            let end = front.add(&len);
            let (start, end_ref) = (AxisRef::Front(front), AxisRef::Front(end.clone()));
            self.item(arg, &items[ci], start, end_ref, &mut reads);
            front = end;
            ci += 1;
        }
        // From the back.
        let mut back = Len::default();
        while ci < cj {
            let Some(len) = self.len_of(&items[cj - 1]) else {
                break;
            };
            if len.reads(arg) {
                rank_tests.push(Test::RankGe(arg, front.add(&back)));
            }
            rank_tests.extend(min_test(&items[cj - 1], &len));
            let start = back.add(&len);
            let (start_ref, end) = (AxisRef::Back(start.clone()), AxisRef::Back(back));
            self.item(arg, &items[cj - 1], start_ref, end, &mut reads);
            back = start;
            cj -= 1;
        }
        let placed = front.add(&back);
        match &items[ci..cj] {
            [] => rank_tests.push(Test::RankEq(arg, placed)),
            [
                AxisPattern::Segment {
                    rank: Rank::Var { name, min },
                    shp,
                },
            ] => {
                rank_tests.push(Test::RankGe(arg, placed.add(&Len::axes(*min))));
                let segment = Measure::Segment {
                    arg,
                    start: AxisRef::Front(front.clone()),
                    end: AxisRef::Back(back.clone()),
                };
                if let Some(r) = name {
                    let rank = if front.is_zero() && back.is_zero() {
                        Measure::Rank(arg)
                    } else {
                        segment.clone()
                    };
                    self.occurrence(*r, rank, &mut reads);
                }
                if let Some(s) = shp {
                    self.occurrence(*s, segment, &mut reads);
                }
            }
            middle => unreachable!(
                "CTP rejects a pattern leaving {} items in the middle (Q97)",
                middle.len()
            ),
        }
        self.tests.extend(rank_tests);
        self.tests.extend(reads);
    }

    /// The tests of one item placed between the boundaries `start` and `end` of `arg`.
    fn item(
        &mut self,
        arg: usize,
        item: &AxisPattern<VarId>,
        start: AxisRef,
        end: AxisRef,
        reads: &mut Vec<Test>,
    ) {
        match item {
            AxisPattern::Extent(Extent::Const(value)) => reads.push(Test::ExtentEq {
                arg,
                axis: start,
                value: *value,
            }),
            AxisPattern::Extent(Extent::Var(v)) => {
                self.occurrence(*v, Measure::Extent(arg, start), reads)
            }
            AxisPattern::Extent(Extent::Any) => {}
            // A rank variable here is already bound: it fixed the segment's length.
            AxisPattern::Segment { shp, .. } => {
                if let Some(s) = shp {
                    self.occurrence(*s, Measure::Segment { arg, start, end }, reads);
                }
            }
        }
    }

    /// An occurrence of `v` measuring `m`: its definition if it is the first, else a test.
    fn occurrence(&mut self, v: VarId, m: Measure, reads: &mut Vec<Test>) {
        match self.defs.get(&v) {
            Some(def) => reads.push(Test::Equal(def.clone(), m)),
            None => {
                self.defs.insert(v, m);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AxisRef::*, Measure::*, Test::*, *};
    use crate::cg::test_util::{family, typed};

    fn len(axes: usize, plus: Vec<Measure>) -> Len {
        Len { axes, plus }
    }

    fn at(k: usize) -> AxisRef {
        Front(Len::axes(k))
    }

    fn from_back(k: usize) -> AxisRef {
        Back(Len::axes(k))
    }

    /// The tests of each UDF of the only family named `name`, in plan order.
    fn plan(src: &str, name: &str) -> Vec<Vec<Test>> {
        let p = typed(src);
        dispatch_plan(&p, family(&p, name))
            .into_iter()
            .map(|(_, t)| t)
            .collect()
    }

    /// A measure's value on concrete argument shapes.
    enum Val {
        N(usize),
        Shape(Vec<usize>),
    }

    impl Val {
        /// The value as a number: a segment's number is its length.
        fn num(&self) -> usize {
            match self {
                Val::N(n) => *n,
                Val::Shape(s) => s.len(),
            }
        }
    }

    fn num(l: &Len, shapes: &[&[usize]]) -> usize {
        l.axes
            + l.plus
                .iter()
                .map(|m| measure(m, shapes).num())
                .sum::<usize>()
    }

    fn pos(a: &AxisRef, arg: usize, shapes: &[&[usize]]) -> usize {
        match a {
            Front(l) => num(l, shapes),
            Back(l) => shapes[arg].len() - num(l, shapes),
        }
    }

    fn measure(m: &Measure, shapes: &[&[usize]]) -> Val {
        match m {
            Rank(a) => Val::N(shapes[*a].len()),
            Extent(a, r) => Val::N(shapes[*a][pos(r, *a, shapes)]),
            Segment { arg, start, end } => {
                Val::Shape(shapes[*arg][pos(start, *arg, shapes)..pos(end, *arg, shapes)].to_vec())
            }
        }
    }

    /// Evaluates `tests` on argument shapes in order, as the generated code does.
    fn eval(tests: &[Test], shapes: &[&[usize]]) -> bool {
        tests.iter().all(|t| match t {
            RankEq(a, l) => shapes[*a].len() == num(l, shapes),
            RankGe(a, l) => shapes[*a].len() >= num(l, shapes),
            ExtentEq { arg, axis, value } => shapes[*arg][pos(axis, *arg, shapes)] == *value,
            Equal(x, y) => match (measure(x, shapes), measure(y, shapes)) {
                (Val::Shape(a), Val::Shape(b)) => a == b,
                (a, b) => a.num() == b.num(),
            },
            LenGe(l, k) => num(l, shapes) >= *k,
        })
    }

    #[test]
    fn overloads_on_one_argument_in_so_order() {
        let plans = plan(
            "fn foo(i32[_:_] a) -> usize { 3 }\nfn foo(i32[n] a) -> usize { 2 }\nfn foo(i32[5] a) -> usize { 1 }",
            "foo",
        );
        assert_eq!(
            plans,
            [
                vec![
                    RankEq(0, Len::axes(1)),
                    ExtentEq {
                        arg: 0,
                        axis: at(0),
                        value: 5
                    }
                ],
                vec![RankEq(0, Len::axes(1))],
                vec![RankGe(0, Len::axes(0))],
            ]
        );
    }

    #[test]
    fn repeated_extent_is_tested_equal() {
        let plans = plan("fn foo(i32[n] a, i32[n] b) -> usize { 1 }", "foo");
        assert_eq!(
            plans,
            [vec![
                RankEq(0, Len::axes(1)),
                RankEq(1, Len::axes(1)),
                Equal(Extent(0, at(0)), Extent(1, at(0))),
            ]]
        );
        assert!(eval(&plans[0], &[&[3], &[3]]));
        assert!(!eval(&plans[0], &[&[3], &[4]]));
    }

    #[test]
    fn axis_counted_from_the_back() {
        let plans = plan("fn foo(i32[d:shp, 3] a) -> usize { 1 }", "foo");
        assert_eq!(
            plans,
            [vec![
                RankGe(0, Len::axes(1)),
                ExtentEq {
                    arg: 0,
                    axis: from_back(1),
                    value: 3
                }
            ]]
        );
        assert!(eval(&plans[0], &[&[7, 2, 3]]));
        assert!(eval(&plans[0], &[&[3]]));
        assert!(!eval(&plans[0], &[&[3, 2]]));
        assert!(!eval(&plans[0], &[&[]]));
    }

    #[test]
    fn repeated_segment_fixes_the_rank_and_compares_shapes() {
        let plans = plan(
            "fn add(i32[d>0:shp] a, i32[d>0:shp] b) -> usize { 1 }",
            "add",
        );
        let whole_a = Segment {
            arg: 0,
            start: at(0),
            end: from_back(0),
        };
        let b_end = Front(len(0, vec![Rank(0)]));
        assert_eq!(
            plans,
            [vec![
                RankGe(0, Len::axes(1)),
                LenGe(len(0, vec![Rank(0)]), 1),
                RankEq(1, len(0, vec![Rank(0)])),
                Equal(
                    whole_a,
                    Segment {
                        arg: 1,
                        start: at(0),
                        end: b_end
                    }
                ),
            ]]
        );
        assert!(eval(&plans[0], &[&[2, 3], &[2, 3]]));
        assert!(!eval(&plans[0], &[&[2, 3], &[3, 2]]));
        assert!(!eval(&plans[0], &[&[2, 3], &[2, 3, 1]]));
        assert!(!eval(&plans[0], &[&[], &[]]));
    }

    #[test]
    fn sel_splits_once_o_is_bound() {
        let plans = plan(
            "fn sel(usize[o] idx, i32[o:oshp,i:ishp] arr) -> i32[i:ishp] { arr }",
            "sel",
        );
        let o = Extent(0, at(0));
        assert_eq!(
            plans,
            [vec![RankEq(0, Len::axes(1)), RankGe(1, len(0, vec![o]))]]
        );
        assert!(eval(&plans[0], &[&[2], &[4, 5, 6]]));
        assert!(eval(&plans[0], &[&[2], &[4, 5]]));
        // `idx: [5]` with `arr` of rank 2 is rejected.
        assert!(!eval(&plans[0], &[&[5], &[4, 5]]));
    }

    #[test]
    fn take_from_basics_imp() {
        let plans = plan(
            "fn take(usize[o] sv, i32[o:oshp,i:ishp] arr) -> i32[o:sv,i:ishp] { arr }",
            "take",
        );
        let o = Extent(0, at(0));
        assert_eq!(
            plans,
            [vec![RankEq(0, Len::axes(1)), RankGe(1, len(0, vec![o]))]]
        );
        assert!(eval(&plans[0], &[&[2], &[4, 5, 6]]));
        assert!(!eval(&plans[0], &[&[2], &[4]]));
    }

    #[test]
    fn take_splits_and_reads_both_segments() {
        // `take` from basics.imp, with the second segment repeated to make its position matter.
        let plans = plan(
            "fn take(usize[o] sv, i32[o:oshp,i:ishp] arr, i32[i:ishp] rest) -> usize { 1 }",
            "take",
        );
        let o = Extent(0, at(0));
        let ishp = Segment {
            arg: 1,
            start: Front(len(0, vec![o.clone()])),
            end: from_back(0),
        };
        assert_eq!(
            plans,
            [vec![
                RankEq(0, Len::axes(1)),
                RankGe(1, len(0, vec![o])),
                RankEq(2, len(0, vec![ishp.clone()])),
                Equal(
                    ishp,
                    Segment {
                        arg: 2,
                        start: at(0),
                        end: Front(len(
                            0,
                            vec![Segment {
                                arg: 1,
                                start: Front(len(0, vec![Extent(0, at(0))])),
                                end: from_back(0),
                            }]
                        )),
                    }
                ),
            ]]
        );
        assert!(eval(&plans[0], &[&[1], &[4, 5, 6], &[5, 6]]));
        assert!(!eval(&plans[0], &[&[1], &[4, 5, 6], &[6, 5]]));
        assert!(!eval(&plans[0], &[&[2], &[4, 5, 6], &[5, 6]]));
    }

    #[test]
    fn bound_rank_minimum_is_tested() {
        let plans = plan(
            "fn sel(usize[n] idx, u32[n>0:shp] arr) -> u32 { 1u32 }",
            "sel",
        );
        let n = len(0, vec![Extent(0, at(0))]);
        assert_eq!(
            plans,
            [vec![
                RankEq(0, Len::axes(1)),
                LenGe(n.clone(), 1),
                RankEq(1, n)
            ]]
        );
        assert!(!eval(&plans[0], &[&[0], &[]]));
        assert!(eval(&plans[0], &[&[2], &[3, 4]]));
    }

    #[test]
    fn guard_before_reading_the_own_argument() {
        let plans = plan("fn f(i32[n, n:s] a) -> usize { 1 }", "f");
        let n = Extent(0, at(0));
        assert_eq!(
            plans,
            [vec![RankGe(0, Len::axes(1)), RankEq(0, len(1, vec![n]))]]
        );
        assert!(eval(&plans[0], &[&[2, 7, 8]]));
        assert!(!eval(&plans[0], &[&[2, 7]]));
        assert!(!eval(&plans[0], &[&[]]));
    }

    /// The guard before `n:t` covers the front axis `n` too, so a scalar is rejected before
    /// `n` is read.
    #[test]
    fn guard_from_the_back_counts_the_front() {
        let plans = plan("fn f(i32[n, d:s, n:t] a) -> usize { 1 }", "f");
        let n = Extent(0, at(0));
        assert_eq!(
            plans,
            [vec![RankGe(0, Len::axes(1)), RankGe(0, len(1, vec![n]))]]
        );
        assert!(!eval(&plans[0], &[&[]]));
        assert!(!eval(&plans[0], &[&[2, 7]]));
        assert!(eval(&plans[0], &[&[2, 7, 8, 9]]));
    }
}
