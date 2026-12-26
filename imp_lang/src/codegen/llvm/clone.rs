//! Dry runs and their clones in `codegen::llvm`.
//!
//! When no body of a comprehension runs and its cell is not closed, the cell shape comes from
//! a **dry run**: the first partition's body, emitted a second time after the loops, in **dry
//! mode** (`FunGen::dry`), with `iv` all zeros of `ub`'s length. It reuses the variables'
//! slots, and only the shape of its result is kept. In dry mode:
//!
//! - `@selVxA` yields a zero of the element type, without a load, when the index has the wrong
//!   length or lies outside the shape; its `OutOfBounds` check is off. `@setVxAxS` with such
//!   an index yields a plain copy of its array, also unchecked.
//! - `debug_print` emits nothing.
//! - A call goes to a clone of its callee instead: `<name>.shape` when the call's result is
//!   used only for its shape (`FunGen::shape_var`), `<name>.dry` otherwise. `<name>` is the
//!   UDF's link name or the dispatch wrapper's name. A `.dry` clone has the original's
//!   signature; a `.shape` clone has its parameters and returns `{ iN dim, ptr shp }`. Both are
//!   the original emitted in dry mode, and a wrapper's clones call the same clone of its UDFs.
//! - Everything else is as normal: nested comprehensions (a nested dry run stays in dry
//!   mode), folds, every other check and every abort.
//!
//! A call's result is used only for its shape when the call defines the result variable of
//! the dry-run body, of a `.shape` clone's body, or of a `Cond` branch in such a position, by
//! the block's last statement, and that variable is not surely a scalar. Its slot then holds
//! an `%ImpArrayRaw` with the shape and a null `data`, which nothing reads.
//!
//! Clones are declared on first use (`FunGen::callee_fn`) and queued; `emit_pending` emits
//! them after the bodies and wrappers, including the clones they request in turn. They are
//! `internal` and `fastcc`, so O2 drops those it inlines everywhere.

use std::{cell::RefCell, collections::HashMap};

use inkwell::{
    module::Linkage,
    values::{BasicValueEnum, FunctionValue, IntValue, PointerValue, StructValue},
};

use super::{
    dispatch,
    fundef::{self, Callees, Cx, DIM, FASTCC, FunGen, SHP},
    rt::Slice,
};
use crate::prelude::*;

/// Which clone of a function a call in dry mode goes to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum CloneKind {
    /// `<name>.dry`: the original's signature.
    Dry,
    /// `<name>.shape`: the original's parameters, and only the result's shape as
    /// `{ iN dim, ptr shp }`.
    Shape,
}

/// The function a clone is made of: a UDF's `.body` or a family's dispatch wrapper.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Original {
    Udf(FundefId),
    Wrapper(FamilyId),
}

/// The clones declared so far, and those not yet emitted.
#[derive(Default)]
pub(super) struct Clones<'ctx> {
    declared: RefCell<HashMap<(Original, CloneKind), FunctionValue<'ctx>>>,
    pending: RefCell<Vec<(Original, CloneKind, FunctionValue<'ctx>)>>,
}

/// Emits every queued clone, and the clones that those request, until none is left.
pub(super) fn emit_pending<'ctx>(cx: &Cx<'_, 'ctx>, callees: &Callees<'ctx>, p: &Program<Typed>) {
    loop {
        let next = callees.clones.pending.borrow_mut().pop();
        let Some((original, kind, function)) = next else {
            return;
        };
        match original {
            Original::Udf(udf) => {
                fundef::emit_body(cx, callees, &p.fundefs[udf], function, Some(kind))
            }
            Original::Wrapper(fam) => {
                dispatch::emit_wrapper(cx, callees, p, fam, function, Some(kind))
            }
        }
    }
}

