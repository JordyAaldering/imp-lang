//! `while` loops in `CGL`.
//!
//! The state lives in the `while`'s lhs slot, which starts as `init`. The head block assigns
//! the state to `cond`'s parameter, emits `cond`'s body inline and branches on its `bool`. The
//! loop body assigns the state to `update`'s parameter, emits `update`'s body inline, stores
//! its result as the new state and jumps back: no call, no recursion, no iteration limit
//! (Q7). The result goes through `represent_as`, because it may be more precise than the
//! state type (a scalar where the state is `i32[*]`).
//!
//! Edge case, dry mode (Q25): a dry run executes on made-up values and could loop forever, so
//! it emits no loop. It evaluates only `init`, stores it as the result and runs neither
//! closure. The dry run only needs the shape, which it takes from `init`: exact when the state
//! type's shape is fixed, an approximation when it has `_` extents.
//!
//! Nothing is hoisted or run speculatively yet, although aborts are unspecified (Q10). Each
//! iteration's old state is not freed (memory-leak note, TODO.md).
//!
//! Q7 (a `while` that never stops hangs) relies on UDFs having no `mustprogress` or
//! `willreturn` attribute: with either, LLVM may delete or assume away a side-effect-free
//! infinite loop. Adding one needs a design decision first.

use inkwell::values::BasicValueEnum;

use super::fundef::FunGen;
use crate::{
    ast::{Closure, Typed, While},
    common::{index_vec::VarId, ty::BaseType},
};

impl<'ctx> FunGen<'_, 'ctx> {
    /// A `while`, its state in `lhs`'s slot. The head assigns the state to `cond`'s parameter,
    /// emits its body and branches on the result; the loop body does the same with `update`,
    /// whose result becomes the state.
    pub(super) fn while_(&mut self, lhs: VarId, w: &While<Typed>) {
        let context = self.cx.context;
        let state_ty = self.vars[lhs].ty.clone();
        let init = self.represent_as(self.load(w.init), &self.vars[w.init].ty, &state_ty);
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
        let pred = self.represent(cond, &BaseType::Bool, self.is_scalar(w.cond.body.ret), true);
        (self.builder)
            .build_conditional_branch(pred.into_int_value(), body, exit)
            .unwrap();

        self.builder.position_at_end(body);
        let next = self.run_on_state(lhs, &w.update);
        let next = self.represent_as(next, &self.vars[w.update.body.ret].ty, &state_ty);
        self.store(lhs, next);
        self.builder.build_unconditional_branch(head).unwrap();

        self.builder.position_at_end(exit);
    }

    /// Assigns the state in `lhs`'s slot to `c`'s one parameter, emits its body inline and
    /// loads the result.
    fn run_on_state(&mut self, lhs: VarId, c: &Closure<Typed>) -> BasicValueEnum<'ctx> {
        let [param] = c.params[..] else {
            panic!("a while closure has one parameter");
        };
        let state = self.represent_as(self.load(lhs), &self.vars[lhs].ty, &self.vars[param].ty);
        self.store(param, state);
        self.block(&c.body);
        self.load(c.body.ret)
    }
}

#[cfg(test)]
mod tests {
    use std::mem::MaybeUninit;

    use imp_core::{ImpArray, ImpArrayRaw};

    use crate::cg::llvm::test_jit::jit;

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

    #[repr(C)]
    struct UsizeVec {
        t: usize,
        v: ImpArrayRaw,
    }

    fn vec2(a: f64, b: f64) -> ImpArrayRaw {
        ImpArray::new(vec![2], vec![a, b]).into_raw()
    }

    /// Example 1: a tuple state with an array element, a pattern parameter and a captured `c`.
    #[test]
    fn escape_time_and_value() {
        let j = jit(&format!(
            "{HELPERS}
            fn escape(f64[2] c, usize depth) -> (usize, f64[2]) {{
                while(
                    (0usize, c),
                    |(t, v)| @andSxS(@ltSxS(t, depth), @leSxS(norm_sq(v), 4f64)),
                    |(t, v)| {{
                        let t2 = @addSxS(t, 1usize);
                        let v2 = add2(mul2(v, v), c);
                        (t2, v2)
                    }}
                )
            }}"
        ));
        let f = unsafe {
            j.get::<unsafe extern "C" fn(*mut UsizeVec, *const ImpArrayRaw, usize)>(
                "IMP_escape__f64_2__usize_0",
            )
        };
        for ((a, b), depth, want) in [
            ((0., 0.), 10, (10, [0., 0.])),
            ((2., 2.), 10, (0, [2., 2.])),
            ((1., 0.), 10, (2, [5., 0.])),
        ] {
            let c = vec2(a, b);
            let mut out = MaybeUninit::uninit();
            unsafe { f.call(out.as_mut_ptr(), &c, depth) };
            let out = unsafe { out.assume_init() };
            let v = unsafe { ImpArray::<f64>::from_raw(out.v) };
            assert_eq!((out.t, v.data()), (want.0, &want.1[..]));
        }
    }

