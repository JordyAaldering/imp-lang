//! Folds in `codegen::llvm`.
//!
//! The accumulator, `lhs`'s slot, starts as the neutral element. One flat loop runs over the
//! frame, the product of the array's leading `rank(arr) - rank(neutral)` extents. Per cell, the
//! accumulator and the cell go into the closure's two parameter slots, its body is emitted
//! inline, and its result is stored back as the accumulator: no call. Ranks known from the
//! types are constants, others are read at run time.
//!
//! A cell that is surely a scalar (`rules::fold_cells`, as in `typecheck::type_infer`) is loaded
//! directly; any other is a fresh `%ImpArray` holding a copy of the array's trailing shape and
//! of its data at offset `k * cell length`. It is a copy, not a view into the array's buffers,
//! because the closure body may return its cell, which then escapes as the accumulator and
//! perhaps to the host, which frees its buffers. An array or neutral that is surely a scalar is
//! read through a view. The closure owns the accumulator and the cell.
//!
//! Unless the neutral is surely a scalar or `fold_cells` proves the split, a split check runs
//! before the loop, also for an empty frame: it fails with `FoldSplit` (the array's shape, the
//! neutral's) if the array's rank is below the neutral's or a trailing extent differs. The
//! frame and the cell length fail with `ShapeOverflow` (the array's shape) when their product
//! overflows `usize`, which only an empty array's can.

use imp::rt::FailKind;
use inkwell::{
    IntPredicate,
    values::{IntValue, PointerValue, StructValue},
};

use super::{
    fundef::{DATA, DIM, FunGen, SHP},
    rt,
};
use crate::prelude::*;
use crate::typecheck::rules::fold_cells;

