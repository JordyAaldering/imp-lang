//! `while` loops in `codegen::llvm`.
//!
//! The state lives in the `while`'s lhs slot, which starts as `init`. The head block assigns
//! the state to `cond`'s parameter, emits `cond`'s body inline and branches on its `bool`. The
//! loop body assigns the state to `update`'s parameter, emits `update`'s body inline, stores
//! its result as the new state and jumps back: no call, no recursion, no iteration limit.
//! The result goes through `represent_as_owned`, because it may be more precise than the
//! state type (a scalar where the state is `i32[_:_]`). An array that is unboxed is released.
//!
//! Edge case, dry mode: a dry run executes on made-up values and could loop forever, so
//! it emits no loop. It evaluates only `init`, stores it as the result and runs neither
//! closure. The dry run only needs the shape, which it takes from `init`: exact when the state
//! type's shape is fixed, an approximation when it has `_` extents.
//!
//! Nothing is hoisted or run speculatively yet, although aborts are unspecified.
//!
//! A `while` that never stops hangs. This relies on UDFs having no `mustprogress` or
//! `willreturn` attribute: with either, LLVM may delete or assume away a side-effect-free
//! infinite loop.

use inkwell::values::BasicValueEnum;

use super::fundef::FunGen;
use crate::prelude::*;

impl<'ctx> FunGen<'_, 'ctx> {
    /// A `while`, its state in `lhs`'s slot. The head assigns the state to `cond`'s parameter,
    /// emits its body and branches on the result; the loop body does the same with `update`,
    /// whose result becomes the state.
    pub(super) fn while_(&mut self, lhs: VarId, w: &While<Counted>) {
        let context = self.cx.context;
        let state_ty = self.vars[lhs].ty.clone();
        let init = self.represent_as_owned(self.load(w.init), &self.vars[w.init].ty, &state_ty);
        self.store(lhs, init);
        if self.dry {
            return;
        }
        let head = context.append_basic_block(self.function, "while");
        let body = context.append_basic_block(self.function, "body");
        let exit = context.append_basic_block(self.function, "exit");
        self.builder.build_unconditional_branch(head).unwrap();

        self.builder.position_at_end(head);
        let cond = self.run_on_state(lhs, &w.cond);
        let ret_scalar = self.is_scalar(w.cond.body.ret);
        let pred = self.represent_owned(cond, &BaseType::Bool, ret_scalar, true);
        (self.builder)
            .build_conditional_branch(pred.into_int_value(), body, exit)
            .unwrap();

        self.builder.position_at_end(body);
        let next = self.run_on_state(lhs, &w.update);
        let next = self.represent_as_owned(next, &self.vars[w.update.body.ret].ty, &state_ty);
        self.store(lhs, next);
        self.builder.build_unconditional_branch(head).unwrap();

        self.builder.position_at_end(exit);
    }

    /// Assigns the state in `lhs`'s slot to `c`'s one parameter, emits its body inline and
    /// loads the result.
    fn run_on_state(&mut self, lhs: VarId, c: &Closure<Counted>) -> BasicValueEnum<'ctx> {
        let [param] = c.params[..] else {
            panic!("a while closure has one parameter");
        };
        debug_assert_eq!(
            self.cx.value_type(&self.vars[param].ty),
            self.cx.value_type(&self.vars[lhs].ty),
            "the closure parameter's representation"
        );
        self.store(param, self.load(lhs));
        self.block(&c.body);
        self.load(c.body.ret)
    }
}

#[cfg(test)]
mod tests {
    use imp::ImpArray;

    use crate::codegen::llvm::test_jit::{call, jit};

    /// The local helpers: tests have no stdlib.
    const HELPERS: &str = "
        fn add2(f64[2] a, f64[2] b) -> f64[2] {
            [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < [2usize]]
        }
        fn mul2(f64[2] a, f64[2] b) -> f64[2] {
            [@mulSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < [2usize]]
        }
        fn norm_sq(f64[2] v) -> f64 {
            @addSxS(@mulSxS(@selVxA([0usize], v), @selVxA([0usize], v)),
                    @mulSxS(@selVxA([1usize], v), @selVxA([1usize], v)))
        }
    ";

    fn vec2(a: f64, b: f64) -> ImpArray<f64> {
        ImpArray::new(vec![2], vec![a, b])
    }