    /// Example 2: a tuple state with an ignored element; 7 and 0 take no iteration.
    #[test]
    fn gcd() {
        let j = jit("
            fn gcd(i32 a, i32 b) -> i32 {
                let (g, _) = while((a, b), |(x, y)| @neSxS(y, 0i32), |(x, y)| (y, @modSxS(x, y)));
                g
            }");
        let f = unsafe { j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_gcd__i32_0__i32_0") };
        assert_eq!(unsafe { f.call(12, 18) }, 6);
        assert_eq!(unsafe { f.call(7, 0) }, 7);
    }

    /// Example 3: an array state, a captured limit, and a `while` in a comprehension.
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
        let a = ImpArray::new(vec![3], vec![1i32, 2, 3]).into_raw();
        let f = unsafe {
            j.get::<unsafe extern "C" fn(*mut ImpArrayRaw, *const ImpArrayRaw, i32)>(
                "IMP_double_until__i32_n__i32_0",
            )
        };
        let mut out = MaybeUninit::uninit();
        unsafe { f.call(out.as_mut_ptr(), &a, 100) };
        let r = unsafe { ImpArray::<i32>::from_raw(out.assume_init()) };
        assert_eq!(r.data(), &[32, 64, 96]);
        let a = ImpArray::new(vec![3], vec![1i32, 60, 200]).into_raw();
        let f = unsafe {
            j.get::<unsafe extern "C" fn(*mut ImpArrayRaw, *const ImpArrayRaw)>("IMP_each__i32_m")
        };
        let mut out = MaybeUninit::uninit();
        unsafe { f.call(out.as_mut_ptr(), &a) };
        let r = unsafe { ImpArray::<i32>::from_raw(out.assume_init()) };
        assert_eq!(r.data(), &[128, 120, 200]);
    }

    /// Example 4: the ignored element is the one `cond` reads.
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
        let f = unsafe { j.get::<unsafe extern "C" fn(f64) -> f64>("IMP_shrink__f64_0") };
        assert!((unsafe { f.call(100.) } - 0.001).abs() < 1e-9);
    }

    /// Example 5: an annotated pattern, and bare function names on an array state.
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
        let f = unsafe { j.get::<unsafe extern "C" fn(usize) -> usize>("IMP_count_up__usize_0") };
        assert_eq!(unsafe { f.call(5) }, 5);
        let f = unsafe {
            j.get::<unsafe extern "C" fn(*mut ImpArrayRaw, *const ImpArrayRaw)>(
                "IMP_halve_while_big__f64_2",
            )
        };
        for (a, want) in [((4., 0.), [1., 0.]), ((0.5, 0.5), [0.5, 0.5])] {
            let v = vec2(a.0, a.1);
            let mut out = MaybeUninit::uninit();
            unsafe { f.call(out.as_mut_ptr(), &v) };
            let r = unsafe { ImpArray::<f64>::from_raw(out.assume_init()) };
            assert_eq!(r.data(), &want);
        }
    }

    /// Q25: a dry run of `f` takes `init` as the `while`'s result and runs neither closure. An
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
        let f = unsafe {
            j.get::<unsafe extern "C" fn(*mut ImpArrayRaw, *const ImpArrayRaw, *const ImpArrayRaw)>(
                "IMP_f__i32_m__i32_d0_s",
            )
        };
        let a = ImpArray::new(vec![2], vec![1i32, 2]).into_raw();
        for (v, want) in [(vec![], vec![]), (vec![5], vec![1, 2])] {
            let v = ImpArray::new(vec![v.len()], v).into_raw();
            let mut out = MaybeUninit::uninit();
            unsafe { f.call(out.as_mut_ptr(), &v, &a) };
            let r = unsafe { ImpArray::<i32>::from_raw(out.assume_init()) };
            assert_eq!(r.data(), &want[..]);
        }
    }
}
