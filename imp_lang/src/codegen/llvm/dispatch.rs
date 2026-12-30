//! Dispatch wrappers in `codegen::llvm`. Every family that some call reaches through
//! `Callee::Wrapper` (`Reached`) gets one internal `fastcc` function, named by `link_names`. It
//! evaluates the family's `dispatch_plan` in order, each UDF's tests as a short-circuit chain,
//! and returns the result of the first UDF whose tests all pass, calling its `.body`. If none
//! passes, it fails with `NoMatchingUdf`, reporting the family's name and the call site. The
//! call site is not known to the wrapper, so every caller passes its `<file>:<line>` as two
//! trailing arguments (a string and its length).
//!
//! A parameter or the result of a wrapper is a plain scalar where every UDF of the family has
//! one there (`scalar_positions`), and an `%ImpArray` otherwise. A tuple result is a struct
//! whose elements follow the same rule per position, like the fields of the family's tuple
//! struct (`Wrapper::ret`). A caller converts its arguments and the result as for a UDF. The
//! rank of a scalar position is checked at the call site (`call_wrapper`): an argument there
//! that is not surely a scalar must have rank 0, or the call fails with `NoMatchingUdf` before
//! unboxing it. In the wrapper's tests, a scalar position has rank 0 and no extents. The
//! wrapper unboxes an array position for a UDF that takes a scalar there (its rank test has
//! proven rank 0) and boxes such a UDF's scalar result, per element for a tuple result.
//!
//! A wrapper holds a reference to each array argument that a call of it consumes
//! (`Program::call_consumes`). It passes the reference on to a UDF that owns the parameter,
//! releases it after the call of one that borrows it, and before the call of one that takes a
//! scalar there.
//!
//! A wrapper's `.dry` clone (`clone.rs`) runs the same tests and calls the `.dry` clone of
//! the UDF it picks.
//!
//! A value occurrence (`r(usize n, i32[n] a)`) reads the argument's data, after its rank test:
//! `Value` is the plain scalar at a scalar position and `data[0]` of the boxed scalar
//! otherwise; `Elems` is the data of a vector, compared element by element like a segment, and
//! its length is its first extent. A value can be any `usize`, so a `Len` is summed with
//! `llvm.uadd.with.overflow`, and a sum that overflows fails the test.
//!
//! ```llvm
//! ; foo(i32[5] a), foo(i32[n] a), and a call `foo(x)` with `x: i32[m]`
//! define internal fastcc i64 @IMP_foo__i32(%ImpArray %0, ptr %1, i64 %2) {
//!   ; dim == 1 && shp[0] == 5: return IMP_foo__i32_5.body(%0)
//!   ; dim == 1: return IMP_foo__i32_n.body(%0)
//!   ; else imp_rt_fail(NoMatchingUdf, %1, %2, "foo", ...)
//! }
//! ```

use imp::rt::FailKind;
use inkwell::{
    IntPredicate,
    basic_block::BasicBlock,
    module::Linkage,
    types::{BasicMetadataTypeEnum, BasicType},
    values::{BasicValueEnum, FunctionValue, IntValue, PointerValue},
};

use super::{
    clone::Original,
    fundef::{Arg, Callees, Cx, DATA, DIM, FASTCC, FunGen, SHP},
    rt::{self, Slice},
};
use crate::prelude::*;
use crate::{
    codegen::{LinkNames, ScalarPositions, dispatch_plan, scalar_positions},
    common::derivation::{AxisRef, Len, Measure, Test},
};

/// The dispatch wrapper of one family.
pub(super) struct Wrapper<'ctx> {
    pub function: FunctionValue<'ctx>,
    /// The family's name, for `NoMatchingUdf`.
    pub name: String,
    /// The base type of each parameter.
    pub bases: Vec<BaseType>,
    /// Which parameters and whether the result are plain scalars.
    pub scalar: ScalarPositions,
    /// The type whose representation the result has: a scalar or AUD per `scalar.ret`, and
    /// for a tuple one such type per field of the family's tuple struct.
    pub ret: ValueType,
}