impl<'ctx> FunGen<'_, 'ctx> {
    /// The function that a call of `original` goes to: the original outside dry mode, else its
    /// `.shape` clone if only the result's shape is used (`shape`), else its `.dry` clone.
    pub(super) fn callee_fn(&self, original: Original, shape: bool) -> FunctionValue<'ctx> {
        let function = match original {
            Original::Udf(udf) => self.callees.udfs[udf].body,
            Original::Wrapper(fam) => {
                let w = (self.callees.wrappers[fam].as_ref())
                    .expect("`Reached` finds every family called through its wrapper");
                w.function
            }
        };
        if !self.dry {
            return function;
        }
        let kind = if shape {
            CloneKind::Shape
        } else {
            CloneKind::Dry
        };
        let clones = &self.callees.clones;
        if let Some(&clone) = clones.declared.borrow().get(&(original, kind)) {
            return clone;
        }
        let name = match original {
            // `.body`'s name is the link name, the thunk's, plus `.body`.
            Original::Udf(udf) => self.callees.udfs[udf].thunk.get_name(),
            Original::Wrapper(_) => function.get_name(),
        };
        let name = name.to_str().expect("link names are ASCII");
        let fn_t = function.get_type();
        let (suffix, fn_t) = match kind {
            CloneKind::Dry => ("dry", fn_t),
            CloneKind::Shape => (
                "shape",
                self.cx.shape_t().fn_type(&fn_t.get_param_types(), false),
            ),
        };
        let clone = (self.cx.module).add_function(
            &format!("{name}.{suffix}"),
            fn_t,
            Some(Linkage::Internal),
        );
        clone.set_call_conventions(FASTCC);
        clones.declared.borrow_mut().insert((original, kind), clone);
        clones.pending.borrow_mut().push((original, kind, clone));
        clone
    }

    /// The variable whose value is used only for its shape when only the shape of `b`'s value
    /// is: `b`'s result, if it is not surely a scalar and `b`'s last statement defines
    /// it, so that no other statement reads it.
    pub(super) fn shape_position(&self, b: &Block<Typed>) -> Option<VarId> {
        match b.stmts.last() {
            Some(Stmt::Let(l)) if l.lhs == b.ret && !self.is_scalar(b.ret) => Some(b.ret),
            _ => None,
        }
    }

    /// Stores in `lhs`'s slot an `%ImpArrayRaw` with the shape `shape` (a `.shape` clone's
    /// result) and a null `data`; only its shape is read.
    pub(super) fn store_shape(&self, lhs: VarId, shape: StructValue<'ctx>) {
        let dim = self.field(shape, 0).into_int_value();
        let shp = self.field(shape, 1).into_pointer_value();
        self.store(
            lhs,
            self.raw(self.cx.usize(0), dim, shp, self.cx.null()).into(),
        );
    }

    /// The shape of `v` as a `.shape` clone returns it: `{ 0, null }` for a surely scalar `v`.
    pub(super) fn shape_of(&self, v: VarId) -> StructValue<'ctx> {
        let (dim, shp) = match self.is_scalar(v) {
            true => (self.cx.usize(0), self.cx.null()),
            false => {
                let raw = self.load(v).into_struct_value();
                let dim = self.field(raw, DIM).into_int_value();
                (dim, self.field(raw, SHP).into_pointer_value())
            }
        };
        self.build_struct(self.cx.shape_t(), [dim.into(), shp.into()])
    }

    /// Dry-runs `p`'s body with `iv` all zeros of length `n`, and returns the shape and
    /// rank of its result.
    pub(super) fn dry_run(&mut self, p: &Partition<Typed>, n: IntValue<'ctx>) -> Slice<'ctx> {
        let iv_data = self.alloc(n, &BaseType::Usize, true);
        self.set_iv(p.iv, n, iv_data);
        let saved = (self.dry, self.shape_var);
        self.dry = true;
        self.shape_var = self.shape_position(&p.body);
        self.block(&p.body);
        (self.dry, self.shape_var) = saved;
        self.raw_shape(self.raw_of(p.body.ret))
    }

    /// Element `flat` of `data` if `inside` holds, else a zero of `base`, without a load: the
    /// guarded selection of dry mode.
    pub(super) fn load_elem_if(
        &mut self,
        inside: IntValue<'ctx>,
        data: PointerValue<'ctx>,
        flat: IntValue<'ctx>,
        base: &BaseType,
    ) -> BasicValueEnum<'ctx> {
        let scalar_t = self.cx.scalar_type(base);
        let elem = self.entry_alloca(scalar_t, "elem");
        self.builder
            .build_store(elem, scalar_t.const_zero())
            .unwrap();
        let context = self.cx.context;
        let load_bb = context.append_basic_block(self.function, "inside");
        let cont_bb = context.append_basic_block(self.function, "cont");
        (self.builder)
            .build_conditional_branch(inside, load_bb, cont_bb)
            .unwrap();
        self.builder.position_at_end(load_bb);
        let value = self.load_elem(data, flat, base);
        self.builder.build_store(elem, value).unwrap();
        self.builder.build_unconditional_branch(cont_bb).unwrap();
        self.builder.position_at_end(cont_bb);
        self.builder.build_load(scalar_t, elem, "").unwrap()
    }

    /// Stores `value` as element `flat` of `data` if `inside` holds: the guarded update of dry
    /// mode.
    pub(super) fn store_elem_if(
        &mut self,
        inside: IntValue<'ctx>,
        data: PointerValue<'ctx>,
        flat: IntValue<'ctx>,
        base: &BaseType,
        value: BasicValueEnum<'ctx>,
    ) {
        let context = self.cx.context;
        let store_bb = context.append_basic_block(self.function, "inside");
        let cont_bb = context.append_basic_block(self.function, "cont");
        (self.builder)
            .build_conditional_branch(inside, store_bb, cont_bb)
            .unwrap();
        self.builder.position_at_end(store_bb);
        self.store_elem(data, flat, base, value);
        self.builder.build_unconditional_branch(cont_bb).unwrap();
        self.builder.position_at_end(cont_bb);
    }
}

