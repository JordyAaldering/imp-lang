//! Dry runs and their clones in `codegen::llvm`.
//!
//! When no body of a comprehension runs and its cell is not closed, the cell shape comes from
//! a **dry run**: the first partition's body, emitted a second time after the loops, in **dry
//! mode** (`FunGen::dry`), with `iv` all zeros of `ub`'s length. It reuses the variables'
//! slots, and only the shape of its result is kept. In dry mode:
//!
//! - `@selVxA` yields a zero of the element type, without a load, when the index has the wrong
//!   length or lies outside the shape; its `OutOfBounds` check is off. `@setVxAxS` with such
//!   an index stores nothing, also unchecked.
//! - `debug_print` emits nothing.
//! - A call goes to its callee's clone `<name>.dry` instead, where `<name>` is the UDF's link
//!   name or the dispatch wrapper's name. A clone has the original's signature and is the
//!   original emitted in dry mode; a wrapper's clone calls the clones of its UDFs.
//! - Everything else is as normal: nested comprehensions (a nested dry run stays in dry
//!   mode), folds, every other check and every abort.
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
    fundef::{self, Callees, Cx, FASTCC, FunGen},
};
use crate::prelude::*;

/// The function a clone is made of: a UDF's `.body` or a family's dispatch wrapper.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Original {
    Udf(FundefId),
    Wrapper(FamilyId),
}

/// The clones declared so far, and those not yet emitted.
#[derive(Default)]
pub(super) struct Clones<'ctx> {
    declared: RefCell<HashMap<Original, FunctionValue<'ctx>>>,
    pending: RefCell<Vec<(Original, FunctionValue<'ctx>)>>,
}

/// Emits every queued clone, and the clones that those request, until none is left.
pub(super) fn emit_pending<'ctx>(cx: &Cx<'_, 'ctx>, callees: &Callees<'ctx>, p: &Program<Counted>) {
    loop {
        let next = callees.clones.pending.borrow_mut().pop();
        let Some((original, function)) = next else {
            return;
        };
        match original {
            Original::Udf(udf) => fundef::emit_body(cx, callees, &p.fundefs[udf], function, true),
            Original::Wrapper(fam) => dispatch::emit_wrapper(cx, callees, p, fam, function, true),
        }
    }
}

