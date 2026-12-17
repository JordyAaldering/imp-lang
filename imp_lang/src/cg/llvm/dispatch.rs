//! Dispatch wrappers in `CGL` (D12). Every family that some call or fold reaches through
//! `Callee::Wrapper` (`Reached`) gets one internal `fastcc` function, named by `link_names`. It
//! evaluates the family's `dispatch_plan` in order, each UDF's tests as a short-circuit chain,
//! and returns the result of the first UDF whose tests all pass, calling its `.body`. If none
//! passes, it fails with `NoMatchingUdf`, reporting the family's name and the call site. The
//! call site is not known to the wrapper, so every caller passes its `<file>:<line>` as two
//! trailing arguments (a string and its length).
//!
//! A parameter or the result of a wrapper is a plain scalar where every UDF of the family has
//! one there (`scalar_positions`), and an `%ImpArrayRaw` otherwise. A tuple result is a struct
//! whose elements follow the same rule per position, like the fields of the family's tuple
//! struct (`Wrapper::ret`). A caller converts its arguments and the result as for a UDF. The
//! rank of a scalar position is checked at the call site (`call_wrapper`): an argument there
//! that is not surely a scalar must have rank 0, or the call fails with `NoMatchingUdf` before
//! unboxing it. In the wrapper's tests, a scalar position has rank 0 and no extents. The
//! wrapper unboxes an array position for a UDF that takes a scalar there (its rank test has
//! proven rank 0) and boxes such a UDF's scalar result, per element for a tuple result.
//!
//! A wrapper's `.dry` and `.shape` clones (D11, `clone.rs`) run the same tests and call the
//! same clone of the UDF they pick; a `.shape` clone returns that UDF's `{ dim, shp }` as is.
//!
//! A value occurrence (`r(usize n, i32[n] a)`) reads the argument's data, after its rank test:
//! `Value` is the plain scalar at a scalar position and `data[0]` of the boxed scalar
//! otherwise; `Elems` is the data of a vector, compared element by element like a segment, and
//! its length is its first extent. A value can be any `usize`, so a `Len` is summed with
//! `llvm.uadd.with.overflow`, and a sum that overflows fails the test (Q9).
//!
//! ```llvm
//! ; foo(i32[5] a), foo(i32[n] a), and a call `foo(x)` with `x: i32[m]`
//! define internal fastcc i64 @IMP_foo__i32(%ImpArrayRaw %0, ptr %1, i64 %2) {
//!   ; dim == 1 && shp[0] == 5: return IMP_foo__i32_5.body(%0)
//!   ; dim == 1: return IMP_foo__i32_n.body(%0)
//!   ; else imp_rt_fail(NoMatchingUdf, %1, %2, "foo", ...)
//! }
//! ```

use imp_core::rt::FailKind;
use inkwell::{
    AddressSpace, IntPredicate,
    basic_block::BasicBlock,
    intrinsics::Intrinsic,
    module::Linkage,
    types::{BasicMetadataTypeEnum, BasicType},
    values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue, IntValue, PointerValue},
};

