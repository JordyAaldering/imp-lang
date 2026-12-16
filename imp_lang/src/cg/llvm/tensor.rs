//! Comprehensions in `CGL` with scalar cells (D9).
//!
//! The bounds of every partition are checked first: a bound must be a vector (`BoundRank`),
//! `lb` and `ub` must have one length (`BoundLength`), and every partition's `ub` the first's
//! (`PartitionLength`); each check is skipped when the types show it. The result's shape is
//! the element-wise max of the `ub`s, its element count a product that fails with
//! `ShapeOverflow` when it overflows. It is allocated up front, zero-filled unless it has a
//! single partition without `lb`. The partitions then fill it in reverse source order, so
//! earlier ones overwrite later ones. Each cell is written at the row-major position of `iv`
//! in the result's shape.
//!
//! A partition whose `iv` has a static length gets one loop per axis; any other one flat loop
//! over its number of indices, unravelled into `iv` in row-major order. Either loop counts
//! over the extent `ub - lb`, clamped to 0, so `lb > ub` runs nothing, and neither does any
//! other zero extent. A flat loop whose bounds are empty at run time (`iv < []`) runs once,
//! with an empty `iv`, and gives a rank-0 array. A static `iv` lives in entry-block allocas
//! (one element even for length 0); a run-time length gets its buffer from `imp.alloc`, once,
//! before the loop. Every iteration overwrites it, which is safe because only the body's
//! scalar value outlives the iteration. A static length 0 (`iv < []`) emits only the first
//! partition's body, once: its value is the result.

use imp_core::rt::FailKind;
use inkwell::{
    AddressSpace, IntPredicate,
    values::{IntValue, PointerValue},
};

use super::{
    fundef::{DATA, DIM, FunGen, LEN},
    rt::Slice,
};
use crate::{
    ast::{Partition, Tensor, Typed},
    common::{
        index_vec::VarId,
        span::Span,
        ty::{AxisPattern, BaseType, Extent, Type, ValueType},
    },
};

/// The bounds of one partition, read before its loops.
struct Bounds<'ctx> {
    /// The data of `lb`, if there is one.
    lb: Option<PointerValue<'ctx>>,
    /// The data of `ub`.
    ub: PointerValue<'ctx>,
    /// The length of `ub`, a constant when `iv`'s length is static.
    n: IntValue<'ctx>,
    /// `iv`'s static length.
    len: Option<usize>,
}