#[cfg(test)]
mod tests {
    use std::mem::MaybeUninit;

    use imp::{ImpArray, ImpArrayRaw};

    use crate::codegen::llvm::test_jit::{Jit, assert_aborts, child_stderr, jit, jit_with};
    use crate::prelude::*;

    type Out1<A> = unsafe extern "C" fn(*mut ImpArrayRaw, A);
    type Out2<A, B> = unsafe extern "C" fn(*mut ImpArrayRaw, A, B);

    /// The shape of the array that `call` writes through the out-pointer it is given.
    fn shape_of(call: impl FnOnce(*mut ImpArrayRaw)) -> Vec<usize> {
        let mut out = MaybeUninit::uninit();
        call(out.as_mut_ptr());
        let a = unsafe { ImpArray::<i32>::from_raw(out.assume_init()) };
        assert!(a.data().iter().all(|&x| x == 0), "{:?}", a.data());
        a.shape().to_vec()
    }

    fn raw(shape: Vec<usize>, data: Vec<i32>) -> ImpArrayRaw {
        ImpArray::new(shape, data).into_raw()
    }

    /// A `Ctx` with the debug checks on.
    fn checked() -> Ctx {
        let mut ctx = Ctx::new("IMPtest");
        ctx.checks = true;
        ctx
    }

    /// `f(a)` for a `fn f(i32[d:s] a) -> i32[_:_]` in `j`: the result's shape.
    fn call1(j: &Jit, f: &str, a: ImpArrayRaw) -> Vec<usize> {
        let f = unsafe { j.get::<Out1<*const ImpArrayRaw>>(&format!("IMP_{f}__i32_d0_s")) };
        shape_of(|o| unsafe { f.call(o, &a) })
    }

    /// The dry run's selection `x[iv]` reads an empty array: it yields 0 without a load, also
    /// with `ctx.checks`, whose `OutOfBounds` check is off in dry mode.
    #[test]
    fn dry_selection_of_an_empty_array() {
        let src = "
            fn mk(i32 x) -> i32[_:_] { [x, x] }
            fn f(i32[n] a) -> i32[_:_] { [mk(@selVxA(iv, a)) : iv < [n]] }";
        for ctx in [Ctx::new("IMPtest"), checked()] {
            let j = jit_with(src, ctx);
            let f = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_f__i32_n") };
            let a = raw(vec![0], vec![]);
            assert_eq!(shape_of(|o| unsafe { f.call(o, &a) }), [0, 2]);
        }
    }

    /// The dry run's `@setVxAxS` at `iv` in an empty array stores nothing and keeps the shape,
    /// also with `ctx.checks`.
    #[test]
    fn dry_set_in_an_empty_array() {
        let src = "
            fn up(usize[1] i, i32[n] a) -> i32[_:_] { @setVxAxS(i, a, 1i32) }
            fn f(i32[n] a) -> i32[_:_] { [up(iv, a) : iv < [n]] }";
        for ctx in [Ctx::new("IMPtest"), checked()] {
            let j = jit_with(src, ctx);
            let f = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_f__i32_n") };
            let a = raw(vec![0], vec![]);
            assert_eq!(shape_of(|o| unsafe { f.call(o, &a) }), [0, 0]);
        }
    }

    /// A dry run whose body calls `id(twice(a))` yields the result shape `[0, 2, 3]`.
    /// IR: `codegen/llvm/shape_and_dry_clones_where_needed`,
    /// `codegen/llvm/no_clones_without_a_dry_run`.
    #[test]
    fn clones_only_where_needed() {
        let src = "
            fn id(i32[d:s] a) -> i32[_:_] { a }
            fn twice(i32[d:s] a) -> i32[_:_] { [a, a] }
            fn f(i32[d:s] a) -> i32[_:_] { [id(twice(a)) : iv < [0]] }";
        assert_eq!(
            call1(&jit(src), "f", raw(vec![3], vec![1, 2, 3])),
            [0, 2, 3]
        );
    }