/// Adds the wrapper of `fam` without a body: its parameters in their representation, then the
/// call site's `ptr` and `usize` length; `internal` and `fastcc`.
pub(super) fn declare_wrapper<'ctx>(
    cx: &Cx<'_, 'ctx>,
    p: &Program<Counted>,
    names: &LinkNames,
    fam: FamilyId,
) -> Wrapper<'ctx> {
    let ((name, sig), udfs) =
        (p.families.get_index(fam.index())).expect("a FamilyId indexes Program::families");
    let scalar = scalar_positions(p, fam);
    let as_type = |base: &BaseType, scalar: bool| match scalar {
        true => Type::scalar(base.clone()),
        false => Type::new_aud(base.clone()),
    };
    let ret = match &p.fundefs[udfs[0]].ret {
        ValueType::Array(ty) => ValueType::Array(as_type(&ty.base, scalar.ret)),
        ValueType::Tuple(_) => {
            let t = (names.tuples[fam].as_ref()).expect("a tuple family has a tuple struct");
            let fields = t.fields.iter().map(|f| as_type(&f.base, !f.array));
            ValueType::Tuple(fields.collect())
        }
    };
    let repr = |base: &BaseType, scalar: bool| match scalar {
        true => cx.scalar_type(base),
        false => cx.array_t.into(),
    };
    let mut params: Vec<BasicMetadataTypeEnum> = (sig.iter().zip(&scalar.params))
        .map(|(base, &s)| repr(base, s).into())
        .collect();
    params.push(cx.ptr_t().into());
    params.push(cx.usize_t.into());
    let fn_t = cx.value_type(&ret).fn_type(&params, false);
    let function = (cx.module).add_function(&names.wrappers[fam], fn_t, Some(Linkage::Internal));
    function.set_call_conventions(FASTCC);
    Wrapper {
        function,
        name: name.as_str().to_string(),
        bases: sig.clone(),
        scalar,
        ret,
    }
}

/// Emits the body of `fam`'s wrapper into `function`: per UDF of the plan, its tests, each
/// jumping to the next UDF when it fails, then the call; after the last UDF, `NoMatchingUdf`.
/// With `dry`, `function` is the wrapper's `.dry` clone: it calls the `.dry` clone of each UDF.
pub(super) fn emit_wrapper<'ctx>(
    cx: &Cx<'_, 'ctx>,
    callees: &Callees<'ctx>,
    p: &Program<Counted>,
    fam: FamilyId,
    function: FunctionValue<'ctx>,
    dry: bool,
) {
    let ((name, _), udfs) =
        (p.families.get_index(fam.index())).expect("a FamilyId indexes Program::families");
    let w = (callees.wrappers[fam].as_ref()).expect("a reached family has a wrapper");
    // A wrapper has no variables.
    let vars = Vars::new(udfs[0]);
    let mut g = FunGen::new(cx, callees, &vars, function);
    g.dry = dry;
    let params = function.get_params();
    // The wrapper holds a reference to each argument that a call of it consumes.
    let consumed: Vec<bool> = (0..w.bases.len())
        .map(|i| p.call_consumes(&Callee::Wrapper(fam), i, |udf| p.fundefs[udf].ownership[i]))
        .collect();
    let n = w.bases.len();
    let (args, loc) = (&params[..n], &params[n..]);
    let raws: Vec<_> = (args.iter().zip(&w.scalar.params))
        .map(|(a, &s)| (!s).then(|| a.into_struct_value()))
        .collect();
    let shapes = Shapes {
        dims: (raws.iter())
            .map(|r| r.map_or(cx.usize(0), |r| g.field(r, DIM).into_int_value()))
            .collect(),
        shps: (raws.iter())
            .map(|r| r.map(|r| g.field(r, SHP).into_pointer_value()))
            .collect(),
        data: (args.iter().zip(&raws))
            .map(|(&a, r)| r.map_or(a, |r| g.field(r, DATA)))
            .collect(),
    };
    for (udf, tests) in dispatch_plan(p, fam) {
        let next = cx.context.append_basic_block(function, "next");
        for t in &tests {
            shapes.test(&mut g, t, next);
        }
        let args: Vec<Arg> = (args.iter().zip(&w.scalar.params).zip(&consumed))
            .map(|((&value, &scalar), &held)| Arg {
                value,
                scalar,
                held,
            })
            .collect();
        let result = g.call_body(udf, &args);
        let result = g.represent_as_owned(result, &p.fundefs[udf].ret, &w.ret);
        g.builder.build_return(Some(&result)).unwrap();
        g.builder.position_at_end(next);
    }
    let name = g.global_str(name.as_str(), "family");
    let loc = (loc[0].into_pointer_value(), loc[1].into_int_value());
    let kind = FailKind::NoMatchingUdf;
    let none = g.no_numbers();
    rt::call_fail(
        &g.builder,
        cx.module,
        cx.usize_t,
        kind,
        Some(loc),
        Some(name),
        none,
        None,
    );
}

