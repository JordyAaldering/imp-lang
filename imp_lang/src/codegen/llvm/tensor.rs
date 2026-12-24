//! Comprehensions in `codegen::llvm`.
//!
//! The bounds of every partition are checked first: a bound must be a vector (`BoundRank`),
//! `lb` and `ub` must have one length (`BoundLength`), and every partition's `ub` the first's
//! (`PartitionLength`); each check is skipped when the types show it. `BoundRank` and
//! `BoundLength` are also skipped on variables they already checked in this or an enclosing
//! block (`FunGen::checked`), such as a nested comprehension's bound from outside, and
//! `BoundLength` when `lb` and `ub` are one variable. The frame shape is
//! the element-wise max of the `ub`s. The result's shape is the frame shape followed by the
//! cell shape, its element count a product that fails with `ShapeOverflow` when it
//! overflows. It is zero-filled unless it has a single partition without `lb`. The
//! partitions fill it in reverse source order, so earlier ones overwrite later ones. Each
//! cell is written at the row-major position of `iv` in the frame shape, times the cell's
//! element count.
//!
//! Where every cell is surely a scalar, the result is allocated up front. Otherwise each
//! cell's data is copied in (a scalar is boxed first), and the cell shape comes from the
//! meet of the bodies' types (`rules::meet_type`, as in `typecheck::type_infer`):
//!
//! - A **closed** cell type, whose normal form has only constant extents, pattern-variable
//!   extents and segments with a shape variable, gives the cell shape from the fundef's
//!   pattern variables, and the result is allocated up front, also when no body runs.
//! - Any other is allocated **lazily**: the first body that runs allocates the result from
//!   its cell's shape. If no body runs, the first partition's body is dry-run (`clone.rs`) with `iv` all zeros, and the zero-filled result is allocated from the shape
//!   of its value.
//!
//! With `ctx.checks`, every cell whose body type is not AKS is compared with the result's
//! cell shape, else `CellShape`; a closed cell too, since `typecheck::type_infer` does not prove
//! the pattern variables of return types. Without, a different shape is undefined behaviour.
//!
//! A partition whose `iv` has a static length gets one loop per axis; any other one flat loop
//! over its number of indices, unravelled into `iv` in row-major order. Either loop counts
//! over the extent `ub - lb`, clamped to 0, so `lb > ub` runs nothing, and neither does any
//! other zero extent. A flat loop whose bounds are empty at run time (`iv < []`) runs once,
//! with an empty `iv`, and gives a rank-0 array. A static `iv` lives in entry-block allocas
//! (one element even for length 0); a run-time length gets its buffer from `imp.alloc`, once,
//! before the loop. Every iteration overwrites it, which is safe because only a copy of the
//! body's value outlives the iteration. A static length 0 (`iv < []`) emits only the first
//! partition's body, once: its value is the result. Where that value is a `usize` array, it
//! may be `iv` itself, so there `iv` gets its buffers from `imp.alloc` instead.

use imp::rt::FailKind;
use inkwell::{
    IntPredicate,
    basic_block::BasicBlock,
    values::{IntValue, PointerValue, StructValue},
};

use super::{
    fundef::{DATA, DIM, FunGen, LEN, SHP},
    rt::Slice,
};
use crate::prelude::*;
use crate::typecheck::rules::{meet_type, normal_form};