impl<'ctx> FunGen<'_, 'ctx> {
    /// A fold, its accumulator in `lhs`'s slot. Per cell, the accumulator and the cell are
    /// assigned to the closure's two parameters, its body is emitted inline, and its result is
    /// the new accumulator. `span` locates the split check, which is omitted when `fold_cells`
    /// proves the split.
    pub(super) fn fold(&mut self, lhs: VarId, f: &Fold<Counted>, span: Span) {
        let (neutral_ty, arr_ty) = (self.ty(f.neutral), self.ty(f.arr));
        let cells =
            fold_cells(neutral_ty, arr_ty).expect("typecheck::type_infer checked the split");
        let cell_is_scalar = cells.ty.is_definitely_scalar();
        let base = arr_ty.base.clone();
        let (neutral_rank, arr_rank) = (neutral_ty.rank(), arr_ty.rank());
        let arr = self.view_of(f.arr);
        let shp = self.field(arr, SHP).into_pointer_value();
        let data = self.field(arr, DATA).into_pointer_value();
        let da = match arr_rank {
            Some(da) => self.cx.usize(da as u64),
            None => self.field(arr, DIM).into_int_value(),
        };
        let dn = match neutral_rank {
            Some(0) => self.cx.usize(0),
            Some(dn) if cells.proven => self.cx.usize(dn as u64),
            _ => {
                let neutral = self.view_of(f.neutral);
                let dn = match neutral_rank {
                    Some(dn) => self.cx.usize(dn as u64),
                    None => self.field(neutral, DIM).into_int_value(),
                };
                self.split_check(shp, da, neutral, dn, span);
                dn
            }
        };
        let lead = self.builder.build_int_sub(da, dn, "").unwrap();
        let frame = self.extent_product(shp, self.cx.usize(0), lead, da, span);
        let clen = self.extent_product(shp, lead, da, da, span);
        // After the split check, which reads the neutral's shape.
        self.assign_owned(lhs, self.load(f.neutral), self.is_scalar(f.neutral));
        self.count_loop(frame, |g, k| {
            let cell = if cell_is_scalar {
                (g.load_elem(data, k, &base), true)
            } else {
                let desc = g.new_desc(dn);
                let cell_shp = g.desc_shape(desc);
                g.copy_usizes(cell_shp, g.elem_ptr(shp, lead, &BaseType::Usize), dn);
                let offset = g.builder.build_int_mul(k, clen, "").unwrap();
                let cell_data = g.alloc(clen, &base, false);
                let from = g.elem_ptr(data, offset, &base);
                g.copy_elems(cell_data, from, clen, &base);
                (g.finish_array(desc, clen, dn, cell_data).into(), false)
            };
            let [acc_var, cell_var] = f.fun.params[..] else {
                panic!("a fold closure has two parameters");
            };
            g.assign_owned(acc_var, g.load(lhs), g.is_scalar(lhs));
            debug_assert_eq!(
                g.is_scalar(cell_var),
                cell.1,
                "the cell parameter's representation"
            );
            g.assign(cell_var, cell.0, cell.1);
            g.block(&f.fun.body);
            g.assign_owned(lhs, g.load(f.fun.body.ret), g.is_scalar(f.fun.body.ret));
        });
    }

    /// Fails with `FoldSplit` unless the array (shape `shp`, rank `da`) has cells of the
    /// neutral's shape: `da >= dn`, and its trailing `dn` extents are the neutral's. The rank
    /// is tested first, so no extent is read out of range.
    fn split_check(
        &mut self,
        shp: PointerValue<'ctx>,
        da: IntValue<'ctx>,
        neutral: StructValue<'ctx>,
        dn: IntValue<'ctx>,
        span: Span,
    ) {
        let neutral_shp = self.field(neutral, SHP).into_pointer_value();
        let (a, b) = ((shp, da), (neutral_shp, dn));
        let enough = (self.builder)
            .build_int_compare(IntPredicate::UGE, da, dn, "")
            .unwrap();
        self.fail_unless(enough, FailKind::FoldSplit, span, a, b);
        let lead = self.builder.build_int_sub(da, dn, "").unwrap();
        self.count_loop(dn, |g, d| {
            let i = g.builder.build_int_add(lead, d, "").unwrap();
            let (x, y) = (g.usize_at(shp, i), g.usize_at(neutral_shp, d));
            let same = (g.builder)
                .build_int_compare(IntPredicate::EQ, x, y, "")
                .unwrap();
            g.fail_unless(same, FailKind::FoldSplit, span, a, b);
        });
    }

    /// The product of the extents `shp[from..to]` of a shape of rank `dim`; fails with
    /// `ShapeOverflow` at `span`, reporting the whole shape, when it overflows `usize`. The one
    /// overflow check for folds and comprehensions. For an existing array's shape it can only
    /// overflow when another extent is 0, as in `[huge, huge, 0]`.
    pub(super) fn extent_product(
        &mut self,
        shp: PointerValue<'ctx>,
        from: IntValue<'ctx>,
        to: IntValue<'ctx>,
        dim: IntValue<'ctx>,
        span: Span,
    ) -> IntValue<'ctx> {
        let usize_t = self.cx.usize_t;
        let product = self.entry_alloca(usize_t, "product");
        self.builder.build_store(product, self.cx.usize(1)).unwrap();
        let n = self.builder.build_int_sub(to, from, "").unwrap();
        self.count_loop(n, |g, d| {
            let i = g.builder.build_int_add(from, d, "").unwrap();
            let acc = g.load_usize(product);
            let extent = g.usize_at(shp, i);
            let (value, overflowed) =
                rt::umul_with_overflow(&g.builder, g.cx.module, usize_t, acc, extent);
            let fits = g.builder.build_not(overflowed, "").unwrap();
            let none = g.no_numbers();
            g.fail_unless(fits, FailKind::ShapeOverflow, span, (shp, dim), none);
            g.builder.build_store(product, value).unwrap();
        });
        self.load_usize(product)
    }
}

#[cfg(test)]
mod tests {
    use imp::ImpArray;

    use imp::rt::FailKind;

    use crate::prelude::*;
    use crate::{
        codegen::llvm::test_jit::{Jit, assert_aborts, call, jit, malformed_desc, parts},
        test_util::run_to_with,
    };

