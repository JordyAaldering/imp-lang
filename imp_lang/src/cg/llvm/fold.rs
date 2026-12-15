//! Folds in `CGL`. CGC's Edge cases are the specification.
//!
//! The accumulator, `lhs`'s slot, starts as the neutral element. One flat loop runs over the
//! frame, the product of the array's leading `rank(arr) - rank(neutral)` extents, and stores
//! the fold function's result on the accumulator and each cell back in the slot. Ranks known
//! from the types are constants, others are read at run time.
//!
//! A cell that is surely a scalar (`rules::fold_cells`, as in `TI`) is loaded directly; any
//! other is a fresh `%ImpArrayRaw` holding a copy of the array's trailing shape and of its
//! data at offset `k * cell length`. It is a copy, not a view into the array's buffers,
//! because the fold function may return its cell, which then escapes as the accumulator and
//! perhaps to the host, which frees its buffers. An array that is surely a scalar is boxed
//! first.
//!
//! Unless the neutral is surely a scalar, a split check runs before the loop, also for an
//! empty frame: it fails with `FoldSplit` (the array's shape, the neutral's) if the array's
//! rank is below the neutral's or a trailing extent differs. It runs even when `fold_cells`
//! proves the split, as long as `ATP` may bind pattern variables at the wrong axis (TODO.md).
//! The frame and the cell length fail with `ShapeOverflow` (the array's shape) when their
//! product overflows `usize`, which only an empty array's can.

use imp_core::rt::FailKind;
use inkwell::{
    IntPredicate,
    intrinsics::Intrinsic,
    values::{IntValue, PointerValue, StructValue},
};

use super::fundef::{DATA, DIM, FunGen, SHP};
use crate::{
    ast::{Callee, Fold, Typed},
    common::{index_vec::VarId, span::Span, ty::BaseType},
    tc::rules::fold_cells,
};