impl<'ctx> FunGen<'_, 'ctx> {
    /// A comprehension, stored in `lhs`'s slot. `span` locates the bound checks.
    pub(super) fn tensor(&mut self, lhs: VarId, t: &Tensor<Typed>, span: Span) {
        let bounds: Vec<Bounds<'ctx>> = t.parts.iter().map(|p| self.bounds(p, span)).collect();
        self.partition_length_checks(t, &bounds, span);
        let first = &t.parts[0];
        let k = bounds.iter().find_map(|b| b.len);
        if k == Some(0) {
            // One index, `[]`: the result is the body's value itself, as `TI` types it.
            let iv_data = self.entry_alloca(self.cx.usize_t.array_type(1), "iv");
            self.set_iv(first.iv, self.cx.usize(0), iv_data);
            self.block(&first.body);
            let ret = first.body.ret;
            self.assign(lhs, self.load(ret), self.is_scalar(ret));
            return;
        }
        if t.parts.iter().any(|p| !self.is_scalar(p.body.ret)) {
            todo!("non-scalar comprehension cells in CGL (S23)");
        }
        let dim = match k {
            Some(k) => self.cx.usize(k as u64),
            None => bounds[0].n,
        };
        let shp = self.alloc(dim, &BaseType::Usize, false);
        self.count_loop(dim, |g, d| {
            let extents = bounds.iter().map(|b| g.usize_at(b.ub, d));
            let max = extents
                .reduce(|a, b| {
                    let b_greater = (g.builder)
                        .build_int_compare(IntPredicate::UGT, b, a, "")
                        .unwrap();
                    (g.builder)
                        .build_select(b_greater, b, a, "")
                        .unwrap()
                        .into_int_value()
                })
                .expect("a comprehension has a partition");
            g.store_elem(shp, d, &BaseType::Usize, max.into());
        });
        let len = self.extent_product(shp, self.cx.usize(0), dim, dim, span);
        let single = t.parts.len() == 1 && first.lb.is_none();
        let base = self.base(lhs).clone();
        let data = self.alloc(len, &base, !single);
        for (p, b) in t.parts.iter().zip(&bounds).rev() {
            self.index_loops(p, b, &mut |g, flat, iv_data| {
                let pos = match flat {
                    Some(flat) if single => flat,
                    _ => g.position(shp, iv_data, b.n),
                };
                g.block(&p.body);
                g.store_elem(data, pos, &base, g.load(p.body.ret));
            });
        }
        self.assign(lhs, self.raw(len, dim, shp, data).into(), false);
    }

    /// Reads `p`'s bounds. Unless the types show it, each bound is checked to be a vector
    /// (`BoundRank`), then `lb` and `ub` to have one length (`BoundLength`).
    fn bounds(&mut self, p: &Partition<Typed>, span: Span) -> Bounds<'ctx> {
        let lb = p.lb.map(|lb| self.raw_of(lb));
        let ub = self.raw_of(p.ub);
        for (v, raw) in p.lb.zip(lb).into_iter().chain([(p.ub, ub)]) {
            if self.ty(v).rank() == Some(1) {
                continue;
            }
            let dim = self.field(raw, DIM).into_int_value();
            let is_vector = (self.builder)
                .build_int_compare(IntPredicate::EQ, dim, self.cx.usize(1), "")
                .unwrap();
            let a = self.numbers(&[dim]);
            self.fail_unless(is_vector, FailKind::BoundRank, span, a, self.no_numbers());
        }
        let ub_len = self.field(ub, LEN).into_int_value();
        if let (Some(lb_var), Some(lb)) = (p.lb, lb)
            && !same_length(self.ty(lb_var), self.ty(p.ub))
        {
            let lb_len = self.field(lb, LEN).into_int_value();
            let same = (self.builder)
                .build_int_compare(IntPredicate::EQ, lb_len, ub_len, "")
                .unwrap();
            let (a, b) = (self.numbers(&[lb_len]), self.numbers(&[ub_len]));
            self.fail_unless(same, FailKind::BoundLength, span, a, b);
        }
        let len = self.ty(p.iv).shape.shape().map(|s| s[0]);
        Bounds {
            lb: lb.map(|lb| self.field(lb, DATA).into_pointer_value()),
            ub: self.field(ub, DATA).into_pointer_value(),
            n: len.map_or(ub_len, |len| self.cx.usize(len as u64)),
            len,
        }
    }

    /// Unless the types show it, checks that every partition's `ub` has the first's length
    /// (`PartitionLength`). With `bounds`' checks, all bounds then have one length.
    fn partition_length_checks(&mut self, t: &Tensor<Typed>, bounds: &[Bounds<'ctx>], span: Span) {
        let ub0 = t.parts[0].ub;
        for (p, b) in t.parts.iter().zip(bounds).skip(1) {
            if same_length(self.ty(ub0), self.ty(p.ub)) {
                continue;
            }
            let same = (self.builder)
                .build_int_compare(IntPredicate::EQ, b.n, bounds[0].n, "")
                .unwrap();
            let (a, b) = (self.numbers(&[bounds[0].n]), self.numbers(&[b.n]));
            self.fail_unless(same, FailKind::PartitionLength, span, a, b);
        }
    }

    /// Emits the loops over `p`'s index space, with `iv` set in the innermost one, and
    /// `body(self, flat, iv_data)` there. `flat` is the flat loop's counter, `None` for
    /// per-axis loops; `iv_data` is `iv`'s buffer.
    fn index_loops(
        &mut self,
        p: &Partition<Typed>,
        b: &Bounds<'ctx>,
        body: &mut dyn FnMut(&mut Self, Option<IntValue<'ctx>>, PointerValue<'ctx>),
    ) {
        if let Some(rank) = b.len {
            let iv_data = self.entry_alloca(self.cx.usize_t.array_type(rank.max(1) as u32), "iv");
            self.set_iv(p.iv, b.n, iv_data);
            self.axis_loops(0, rank, b, iv_data, &mut |g| body(g, None, iv_data));
            return;
        }
        let iv_data = self.alloc(b.n, &BaseType::Usize, false);
        self.set_iv(p.iv, b.n, iv_data);
        // No overflow: each extent is at most the result's, whose count `extent_product` checked.
        let count = self.entry_alloca(self.cx.usize_t, "count");
        self.builder.build_store(count, self.cx.usize(1)).unwrap();
        self.count_loop(b.n, |g, d| {
            let e = g.extent(b, d);
            let acc = g.load_usize(count);
            let acc = g.builder.build_int_mul(acc, e, "").unwrap();
            g.builder.build_store(count, acc).unwrap();
        });
        let count = self.load_usize(count);
        let rest = self.entry_alloca(self.cx.usize_t, "rest");
        self.count_loop(count, |g, flat| {
            g.builder.build_store(rest, flat).unwrap();
            // The last axis varies fastest. A loop that runs has no zero extent.
            g.count_loop(b.n, |g, c| {
                let last = g.builder.build_int_sub(b.n, g.cx.usize(1), "").unwrap();
                let d = g.builder.build_int_sub(last, c, "").unwrap();
                let e = g.extent(b, d);
                let r = g.load_usize(rest);
                let i = g.builder.build_int_unsigned_rem(r, e, "").unwrap();
                let i = g.builder.build_int_add(g.lower(b, d), i, "").unwrap();
                g.store_elem(iv_data, d, &BaseType::Usize, i.into());
                let r = g.builder.build_int_unsigned_div(r, e, "").unwrap();
                g.builder.build_store(rest, r).unwrap();
            });
            body(g, Some(flat), iv_data);
        });
    }

    /// One loop per axis from `d` to `rank`, each setting `iv_data[d]`, and `body` inside the
    /// innermost.
    fn axis_loops(
        &mut self,
        d: usize,
        rank: usize,
        b: &Bounds<'ctx>,
        iv_data: PointerValue<'ctx>,
        body: &mut dyn FnMut(&mut Self),
    ) {
        if d == rank {
            body(self);
            return;
        }
        let axis = self.cx.usize(d as u64);
        let (lo, e) = (self.lower(b, axis), self.extent(b, axis));
        self.count_loop(e, |g, c| {
            let i = g.builder.build_int_add(lo, c, "").unwrap();
            g.store_elem(iv_data, axis, &BaseType::Usize, i.into());
            g.axis_loops(d + 1, rank, b, iv_data, body);
        });
    }

    /// Stores in `iv`'s slot the vector of length `n` whose data is `iv_data`; its shape
    /// `[n]` is an entry-block alloca.
    fn set_iv(&self, iv: VarId, n: IntValue<'ctx>, iv_data: PointerValue<'ctx>) {
        let shp = self.entry_alloca(self.cx.usize_t, "iv_shp");
        self.builder.build_store(shp, n).unwrap();
        self.store(iv, self.raw(n, self.cx.usize(1), shp, iv_data).into());
    }

    /// The lower bound on axis `d`: `lb[d]`, or 0 without `lb`.
    fn lower(&self, b: &Bounds<'ctx>, d: IntValue<'ctx>) -> IntValue<'ctx> {
        match b.lb {
            Some(lb) => self.usize_at(lb, d),
            None => self.cx.usize(0),
        }
    }

    /// The extent on axis `d`: `ub[d] - lb[d]`, clamped to 0 where `lb > ub` (it would wrap).
    fn extent(&self, b: &Bounds<'ctx>, d: IntValue<'ctx>) -> IntValue<'ctx> {
        let ub = self.usize_at(b.ub, d);
        let Some(lb) = b.lb else {
            return ub;
        };
        let lb = self.usize_at(lb, d);
        let builder = &self.builder;
        let above = (builder)
            .build_int_compare(IntPredicate::UGT, ub, lb, "")
            .unwrap();
        let diff = builder.build_int_sub(ub, lb, "").unwrap();
        (builder)
            .build_select(above, diff, self.cx.usize(0), "")
            .unwrap()
            .into_int_value()
    }

    /// The row-major position of the index `iv_data` (of length `n`) in the shape `shp`.
    fn position(
        &mut self,
        shp: PointerValue<'ctx>,
        iv_data: PointerValue<'ctx>,
        n: IntValue<'ctx>,
    ) -> IntValue<'ctx> {
        let pos = self.entry_alloca(self.cx.usize_t, "pos");
        self.builder.build_store(pos, self.cx.usize(0)).unwrap();
        self.count_loop(n, |g, d| {
            let acc = g.load_usize(pos);
            let acc = (g.builder)
                .build_int_mul(acc, g.usize_at(shp, d), "")
                .unwrap();
            let acc = (g.builder)
                .build_int_add(acc, g.usize_at(iv_data, d), "")
                .unwrap();
            g.builder.build_store(pos, acc).unwrap();
        });
        self.load_usize(pos)
    }

    /// `v`'s array type. A bound, `iv`, or a fold's neutral or array is never a tuple.
    pub(super) fn ty(&self, v: VarId) -> &Type<VarId> {
        match &self.vars[v].ty {
            ValueType::Array(ty) => ty,
            ValueType::Tuple(_) => unreachable!("a bound, `iv` or a fold operand is an array"),
        }
    }

    /// The `usize` at index `i` of `data`.
    pub(super) fn usize_at(&self, data: PointerValue<'ctx>, i: IntValue<'ctx>) -> IntValue<'ctx> {
        self.load_elem(data, i, &BaseType::Usize).into_int_value()
    }

    /// The `usize` in the slot `slot`.
    pub(super) fn load_usize(&self, slot: PointerValue<'ctx>) -> IntValue<'ctx> {
        (self.builder)
            .build_load(self.cx.usize_t, slot, "")
            .unwrap()
            .into_int_value()
    }

    /// `values` in an entry-block buffer, as a slice for `imp_rt_fail`.
    fn numbers(&self, values: &[IntValue<'ctx>]) -> Slice<'ctx> {
        let n = values.len() as u32;
        let buf = self.entry_alloca(self.cx.usize_t.array_type(n), "numbers");
        for (i, &v) in values.iter().enumerate() {
            self.store_elem(buf, self.cx.usize(i as u64), &BaseType::Usize, v.into());
        }
        (buf, self.cx.usize(n as u64))
    }

    /// The empty slice, for a failure that reports no second number.
    pub(super) fn no_numbers(&self) -> Slice<'ctx> {
        let null = self
            .cx
            .context
            .ptr_type(AddressSpace::default())
            .const_null();
        (null, self.cx.usize(0))
    }
}

/// Whether vectors of types `a` and `b` surely have the same length: an equal constant or
/// pattern variable as their one extent.
fn same_length(a: &Type<VarId>, b: &Type<VarId>) -> bool {
    match (a.get_vector(), b.get_vector()) {
        (Some(AxisPattern::Extent(x)), Some(AxisPattern::Extent(y))) => x == y && *x != Extent::Any,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::mem::MaybeUninit;

    use imp_core::{ImpArray, ImpArrayRaw};

    use crate::cg::llvm::test_jit::{Jit, assert_aborts, jit};

    type Out0 = unsafe extern "C" fn(*mut ImpArrayRaw);
    type Out1<A> = unsafe extern "C" fn(*mut ImpArrayRaw, A);
    type Out2<A, B> = unsafe extern "C" fn(*mut ImpArrayRaw, A, B);

    /// The array that `call` writes through the out-pointer it is given (D4), as its shape
    /// and data.
    fn out<T: Copy>(call: impl FnOnce(*mut ImpArrayRaw)) -> (Vec<usize>, Vec<T>) {
        let mut out = MaybeUninit::uninit();
        call(out.as_mut_ptr());
        let a = unsafe { ImpArray::<T>::from_raw(out.assume_init()) };
        (a.shape().to_vec(), a.data().to_vec())
    }

    fn raw<T: Copy>(shape: Vec<usize>, data: Vec<T>) -> ImpArrayRaw {
        ImpArray::new(shape, data).into_raw()
    }

    /// A static `iv` length gets one loop per axis; `iv` counts in row-major order.
    #[test]
    fn per_axis_loops() {
        let j = jit("
            fn m() -> usize[_,_] {
                { @addSxS(@mulSxS(@selVxA([0], iv), 10), @selVxA([1], iv)) | iv < [2, 3] }
            }
        ");
        let m = unsafe { j.get::<Out0>("IMP_m__void") };
        assert_eq!(
            out::<usize>(|o| unsafe { m.call(o) }),
            (vec![2, 3], vec![0, 1, 2, 10, 11, 12])
        );
    }

    const COPY: &str = "
        fn copy(i32[d:s] a) -> i32[d:s] { { @selVxA(iv, a) | iv < @shapeA(a) } }
        fn from(usize[d] l, i32[d:s] a) -> i32[d:s] { { @selVxA(iv, a) | l <= iv < @shapeA(a) } }
    ";

    fn copy(j: &Jit, a: ImpArrayRaw) -> (Vec<usize>, Vec<i32>) {
        let copy = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_copy__i32_d0_s") };
        out(|o| unsafe { copy.call(o, &a) })
    }

    fn from(j: &Jit, l: Vec<usize>, a: ImpArrayRaw) -> (Vec<usize>, Vec<i32>) {
        let from = unsafe {
            j.get::<Out2<*const ImpArrayRaw, *const ImpArrayRaw>>("IMP_from__usize_d__i32_d0_s")
        };
        out(|o| unsafe { from.call(o, &ImpArray::vector(l).into_raw(), &a) })
    }

    /// A run-time `iv` length gets one flat loop, unravelled in row-major order; the run-time
    /// `iv < []` runs once and gives a rank-0 array.
    #[test]
    fn flat_loop() {
        let j = jit(COPY);
        let data: Vec<i32> = (0..24).collect();
        assert_eq!(
            copy(&j, raw(vec![2, 3, 4], data.clone())),
            (vec![2, 3, 4], data)
        );
        assert_eq!(
            copy(&j, raw(vec![5], vec![1, 2, 3, 4, 5])).1,
            [1, 2, 3, 4, 5]
        );
        assert_eq!(copy(&j, raw(vec![], vec![7])), (vec![], vec![7]));
    }

    /// A flat loop with a lower bound starts there and leaves the rest zero; `lb > ub` on one
    /// axis empties the whole space.
    #[test]
    fn flat_loop_with_a_lower_bound() {
        let j = jit(COPY);
        let a = || raw(vec![2, 3], vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(
            from(&j, vec![1, 1], a()),
            (vec![2, 3], vec![0, 0, 0, 0, 5, 6])
        );
        assert_eq!(from(&j, vec![0, 5], a()), (vec![2, 3], vec![0; 6]));
    }

    /// A zero extent gives an empty result, in both kinds of loop.
    #[test]
    fn zero_extent() {
        let j = jit("fn z(usize n) -> usize[_,_] { { 1 | iv < [n, 3] } }");
        let z = unsafe { j.get::<Out1<usize>>("IMP_z__usize_0") };
        assert_eq!(
            out::<usize>(|o| unsafe { z.call(o, 0) }),
            (vec![0, 3], vec![])
        );
        assert_eq!(
            out::<usize>(|o| unsafe { z.call(o, 1) }),
            (vec![1, 3], vec![1, 1, 1])
        );
        let j = jit(COPY);
        assert_eq!(
            copy(&j, raw(vec![2, 0], Vec::<i32>::new())),
            (vec![2, 0], vec![])
        );
    }

    /// Earlier partitions overwrite later ones; the shape is the max of the `ub`s, and what no
    /// partition covers is zero.
    #[test]
    fn partitions_overwrite_in_source_order() {
        let j = jit("
            fn p() -> usize[_] { { 1 | iv < [2]; 2 | [1] <= iv < [4]; 3 | iv < [5] } }
            fn z() -> bool[_] { { true | [2] <= iv < [4] } }
        ");
        let p = unsafe { j.get::<Out0>("IMP_p__void") };
        assert_eq!(
            out::<usize>(|o| unsafe { p.call(o) }),
            (vec![5], vec![1, 1, 2, 2, 3])
        );
        let z = unsafe { j.get::<Out0>("IMP_z__void") };
        assert_eq!(
            out::<bool>(|o| unsafe { z.call(o) }),
            (vec![4], vec![false, false, true, true])
        );
    }

    /// `lb > ub` on an axis runs nothing (the extent does not wrap around).
    #[test]
    fn lower_bound_above_upper_bound() {
        let j = jit("fn r(usize l) -> usize[_] { { 7 | [l] <= iv < [2] } }");
        let r = unsafe { j.get::<Out1<usize>>("IMP_r__usize_0") };
        assert_eq!(
            out::<usize>(|o| unsafe { r.call(o, 3) }),
            (vec![2], vec![0, 0])
        );
        assert_eq!(
            out::<usize>(|o| unsafe { r.call(o, 1) }),
            (vec![2], vec![0, 7])
        );
    }

    /// A static `iv < []` runs the first body once; its value is the result.
    #[test]
    fn empty_index_vector() {
        let j = jit("fn e(i32 x) -> i32 { { x | iv < [] } }");
        let e = unsafe { j.get::<unsafe extern "C" fn(i32) -> i32>("IMP_e__i32_0") };
        assert_eq!(unsafe { e.call(5) }, 5);
    }

    #[test]
    fn bound_of_rank_two_aborts() {
        assert_aborts(
            concat!(module_path!(), "::bound_of_rank_two_aborts"),
            "<input>:1: bound of rank 2, expected rank 1",
            || {
                let j = jit("fn b(usize[d:s] u) -> usize[d:s] { { 1 | iv < u } }");
                let b = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_b__usize_d0_s") };
                out::<usize>(|o| unsafe { b.call(o, &raw(vec![1, 1], vec![1usize])) });
            },
        );
    }

    #[test]
    fn bounds_of_different_lengths_abort() {
        assert_aborts(
            concat!(module_path!(), "::bounds_of_different_lengths_abort"),
            "<input>:1: bounds of different lengths: lower 1, upper 2",
            || {
                let j =
                    jit("fn l(usize[n] lo, usize[m] hi) -> usize[m:hi] { { 1 | lo <= iv < hi } }");
                let l = unsafe {
                    j.get::<Out2<*const ImpArrayRaw, *const ImpArrayRaw>>("IMP_l__usize_n__usize_m")
                };
                let (lo, hi) = (
                    ImpArray::vector(vec![0usize]),
                    ImpArray::vector(vec![1usize, 2]),
                );
                out::<usize>(|o| unsafe { l.call(o, &lo.into_raw(), &hi.into_raw()) });
            },
        );
    }

    #[test]
    fn partitions_of_different_lengths_abort() {
        assert_aborts(
            concat!(module_path!(), "::partitions_of_different_lengths_abort"),
            "<input>:1: partition bounds of different lengths: 1 and 2",
            || {
                let j = jit(
                    "fn q(usize[n] a, usize[m] b) -> usize[n:a] { { 1 | iv < a; 2 | iv < b } }",
                );
                let q = unsafe {
                    j.get::<Out2<*const ImpArrayRaw, *const ImpArrayRaw>>("IMP_q__usize_n__usize_m")
                };
                let (a, b) = (
                    ImpArray::vector(vec![1usize]),
                    ImpArray::vector(vec![1usize, 2]),
                );
                out::<usize>(|o| unsafe { q.call(o, &a.into_raw(), &b.into_raw()) });
            },
        );
    }

    /// `n - 1` with `n = 0` wraps to `usize::MAX`; the second axis makes the element count
    /// overflow.
    #[test]
    fn shape_overflow_aborts() {
        assert_aborts(
            concat!(module_path!(), "::shape_overflow_aborts"),
            &format!(
                "<input>:1: the size of shape [{}, 2] overflows usize",
                usize::MAX
            ),
            || {
                let j = jit("fn o(usize n) -> usize[_,_] { { 0 | j < [@subSxS(n, 1), 2] } }");
                let o_ = unsafe { j.get::<Out1<usize>>("IMP_o__usize_0") };
                out::<usize>(|o| unsafe { o_.call(o, 0) });
            },
        );
    }

    /// The stdlib's `cat` and partial `sel` for `i32` (S18). A copy of
    /// `examples/cells/src/cells.imp`, which is the reference: keep the two in sync.
    const SEL: &str = "
        fn cat(usize[n] a, usize[m] b) -> usize[o] {
            { @selVxA([i], a)             | [0] <= [i] < [n];
              @selVxA([@subSxS(i, n)], b) | [n] <= [i] < [@addSxS(n, m)] }
        }
        fn sel(usize[o] idx, i32[o:oshp,i:ishp] arr) -> i32[i:ishp] {
            { @selVxA(cat(idx, iv), arr) | iv < ishp }
        }
        fn sel(usize idx, i32[n,i:ishp] arr) -> i32[i:ishp] {
            { @selVxA(cat([idx], iv), arr) | iv < ishp }
        }
    ";

    /// Partial `sel` with an index vector gives the cell at that index: a row, the whole
    /// array for `[]`, and a rank-0 cell for a full index.
    #[test]
    fn partial_sel() {
        let j = jit(SEL);
        let sel = unsafe {
            j.get::<Out2<*const ImpArrayRaw, *const ImpArrayRaw>>(
                "IMP_sel__usize_o__i32_o0_oshp_i0_ishp",
            )
        };
        let call = |idx: Vec<usize>| {
            let (idx, a) = (
                ImpArray::vector(idx).into_raw(),
                raw(vec![2, 2], vec![1i32, 2, 3, 4]),
            );
            out::<i32>(|o| unsafe { sel.call(o, &idx, &a) })
        };
        assert_eq!(call(vec![1]), (vec![2], vec![3, 4]));
        assert_eq!(call(vec![]), (vec![2, 2], vec![1, 2, 3, 4]));
        assert_eq!(call(vec![1, 0]), (vec![], vec![3]));
    }

    /// Partial `sel` into an array with an empty axis gives an empty cell of the right shape.
    #[test]
    fn partial_sel_of_an_empty_cell() {
        let j = jit(SEL);
        let sel = unsafe {
            j.get::<Out2<*const ImpArrayRaw, *const ImpArrayRaw>>(
                "IMP_sel__usize_o__i32_o0_oshp_i0_ishp",
            )
        };
        let (idx, a) = (
            ImpArray::vector(vec![0usize]).into_raw(),
            raw(vec![2, 0], Vec::<i32>::new()),
        );
        assert_eq!(
            out::<i32>(|o| unsafe { sel.call(o, &idx, &a) }),
            (vec![0], vec![])
        );
    }

    /// Partial `sel` with a scalar index gives that row.
    #[test]
    fn partial_sel_with_a_scalar_index() {
        let j = jit(SEL);
        let sel =
            unsafe { j.get::<Out2<usize, *const ImpArrayRaw>>("IMP_sel__usize_0__i32_n_i0_ishp") };
        let a = raw(vec![2, 2], vec![1i32, 2, 3, 4]);
        assert_eq!(
            out::<i32>(|o| unsafe { sel.call(o, 0, &a) }),
            (vec![2], vec![1, 2])
        );
    }
}
