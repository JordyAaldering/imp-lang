//! The runtime selection of a UDF in a family, shared by the LLVM dispatch wrappers
//! (`codegen::llvm`) and the Rust wrappers (`codegen::ffi`), so the two cannot select differently.
//!
//! `dispatch_plan` lists a family's UDFs in `typecheck::sort_overloads` order, each with
//! `derive(..).tests` on its declared parameter types (`Param::ty`); the first UDF whose tests all
//! pass is called. It never reads `typepattern::analyse`'s code. The tests and their semantics are
//! in `common::derivation`.

use crate::common::derivation::{Test, derive};
use crate::prelude::*;

/// A family's UDFs in `typecheck::sort_overloads` order, each with its tests.
pub type DispatchPlan = Vec<(FundefId, Vec<Test>)>;

/// The plan for `family`: its UDFs in the order `typecheck::sort_overloads` left them, with their
/// tests.
pub fn dispatch_plan(p: &Program<Typed>, family: FamilyId) -> DispatchPlan {
    let (_, udfs) =
        (p.families.get_index(family.index())).expect("a FamilyId indexes Program::families");
    udfs.iter()
        .map(|&f| {
            let params: Vec<_> = (p.fundefs[f].params.iter())
                .map(|param| (param.var, &param.ty))
                .collect();
            let d = derive(&params).expect("typepattern::validate rejects underivable signatures");
            (f, d.tests)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        codegen::test_util::{family, typed},
        common::derivation::{AxisRef, AxisRef::*, Len, Measure, Measure::*, Test::*, eval::eval},
    };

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
                EqualNum(Extent(0, at(0)), Extent(1, at(0))),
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
                RankEq(1, len(0, vec![Rank(0)])),
                EqualVec(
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
                EqualVec(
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