impl<'ctx> FunGen<'_, 'ctx> {
    /// A fold, its accumulator in `lhs`'s slot. The first placeholder of the fold function is
    /// the accumulator, any other the cell. `span` locates the split check. A fold function
    /// called through a dispatch wrapper is S13.
    pub(super) fn fold(&mut self, lhs: VarId, f: &Fold<Typed>, span: Span) {
        let udf = match f.fun.callee {
            Callee::Udf { udf, .. } => udf,
            Callee::Wrapper(_) => todo!("dispatch wrappers in CGL (S13)"),
        };
        self.assign(lhs, self.load(f.neutral), self.is_scalar(f.neutral));
        let (neutral_ty, arr_ty) = (self.ty(f.neutral), self.ty(f.arr));
        let cell_is_scalar = fold_cells(neutral_ty, arr_ty)
            .expect("TI checked the split")
            .ty
            .is_definitely_scalar();
        let base = arr_ty.base.clone();
        let (neutral_rank, arr_rank) = (neutral_ty.rank(), arr_ty.rank());
        let arr = self.raw_of(f.arr);
        let shp = self.field(arr, SHP).into_pointer_value();
        let data = self.field(arr, DATA).into_pointer_value();
        let da = match arr_rank {
            Some(da) => self.cx.usize(da as u64),
            None => self.field(arr, DIM).into_int_value(),
        };
        let dn = match neutral_rank {
            Some(0) => self.cx.usize(0),
            _ => {
                let neutral = self.raw_of(f.neutral);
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
        self.count_loop(frame, |g, k| {
            let cell = if cell_is_scalar {
                (g.load_elem(data, k, &base), true)
            } else {
                let cell_shp = g.alloc(dn, &BaseType::Usize, false);
                g.copy_usizes(cell_shp, g.elem_ptr(shp, lead, &BaseType::Usize), dn);
                let offset = g.builder.build_int_mul(k, clen, "").unwrap();
                let cell_data = g.alloc(clen, &base, false);
                let bytes = (g.builder)
                    .build_int_mul(clen, g.cx.elem_size(&base), "")
                    .unwrap();
                let from = g.elem_ptr(data, offset, &base);
                (g.builder)
                    .build_memcpy(cell_data, 1, from, 1, bytes)
                    .unwrap();
                (g.raw(clen, dn, cell_shp, cell_data).into(), false)
            };
            let mut holes = 0;
            let args: Vec<_> = (f.fun.args.iter())
                .map(|arg| match *arg {
                    Some(v) => (g.load(v), g.is_scalar(v)),
                    None => {
                        holes += 1;
                        match holes {
                            1 => (g.load(lhs), g.is_scalar(lhs)),
                            _ => cell,
                        }
                    }
                })
                .collect();
            g.call_udf(lhs, udf, &args);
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
    /// `ShapeOverflow` at `span`, reporting the whole shape, when it overflows `usize`. That
    /// can only happen when another extent is 0, as in `[huge, huge, 0]`.
    fn extent_product(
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
        let mul = Intrinsic::find("llvm.umul.with.overflow")
            .and_then(|i| i.get_declaration(self.cx.module, &[usize_t.into()]))
            .expect("LLVM has `llvm.umul.with.overflow`");
        let n = self.builder.build_int_sub(to, from, "").unwrap();
        self.count_loop(n, |g, d| {
            let i = g.builder.build_int_add(from, d, "").unwrap();
            let acc = g.load_usize(product);
            let result = (g.builder)
                .build_call(mul, &[acc.into(), g.usize_at(shp, i).into()], "")
                .unwrap()
                .try_as_basic_value()
                .unwrap_basic()
                .into_struct_value();
            let value = g.builder.build_extract_value(result, 0, "").unwrap();
            let overflowed = g.builder.build_extract_value(result, 1, "").unwrap();
            let fits = (g.builder)
                .build_not(overflowed.into_int_value(), "")
                .unwrap();
            let none = g.no_numbers();
            g.fail_unless(fits, FailKind::ShapeOverflow, span, (shp, dim), none);
            g.builder.build_store(product, value).unwrap();
        });
        self.load_usize(product)
    }
}

#[cfg(test)]
mod tests {
    use std::mem::MaybeUninit;

    use imp_core::{ImpArray, ImpArrayRaw};

    use crate::cg::llvm::test_jit::{Jit, assert_aborts, jit};

    type Scalar1 = unsafe extern "C" fn(*const ImpArrayRaw) -> i32;
    type Out1 = unsafe extern "C" fn(*mut ImpArrayRaw, *const ImpArrayRaw);
    type Out2 = unsafe extern "C" fn(*mut ImpArrayRaw, *const ImpArrayRaw, *const ImpArrayRaw);

    const FOLDS: &str = "
        fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
        fn add(i32[n] a, i32[n] b) -> i32[n] { { @addSxS(@selVxA(iv, a), @selVxA(iv, b)) | iv < [n] } }
        fn total(i32[d:shp] arr) -> i32 { fold(0i32, +, arr) }
        fn colsum(i32[m,n] arr) -> i32[n] { fold({ 0i32 | _ < [n] }, +, arr) }
        fn sumlast(i32[d:shp,n] arr) -> i32[n] { fold({ 0i32 | _ < [n] }, +, arr) }
        fn h(i32 z, i32[d:t] a) -> i32 { fold(z, add, a) }
        fn first(i32[5] a, i32[_] b) -> i32[5] { a }
        fn bad(i32[5] z, i32[m,n] arr) -> i32[5] { fold(z, first, arr) }
    ";

    fn raw(shape: Vec<usize>, data: Vec<i32>) -> ImpArrayRaw {
        ImpArray::new(shape, data).into_raw()
    }

    fn ones(shape: Vec<usize>) -> ImpArrayRaw {
        let n = shape.iter().product();
        raw(shape, vec![1; n])
    }

    /// The array that `call` writes through the out-pointer it is given (D4), as its shape
    /// and data.
    fn out(call: impl FnOnce(*mut ImpArrayRaw)) -> (Vec<usize>, Vec<i32>) {
        let mut out = MaybeUninit::uninit();
        call(out.as_mut_ptr());
        let a = unsafe { ImpArray::<i32>::from_raw(out.assume_init()) };
        (a.shape().to_vec(), a.data().to_vec())
    }

    fn total(j: &Jit, a: ImpArrayRaw) -> i32 {
        let total = unsafe { j.get::<Scalar1>("IMP_total__i32_d0_shp") };
        unsafe { total.call(&a) }
    }

    fn vector_fold(j: &Jit, name: &str, a: ImpArrayRaw) -> (Vec<usize>, Vec<i32>) {
        let f = unsafe { j.get::<Out1>(name) };
        out(|o| unsafe { f.call(o, &a) })
    }

    /// A scalar neutral folds every element, whatever the rank; a rank-0 array is one cell.
    #[test]
    fn sum_over_ranks() {
        let j = jit(FOLDS);
        assert_eq!(total(&j, raw(vec![], vec![7])), 7);
        assert_eq!(total(&j, raw(vec![4], vec![1, 2, 3, 4])), 10);
        assert_eq!(total(&j, raw(vec![2, 2], vec![1, 2, 3, 4])), 10);
        assert_eq!(total(&j, ones(vec![2, 3, 4])), 24);
        let h = unsafe {
            j.get::<unsafe extern "C" fn(i32, *const ImpArrayRaw) -> i32>("IMP_h__i32_0__i32_d0_t")
        };
        assert_eq!(unsafe { h.call(5, &ones(vec![2, 2, 3])) }, 17);
    }

    /// A vector neutral folds the rows: the cells are views of the trailing axis.
    #[test]
    fn sum_of_rows() {
        let j = jit(FOLDS);
        assert_eq!(
            vector_fold(
                &j,
                "IMP_colsum__i32_m_n",
                raw(vec![2, 3], vec![1, 2, 3, 4, 5, 6])
            ),
            (vec![3], vec![5, 7, 9])
        );
        assert_eq!(
            vector_fold(
                &j,
                "IMP_sumlast__i32_d0_shp_n",
                raw(vec![2, 3], vec![1, 2, 3, 4, 5, 6])
            ),
            (vec![3], vec![5, 7, 9])
        );
        // `ATP` reads `n` at axis 1, not the last axis (TODO.md), so both are 3 here.
        assert_eq!(
            vector_fold(&j, "IMP_sumlast__i32_d0_shp_n", ones(vec![2, 3, 3])),
            (vec![3], vec![6, 6, 6])
        );
    }

    /// An empty frame leaves the neutral; an empty cell is not an empty frame.
    #[test]
    fn empty_frame() {
        let j = jit(FOLDS);
        assert_eq!(total(&j, raw(vec![0, 3], vec![])), 0);
        assert_eq!(
            vector_fold(&j, "IMP_colsum__i32_m_n", raw(vec![0, 3], vec![])),
            (vec![3], vec![0, 0, 0])
        );
        assert_eq!(
            vector_fold(&j, "IMP_colsum__i32_m_n", raw(vec![2, 0], vec![])),
            (vec![0], vec![])
        );
    }

    /// A fixed argument of the fold function is passed in every call, in its position.
    #[test]
    fn fixed_arguments() {
        let j = jit("
            fn mad(i32 k, i32 acc, i32 x, i32 m) -> i32 { @addSxS(acc, @subSxS(@mulSxS(k, x), m)) }
            fn f(i32 k, i32 m, i32[n] a) -> i32 { fold(0i32, mad(k, _, _, m), a) }
        ");
        let f = unsafe {
            j.get::<unsafe extern "C" fn(i32, i32, *const ImpArrayRaw) -> i32>(
                "IMP_f__i32_0__i32_0__i32_n",
            )
        };
        assert_eq!(unsafe { f.call(10, 1, &raw(vec![3], vec![1, 2, 3])) }, 57);
    }

    /// `bool` elements are stored as `i8` and loaded as `i1`.
    #[test]
    fn fold_over_bools() {
        let j = jit("
            fn or(bool a, bool b) -> bool { @orSxS(a, b) }
            fn any(bool[d:s] a) -> bool { fold(false, or, a) }
        ");
        let any = unsafe {
            j.get::<unsafe extern "C" fn(*const ImpArrayRaw) -> bool>("IMP_any__bool_d0_s")
        };
        let bools = |data: Vec<bool>| ImpArray::new(vec![data.len()], data).into_raw();
        assert!(unsafe { any.call(&bools(vec![false, true, false])) });
        assert!(!unsafe { any.call(&bools(vec![false, false])) });
        assert!(!unsafe { any.call(&bools(vec![])) });
    }

    /// A fold function that returns its cell makes the cell the result, which the host owns
    /// and frees: the cell is a copy, not a view into the array.
    #[test]
    fn returned_cell_is_owned() {
        let j = jit("
            fn second(i32[n] a, i32[n] b) -> i32[n] { b }
            fn last(i32[n] z, i32[m,n] arr) -> i32[n] { fold(z, second, arr) }
        ");
        let last = unsafe { j.get::<Out2>("IMP_last__i32_n__i32_m_n") };
        let (z, arr) = (
            raw(vec![2], vec![0, 0]),
            raw(vec![3, 2], vec![1, 2, 3, 4, 5, 6]),
        );
        assert_eq!(
            out(|o| unsafe { last.call(o, &z, &arr) }),
            (vec![2], vec![5, 6])
        );
    }

    /// `ImpArrayRaw`'s layout, to build an array by hand whose shape `ImpArray::new` rejects,
    /// such as `[usize::MAX, 2, 0]`: its product overflows before it reaches the 0.
    #[repr(C)]
    struct Raw {
        len: usize,
        dim: usize,
        shp: *const usize,
        data: *const i32,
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
                    "fn c(i32[a,b,n] arr) -> i32[n] { fold({ 0i32 | _ < [n] }, +, arr) } \
                     fn add(i32[n] a, i32[n] b) -> i32[n] { a }",
                );
                let c = unsafe { j.get::<Out1>("IMP_c__i32_a_b_n") };
                let shape = [usize::MAX, 2, 0];
                let arr = Raw {
                    len: 0,
                    dim: 3,
                    shp: shape.as_ptr(),
                    data: std::ptr::null(),
                };
                let arr = &arr as *const Raw as *const ImpArrayRaw;
                let mut o = MaybeUninit::uninit();
                unsafe { c.call(o.as_mut_ptr(), arr) };
            },
        );
    }

    fn bad(shape: Vec<usize>) {
        let j = jit(FOLDS);
        let bad = unsafe { j.get::<Out2>("IMP_bad__i32_5__i32_m_n") };
        let z = raw(vec![5], vec![0; 5]);
        out(|o| unsafe { bad.call(o, &z, &ones(shape)) });
    }

    #[test]
    fn fold_split_aborts() {
        assert_aborts(
            concat!(module_path!(), "::fold_split_aborts"),
            "<input>:9: fold: array of shape [2, 3] has no cells of the neutral element's shape [5]",
            || bad(vec![2, 3]),
        );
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
                let k = unsafe { j.get::<Out2>("IMP_k__i32_2_2__i32_d0_s") };
                let z = raw(vec![2, 2], vec![0; 4]);
                out(|o| unsafe { k.call(o, &z, &raw(vec![3], vec![1, 2, 3])) });
            },
        );
    }
}