    const FOLDS: &str = "
        fn + (i32 a, i32 b) -> i32 { @addSxS(a, b) }
        fn + (i32[n] a, i32[n] b) -> i32[n] { [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < [n]] }
        fn total(i32[d:shp] arr) -> i32 { fold(0i32, +, arr) }
        fn colsum(i32[m,n] arr) -> i32[n] { fold([0i32 : _ < [n]], +, arr) }
        fn sumlast(i32[d:shp,n] arr) -> i32[n] { fold([0i32 : _ < [n]], +, arr) }
        fn h(i32 z, i32[d:t] a) -> i32 { fold(z, +, a) }
        fn first(i32[5] a, i32[_] b) -> i32[5] { a }
        fn bad(i32[5] z, i32[m,n] arr) -> i32[5] { fold(z, first, arr) }
    ";

    fn ones(shape: Vec<usize>) -> ImpArray<i32> {
        let n = shape.iter().product();
        ImpArray::new(shape, vec![1; n])
    }

    fn total(j: &Jit, a: ImpArray<i32>) -> i32 {
        call!(j, "IMP_total__i32_d0_shp"(arr a) -> i32)
    }

    fn vector_fold(j: &Jit, name: &str, a: ImpArray<i32>) -> (Vec<usize>, Vec<i32>) {
        parts(call!(j, name(arr a) -> arr i32))
    }

    /// A scalar neutral folds every element, whatever the rank; a rank-0 array is one cell.
    #[test]
    fn sum_over_ranks() {
        let j = jit(FOLDS);
        assert_eq!(total(&j, ImpArray::new(vec![], vec![7])), 7);
        assert_eq!(total(&j, ImpArray::new(vec![4], vec![1, 2, 3, 4])), 10);
        assert_eq!(total(&j, ImpArray::new(vec![2, 2], vec![1, 2, 3, 4])), 10);
        assert_eq!(total(&j, ones(vec![2, 3, 4])), 24);
        let a = ones(vec![2, 2, 3]);
        assert_eq!(call!(j, "IMP_h__i32_0__i32_d0_t"(5i32, arr a) -> i32), 17);
    }

    /// A vector neutral folds the rows: the cells are copies of the rows.
    #[test]
    fn sum_of_rows() {
        let j = jit(FOLDS);
        assert_eq!(
            vector_fold(
                &j,
                "IMP_colsum__i32_m_n",
                ImpArray::new(vec![2, 3], vec![1, 2, 3, 4, 5, 6])
            ),
            (vec![3], vec![5, 7, 9])
        );
        assert_eq!(
            vector_fold(
                &j,
                "IMP_sumlast__i32_d0_shp_n",
                ImpArray::new(vec![2, 3], vec![1, 2, 3, 4, 5, 6])
            ),
            (vec![3], vec![5, 7, 9])
        );
        // `n` is the last extent, not axis 1.
        assert_eq!(
            vector_fold(&j, "IMP_sumlast__i32_d0_shp_n", ones(vec![2, 3, 4])),
            (vec![4], vec![6, 6, 6, 6])
        );
    }

    /// An empty frame leaves the neutral; an empty cell is not an empty frame.
    #[test]
    fn empty_frame() {
        let j = jit(FOLDS);
        assert_eq!(total(&j, ImpArray::new(vec![0, 3], vec![])), 0);
        assert_eq!(
            vector_fold(&j, "IMP_colsum__i32_m_n", ImpArray::new(vec![0, 3], vec![])),
            (vec![3], vec![0, 0, 0])
        );
        assert_eq!(
            vector_fold(&j, "IMP_colsum__i32_m_n", ImpArray::new(vec![2, 0], vec![])),
            (vec![0], vec![])
        );
    }