impl<'ctx> FunGen<'_, 'ctx> {
    /// The function that a call of `original` goes to: the original outside dry mode, else its
    /// `.dry` clone.
    pub(super) fn callee_fn(&self, original: Original) -> FunctionValue<'ctx> {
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
        let clones = &self.callees.clones;
        if let Some(&clone) = clones.declared.borrow().get(&original) {
            return clone;
        }
        let name = match original {
            // `.body`'s name is the link name, the thunk's, plus `.body`.
            Original::Udf(udf) => self.callees.udfs[udf].thunk.get_name(),
            Original::Wrapper(_) => function.get_name(),
        };
        let name = name.to_str().expect("link names are ASCII");
        let clone = (self.cx.module).add_function(
            &format!("{name}.dry"),
            function.get_type(),
            Some(Linkage::Internal),
        );
        clone.set_call_conventions(FASTCC);
        clones.declared.borrow_mut().insert(original, clone);
        clones.pending.borrow_mut().push((original, clone));
        clone
    }

    /// Dry-runs `p`'s body with `iv` all zeros of length `n`, and returns its result, boxed if
    /// it is a scalar. The caller reads only its shape, and then releases it.
    pub(super) fn dry_run(
        &mut self,
        p: &Partition<Counted>,
        n: IntValue<'ctx>,
    ) -> StructValue<'ctx> {
        let iv_data = self.alloc(n, &BaseType::Usize, true);
        self.set_iv(p.iv, n, iv_data);
        let saved = self.dry;
        self.dry = true;
        self.block(&p.body);
        self.dry = saved;
        let result = self.array_of(p.body.ret);
        self.free_buffer(iv_data);
        result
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
    use imp::ImpArray;

    use crate::codegen::llvm::test_jit::{Jit, assert_aborts, call, child_stderr, jit, jit_with};
    use crate::prelude::*;

    /// The shape of `a`, whose data must be all 0.
    fn shape_of(a: ImpArray<i32>) -> Vec<usize> {
        assert!(a.data().iter().all(|&x| x == 0), "{:?}", a.data());
        a.shape().to_vec()
    }

    /// A `Ctx` with the debug checks on.
    fn checked() -> Ctx {
        let mut ctx = Ctx::new("IMPtest");
        ctx.checks = true;
        ctx
    }

    /// `f(a)` for a `fn f(i32[d:s] a)` in `j` that returns an array of `i32`: the result's shape.
    fn call1(j: &Jit, f: &str, a: ImpArray<i32>) -> Vec<usize> {
        let name = format!("IMP_{f}__i32_d0_s");
        shape_of(call!(j, name(arr a) -> arr i32))
    }

    /// The dry run's selection `x[iv]` reads an empty array: it yields 0 without a load, also
    /// with `ctx.checks`, whose `OutOfBounds` check is off in dry mode.
    #[test]
    fn dry_selection_of_an_empty_array() {
        let src = "
            fn mk(i32 x) -> i32[e:t] { let x = [x, x]; let e = @dimA(x); let t = @shapeA(x); x }
            fn f(i32[n] a) -> i32[e:t] { let x = [mk(@selVxA(iv, a)) : iv < [n]];
                let e = @dimA(x); let t = @shapeA(x); x }";
        for ctx in [Ctx::new("IMPtest"), checked()] {
            let j = jit_with(src, ctx);
            let a = ImpArray::<i32>::new(vec![0], vec![]);
            let r = call!(j, "IMP_f__i32_n"(arr a) -> arr i32);
            assert_eq!(shape_of(r), [0, 2]);
        }
    }

    /// The dry run's `@setVxAxS` at `iv` in an empty array stores nothing and keeps the shape,
    /// also with `ctx.checks`.
    #[test]
    fn dry_set_in_an_empty_array() {
        let src = "
            fn up(usize[1] i, i32[n] a) -> i32[e:t] { let x = @setVxAxS(i, a, 1i32);
                let e = @dimA(x); let t = @shapeA(x); x }
            fn f(i32[n] a) -> i32[e:t] { let x = [up(iv, a) : iv < [n]];
                let e = @dimA(x); let t = @shapeA(x); x }";
        for ctx in [Ctx::new("IMPtest"), checked()] {
            let j = jit_with(src, ctx);
            let a = ImpArray::<i32>::new(vec![0], vec![]);
            let r = call!(j, "IMP_f__i32_n"(arr a) -> arr i32);
            assert_eq!(shape_of(r), [0, 0]);
        }
    }

    /// A dry run whose body calls `id(twice(a))` yields the result shape `[0, 2, 3]`.
    /// IR: `codegen/llvm/dry_clones_where_needed`,
    /// `codegen/llvm/no_clones_without_a_dry_run`.
    #[test]
    fn clones_only_where_needed() {
        let src = "
            fn id(i32[d:s] a) -> i32[e:t] { let e = @dimA(a); let t = @shapeA(a); a }
            fn twice(i32[d:s] a) -> i32[e:t] { let x = [a, a];
                let e = @dimA(x); let t = @shapeA(x); x }
            fn f(i32[d:s] a) -> i32[e:t] { let x = [id(twice(a)) : iv < [0]];
                let e = @dimA(x); let t = @shapeA(x); x }";
        assert_eq!(
            call1(&jit(src), "f", ImpArray::new(vec![3], vec![1, 2, 3])),
            [0, 2, 3]
        );
    }

    /// A dry run through an overloaded `mk`, called directly and inside `id`, yields the
    /// result shape of the overload chosen for a scalar and for a vector argument.
    /// IR: `codegen/llvm/dry_run_through_a_wrapper_calls_its_clones`.
    #[test]
    fn dry_run_through_a_wrapper() {
        let src = "
            fn id(i32[d:s] a) -> i32[e:t] { let e = @dimA(a); let t = @shapeA(a); a }
            fn mk(i32 x) -> i32[e:t] { let x = [x, x]; let e = @dimA(x); let t = @shapeA(x); x }
            fn mk(i32[n] x) -> i32[e:t] { let x = [x, x, x];
                let e = @dimA(x); let t = @shapeA(x); x }
            fn f(i32[d:s] a) -> i32[e:t] { let x = [mk(a) : iv < [0]];
                let e = @dimA(x); let t = @shapeA(x); x }
            fn g(i32[d:s] a) -> i32[e:t] { let x = [id(mk(a)) : iv < [0]];
                let e = @dimA(x); let t = @shapeA(x); x }";
        let j = jit(src);
        for f in ["f", "g"] {
            assert_eq!(call1(&j, f, ImpArray::new(vec![], vec![7])), [0, 2]);
            assert_eq!(call1(&j, f, ImpArray::new(vec![2], vec![1, 2])), [0, 3, 2]);
        }
    }

    /// A dry run inside a nested dry run, and over an `if` whose branches differ in shape,
    /// yield the expected result shapes.
    /// IR: `codegen/llvm/nested_dry_run_and_conditional_use_dry_clones`.
    #[test]
    fn nested_dry_run_and_conditional() {
        let src = "
            fn id(i32[d:s] a) -> i32[e:t] { let e = @dimA(a); let t = @shapeA(a); a }
            fn inner(i32[d:s] a) -> i32[e:t] { let x = [id(a) : iv < [0]];
                let e = @dimA(x); let t = @shapeA(x); x }
            fn outer(i32[d:s] a) -> i32[e:t] { let x = [inner(a) : iv < [0]];
                let e = @dimA(x); let t = @shapeA(x); x }
            fn pick(bool c, i32[d:s] a) -> i32[e:t] { let x = if c { id(a) } else { [a, a] };
                let e = @dimA(x); let t = @shapeA(x); x }
            fn g(bool c, i32[d:s] a) -> i32[e:t] { let x = [pick(c, a) : iv < [0]];
                let e = @dimA(x); let t = @shapeA(x); x }";
        let j = jit(src);
        assert_eq!(
            call1(&j, "outer", ImpArray::new(vec![2], vec![1, 2])),
            [0, 0, 2]
        );
        let g = |c: bool| {
            let a = ImpArray::new(vec![2], vec![1, 2]);
            shape_of(call!(j, "IMP_g__bool_0__i32_d0_s"(c, arr a) -> arr i32))
        };
        assert_eq!(g(true), [0, 2]);
        assert_eq!(g(false), [0, 2, 2]);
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
                let j = jit("fn f(usize[n] x) -> usize[e:t] {
                    let r = [[1 : j < [@subSxS(@selVxA(iv, x), 1)]] : iv < [n]];
                    let e = @dimA(r);
                    let t = @shapeA(r);
                    r
                }");
                let x = ImpArray::<usize>::vec(vec![]);
                call!(j, "IMP_f__usize_n"(arr x) -> arr usize);
            },
        );
    }

    /// A `debug_print` in a dry run prints nothing, also inside a clone; the same function
    /// called normally prints.
    #[test]
    fn dry_run_prints_nothing() {
        let src = "
            fn show(i32[d:s] a) -> i32[e:t] { debug_print(a);
                let e = @dimA(a); let t = @shapeA(a); a }
            fn f(i32[d:s] a) -> i32[e:t] { let x = [show(a) : iv < [0]];
                let e = @dimA(x); let t = @shapeA(x); x }
            fn g(i32[d:s] a) -> i32[e:t] { let x = [show(a) : iv < [1]];
                let e = @dimA(x); let t = @shapeA(x); x }";
        let mut ctx = Ctx::new("IMPtest");
        ctx.debug_print = true;
        let stderr = child_stderr(concat!(module_path!(), "::dry_run_prints_nothing"), || {
            let j = jit_with(src, ctx);
            assert_eq!(call1(&j, "f", ImpArray::new(vec![2], vec![1, 2])), [0, 2]);
            eprintln!("between");
            let a = ImpArray::new(vec![2], vec![1, 2]);
            call!(j, "IMP_g__i32_d0_s"(arr a) -> arr i32);
        });
        if let Some(stderr) = stderr {
            let (dry, normal) = stderr.split_once("between").unwrap();
            assert!(!dry.contains("i32["), "{stderr}");
            assert!(normal.contains("<input>:2 i32[2] = [1, 2]"), "{stderr}");
        }
    }
}