use super::{
    clone::{CloneKind, Original},
    fundef::{Callees, Cx, DATA, DIM, FASTCC, FunGen, SHP},
    rt::{self, Slice},
};
use crate::{
    ast::{Program, Typed, Vars},
    cg::{LinkNames, ScalarPositions, dispatch_plan, scalar_positions},
    common::{
        derivation::{AxisRef, Len, Measure, Test},
        index_vec::{FamilyId, Idx, VarId},
        span::Span,
        ty::{BaseType, Type, ValueType},
    },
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
    p: &Program<Typed>,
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
        false => cx.raw_t.into(),
    };
    let mut params: Vec<BasicMetadataTypeEnum> = (sig.iter().zip(&scalar.params))
        .map(|(base, &s)| repr(base, s).into())
        .collect();
    params.push(cx.context.ptr_type(AddressSpace::default()).into());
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
/// With `clone`, `function` is that clone of the wrapper (D11): it calls the same clone of
/// each UDF, and a `.shape` clone returns the shape as it gets it.
pub(super) fn emit_wrapper<'ctx>(
    cx: &Cx<'_, 'ctx>,
    callees: &Callees<'ctx>,
    p: &Program<Typed>,
    fam: FamilyId,
    function: FunctionValue<'ctx>,
    clone: Option<CloneKind>,
) {
    let ((name, _), udfs) =
        (p.families.get_index(fam.index())).expect("a FamilyId indexes Program::families");
    let w = (callees.wrappers[fam].as_ref()).expect("a reached family has a wrapper");
    // A wrapper has no variables.
    let vars = Vars::new(udfs[0]);
    let mut g = FunGen::new(cx, callees, &vars, function);
    g.dry = clone.is_some();
    let shape = clone == Some(CloneKind::Shape);
    let params = function.get_params();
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
        let f = &p.fundefs[udf];
        let call_args: Vec<BasicMetadataValueEnum> = (f.params.iter().zip(args).enumerate())
            .map(|(i, (param, &arg))| {
                let to_scalar = param.ty.is_definitely_scalar();
                (g.represent(arg, &param.ty.base, w.scalar.params[i], to_scalar)).into()
            })
            .collect();
        let udf_fn = g.callee_fn(Original::Udf(udf), shape);
        let call = g.builder.build_call(udf_fn, &call_args, "").unwrap();
        call.set_call_convention(FASTCC);
        let mut result = call.try_as_basic_value().unwrap_basic();
        if !shape {
            result = g.represent_as(result, &f.ret, &w.ret);
        }
        g.builder.build_return(Some(&result)).unwrap();
        g.builder.position_at_end(next);
    }
    let name_ptr = (g.builder)
        .build_global_string_ptr(name.as_str(), "family")
        .unwrap()
        .as_pointer_value();
    let name = (name_ptr, cx.usize(name.as_str().len() as u64));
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
    /// A call of `fam`'s dispatch wrapper with `args`, each a value and whether it is a scalar,
    /// converted to the wrapper's representation; `span` is the call site. The result is
    /// stored in `lhs`'s slot. An argument that the wrapper takes as a scalar but that is not
    /// surely one must have rank 0; otherwise no UDF accepts it, and the call fails with
    /// `NoMatchingUdf` before it is unboxed (D12).
    pub(super) fn call_wrapper(
        &mut self,
        lhs: VarId,
        fam: FamilyId,
        args: &[(BasicValueEnum<'ctx>, bool)],
        span: Span,
        shape: bool,
    ) {
        let callees = self.callees;
        let w = (callees.wrappers[fam].as_ref())
            .expect("`Reached` finds every family called through its wrapper");
        let (loc, loc_len) = self.loc(span);
        let rank_zero = (args.iter().zip(&w.scalar.params))
            .filter(|&(&(_, from_scalar), &to_scalar)| to_scalar && !from_scalar)
            .map(|(&(value, _), _)| {
                let dim = self.field(value.into_struct_value(), DIM);
                (self.builder)
                    .build_int_compare(IntPredicate::EQ, dim.into_int_value(), self.cx.usize(0), "")
                    .unwrap()
            })
            .reduce(|a, b| self.builder.build_and(a, b, "").unwrap());
        if let Some(ok) = rank_zero {
            self.fail_no_matching_udf_unless(ok, w, (loc, loc_len));
        }
        let mut values: Vec<BasicMetadataValueEnum> = (args.iter().zip(&w.bases))
            .zip(&w.scalar.params)
            .map(|((&(value, from_scalar), base), &to_scalar)| {
                (self.represent(value, base, from_scalar, to_scalar)).into()
            })
            .collect();
        values.push(loc.into());
        values.push(loc_len.into());
        let function = self.callee_fn(Original::Wrapper(fam), shape);
        let call = (self.builder).build_call(function, &values, "").unwrap();
        call.set_call_convention(FASTCC);
        let result = call.try_as_basic_value().unwrap_basic();
        if self.dry && shape {
            return self.store_shape(lhs, result.into_struct_value());
        }
        self.store(lhs, self.represent_as(result, &w.ret, &self.vars[lhs].ty));
    }

    /// Calls `imp_rt_fail` with `NoMatchingUdf`, `w`'s family and `loc` unless `ok` holds;
    /// emission continues where it does.
    fn fail_no_matching_udf_unless(&self, ok: IntValue<'ctx>, w: &Wrapper<'ctx>, loc: Slice<'ctx>) {
        let context = self.cx.context;
        let fail_bb = context.append_basic_block(self.function, "fail");
        let ok_bb = context.append_basic_block(self.function, "ok");
        (self.builder)
            .build_conditional_branch(ok, ok_bb, fail_bb)
            .unwrap();
        self.builder.position_at_end(fail_bb);
        let name_ptr = (self.builder)
            .build_global_string_ptr(&w.name, "family")
            .unwrap()
            .as_pointer_value();
        let name = (name_ptr, self.cx.usize(w.name.len() as u64));
        rt::call_fail(
            &self.builder,
            self.cx.module,
            self.cx.usize_t,
            FailKind::NoMatchingUdf,
            Some(loc),
            Some(name),
            self.no_numbers(),
            None,
        );
        self.builder.position_at_end(ok_bb);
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
    /// occurrence can be any `usize`, and no argument has that many axes (Q9).
    fn len(&self, g: &FunGen<'_, 'ctx>, l: &Len, next: BasicBlock<'ctx>) -> IntValue<'ctx> {
        let add = Intrinsic::find("llvm.uadd.with.overflow")
            .and_then(|i| i.get_declaration(g.cx.module, &[g.cx.usize_t.into()]))
            .expect("LLVM has `llvm.uadd.with.overflow`");
        let mut sum = g.cx.usize(l.axes as u64);
        for m in &l.plus {
            let m = self.num(g, m, next);
            let result = (g.builder)
                .build_call(add, &[sum.into(), m.into()], "")
                .unwrap()
                .try_as_basic_value()
                .unwrap_basic()
                .into_struct_value();
            sum = (g.builder.build_extract_value(result, 0, ""))
                .unwrap()
                .into_int_value();
            let overflowed = g.builder.build_extract_value(result, 1, "").unwrap();
            let fits = (g.builder)
                .build_not(overflowed.into_int_value(), "")
                .unwrap();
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
    use std::mem::MaybeUninit;

    use imp_core::{ImpArray, ImpArrayRaw};

    use crate::{
        Phase,
        cg::llvm::test_jit::{assert_aborts, jit},
        driver::Ctx,
        test_util::run_to_with,
    };

    type I32x1 = unsafe extern "C" fn(*const ImpArrayRaw) -> i32;
    type Usize1 = unsafe extern "C" fn(*const ImpArrayRaw) -> usize;
    type Usize2 = unsafe extern "C" fn(*const ImpArrayRaw, *const ImpArrayRaw) -> usize;
    type Out1 = unsafe extern "C" fn(*mut ImpArrayRaw, *const ImpArrayRaw);
    type Out2 = unsafe extern "C" fn(*mut ImpArrayRaw, *const ImpArrayRaw, *const ImpArrayRaw);

    const FOO: &str = "
        fn foo(i32[5] a) -> usize { 1 }
        fn foo(i32[n] a) -> usize { 2 }
        fn bar(i32 a) -> i32 { a }
        fn g(i32[m] x) -> usize { foo(x) }
        fn h(i32 x) -> i32 { bar(x) }
    ";

    fn raw(shape: Vec<usize>, data: Vec<i32>) -> ImpArrayRaw {
        ImpArray::new(shape, data).into_raw()
    }

    fn zeros(shape: Vec<usize>) -> ImpArrayRaw {
        let n = shape.iter().product();
        raw(shape, vec![0; n])
    }

    /// The array that `call` writes through the out-pointer it is given (D4), as its shape
    /// and data.
    fn out(call: impl FnOnce(*mut ImpArrayRaw)) -> (Vec<usize>, Vec<i32>) {
        let mut out = MaybeUninit::uninit();
        call(out.as_mut_ptr());
        let a = unsafe { ImpArray::<i32>::from_raw(out.assume_init()) };
        (a.shape().to_vec(), a.data().to_vec())
    }

    /// Only a family called through its wrapper gets one: internal, `fastcc`, a scalar
    /// result where every UDF returns one, and the call site as two trailing parameters.
    #[test]
    fn wrapper_only_for_families_reached_through_it() {
        let ctx = Ctx::new("IMPtest");
        let ir = run_to_with(FOO, Phase::CGL, ctx).unwrap_or_else(|d| panic!("{d:?}"));
        assert!(
            ir.contains(
                "define internal fastcc i64 @IMP_foo__i32(%ImpArrayRaw %0, ptr %1, i64 %2)"
            ),
            "{ir}"
        );
        assert!(!ir.contains("@IMP_bar__i32("), "{ir}");
        assert!(ir.contains("call fastcc i32 @IMP_bar__i32_0.body("), "{ir}");
    }

    /// The plan is tested in order: `foo(i32[5])` before `foo(i32[n])`.
    #[test]
    fn dispatch_through_a_wrapper() {
        let j = jit(FOO);
        let g = unsafe { j.get::<Usize1>("IMP_g__i32_m") };
        assert_eq!(unsafe { g.call(&zeros(vec![5])) }, 1);
        assert_eq!(unsafe { g.call(&zeros(vec![3])) }, 2);
        assert_eq!(unsafe { g.call(&zeros(vec![0])) }, 2);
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
        let g = unsafe { j.get::<Out1>("IMP_g__i32_d0_s") };
        assert_eq!(
            out(|o| unsafe { g.call(o, &raw(vec![], vec![7])) }),
            (vec![], vec![8])
        );
        assert_eq!(
            out(|o| unsafe { g.call(o, &raw(vec![2], vec![1, 2])) }),
            (vec![2], vec![1, 2])
        );
    }

    /// Two segments are equal when their lengths and every extent are.
    #[test]
    fn segment_equality() {
        let j = jit("
            fn same(i32[d>0:s] a, i32[d>0:s] b) -> usize { 1 }
            fn same(i32[d:s] a, i32[_] b) -> usize { 2 }
            fn h(i32[d:s] a, i32[n] b) -> usize { same(a, b) }
        ");
        let h = unsafe { j.get::<Usize2>("IMP_h__i32_d0_s__i32_n") };
        let call = |a, b| unsafe { h.call(&zeros(a), &zeros(b)) };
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
        let f = unsafe { j.get::<Out2>("IMP_f__i32_n__i32_m_n") };
        let arr = raw(vec![2, 2], vec![1, 2, 3, 4]);
        assert_eq!(
            out(|o| unsafe { f.call(o, &zeros(vec![2]), &arr) }),
            (vec![2], vec![3, 4])
        );
        let arr = raw(vec![2, 3], vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(
            out(|o| unsafe { f.call(o, &zeros(vec![3]), &arr) }),
            (vec![3], vec![0, 0, 0])
        );
    }

    /// The neutral's rank is known only at run time, so are the cells'.
    #[test]
    fn fold_with_a_neutral_of_run_time_rank() {
        let j = jit("
            fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
            fn add(i32[n] a, i32[n] b) -> i32[n] { { @addSxS(@selVxA(iv, a), @selVxA(iv, b)) | iv < [n] } }
            fn add(i32[d:s] a, i32[d:s] b) -> i32[d:s] { { @addSxS(@selVxA(iv, a), @selVxA(iv, b)) | iv < s } }
            fn g(i32[d:s] z, i32[k,d:t] a) -> i32[d:s] { fold(z, add, a) }
        ");
        let g = unsafe { j.get::<Out2>("IMP_g__i32_d0_s__i32_k_d0_t") };
        let a = raw(vec![2, 3], vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(
            out(|o| unsafe { g.call(o, &zeros(vec![3]), &a) }),
            (vec![3], vec![5, 7, 9])
        );
        let a = raw(vec![4], vec![1, 2, 3, 4]);
        assert_eq!(
            out(|o| unsafe { g.call(o, &raw(vec![], vec![10]), &a) }),
            (vec![], vec![20])
        );
        let a = raw(vec![2, 2, 2], vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            out(|o| unsafe { g.call(o, &zeros(vec![2, 2]), &a) }),
            (vec![2, 2], vec![6, 8, 10, 12])
        );
    }

    type UsizeArr = unsafe extern "C" fn(usize, *const ImpArrayRaw) -> usize;

    fn usizes(shape: Vec<usize>, data: Vec<usize>) -> ImpArrayRaw {
        ImpArray::new(shape, data).into_raw()
    }

    /// A value occurrence at a scalar position reads the scalar: `r(usize n, i32[n] a)`.
    #[test]
    fn value_at_a_scalar_position() {
        let j = jit("
            fn r(usize n, i32[n] a) -> usize { n }
            fn r(usize n, i32[_:_] a) -> usize { 0 }
            fn g(usize m, i32[k] x) -> usize { r(m, x) }
        ");
        let g = unsafe { j.get::<UsizeArr>("IMP_g__usize_0__i32_k") };
        assert_eq!(unsafe { g.call(3, &zeros(vec![3])) }, 3);
        assert_eq!(unsafe { g.call(2, &zeros(vec![3])) }, 0);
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
        let g = unsafe { j.get::<Usize2>("IMP_g__usize_d0_q__i32_e0_t") };
        let call = |m, x| unsafe { g.call(&m, &zeros(x)) };
        assert_eq!(call(usizes(vec![], vec![2]), vec![2]), 1);
        assert_eq!(call(usizes(vec![], vec![3]), vec![2]), 3);
        assert_eq!(call(usizes(vec![2], vec![2, 3]), vec![2, 3, 7]), 2);
        assert_eq!(call(usizes(vec![2], vec![2, 3]), vec![3, 2]), 3);
        assert_eq!(call(usizes(vec![0], vec![]), vec![4]), 2);
        assert_eq!(call(usizes(vec![2], vec![2, 3]), vec![2]), 3);
    }

    /// A value in a sum (`1 + n` axes) that overflows matches no UDF, rather than wrapping
    /// around to a small rank (Q9).
    #[test]
    fn value_sum_overflow_does_not_match() {
        let j = jit("
            fn w(usize n, i32[_:_, n:s, m] a) -> usize { m }
            fn w(usize n, i32[_:_] a) -> usize { 0 }
            fn g(usize j, i32[d:s] x) -> usize { w(j, x) }
        ");
        let g = unsafe { j.get::<UsizeArr>("IMP_g__usize_0__i32_d0_s") };
        let call = |n, x| unsafe { g.call(n, &zeros(x)) };
        let a = raw(vec![2, 3, 4], vec![0; 24]);
        assert_eq!(unsafe { g.call(1, &a) }, 4);
        assert_eq!(call(usize::MAX, vec![]), 0);
        assert_eq!(call(usize::MAX, vec![5]), 0);
    }

    /// A sum of two values that would wrap to the argument's rank does not match: unchecked,
    /// `usize::MAX + 2` is 1. A single UDF, since `SO` cannot order `i32[n:s, k:t]` against
    /// a fallback `i32[_:_]`, so no match aborts.
    #[test]
    fn wrapping_value_sum_does_not_match() {
        type UsizeUsizeArr = unsafe extern "C" fn(usize, usize, *const ImpArrayRaw) -> usize;
        let j = jit("
            fn q(usize n, usize k, i32[n:s, k:t] a) -> usize { k }
            fn g(usize n, usize k, i32[d:s] x) -> usize { q(n, k, x) }
        ");
        let g = unsafe { j.get::<UsizeUsizeArr>("IMP_g__usize_0__usize_0__i32_d0_s") };
        assert_eq!(unsafe { g.call(1, 2, &zeros(vec![2, 3, 4])) }, 2);
        assert_aborts(
            concat!(module_path!(), "::wrapping_value_sum_does_not_match"),
            "<input>:3: no UDF of `q` accepts these arguments",
            || unsafe {
                g.call(usize::MAX, 2, &zeros(vec![5]));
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
                let g = unsafe { j.get::<Usize1>("IMP_g__i32_d0_s") };
                unsafe { g.call(&zeros(vec![3])) };
            },
        );
    }

    /// A scalar position of the wrapper given an argument of run-time rank: rank 0 is
    /// unboxed and passed.
    #[test]
    fn scalar_position_accepts_rank_zero() {
        let j = jit(BAR_OF_ANY_RANK);
        let g = unsafe { j.get::<I32x1>("IMP_g__i32_d0_s") };
        assert_eq!(unsafe { g.call(&raw(vec![], vec![7])) }, 7);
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
                let g = unsafe { j.get::<I32x1>("IMP_g__i32_d0_s") };
                unsafe { g.call(&raw(vec![3], vec![1, 2, 3])) };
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
        #[repr(C)]
        struct ArrArr {
            f0: ImpArrayRaw,
            f1: ImpArrayRaw,
        }
        let src = "
            fn f(i32[5] a) -> (i32, i32[5]) { (1i32, a) }
            fn f(i32[n] a) -> (i32[n], i32) { (a, 2i32) }
            fn g(i32[n] a) -> (i32[d:s], i32[e:t]) { let x, y = f(a); (x, y) }";
        assert_g_calls_the_wrapper_of_f(src);
        let j = jit(src);
        let g = unsafe {
            j.get::<unsafe extern "C" fn(*mut ArrArr, *const ImpArrayRaw)>("IMP_g__i32_n")
        };
        let call = |a: ImpArrayRaw| {
            let mut out = MaybeUninit::uninit();
            let r: ArrArr = unsafe {
                g.call(out.as_mut_ptr(), &a);
                out.assume_init()
            };
            let (x, y) = unsafe {
                (
                    ImpArray::<i32>::from_raw(r.f0),
                    ImpArray::<i32>::from_raw(r.f1),
                )
            };
            let x = (x.shape().to_vec(), x.data().to_vec());
            (x, (y.shape().to_vec(), y.data().to_vec()))
        };
        assert_eq!(
            call(raw(vec![5], vec![1, 2, 3, 4, 5])),
            ((vec![], vec![1]), (vec![5], vec![1, 2, 3, 4, 5]))
        );
        assert_eq!(
            call(raw(vec![3], vec![7, 8, 9])),
            ((vec![3], vec![7, 8, 9]), (vec![], vec![2]))
        );
    }

    /// Fields that every overload returns as scalars stay scalar in the wrapper, and a
    /// `bool` field (`i1` in registers) is one byte in the caller's thunk struct, read as
    /// `u8` so that a byte other than 0 or 1 fails the test instead of being UB.
    #[test]
    fn scalar_tuple_result_through_a_wrapper() {
        #[repr(C)]
        struct IntBool {
            f0: i32,
            f1: u8,
        }
        let src = "
            fn f(i32[5] a) -> (i32, bool) { (1i32, true) }
            fn f(i32[n] a) -> (i32, bool) { (2i32, false) }
            fn g(i32[n] a) -> (i32, bool) { let x, y = f(a); (x, y) }";
        assert_g_calls_the_wrapper_of_f(src);
        let j = jit(src);
        let g = unsafe {
            j.get::<unsafe extern "C" fn(*mut IntBool, *const ImpArrayRaw)>("IMP_g__i32_n")
        };
        let call = |a: ImpArrayRaw| {
            let mut out = MaybeUninit::uninit();
            let r: IntBool = unsafe {
                g.call(out.as_mut_ptr(), &a);
                out.assume_init()
            };
            (r.f0, r.f1)
        };
        assert_eq!(call(raw(vec![5], vec![1, 2, 3, 4, 5])), (1, 1));
        assert_eq!(call(raw(vec![3], vec![7, 8, 9])), (2, 0));
    }

    /// `g` reaches `f` through its wrapper, so the tests above fail if dispatch ever
    /// resolves the call statically.
    fn assert_g_calls_the_wrapper_of_f(src: &str) {
        let ir =
            run_to_with(src, Phase::CGL, Ctx::new("IMPtest")).unwrap_or_else(|d| panic!("{d:?}"));
        assert!(
            ir.lines()
                .any(|l| l.contains("call fastcc") && l.contains("@IMP_f__i32(")),
            "{ir}"
        );
    }
}