impl<'ctx> FunGen<'_, 'ctx> {
    /// A call of `fam`'s dispatch wrapper with `args`, converted to the wrapper's
    /// representation (`call_with`); the wrapper takes each held reference. `span` is the call
    /// site. The result is stored in `lhs`'s slot. An argument that the wrapper takes as a scalar
    /// but that is not surely one must have rank 0; otherwise no UDF accepts it, and the call
    /// fails with `NoMatchingUdf` before it is unboxed.
    pub(super) fn call_wrapper(
        &mut self,
        lhs: VarId,
        fam: FamilyId,
        args: &[Arg<'ctx>],
        span: Span,
    ) {
        let callees = self.callees;
        let w = (callees.wrappers[fam].as_ref())
            .expect("`Reached` finds every family called through its wrapper");
        let (loc, loc_len) = self.loc(span);
        let rank_zero = (args.iter().zip(&w.scalar.params))
            .filter(|&(arg, &to_scalar)| to_scalar && !arg.scalar)
            .map(|(arg, _)| {
                let dim = self.field(arg.value.into_struct_value(), DIM);
                (self.builder)
                    .build_int_compare(IntPredicate::EQ, dim.into_int_value(), self.cx.usize(0), "")
                    .unwrap()
            })
            .reduce(|a, b| self.builder.build_and(a, b, "").unwrap());
        if let Some(ok) = rank_zero {
            self.fail_no_matching_udf_unless(ok, w, (loc, loc_len));
        }
        let params = (w.bases.iter().zip(&w.scalar.params).zip(args))
            .map(|((base, &to_scalar), arg)| (base, to_scalar, arg.held));
        let function = self.callee_fn(Original::Wrapper(fam));
        let result = self.call_with(function, args, params, &[loc.into(), loc_len.into()]);
        let result = self.represent_as_owned(result, &w.ret, &self.vars[lhs].ty);
        self.store(lhs, result);
    }

    /// Calls `imp_rt_fail` with `NoMatchingUdf`, `w`'s family and `loc` unless `ok` holds;
    /// emission continues where it does.
    fn fail_no_matching_udf_unless(&self, ok: IntValue<'ctx>, w: &Wrapper<'ctx>, loc: Slice<'ctx>) {
        let name = self.global_str(&w.name, "family");
        let kind = FailKind::NoMatchingUdf;
        self.fail_unless_with(ok, kind, loc, Some(name), self.no_numbers(), None);
    }
}

/// The rank of each wrapper argument (0 for a scalar position), its shape (`None` for a
/// scalar position, which no test reads an extent of), and its data for value occurrences (the
/// scalar itself at a scalar position, else the data pointer).
struct Shapes<'ctx> {
    dims: Vec<IntValue<'ctx>>,
    shps: Vec<Option<PointerValue<'ctx>>>,
    data: Vec<BasicValueEnum<'ctx>>,
}