    /// A dry run through an overloaded `mk`, called directly and inside `id`, yields the
    /// result shape of the overload chosen for a scalar and for a vector argument.
    /// IR: `codegen/llvm/dry_run_through_a_wrapper_calls_its_clones`.
    #[test]
    fn dry_run_through_a_wrapper() {
        let src = "
            fn id(i32[d:s] a) -> i32[_:_] { a }
            fn mk(i32 x) -> i32[_:_] { [x, x] }
            fn mk(i32[n] x) -> i32[_:_] { [x, x, x] }
            fn f(i32[d:s] a) -> i32[_:_] { [mk(a) : iv < [0]] }
            fn g(i32[d:s] a) -> i32[_:_] { [id(mk(a)) : iv < [0]] }";
        let j = jit(src);
        for f in ["f", "g"] {
            assert_eq!(call1(&j, f, raw(vec![], vec![7])), [0, 2]);
            assert_eq!(call1(&j, f, raw(vec![2], vec![1, 2])), [0, 3, 2]);
        }
    }

    /// A dry run inside a nested dry run, and over an `if` whose branches differ in shape,
    /// yield the expected result shapes.
    /// IR: `codegen/llvm/nested_dry_run_and_conditional_use_shape_clones`.
    #[test]
    fn nested_dry_run_and_conditional() {
        let src = "
            fn id(i32[d:s] a) -> i32[_:_] { a }
            fn inner(i32[d:s] a) -> i32[_:_] { [id(a) : iv < [0]] }
            fn outer(i32[d:s] a) -> i32[_:_] { [inner(a) : iv < [0]] }
            fn pick(bool c, i32[d:s] a) -> i32[_:_] { if c { id(a) } else { [a, a] } }
            fn g(bool c, i32[d:s] a) -> i32[_:_] { [pick(c, a) : iv < [0]] }";
        let j = jit(src);
        assert_eq!(call1(&j, "outer", raw(vec![2], vec![1, 2])), [0, 0, 2]);
        let g = unsafe { j.get::<Out2<bool, *const ImpArrayRaw>>("IMP_g__bool_0__i32_d0_s") };
        let a = || raw(vec![2], vec![1, 2]);
        assert_eq!(shape_of(|o| unsafe { g.call(o, true, &a()) }), [0, 2]);
        assert_eq!(shape_of(|o| unsafe { g.call(o, false, &a()) }), [0, 2, 2]);
    }

    /// An abort in a dry run aborts: `x[iv]` reads 0 from the empty `x`, so the inner
    /// bound is `[usize::MAX]`, whose allocation overflows.
    #[test]
    fn dry_run_that_aborts() {
        assert_aborts(
            concat!(module_path!(), "::dry_run_that_aborts"),
            &format!(
                "allocation of {} elements of 8 bytes overflows usize",
                usize::MAX
            ),
            || {
                let j = jit("fn f(usize[n] x) -> usize[_:_] {
                    [[1 : j < [@subSxS(@selVxA(iv, x), 1)]] : iv < [n]]
                }");
                let f = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_f__usize_n") };
                let x = ImpArray::<usize>::vec(vec![]).into_raw();
                let mut out = MaybeUninit::uninit();
                unsafe { f.call(out.as_mut_ptr(), &x) };
            },
        );
    }

    /// A `debug_print` in a dry run prints nothing, also inside a clone; the same function
    /// called normally prints.
    #[test]
    fn dry_run_prints_nothing() {
        let src = "
            fn show(i32[d:s] a) -> i32[_:_] { debug_print(a); a }
            fn f(i32[d:s] a) -> i32[_:_] { [show(a) : iv < [0]] }
            fn g(i32[d:s] a) -> i32[_:_] { [show(a) : iv < [1]] }";
        let mut ctx = Ctx::new("IMPtest");
        ctx.debug_print = true;
        let stderr = child_stderr(concat!(module_path!(), "::dry_run_prints_nothing"), || {
            let j = jit_with(src, ctx);
            assert_eq!(call1(&j, "f", raw(vec![2], vec![1, 2])), [0, 2]);
            eprintln!("between");
            let g = unsafe { j.get::<Out1<*const ImpArrayRaw>>("IMP_g__i32_d0_s") };
            let a = raw(vec![2], vec![1, 2]);
            let mut out = MaybeUninit::uninit();
            unsafe { g.call(out.as_mut_ptr(), &a) };
        });
        if let Some(stderr) = stderr {
            let (dry, normal) = stderr.split_once("between").unwrap();
            assert!(!dry.contains("i32["), "{stderr}");
            assert!(normal.contains("<input>:2 i32[2] = [1, 2]"), "{stderr}");
        }
    }
}