/// A bound check that `FunGen::checked` records as emitted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Checked {
    /// `BoundRank` on the variable.
    Rank(VarId),
    /// `BoundLength` on `lb` and `ub`.
    Length(VarId, VarId),
}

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
            // One index, `[]`: the result is the body's value itself, as `typecheck::type_infer`
            // types it.
            let ret = first.body.ret;
            if *self.base(ret) == BaseType::Usize && !self.is_scalar(ret) {
                // That value may be `iv` itself (also through a call or a `Cond`), so `iv`
                // lives on the heap: the result may outlive this frame.
                let one = self.cx.usize(1);
                let shp = self.alloc(one, &BaseType::Usize, true);
                let iv_data = self.alloc(one, &BaseType::Usize, false);
                let iv = self.raw(self.cx.usize(0), one, shp, iv_data);
                self.store(first.iv, iv.into());
            } else {
                let iv_data = self.entry_alloca(self.cx.usize_t.array_type(1), "iv");
                self.set_iv(first.iv, self.cx.usize(0), iv_data);
            }
            self.block(&first.body);
            self.assign(lhs, self.load(ret), self.is_scalar(ret));
            return;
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
        let single = t.parts.len() == 1 && first.lb.is_none();
        if t.parts.iter().any(|p| !self.is_scalar(p.body.ret)) {
            return self.tensor_of_cells(lhs, t, &bounds, (shp, dim), single, span);
        }
        let len = self.extent_product(shp, self.cx.usize(0), dim, dim, span);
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

    /// A comprehension whose cells are not all surely scalars, stored in `lhs`'s slot.
    /// `frame` is the frame shape and its rank, `single` whether its one partition has no `lb`.
    /// The result is built in an entry-block `%ImpArrayRaw` slot: allocated up front when the
    /// cell is closed, otherwise by the first body that runs, from that cell's shape. Each
    /// cell is copied in at `position * cell length`; with `ctx.checks`, one whose body is not
    /// AKS is first compared with the result's cell shape (`CellShape` at `span`).
    fn tensor_of_cells(
        &mut self,
        lhs: VarId,
        t: &Tensor<Typed>,
        bounds: &[Bounds<'ctx>],
        frame: Slice<'ctx>,
        single: bool,
        span: Span,
    ) {
        let base = self.base(lhs).clone();
        let (fshp, fdim) = frame;
        let result = self.entry_alloca(self.cx.raw_t, "result");
        let cell_len = self.entry_alloca(self.cx.usize_t, "cell_len");
        let cell_ty = (t.parts.iter())
            .map(|p| self.ty(p.body.ret).clone())
            .reduce(|a, b| {
                meet_type(&a, &b).expect("typecheck::type_infer checked that no two cells differ")
            })
            .expect("a comprehension has a partition");
        let closed = self.closed_cell_shape(&cell_ty);
        match closed {
            Some(cell) => self.alloc_cells(result, cell_len, frame, cell, !single, &base, span),
            None => {
                let null = self.null();
                let raw = self.raw(self.cx.usize(0), fdim, null, null);
                self.builder.build_store(result, raw).unwrap();
            }
        }
        for (p, b) in t.parts.iter().zip(bounds).rev() {
            self.index_loops(p, b, &mut |g, flat, iv_data| {
                let pos = match flat {
                    Some(flat) if single => flat,
                    _ => g.position(fshp, iv_data, b.n),
                };
                g.block(&p.body);
                let cell = g.raw_of(p.body.ret);
                if closed.is_none() {
                    let (alloc_bb, cont_bb) = g.branch_if_null(g.result_data(result), "alloc");
                    g.builder.position_at_end(alloc_bb);
                    let shape = (
                        g.field(cell, SHP).into_pointer_value(),
                        g.field(cell, DIM).into_int_value(),
                    );
                    g.alloc_cells(result, cell_len, frame, shape, !single, &base, span);
                    g.builder.build_unconditional_branch(cont_bb).unwrap();
                    g.builder.position_at_end(cont_bb);
                }
                let raw = g.load_raw(result);
                if g.cx.ctx.checks && !g.is_aks(p.body.ret) {
                    let shp = g.field(raw, SHP).into_pointer_value();
                    let dim = g.field(raw, DIM).into_int_value();
                    let cell_shp = g.elem_ptr(shp, fdim, &BaseType::Usize);
                    let cell_dim = g.builder.build_int_sub(dim, fdim, "").unwrap();
                    g.cell_shape_check((cell_shp, cell_dim), cell, span);
                }
                let clen = g.load_usize(cell_len);
                let start = g.builder.build_int_mul(pos, clen, "").unwrap();
                let data = g.field(raw, DATA).into_pointer_value();
                let to = g.elem_ptr(data, start, &base);
                let from = g.field(cell, DATA).into_pointer_value();
                g.copy_elems(to, from, clen, &base);
            });
        }
        if closed.is_none() {
            // No body ran: the cell shape comes from a dry run of the first partition.
            let (dry_bb, cont_bb) = self.branch_if_null(self.result_data(result), "dry");
            self.builder.position_at_end(dry_bb);
            let cell = self.dry_run(&t.parts[0], bounds[0].n);
            self.alloc_cells(result, cell_len, frame, cell, true, &base, span);
            self.builder.build_unconditional_branch(cont_bb).unwrap();
            self.builder.position_at_end(cont_bb);
        }
        self.assign(lhs, self.load_raw(result).into(), false);
    }

    /// Branches on whether `ptr` is null, and returns the block taken then, named `name`, and
    /// the block after it. The caller positions the builder in each.
    fn branch_if_null(
        &self,
        ptr: PointerValue<'ctx>,
        name: &str,
    ) -> (BasicBlock<'ctx>, BasicBlock<'ctx>) {
        let context = self.cx.context;
        let then_bb = context.append_basic_block(self.function, name);
        let cont_bb = context.append_basic_block(self.function, "cont");
        let is_null = self.builder.build_is_null(ptr, "").unwrap();
        (self.builder)
            .build_conditional_branch(is_null, then_bb, cont_bb)
            .unwrap();
        (then_bb, cont_bb)
    }

    /// The `data` of the `%ImpArrayRaw` in the slot `result`.
    fn result_data(&self, result: PointerValue<'ctx>) -> PointerValue<'ctx> {
        self.field(self.load_raw(result), DATA).into_pointer_value()
    }

    /// The `%ImpArrayRaw` in the slot `slot`.
    fn load_raw(&self, slot: PointerValue<'ctx>) -> StructValue<'ctx> {
        (self.builder)
            .build_load(self.cx.raw_t, slot, "")
            .unwrap()
            .into_struct_value()
    }

    /// Allocates a comprehension's result of shape `frame ++ cell` (each a shape and its rank),
    /// zero-filled if `zeroed`, into the slot `result`, and stores the cell's element count in
    /// `cell_len`. Both counts fail with `ShapeOverflow` at `span`, reporting the whole shape.
    #[allow(clippy::too_many_arguments)]
    fn alloc_cells(
        &mut self,
        result: PointerValue<'ctx>,
        cell_len: PointerValue<'ctx>,
        frame: Slice<'ctx>,
        cell: Slice<'ctx>,
        zeroed: bool,
        base: &BaseType,
        span: Span,
    ) {
        let ((fshp, fdim), (cshp, cdim)) = (frame, cell);
        let dim = self.builder.build_int_add(fdim, cdim, "").unwrap();
        let shp = self.alloc(dim, &BaseType::Usize, false);
        self.copy_usizes(shp, fshp, fdim);
        self.copy_usizes(self.elem_ptr(shp, fdim, &BaseType::Usize), cshp, cdim);
        let clen = self.extent_product(shp, fdim, dim, dim, span);
        let len = self.extent_product(shp, self.cx.usize(0), dim, dim, span);
        let data = self.alloc(len, base, zeroed);
        self.builder.build_store(cell_len, clen).unwrap();
        let raw = self.raw(len, dim, shp, data);
        self.builder.build_store(result, raw).unwrap();
    }

    /// The shape and rank of a closed cell type, computed from the fundef's pattern
    /// variables, which are always in scope; `None` if `cell`'s normal form has an extent `_`
    /// or a segment without a shape variable.
    fn closed_cell_shape(&mut self, cell: &Type<VarId>) -> Option<Slice<'ctx>> {
        let axes = normal_form(cell).shape.0;
        let closed = axes.iter().all(|axis| {
            matches!(
                axis,
                AxisPattern::Extent(Extent::Const(_) | Extent::Var(_))
                    | AxisPattern::Segment { shp: Some(_), .. }
            )
        });
        if !closed {
            return None;
        }
        // Each axis as its extent, or a segment as its shape vector.
        let parts: Vec<Result<IntValue<'ctx>, StructValue<'ctx>>> = (axes.iter())
            .map(|axis| match axis {
                &AxisPattern::Extent(Extent::Const(n)) => Ok(self.cx.usize(n as u64)),
                AxisPattern::Extent(Extent::Var(v)) => {
                    let value = self.load(*v);
                    let extent = self.represent(value, &BaseType::Usize, self.is_scalar(*v), true);
                    Ok(extent.into_int_value())
                }
                AxisPattern::Segment { shp: Some(s), .. } => Err(self.raw_of(*s)),
                _ => unreachable!("the cell is closed"),
            })
            .collect();
        let rank = |g: &Self, part: &Result<_, StructValue<'ctx>>| match part {
            Ok(_) => g.cx.usize(1),
            Err(shp) => g.field(*shp, LEN).into_int_value(),
        };
        let mut dim = self.cx.usize(0);
        for part in &parts {
            dim = (self.builder)
                .build_int_add(dim, rank(self, part), "")
                .unwrap();
        }
        let shp = self.alloc(dim, &BaseType::Usize, false);
        let mut at = self.cx.usize(0);
        for part in &parts {
            match part {
                Ok(extent) => self.store_elem(shp, at, &BaseType::Usize, (*extent).into()),
                Err(seg) => {
                    let to = self.elem_ptr(shp, at, &BaseType::Usize);
                    let from = self.field(*seg, DATA).into_pointer_value();
                    self.copy_usizes(to, from, rank(self, part));
                }
            }
            at = (self.builder)
                .build_int_add(at, rank(self, part), "")
                .unwrap();
        }
        Some((shp, dim))
    }

    /// Reads `p`'s bounds. Unless the types show it, each bound is checked to be a vector
    /// (`BoundRank`), then `lb` and `ub` to have one length (`BoundLength`). A check already
    /// emitted on the same variables in this or an enclosing block (`FunGen::checked`) is
    /// skipped, and so is `BoundLength` when `lb` and `ub` are one variable.
    fn bounds(&mut self, p: &Partition<Typed>, span: Span) -> Bounds<'ctx> {
        let lb = p.lb.map(|lb| self.raw_of(lb));
        let ub = self.raw_of(p.ub);
        for (v, raw) in p.lb.zip(lb).into_iter().chain([(p.ub, ub)]) {
            if self.ty(v).rank() == Some(1) || self.checked.contains(&Checked::Rank(v)) {
                continue;
            }
            self.checked.push(Checked::Rank(v));
            let dim = self.field(raw, DIM).into_int_value();
            let is_vector = (self.builder)
                .build_int_compare(IntPredicate::EQ, dim, self.cx.usize(1), "")
                .unwrap();
            let a = self.numbers(&[dim]);
            self.fail_unless(is_vector, FailKind::BoundRank, span, a, self.no_numbers());
        }
        let ub_len = self.field(ub, LEN).into_int_value();
        if let (Some(lb_var), Some(lb)) = (p.lb, lb)
            && lb_var != p.ub
            && !same_length(self.ty(lb_var), self.ty(p.ub))
            && !self.checked.contains(&Checked::Length(lb_var, p.ub))
        {
            self.checked.push(Checked::Length(lb_var, p.ub));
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
    pub(super) fn set_iv(&self, iv: VarId, n: IntValue<'ctx>, iv_data: PointerValue<'ctx>) {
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
        (self.cx.null(), self.cx.usize(0))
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

    use imp::{ImpArray, ImpArrayRaw, rt::FailKind};

    use crate::prelude::*;
    use crate::{
        codegen::llvm::test_jit::{Jit, assert_aborts, jit, jit_with},
        test_util::run_to_with,
    };

    type Out0 = unsafe extern "C" fn(*mut ImpArrayRaw);
    type Out1<A> = unsafe extern "C" fn(*mut ImpArrayRaw, A);
    type Out2<A, B> = unsafe extern "C" fn(*mut ImpArrayRaw, A, B);

    /// The array that `call` writes through the out-pointer it is given, as its shape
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

    const COPY: &str = "
        fn copy(i32[d:s] a) -> i32[d:s] { [@selVxA(iv, a) : iv < @shapeA(a)] }
        fn from(usize[d] l, i32[d:s] a) -> i32[d:s] { [@selVxA(iv, a) : l <= iv < @shapeA(a)] }
    ";

    fn copy(j: &Jit, a: ImpArrayRaw) -> (Vec<usize>, Vec<i32>) {
        let copy = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_copy__i32_d0_s") };
        out(|o| unsafe { copy.call(o, &a) })
    }

    fn from(j: &Jit, l: Vec<usize>, a: ImpArrayRaw) -> (Vec<usize>, Vec<i32>) {
        let from = unsafe {
            j.get::<Out2<*const ImpArrayRaw, *const ImpArrayRaw>>("IMP_from__usize_d__i32_d0_s")
        };
        out(|o| unsafe { from.call(o, &ImpArray::vec(l).into_raw(), &a) })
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
        let j = jit("fn z(usize n) -> usize[_,_] { [1 : iv < [n, 3]] }");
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
            fn p() -> usize[_] { [1 : iv < [2]; 2 : [1] <= iv < [4]; 3 : iv < [5]] }
            fn z() -> bool[_] { [true : [2] <= iv < [4]] }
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
        let j = jit("fn r(usize l) -> usize[_] { [7 : [l] <= iv < [2]] }");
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
        let j = jit("fn e(i32 x) -> i32 { [x : iv < []] }");
        let e = unsafe { j.get::<unsafe extern "C" fn(i32) -> i32>("IMP_e__i32_0") };
        assert_eq!(unsafe { e.call(5) }, 5);
    }

    #[test]
    fn bound_of_rank_two_aborts() {
        assert_aborts(
            concat!(module_path!(), "::bound_of_rank_two_aborts"),
            "<input>:1: bound of rank 2, expected rank 1",
            || {
                let j = jit("fn b(usize[d:s] u) -> usize[d:s] { [1 : iv < u] }");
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
                    jit("fn l(usize[n] lo, usize[m] hi) -> usize[m:hi] { [1 : lo <= iv < hi] }");
                let l = unsafe {
                    j.get::<Out2<*const ImpArrayRaw, *const ImpArrayRaw>>("IMP_l__usize_n__usize_m")
                };
                let (lo, hi) = (ImpArray::vec(vec![0usize]), ImpArray::vec(vec![1usize, 2]));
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
                let j =
                    jit("fn q(usize[n] a, usize[m] b) -> usize[n:a] { [1 : iv < a; 2 : iv < b] }");
                let q = unsafe {
                    j.get::<Out2<*const ImpArrayRaw, *const ImpArrayRaw>>("IMP_q__usize_n__usize_m")
                };
                let (a, b) = (ImpArray::vec(vec![1usize]), ImpArray::vec(vec![1usize, 2]));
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
                let j = jit("fn o(usize n) -> usize[_,_] { [0 : j < [@subSxS(n, 1), 2]] }");
                let o_ = unsafe { j.get::<Out1<usize>>("IMP_o__usize_0") };
                out::<usize>(|o| unsafe { o_.call(o, 0) });
            },
        );
    }

    /// The stdlib's `cat` and partial `sel` for `i32`. A copy of
    /// `examples/cells/src/cells.imp`, which is the reference: keep the two in sync.
    const SEL: &str = "
        fn cat(usize[n] a, usize[m] b) -> usize[o] {
            [@selVxA([i], a)             : [0] <= [i] < [n];
             @selVxA([@subSxS(i, n)], b) : [n] <= [i] < [@addSxS(n, m)]]
        }
        fn sel(usize[o] idx, i32[o:oshp,i:ishp] arr) -> i32[i:ishp] {
            [@selVxA(cat(idx, iv), arr) : iv < ishp]
        }
        fn sel(usize idx, i32[n,i:ishp] arr) -> i32[i:ishp] {
            [@selVxA(cat([idx], iv), arr) : iv < ishp]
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
                ImpArray::vec(idx).into_raw(),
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
            ImpArray::vec(vec![0usize]).into_raw(),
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

    /// A `Ctx` with the debug checks on.
    fn checked() -> Ctx {
        let mut ctx = Ctx::new("IMPtest");
        ctx.checks = true;
        ctx
    }

    /// Cell examples over the `SEL` instances, with a rank-2 `colsum`. `rows` and
    /// `colsum` have the closed cell `i32[n]`; `whole` is one cell.
    fn cells() -> String {
        format!(
            "{SEL}
            fn add(i32 a, i32 b) -> i32 {{ @addSxS(a, b) }}
            fn add(i32[d>0:shp] a, i32[d>0:shp] b) -> i32[d>0:shp] {{
                [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < shp]
            }}
            fn rows(i32[m,n] a) -> i32[m,n] {{ [sel(iv, a) : iv < [m]] }}
            fn whole(i32[d:shp] a) -> i32[d:shp] {{ [a : iv < []] }}
            fn colsum(i32[m,n] a) -> i32[n] {{
                fold([0i32 : _ < [n]], +, [sel(iv, a) : iv < [m]])
            }}"
        )
    }

    /// A closed cell is allocated up front, also when no body runs (`rows(i32[0,3])`), and
    /// each cell is copied at its row; with `ctx.checks` too.
    #[test]
    fn closed_cells() {
        for ctx in [Ctx::new("IMPtest"), checked()] {
            let j = jit_with(&cells(), ctx);
            let rows = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_rows__i32_m_n") };
            let call = |a: ImpArrayRaw| out::<i32>(|o| unsafe { rows.call(o, &a) });
            assert_eq!(
                call(raw(vec![2, 2], vec![1, 2, 3, 4])),
                (vec![2, 2], vec![1, 2, 3, 4])
            );
            assert_eq!(
                call(raw(vec![0, 3], Vec::<i32>::new())),
                (vec![0, 3], vec![])
            );
            let colsum = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_colsum__i32_m_n") };
            let a = raw(vec![2, 3], vec![1, 2, 3, 4, 5, 6]);
            assert_eq!(
                out::<i32>(|o| unsafe { colsum.call(o, &a) }),
                (vec![3], vec![5, 7, 9])
            );
            let whole = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_whole__i32_d0_shp") };
            let a = raw(vec![3], vec![1, 2, 3]);
            assert_eq!(
                out::<i32>(|o| unsafe { whole.call(o, &a) }),
                (vec![3], vec![1, 2, 3])
            );
        }
    }

    /// An empty space whose cell type is AUD gets its cell shape from a dry run through the
    /// rank-polymorphic `sel`, which reads the empty array: `sums(i32[0,3]) = [0, 0, 0]`. With
    /// `ctx.checks` too, since a dry run's selections are not checked.
    #[test]
    fn dry_run_through_partial_sel() {
        let src = format!(
            "{}
            fn sums(i32[m,d:shp] a) -> i32[d:shp] {{
                fold([0i32 : _ < shp], +, [sel(iv, a) : iv < [m]])
            }}",
            cells()
        );
        for ctx in [Ctx::new("IMPtest"), checked()] {
            let j = jit_with(&src, ctx);
            let sums = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_sums__i32_m_d0_shp") };
            let call = |a: ImpArrayRaw| out::<i32>(|o| unsafe { sums.call(o, &a) });
            assert_eq!(
                call(raw(vec![0, 3], Vec::<i32>::new())),
                (vec![3], vec![0, 0, 0])
            );
            assert_eq!(
                call(raw(vec![2, 3], vec![1, 2, 3, 4, 5, 6])),
                (vec![3], vec![5, 7, 9])
            );
        }
        assert!(has_dry_run(&src));
    }

    /// Cells of type `i32[_:_]` are not closed: the first body that runs allocates the
    /// result from its cell's shape, zero-filled where no partition covers it.
    const LAZY: &str = "
        fn id(i32[d:s] a) -> i32[_:_] { a }
        fn twice(i32[d:s] a) -> i32[_:_] { [id(a) : iv < [2]] }
        fn tail(i32[d:s] a) -> i32[_:_] { [id(a) : [1] <= iv < [3]] }
    ";

    #[test]
    fn lazily_allocated_cells() {
        let j = jit(LAZY);
        let twice = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_twice__i32_d0_s") };
        let a = raw(vec![2, 2], vec![1, 2, 3, 4]);
        assert_eq!(
            out::<i32>(|o| unsafe { twice.call(o, &a) }),
            (vec![2, 2, 2], vec![1, 2, 3, 4, 1, 2, 3, 4])
        );
        let a = raw(vec![], vec![7]);
        assert_eq!(
            out::<i32>(|o| unsafe { twice.call(o, &a) }),
            (vec![2], vec![7, 7])
        );
        let tail = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_tail__i32_d0_s") };
        let a = raw(vec![2], vec![1, 2]);
        assert_eq!(
            out::<i32>(|o| unsafe { tail.call(o, &a) }),
            (vec![3, 2], vec![0, 0, 1, 2, 1, 2])
        );
    }

    /// Whether the codegen::llvm IR of `src` has a dry run (its `dry` block).
    fn has_dry_run(src: &str) -> bool {
        let ir = run_to_with(src, Pass::Codegen(Codegen::Llvm), Ctx::new("IMPtest")).unwrap();
        ir.contains("\ndry")
    }

    /// A space where no body runs and whose cell is not closed gets its cell shape from a dry
    /// run: `id(a)` over the empty frame `iv < [0]`, and over a frame that no partition covers.
    #[test]
    fn empty_space_without_closed_cell() {
        let j = jit("fn id(i32[d:s] a) -> i32[_:_] { a }
            fn none(i32[d:s] a) -> i32[_:_] { [id(a) : iv < [0]] }
            fn gap(i32[d:s] a) -> i32[_:_] { [id(a) : [2] <= iv < [1]; id(a) : [3] <= iv < [2]] }");
        let none = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_none__i32_d0_s") };
        let a = raw(vec![2], vec![1i32, 2]);
        assert_eq!(
            out::<i32>(|o| unsafe { none.call(o, &a) }),
            (vec![0, 2], vec![])
        );
        let gap = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_gap__i32_d0_s") };
        let a = raw(vec![2], vec![1i32, 2]);
        assert_eq!(
            out::<i32>(|o| unsafe { gap.call(o, &a) }),
            (vec![2, 2], vec![0; 4])
        );
    }

    /// `[iv : iv < []]` returned from a function, directly (`ivs`) and through the `.shape`
    /// clone of a dry run (`none`), has its buffers on the heap: `out` frees them, which
    /// aborts on a stack pointer, and no `iv` alloca is left in the IR.
    #[test]
    fn empty_iv_returned_from_a_function() {
        let src = "fn ivs() -> usize[_:_] { [iv : iv < []] }
            fn none(usize n) -> usize[_:_] { [ivs() : iv < [n]] }";
        let j = jit(src);
        let ivs = unsafe { j.get::<Out0>("IMP_ivs__void") };
        assert_eq!(out::<usize>(|o| unsafe { ivs.call(o) }), (vec![0], vec![]));
        let none = unsafe { j.get::<Out1<usize>>("IMP_none__usize_0") };
        assert_eq!(
            out::<usize>(|o| unsafe { none.call(o, 0) }),
            (vec![0, 0], vec![])
        );
        assert_eq!(
            out::<usize>(|o| unsafe { none.call(o, 2) }),
            (vec![2, 0], vec![])
        );
        assert!(has_dry_run(src));
        let ir = run_to_with(src, Pass::Codegen(Codegen::Llvm), Ctx::new("IMPtest")).unwrap();
        let ivs_fns = ir.split("\ndefine ").filter(|f| {
            f.lines()
                .next()
                .is_some_and(|l| l.contains("@IMP_ivs__void."))
        });
        assert_eq!(ivs_fns.clone().count(), 2, "`.body` and `.shape`: {ir}");
        for f in ivs_fns {
            assert!(!f.contains("%iv_shp") && !f.contains("[1 x i64]"), "{f}");
        }
    }

    /// `rep` has a closed cell with a segment (`i32[d:shp]`); `rep0` the same over an empty
    /// frame, whose result shape `[0] ++ shp` is known only because the cell is closed.
    const REP: &str = "
        fn rep(i32[d:shp] a) -> i32[_:_] { [a : iv < [2]] }
        fn rep0(i32[d:shp] a) -> i32[_:_] { [a : iv < [0]] }
    ";

    /// A closed cell with a segment: its shape comes from the pattern variables, for a
    /// rank-2 and a rank-0 argument, also over an empty frame; with `ctx.checks` too. It
    /// needs no dry run.
    #[test]
    fn closed_cell_with_a_segment() {
        for ctx in [Ctx::new("IMPtest"), checked()] {
            let j = jit_with(REP, ctx);
            let rep = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_rep__i32_d0_shp") };
            let call = |a: ImpArrayRaw| out::<i32>(|o| unsafe { rep.call(o, &a) });
            assert_eq!(
                call(raw(vec![2, 2], vec![1, 2, 3, 4])),
                (vec![2, 2, 2], vec![1, 2, 3, 4, 1, 2, 3, 4])
            );
            assert_eq!(call(raw(vec![], vec![7])), (vec![2], vec![7, 7]));
            let rep0 = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_rep0__i32_d0_shp") };
            let call = |a: ImpArrayRaw| out::<i32>(|o| unsafe { rep0.call(o, &a) });
            assert_eq!(
                call(raw(vec![2, 3], vec![1, 2, 3, 4, 5, 6])),
                (vec![0, 2, 3], vec![])
            );
            assert_eq!(call(raw(vec![], vec![7])), (vec![0], vec![]));
        }
        assert!(!has_dry_run(REP));
    }

    /// An empty frame whose closed cell has an overflowing element count still aborts with
    /// `ShapeOverflow`: `mk`'s result type `i32[usize::MAX, 2]` is closed, and its body
    /// never runs.
    #[test]
    fn closed_cell_overflow_in_empty_frame_aborts() {
        assert_aborts(
            concat!(
                module_path!(),
                "::closed_cell_overflow_in_empty_frame_aborts"
            ),
            &format!(
                "<input>:2: the size of shape [0, {}, 2] overflows usize",
                usize::MAX
            ),
            || {
                let j = jit(&format!(
                    "fn mk() -> i32[{m},2] {{ [0i32 : iv < [{m}, 2]] }}
                    fn o() -> i32[_:_] {{ [mk() : iv < [0]] }}",
                    m = usize::MAX
                ));
                let o_ = unsafe { j.get::<Out0>("IMP_o__void") };
                out::<i32>(|o| unsafe { o_.call(o) });
            },
        );
    }

    /// With `ctx.checks`, a closed cell is checked too: `bad` claims `i32[k]` but
    /// returns an `i32[3]`, so `g([1, 2])` builds a cell of shape `[3]` where `[2]` was
    /// expected.
    #[test]
    fn closed_cell_shape_aborts() {
        assert_aborts(
            concat!(module_path!(), "::closed_cell_shape_aborts"),
            "<input>:2: cell of shape [3] where shape [2] was expected",
            || {
                let j = jit_with(
                    "fn bad(i32[k] x) -> i32[k] { [1i32, 2i32, 3i32] }
                    fn g(i32[n] a) -> i32[_,_] { [bad(a) : iv < [2]] }",
                    checked(),
                );
                let g = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_g__i32_n") };
                let a = raw(vec![2], vec![1i32, 2]);
                out::<i32>(|o| unsafe { g.call(o, &a) });
            },
        );
    }

    /// With `ctx.checks`, cells of different shapes abort with `CellShape`: `g(0)` is
    /// an `i32[2]`, `g(1)` an `i32[3]`.
    #[test]
    fn cell_shape_aborts() {
        assert_aborts(
            concat!(module_path!(), "::cell_shape_aborts"),
            "<input>:3: cell of shape [3] where shape [2] was expected",
            || {
                let j = jit_with(
                    "fn g(usize i) -> i32[_] { if @eqSxS(i, 0) { [1i32, 2i32] } else { [1i32, 2i32, 3i32] } }
                    fn f() -> i32[_,_] {
                        [g(i) : [i] < [2]]
                    }",
                    checked(),
                );
                let f = unsafe { j.get::<Out0>("IMP_f__void") };
                out::<i32>(|o| unsafe { f.call(o) });
            },
        );
    }

    /// The number of `kind` failures in the `.body` of the UDF whose link name starts with
    /// `name`, in the codegen::llvm IR of `src`.
    fn fails_in_body(src: &str, name: &str, kind: FailKind) -> usize {
        let ir = run_to_with(src, Pass::Codegen(Codegen::Llvm), Ctx::new("IMPtest")).unwrap();
        let body = (ir.split("\ndefine "))
            .find(|f| {
                f.lines()
                    .next()
                    .is_some_and(|l| l.contains(&format!("@{name}")) && l.contains(".body("))
            })
            .unwrap_or_else(|| panic!("no `.body` of `{name}`: {ir}"));
        body.matches(&format!("@imp_rt_fail(i32 {},", kind as u32))
            .count()
    }

    /// `lb == ub`: one `BoundRank`, and no `BoundLength` of `u` with itself.
    #[test]
    fn same_lb_and_ub_are_checked_once() {
        let src = "fn s(usize[d:t] u) -> usize[_:_] { [1 : u <= iv < u] }";
        assert_eq!(fails_in_body(src, "IMP_s__", FailKind::BoundRank), 1);
        assert_eq!(fails_in_body(src, "IMP_s__", FailKind::BoundLength), 0);
    }

    /// A nested comprehension does not re-check a bound that the enclosing one checked.
    #[test]
    fn nested_bound_checked_outside_is_not_rechecked() {
        let src = "fn n(usize[d:t] u, usize[e:r] v) -> usize[_:_] {
            [[1 : v <= iv < u] : v <= iv < u] }";
        assert_eq!(fails_in_body(src, "IMP_n__", FailKind::BoundRank), 2);
        assert_eq!(fails_in_body(src, "IMP_n__", FailKind::BoundLength), 1);
    }

    /// A check inside a loop body need not have run after the loop, so it runs again there:
    /// in the body, in its dry run (the cell of `x` is not closed) and after the loop.
    #[test]
    fn check_inside_a_body_is_forgotten_after_it() {
        let src = "fn c(usize[d:t] u) -> usize[_:_] {
            let x = [[1 : iv < u] : iv < [2]];
            [x : iv < u] }";
        assert_eq!(fails_in_body(src, "IMP_c__", FailKind::BoundRank), 3);
    }
}