    /// An array state, a captured limit, and a `while` in a comprehension.
    #[test]
    fn array_state() {
        let j = jit("
            fn total(i32[n] v) -> i32 { fold(0i32, @addSxS, v) }
            fn double_until(i32[n] v, i32 limit) -> i32[n] {
                while(v, |w| @ltSxS(total(w), limit), |w| [@addSxS(@selVxA(iv, w), @selVxA(iv, w)) : iv < [n]])
            }
            fn each(i32[m] v) -> i32[m] {
                [while(@selVxA(iv, v), |x| @ltSxS(x, 100i32), |x| @addSxS(x, x)) : iv < [m]]
            }");
        let a = ImpArray::new(vec![3], vec![1i32, 2, 3]);
        let r = call!(j, "IMP_double_until__i32_n__i32_0"(arr a, 100i32) -> arr i32);
        assert_eq!(r.data(), &[32, 64, 96]);
        let a = ImpArray::new(vec![3], vec![1i32, 60, 200]);
        let r = call!(j, "IMP_each__i32_m"(arr a) -> arr i32);
        assert_eq!(r.data(), &[128, 120, 200]);
    }

    /// The ignored element is the one `cond` reads.
    #[test]
    fn shrink() {
        let j = jit("
            fn shrink(f64 x0) -> f64 {
                let (x, _) = while(
                    (x0, 1f64),
                    |(_, d)| @geSxS(d, 0.01f64),
                    |(x, _)| { let y = @divSxS(x, 10f64); (y, @subSxS(x, y)) }
                );
                x
            }");
        let x = call!(j, "IMP_shrink__f64_0"(100f64) -> f64);
        assert!((x - 0.001).abs() < 1e-9);
    }

    /// An annotated pattern, and bare function names on an array state.
    #[test]
    fn annotated_pattern_and_function_names() {
        let j = jit(&format!(
            "{HELPERS}
            fn count_up(usize n) -> usize {{
                let (k, _) = while((0usize, n), |(usize k, usize m)| @ltSxS(k, m),
                                   |(k, m)| (@addSxS(k, 1usize), m));
                k
            }}
            fn too_big(f64[2] v) -> bool {{ @gtSxS(norm_sq(v), 1f64) }}
            fn halve(f64[2] v) -> f64[2] {{ [@divSxS(@selVxA(iv, v), 2f64) : iv < [2usize]] }}
            fn halve_while_big(f64[2] v) -> f64[2] {{ while(v, too_big, halve) }}"
        ));
        assert_eq!(call!(j, "IMP_count_up__usize_0"(5usize) -> usize), 5);
        for (a, want) in [((4., 0.), [1., 0.]), ((0.5, 0.5), [0.5, 0.5])] {
            let v = vec2(a.0, a.1);
            let r = call!(j, "IMP_halve_while_big__f64_2"(arr v) -> arr f64);
            assert_eq!(r.data(), &want);
        }
    }

    /// An `init` that the step function also captures is copied by the first update only: later
    /// states are the loop's own.
    #[cfg(debug_assertions)]
    #[test]
    fn captured_init_is_copied_once() {
        let j = jit("
            fn set(usize i, i32[n] a, i32 s) -> i32[n] { @setVxAxS([i], a, s) }
            fn sel(usize i, i32[n] a) -> i32 { @selVxA([i], a) }
            fn f(i32[n] a) -> i32[n] {
                while(a, |s| @ltSxS(s[0], 50i32), |s| set(0, s, @addSxS(s[0], a[1])))
            }");
        let a = ImpArray::vec(vec![1, 20]);
        imp::stats::reset();
        let r = call!(j, "IMP_f__i32_n"(arr a) -> arr i32);
        let stats = imp::stats::get();
        assert_eq!(r.data(), &[61, 20]);
        assert_eq!((stats.updates_in_place, stats.updates_copied), (2, 1));
    }

    /// A dry run of `f` takes `init` as the `while`'s result and runs neither closure. An
    /// empty `v` makes the dry run's `iv` select from an empty array, and a looping dry run
    /// would hang here.
    #[test]
    fn dry_run_does_not_loop() {
        let j = jit("
            fn id(i32[d:s] a) -> i32[d:s] { a }
            fn step(i32 x0, i32[d:s] a) -> i32[d:s] {
                let x = while(x0, |x| @ltSxS(x, 100i32), |x| @addSxS(x, x));
                a
            }
            fn f(i32[m] v, i32[d:s] a) -> i32[m,d:s] {
                [step(@selVxA(iv, v), id(a)) : iv < [m]]
            }");
        let a = ImpArray::new(vec![2], vec![1i32, 2]);
        for (v, want) in [(vec![], vec![]), (vec![5], vec![1, 2])] {
            let v = ImpArray::new(vec![v.len()], v);
            let r = call!(j, "IMP_f__i32_m__i32_d0_s"(arr v, arr a.clone()) -> arr i32);
            assert_eq!(r.data(), &want[..]);
        }
    }
}