impl<'ctx> Shapes<'ctx> {
    /// Emits test `t`; it jumps to `next` if it fails, and emission continues where it passes.
    /// Two vectors (segments or `Elems`) are equal when their lengths are, and then each pair
    /// of elements.
    fn test(&self, g: &mut FunGen<'_, 'ctx>, t: &Test, next: BasicBlock<'ctx>) {
        let ok = match t {
            Test::RankEq(arg, l) => self.compare(g, IntPredicate::EQ, self.dims[*arg], l, next),
            Test::RankGe(arg, l) => self.compare(g, IntPredicate::UGE, self.dims[*arg], l, next),
            Test::LenGe(l, k) => {
                let len = self.len(g, l, next);
                (g.builder)
                    .build_int_compare(IntPredicate::UGE, len, g.cx.usize(*k as u64), "")
                    .unwrap()
            }
            Test::ExtentEq { arg, axis, value } => {
                let extent = self.extent(g, *arg, axis, next);
                (g.builder)
                    .build_int_compare(IntPredicate::EQ, extent, g.cx.usize(*value as u64), "")
                    .unwrap()
            }
            Test::EqualVec(x, y) => {
                let n = self.num(g, x, next);
                let same_len = (g.builder)
                    .build_int_compare(IntPredicate::EQ, n, self.num(g, y, next), "")
                    .unwrap();
                pass_or(g, same_len, next);
                let ((sa, pa), (sb, pb)) = (self.vector(g, x, next), self.vector(g, y, next));
                g.count_loop(n, |g, i| {
                    let ia = g.builder.build_int_add(pa, i, "").unwrap();
                    let ib = g.builder.build_int_add(pb, i, "").unwrap();
                    let (x, y) = (g.usize_at(sa, ia), g.usize_at(sb, ib));
                    let same = (g.builder)
                        .build_int_compare(IntPredicate::EQ, x, y, "")
                        .unwrap();
                    pass_or(g, same, next);
                });
                return;
            }
            Test::EqualNum(x, y) => {
                let (x, y) = (self.num(g, x, next), self.num(g, y, next));
                (g.builder)
                    .build_int_compare(IntPredicate::EQ, x, y, "")
                    .unwrap()
            }
        };
        pass_or(g, ok, next);
    }

    /// `value <pred> l`.
    fn compare(
        &self,
        g: &FunGen<'_, 'ctx>,
        pred: IntPredicate,
        value: IntValue<'ctx>,
        l: &Len,
        next: BasicBlock<'ctx>,
    ) -> IntValue<'ctx> {
        let l = self.len(g, l, next);
        g.builder.build_int_compare(pred, value, l, "").unwrap()
    }

    /// A `Len`: its constant plus its measures. A sum that overflows jumps to `next`: a value
    /// occurrence can be any `usize`, and no argument has that many axes.
    fn len(&self, g: &FunGen<'_, 'ctx>, l: &Len, next: BasicBlock<'ctx>) -> IntValue<'ctx> {
        let mut sum = g.cx.usize(l.axes as u64);
        for m in &l.plus {
            let m = self.num(g, m, next);
            let overflowed;
            (sum, overflowed) =
                rt::with_overflow("llvm.uadd", &g.builder, g.cx.module, g.cx.usize_t, sum, m);
            let fits = g.builder.build_not(overflowed, "").unwrap();
            pass_or(g, fits, next);
        }
        sum
    }

    /// The axis index of a boundary of `arg`.
    fn pos(
        &self,
        g: &FunGen<'_, 'ctx>,
        arg: usize,
        r: &AxisRef,
        next: BasicBlock<'ctx>,
    ) -> IntValue<'ctx> {
        match r {
            AxisRef::Front(l) => self.len(g, l, next),
            AxisRef::Back(l) => {
                let l = self.len(g, l, next);
                g.builder.build_int_sub(self.dims[arg], l, "").unwrap()
            }
        }
    }

    /// A measure as a number; a segment's number is its length.
    fn num(&self, g: &FunGen<'_, 'ctx>, m: &Measure, next: BasicBlock<'ctx>) -> IntValue<'ctx> {
        match m {
            Measure::Rank(arg) => self.dims[*arg],
            Measure::Extent(arg, r) => self.extent(g, *arg, r, next),
            Measure::Segment { arg, start, end } => {
                let start = self.pos(g, *arg, start, next);
                let end = self.pos(g, *arg, end, next);
                g.builder.build_int_sub(end, start, "").unwrap()
            }
            Measure::Value(arg) => match self.shps[*arg] {
                None => self.data[*arg].into_int_value(),
                Some(_) => g.usize_at(self.data[*arg].into_pointer_value(), g.cx.usize(0)),
            },
            Measure::Elems(arg) => g.usize_at(self.shp(*arg), g.cx.usize(0)),
        }
    }

    /// Vector `m` as a buffer of `usize` and the index of its first element: a segment in its
    /// argument's shape, or a parameter's elements in its data.
    fn vector(
        &self,
        g: &FunGen<'_, 'ctx>,
        m: &Measure,
        next: BasicBlock<'ctx>,
    ) -> (PointerValue<'ctx>, IntValue<'ctx>) {
        match m {
            Measure::Segment { arg, start, .. } => (self.shp(*arg), self.pos(g, *arg, start, next)),
            Measure::Elems(arg) => (self.data[*arg].into_pointer_value(), g.cx.usize(0)),
            _ => unreachable!("EqualVec compares two segments or parameters"),
        }
    }

    /// The extent of `arg` at the axis that starts at boundary `r`.
    fn extent(
        &self,
        g: &FunGen<'_, 'ctx>,
        arg: usize,
        r: &AxisRef,
        next: BasicBlock<'ctx>,
    ) -> IntValue<'ctx> {
        let i = self.pos(g, arg, r, next);
        g.usize_at(self.shp(arg), i)
    }

    fn shp(&self, arg: usize) -> PointerValue<'ctx> {
        self.shps[arg].expect("a dispatch test reads no extent of a scalar position")
    }
}