    /// A closure captures `k` and `m` from the enclosing function.
    #[test]
    fn fixed_arguments() {
        let j = jit("
            fn mad(i32 k, i32 acc, i32 x, i32 m) -> i32 { @addSxS(acc, @subSxS(@mulSxS(k, x), m)) }
            fn f(i32 k, i32 m, i32[n] a) -> i32 { fold(0i32, |acc, v| mad(k, acc, v, m), a) }
        ");
        let a = ImpArray::new(vec![3], vec![1, 2, 3]);
        let r = call!(j, "IMP_f__i32_0__i32_0__i32_n"(10i32, 1i32, arr a) -> i32);
        assert_eq!(r, 57);
    }

    /// `bool` elements are stored as `i8` and loaded as `i1`.
    #[test]
    fn fold_over_bools() {
        let j = jit("
            fn || (bool a, bool b) -> bool { @orSxS(a, b) }
            fn any(bool[d:s] a) -> bool { fold(false, ||, a) }
        ");
        let any = |data| call!(j, "IMP_any__bool_d0_s"(arr ImpArray::<bool>::vec(data)) -> bool);
        assert!(any(vec![false, true, false]));
        assert!(!any(vec![false, false]));
        assert!(!any(vec![]));
    }

    /// A fold function that returns its cell makes the cell the result, which the host owns
    /// and frees: the cell is a copy, not a view into the array.
    #[test]
    fn returned_cell_is_owned() {
        let j = jit("
            fn second(i32[n] a, i32[n] b) -> i32[n] { b }
            fn last(i32[n] z, i32[m,n] arr) -> i32[n] { fold(z, second, arr) }
        ");
        let (z, a) = (
            ImpArray::new(vec![2], vec![0, 0]),
            ImpArray::new(vec![3, 2], vec![1, 2, 3, 4, 5, 6]),
        );
        let r = call!(j, "IMP_last__i32_n__i32_m_n"(arr z, arr a) -> arr i32);
        assert_eq!(parts(r), (vec![2], vec![5, 6]));
    }

    /// An accumulator that only the fold holds is updated in place in every step.
    #[cfg(debug_assertions)]
    #[test]
    fn accumulator_is_updated_in_place() {
        let j = jit("
            fn set(usize i, i32[n] a, i32 s) -> i32[n] { @setVxAxS([i], a, s) }
            fn sel(usize i, i32[n] a) -> i32 { @selVxA([i], a) }
            fn f(i32[n] a, i32[m,n] c) -> i32[n] { fold(a, |x, y| set(0, x, y[0]), c) }
        ");
        let a = ImpArray::vec(vec![1, 2]);
        let c = ImpArray::new(vec![3, 2], vec![3, 4, 5, 6, 7, 8]);
        imp::stats::reset();
        let r = call!(j, "IMP_f__i32_n__i32_m_n"(arr a, arr c) -> arr i32);
        let stats = imp::stats::get();
        assert_eq!(r.data(), &[7, 2]);
        assert_eq!((stats.updates_in_place, stats.updates_copied), (3, 0));
    }

    /// The cell parameter is the meet of the cell and the neutral: `foo` takes two
    /// `i32[5]`, so it is chosen for the cell `i32[m]`, which the split check proves is `[5]`. This covers code generation only; the typing
    /// is tested in `typecheck/type_infer.rs`.
    #[test]
    fn cell_parameter_is_the_meet() {
        let j = jit("
            fn foo(i32[5] a, i32[5] b) -> i32[5] { b }
            fn f(i32[5] x, i32[m] y) -> i32[5] { fold(x, foo, [y : iv < [3]]) }
        ");
        let (x, y) = (
            ImpArray::new(vec![5], vec![0; 5]),
            ImpArray::new(vec![5], vec![1, 2, 3, 4, 5]),
        );
        let r = call!(j, "IMP_f__i32_5__i32_m"(arr x, arr y) -> arr i32);
        assert_eq!(parts(r), (vec![5], vec![1, 2, 3, 4, 5]));
    }

    /// A closure body runs per cell, with outer variables as plain uses.
    #[test]
    fn closure_sum_mod() {
        let j = jit("
            fn sum_mod(i32[n] a, i32 m) -> i32 { fold(0i32, |x, y| @modSxS(@addSxS(x, y), m), a) }
        ");
        let f = |a: ImpArray<i32>| call!(j, "IMP_sum_mod__i32_n__i32_0"(arr a, 10i32) -> i32);
        assert_eq!(f(ImpArray::new(vec![3], vec![5, 7, 9])), 1);
        assert_eq!(f(ImpArray::new(vec![0], vec![])), 0);
    }

    /// A closure may use an outer array, and a nested closure the outer closure's parameter.
    #[test]
    fn closures_capture_arrays_and_parameters() {
        let j = jit("
            fn cap(i32[k] w, i32[n] a) -> i32 {
                fold(0i32, |x, y| @addSxS(x, @mulSxS(y, @selVxA([0], w))), a)
            }
            fn nested(i32[n] a) -> i32 {
                fold(0i32, |x, y| fold(x, |u, v| @addSxS(@addSxS(u, v), @mulSxS(0i32, y)), [y]), a)
            }
        ");
        let a = ImpArray::new(vec![3], vec![1, 2, 3]);
        let w = ImpArray::new(vec![2], vec![2, 9]);
        let r = call!(j, "IMP_cap__i32_k__i32_n"(arr w, arr a.clone()) -> i32);
        assert_eq!(r, 12);
        assert_eq!(call!(j, "IMP_nested__i32_n"(arr a) -> i32), 6);
    }

    /// The frame `[usize::MAX, 2]` of an empty array overflows.
    #[test]
    fn frame_overflow_aborts() {
        assert_aborts(
            concat!(module_path!(), "::frame_overflow_aborts"),
            &format!(
                "<input>:1: the size of shape [{}, 2, 0] overflows usize",
                usize::MAX
            ),
            || {
                let j = jit(
                    "fn c(i32[a,b,n] arr) -> i32[n] { fold([0i32 : _ < [n]], +, arr) } \
                     fn + (i32[n] a, i32[n] b) -> i32[n] { a }",
                );
                let arr = malformed_desc([usize::MAX, 2, 0]);
                call!(j, "IMP_c__i32_a_b_n"(arr) -> arr i32);
            },
        );
    }

    fn bad(shape: Vec<usize>) {
        let j = jit(FOLDS);
        let z = ImpArray::new(vec![5], vec![0; 5]);
        call!(j, "IMP_bad__i32_5__i32_m_n"(arr z, arr ones(shape)) -> arr i32);
    }

    #[test]
    fn fold_split_aborts() {
        assert_aborts(
            concat!(module_path!(), "::fold_split_aborts"),
            "<input>:9: fold: array of shape [2, 3] has no cells of the neutral element's shape [5]",
            || bad(vec![2, 3]),
        );
    }

    /// A split that `rules::fold_cells` proves (`colsum`, `sumlast`: the cell and the neutral
    /// are both `[n]`) has no run-time check; one it does not (`bad`: `[n]` and `[5]`) has.
    #[test]
    fn proven_split_is_not_checked() {
        let ir = run_to_with(FOLDS, Pass::Codegen(Codegen::Llvm), Ctx::new("IMPtest")).unwrap();
        let split_check = format!("@imp_rt_fail(i32 {}", FailKind::FoldSplit as u32);
        let checks = |name: &str| {
            let mut fns = ir.split("\ndefine ").filter(|f| {
                f.lines()
                    .next()
                    .is_some_and(|l| l.contains(&format!("@IMP_{name}__")))
            });
            let f = fns.next().unwrap_or_else(|| panic!("no `{name}` in {ir}"));
            f.contains(&split_check)
        };
        assert!(!checks("colsum") && !checks("sumlast"), "{ir}");
        assert!(checks("bad"), "{ir}");
    }

    /// The split is checked before the loop, so also for an empty frame.
    #[test]
    fn fold_split_of_an_empty_frame_aborts() {
        assert_aborts(
            concat!(module_path!(), "::fold_split_of_an_empty_frame_aborts"),
            "<input>:9: fold: array of shape [0, 3] has no cells of the neutral element's shape [5]",
            || bad(vec![0, 3]),
        );
    }

    /// An array whose rank is below the neutral's has no cells; no extent is read past it.
    #[test]
    fn fold_split_of_a_lower_rank_aborts() {
        assert_aborts(
            concat!(module_path!(), "::fold_split_of_a_lower_rank_aborts"),
            "<input>:3: fold: array of shape [3] has no cells of the neutral element's shape [2, 2]",
            || {
                let j = jit("
                    fn keep(i32[2,2] a, i32[_,_] b) -> i32[2,2] { a }
                    fn k(i32[2,2] z, i32[d:s] arr) -> i32[2,2] { fold(z, keep, arr) }
                ");
                let z = ImpArray::new(vec![2, 2], vec![0; 4]);
                let a = ImpArray::new(vec![3], vec![1, 2, 3]);
                call!(j, "IMP_k__i32_2_2__i32_d0_s"(arr z, arr a) -> arr i32);
            },
        );
    }
}