/// Continues in a new block if `ok` holds, else jumps to `next`.
fn pass_or<'ctx>(g: &FunGen<'_, 'ctx>, ok: IntValue<'ctx>, next: BasicBlock<'ctx>) {
    let pass = (g.cx.context).append_basic_block(g.function, "pass");
    (g.builder)
        .build_conditional_branch(ok, pass, next)
        .unwrap();
    g.builder.position_at_end(pass);
}

#[cfg(test)]
mod tests {
    use imp::ImpArray;

    #[cfg(debug_assertions)]
    use crate::codegen::llvm::test_jit::peak_live;
    use crate::prelude::*;
    use crate::{
        codegen::llvm::test_jit::{assert_aborts, call, jit, parts},
        test_util::run_to_with,
    };

    const FOO: &str = "
        fn foo(i32[5] a) -> usize { 1 }
        fn foo(i32[n] a) -> usize { 2 }
        fn bar(i32 a) -> i32 { a }
        fn g(i32[m] x) -> usize { foo(x) }
        fn h(i32 x) -> i32 { bar(x) }
    ";

    fn zeros(shape: Vec<usize>) -> ImpArray<i32> {
        let n = shape.iter().product();
        ImpArray::new(shape, vec![0; n])
    }

    /// The plan is tested in order: `foo(i32[5])` before `foo(i32[n])`.
    #[test]
    fn dispatch_through_a_wrapper() {
        let j = jit(FOO);
        let g = |x| call!(j, "IMP_g__i32_m"(arr zeros(x)) -> usize);
        assert_eq!(g(vec![5]), 1);
        assert_eq!(g(vec![3]), 2);
        assert_eq!(g(vec![0]), 2);
    }

    /// A position where the family mixes scalars and arrays is an array in the wrapper: the
    /// argument is unboxed for the scalar UDF, and its result boxed.
    #[test]
    fn mixed_scalar_and_array_positions() {
        let j = jit("
            fn foo(i32 a) -> i32 { @addSxS(a, 1i32) }
            fn foo(i32[n] a) -> i32[n] { a }
            fn g(i32[d:s] x) -> i32[d:s] { foo(x) }
        ");
        let g = |x: ImpArray<i32>| parts(call!(j, "IMP_g__i32_d0_s"(arr x) -> arr i32));
        assert_eq!(g(ImpArray::new(vec![], vec![7])), (vec![], vec![8]));
        assert_eq!(g(ImpArray::new(vec![2], vec![1, 2])), (vec![2], vec![1, 2]));
    }

    /// Two segments are equal when their lengths and every extent are.
    #[test]
    fn segment_equality() {
        let j = jit("
            fn same(i32[d>0:s] a, i32[d>0:s] b) -> usize { 1 }
            fn same(i32[d:s] a, i32[_] b) -> usize { 2 }
            fn h(i32[d:s] a, i32[n] b) -> usize { same(a, b) }
        ");
        let call = |a, b| call!(j, "IMP_h__i32_d0_s__i32_n"(arr zeros(a), arr zeros(b)) -> usize);
        assert_eq!(call(vec![3], vec![3]), 1);
        assert_eq!(call(vec![2], vec![3]), 2);
        assert_eq!(call(vec![2, 3], vec![3]), 2);
    }

    /// A fold function called through a wrapper is dispatched on every call: here on the
    /// rows' length.
    #[test]
    fn fold_function_through_a_wrapper() {
        let j = jit("
            fn comb(i32[2] a, i32[2] b) -> i32[2] { b }
            fn comb(i32[n] a, i32[n] b) -> i32[n] { a }
            fn f(i32[n] z, i32[m,n] arr) -> i32[n] { fold(z, comb, arr) }
        ");
        let f = |z: ImpArray<i32>, a: ImpArray<i32>| {
            parts(call!(j, "IMP_f__i32_n__i32_m_n"(arr z, arr a) -> arr i32))
        };
        let a = ImpArray::new(vec![2, 2], vec![1, 2, 3, 4]);
        assert_eq!(f(zeros(vec![2]), a), (vec![2], vec![3, 4]));
        let a = ImpArray::new(vec![2, 3], vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(f(zeros(vec![3]), a), (vec![3], vec![0, 0, 0]));
    }

    /// The neutral's rank is known only at run time, so are the cells'.
    #[test]
    fn fold_with_a_neutral_of_run_time_rank() {
        let j = jit("
            fn + (i32 a, i32 b) -> i32 { @addSxS(a, b) }
            fn + (i32[n] a, i32[n] b) -> i32[n] { [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < [n]] }
            fn + (i32[d:s] a, i32[d:s] b) -> i32[d:s] { [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < s] }
            fn g(i32[d:s] z, i32[k,d:t] a) -> i32[d:s] { fold(z, +, a) }
        ");
        let g = |z: ImpArray<i32>, a: ImpArray<i32>| {
            parts(call!(j, "IMP_g__i32_d0_s__i32_k_d0_t"(arr z, arr a) -> arr i32))
        };
        let a = ImpArray::new(vec![2, 3], vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(g(zeros(vec![3]), a), (vec![3], vec![5, 7, 9]));
        let a = ImpArray::new(vec![4], vec![1, 2, 3, 4]);
        assert_eq!(g(ImpArray::new(vec![], vec![10]), a), (vec![], vec![20]));
        let a = ImpArray::new(vec![2, 2, 2], vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(g(zeros(vec![2, 2]), a), (vec![2, 2], vec![6, 8, 10, 12]));
    }

    fn usizes(shape: Vec<usize>, data: Vec<usize>) -> ImpArray<usize> {
        ImpArray::new(shape, data)
    }

    /// A value occurrence at a scalar position reads the scalar: `r(usize n, i32[n] a)`.
    #[test]
    fn value_at_a_scalar_position() {
        let j = jit("
            fn r(usize n, i32[n] a) -> usize { n }
            fn r(usize n, i32[_:_] a) -> usize { 0 }
            fn g(usize m, i32[k] x) -> usize { r(m, x) }
        ");
        let g = |m: usize| call!(j, "IMP_g__usize_0__i32_k"(m, arr zeros(vec![3])) -> usize);
        assert_eq!(g(3), 3);
        assert_eq!(g(2), 0);
    }

    /// At an array position, a value is `data[0]` once the rank test has passed, and a vector's
    /// elements are compared with a segment.
    #[test]
    fn values_at_an_array_position() {
        let j = jit("
            fn v(usize n, i32[n] a) -> usize { 1 }
            fn v(usize[k] s, i32[k:s, _:_] a) -> usize { 2 }
            fn v(usize[_:_] s, i32[_:_] a) -> usize { 3 }
            fn g(usize[d:q] m, i32[e:t] x) -> usize { v(m, x) }
        ");
        let call = |m: ImpArray<usize>, x| {
            let x = zeros(x);
            call!(j, "IMP_g__usize_d0_q__i32_e0_t"(arr m, arr x) -> usize)
        };
        assert_eq!(call(usizes(vec![], vec![2]), vec![2]), 1);
        assert_eq!(call(usizes(vec![], vec![3]), vec![2]), 3);
        assert_eq!(call(usizes(vec![2], vec![2, 3]), vec![2, 3, 7]), 2);
        assert_eq!(call(usizes(vec![2], vec![2, 3]), vec![3, 2]), 3);
        assert_eq!(call(usizes(vec![0], vec![]), vec![4]), 2);
        assert_eq!(call(usizes(vec![2], vec![2, 3]), vec![2]), 3);
    }

    /// A value in a sum (`1 + n` axes) that overflows matches no UDF, rather than wrapping
    /// around to a small rank.
    #[test]
    fn value_sum_overflow_does_not_match() {
        let j = jit("
            fn w(usize n, i32[_:_, n:s, m] a) -> usize { m }
            fn w(usize n, i32[_:_] a) -> usize { 0 }
            fn g(usize j, i32[d:s] x) -> usize { w(j, x) }
        ");
        let call = |n: usize, x| call!(j, "IMP_g__usize_0__i32_d0_s"(n, arr zeros(x)) -> usize);
        assert_eq!(call(1, vec![2, 3, 4]), 4);
        assert_eq!(call(usize::MAX, vec![]), 0);
        assert_eq!(call(usize::MAX, vec![5]), 0);
    }

    /// A sum of two values that would wrap to the argument's rank does not match: unchecked,
    /// `usize::MAX + 2` is 1. A single UDF, since `typecheck::sort_overloads` cannot order
    /// `i32[n:s, k:t]` against a fallback `i32[_:_]`, so no match aborts.
    #[test]
    fn wrapping_value_sum_does_not_match() {
        let j = jit("
            fn q(usize n, usize k, i32[n:s, k:t] a) -> usize { k }
            fn g(usize n, usize k, i32[d:s] x) -> usize { q(n, k, x) }
        ");
        let g = |n: usize, x| {
            let x = zeros(x);
            call!(j, "IMP_g__usize_0__usize_0__i32_d0_s"(n, 2usize, arr x) -> usize)
        };
        assert_eq!(g(1, vec![2, 3, 4]), 2);
        assert_aborts(
            concat!(module_path!(), "::wrapping_value_sum_does_not_match"),
            "<input>:3: no UDF of `q` accepts these arguments",
            || {
                g(usize::MAX, vec![5]);
            },
        );
    }

    /// No UDF accepts the argument: the failure names the family and the call site.
    #[test]
    fn no_matching_udf_aborts() {
        assert_aborts(
            concat!(module_path!(), "::no_matching_udf_aborts"),
            "<input>:4: no UDF of `foo` accepts these arguments",
            || {
                let j = jit("
                    fn foo(i32[5] a) -> usize { 1 }
                    fn foo(i32[2,2] a) -> usize { 2 }
                    fn g(i32[d:s] x) -> usize { foo(x) }
                ");
                call!(j, "IMP_g__i32_d0_s"(arr zeros(vec![3])) -> usize);
            },
        );
    }

    /// A scalar position of the wrapper given an argument of run-time rank: rank 0 is
    /// unboxed and passed.
    #[test]
    fn scalar_position_accepts_rank_zero() {
        let j = jit(BAR_OF_ANY_RANK);
        let x = ImpArray::new(vec![], vec![7]);
        assert_eq!(call!(j, "IMP_g__i32_d0_s"(arr x) -> i32), 7);
    }

    /// A scalar position of the wrapper given an argument of run-time rank 1: no UDF accepts
    /// it, and the call site fails before unboxing it.
    #[test]
    fn scalar_position_rejects_an_array() {
        assert_aborts(
            concat!(module_path!(), "::scalar_position_rejects_an_array"),
            "<input>:3: no UDF of `bar` accepts these arguments",
            || {
                let j = jit(BAR_OF_ANY_RANK);
                let x = ImpArray::new(vec![3], vec![1, 2, 3]);
                call!(j, "IMP_g__i32_d0_s"(arr x) -> i32);
            },
        );
    }

    const BAR_OF_ANY_RANK: &str = "
        fn bar(i32 a) -> i32 { a }
        fn g(i32[d:s] x) -> i32 { bar(x) }
    ";

    /// A tuple result through a wrapper: each overload boxes its scalar element into the
    /// wrapper's struct of two arrays, and `g` projects both elements.
    #[test]
    fn tuple_result_through_a_wrapper() {
        let src = "
            fn f(i32[5] a) -> (i32, i32[5]) { (1i32, a) }
            fn f(i32[n] a) -> (i32[n], i32) { (a, 2i32) }
            fn g(i32[n] a) -> (i32[d:s], i32[e:t]) {
                let (x, y) = f(a);
                let d = @dimA(x); let s = @shapeA(x);
                let e = @dimA(y); let t = @shapeA(y);
                (x, y)
            }";
        assert_g_calls_the_wrapper_of_f(src);
        let j = jit(src);
        let call = |a: ImpArray<i32>| {
            let (x, y) = call!(j, "IMP_g__i32_n"(arr a) -> (arr i32, arr i32));
            (parts(x), parts(y))
        };
        assert_eq!(
            call(ImpArray::new(vec![5], vec![1, 2, 3, 4, 5])),
            ((vec![], vec![1]), (vec![5], vec![1, 2, 3, 4, 5]))
        );
        assert_eq!(
            call(ImpArray::new(vec![3], vec![7, 8, 9])),
            ((vec![3], vec![7, 8, 9]), (vec![], vec![2]))
        );
    }

    /// Fields that every overload returns as scalars stay scalar in the wrapper, and a
    /// `bool` field (`i1` in registers) is one byte in the caller's thunk struct, read as
    /// `u8` so that a byte other than 0 or 1 fails the test instead of being UB.
    #[test]
    fn scalar_tuple_result_through_a_wrapper() {
        let src = "
            fn f(i32[5] a) -> (i32, bool) { (1i32, true) }
            fn f(i32[n] a) -> (i32, bool) { (2i32, false) }
            fn g(i32[n] a) -> (i32, bool) { let (x, y) = f(a); (x, y) }";
        assert_g_calls_the_wrapper_of_f(src);
        let j = jit(src);
        let call = |a: ImpArray<i32>| call!(j, "IMP_g__i32_n"(arr a) -> (i32, u8));
        assert_eq!(call(ImpArray::new(vec![5], vec![1, 2, 3, 4, 5])), (1, 1));
        assert_eq!(call(ImpArray::new(vec![3], vec![7, 8, 9])), (2, 0));
    }

    /// `g` reaches `f` through its wrapper, so the tests above fail if dispatch ever
    /// resolves the call statically.
    fn assert_g_calls_the_wrapper_of_f(src: &str) {
        let ir = run_to_with(src, Pass::Codegen(Codegen::Llvm), Ctx::new("IMPtest"))
            .unwrap_or_else(|d| panic!("{d:?}"));
        assert!(
            ir.lines()
                .any(|l| l.contains("call fastcc") && l.contains("@IMP_f__i32(")),
            "{ir}"
        );
    }

    /// Tail calls that pass an array where the parameter is a scalar, or a boxed scalar where it
    /// is an array, hold the same number of arrays at any depth: a direct call, and two families
    /// that are only reached through their wrapper.
    #[cfg(debug_assertions)]
    #[test]
    fn tail_calls_hold_a_bounded_number_of_arrays() {
        const WIDE: &str = "fn wide(i32[d:s] y) -> i32[d:s] { [@selVxA(iv, y) : iv < @shapeA(y)] }";
        const GO: &str = "
            fn go(usize k, i32 x, i32[d:s] y) -> i32 {
                if @eqSxS(k, 0usize) { x } else { go(@subSxS(k, 1usize), wide(y), y) }
            }";
        const OVERLOAD: &str = "fn go(usize k, i32[n] x, i32[d:s] y) -> i32 { 0i32 }";
        const B: &str = "
            fn b(usize k, i32 x, i32[1] y) -> i32 { x }
            fn b(usize k, i32 x, i32[n] y) -> i32 {
                if @eqSxS(k, 0usize) { x } else { b(@subSxS(k, 1usize), x, y) }
            }
            fn b(usize k, i32[n] x, i32[n] y) -> i32 { 0i32 }
            fn start(usize k, i32 x, i32[n] y) -> i32 { b(k, x, y) }";
        let go = |src: String| {
            let j = jit(&src);
            [3, 100].map(|k: usize| {
                peak_live(|| {
                    let y = ImpArray::new(vec![], vec![7i32]);
                    let r = call!(j, "IMP_go__usize_0__i32_0__i32_d0_s"(k, 1i32, arr y) -> i32);
                    assert_eq!(r, 7);
                })
            })
        };
        let [shallow, deep] = go(format!("{WIDE} {GO}"));
        assert_eq!(shallow, deep);
        let [shallow, deep] = go(format!("{WIDE} {GO} {OVERLOAD}"));
        assert_eq!(shallow, deep);

        let j = jit(B);
        let [shallow, deep] = [3, 100].map(|k: usize| {
            peak_live(|| {
                let y = ImpArray::vec(vec![1i32, 2]);
                let r = call!(j, "IMP_start__usize_0__i32_0__i32_n"(k, 5i32, arr y) -> i32);
                assert_eq!(r, 5);
            })
        });
        assert_eq!(shallow, deep);
    }
}
