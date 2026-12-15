//! UDFs in `CGL`: every UDF's internal `.body` and its exported thunk (D4), and the
//! statements and expressions of a body (D5), including the scalar primitives (D8).
//!
//! `FunGen` emits one `.body`. Every variable gets an entry-block `alloca` (its slot); a `Let`
//! stores into its lhs's slot and a use loads from it, so a `Cond` needs no phi: each branch
//! stores its result into the lhs's slot. O2's `mem2reg` turns the slots into registers.

use inkwell::{
    FloatPredicate, IntPredicate,
    attributes::{Attribute, AttributeLoc},
    builder::Builder,
    context::Context,
    intrinsics::Intrinsic,
    llvm_sys::LLVMCallConv,
    module::{Linkage, Module},
    types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, IntType},
    values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue, PointerValue},
};

use crate::{
    ast::{Block, Call, Callee, Cond, Const, Expr, Fundef, Prf, Stmt, Typed, Vars},
    common::{
        index_vec::{FundefId, IndexVec, VarId},
        ty::{BaseType, Type, ValueType},
    },
    driver::Ctx,
};

/// LLVM's `fastcc`, the calling convention of every `.body`.
const FASTCC: u32 = LLVMCallConv::LLVMFastCallConv as u32;

/// What every function of the module shares.
pub(super) struct Cx<'a, 'ctx> {
    pub context: &'ctx Context,
    pub module: &'a Module<'ctx>,
    pub ctx: &'a Ctx,
    /// `usize`: the target's pointer-sized integer.
    pub usize_t: IntType<'ctx>,
}

/// The two functions of one UDF.
#[derive(Clone, Copy)]
pub(super) struct Udf<'ctx> {
    /// `<link name>.body`: internal, `fastcc`, natural LLVM types.
    pub body: FunctionValue<'ctx>,
    /// `<link name>`: exported, C calling convention, the host ABI (D4).
    pub thunk: FunctionValue<'ctx>,
}

impl<'ctx> Cx<'_, 'ctx> {
    /// The LLVM type of a value of type `ty` in a register.
    fn value_type(&self, ty: &ValueType) -> BasicTypeEnum<'ctx> {
        match ty {
            ValueType::Array(ty) => self.array_type(ty),
            ValueType::Tuple(_) => todo!("tuples in CGL (S21)"),
        }
    }

    /// The LLVM type of an array type: its base type if it is surely a scalar.
    fn array_type(&self, ty: &Type<VarId>) -> BasicTypeEnum<'ctx> {
        if !ty.is_definitely_scalar() {
            todo!("arrays in CGL (S9)");
        }
        match &ty.base {
            BaseType::Bool => self.context.bool_type().into(),
            BaseType::Usize => self.usize_t.into(),
            BaseType::U32 | BaseType::I32 => self.context.i32_type().into(),
            BaseType::U64 | BaseType::I64 => self.context.i64_type().into(),
            BaseType::F32 => self.context.f32_type().into(),
            BaseType::F64 => self.context.f64_type().into(),
        }
    }

    fn zeroext(&self) -> Attribute {
        let kind = Attribute::get_named_enum_kind_id("zeroext");
        self.context.create_enum_attribute(kind, 0)
    }
}

/// Adds the `.body` and the thunk of `f`, named after its link name `name`, without bodies.
/// A `bool` parameter or result of the thunk is `i1 zeroext`, like Rust's `bool` in C.
pub(super) fn declare_udf<'ctx>(cx: &Cx<'_, 'ctx>, f: &Fundef<Typed>, name: &str) -> Udf<'ctx> {
    let params: Vec<BasicMetadataTypeEnum> = f
        .params
        .iter()
        .map(|p| cx.array_type(&p.ty).into())
        .collect();
    let fn_t = cx.value_type(&f.ret).fn_type(&params, false);
    let body = cx
        .module
        .add_function(&format!("{name}.body"), fn_t, Some(Linkage::Internal));
    body.set_call_conventions(FASTCC);
    let thunk = cx.module.add_function(name, fn_t, None);
    for (i, p) in f.params.iter().enumerate() {
        if p.ty.base == BaseType::Bool {
            thunk.add_attribute(AttributeLoc::Param(i as u32), cx.zeroext());
        }
    }
    if matches!(&f.ret, ValueType::Array(ty) if ty.base == BaseType::Bool) {
        thunk.add_attribute(AttributeLoc::Return, cx.zeroext());
    }
    Udf { body, thunk }
}

/// Emits the `.body` of `f` and its thunk, which passes its arguments on and returns the
/// result.
pub(super) fn emit_udf<'ctx>(
    cx: &Cx<'_, 'ctx>,
    udfs: &IndexVec<FundefId, Udf<'ctx>>,
    f: &Fundef<Typed>,
    udf: Udf<'ctx>,
) {
    emit_body(cx, udfs, f, udf.body);
    let builder = cx.context.create_builder();
    builder.position_at_end(cx.context.append_basic_block(udf.thunk, "entry"));
    let args: Vec<BasicMetadataValueEnum> =
        udf.thunk.get_params().into_iter().map(Into::into).collect();
    let call = builder.build_call(udf.body, &args, "result").unwrap();
    call.set_call_convention(FASTCC);
    let result = call.try_as_basic_value().unwrap_basic();
    builder.build_return(Some(&result)).unwrap();
}

fn emit_body<'ctx>(
    cx: &Cx<'_, 'ctx>,
    udfs: &IndexVec<FundefId, Udf<'ctx>>,
    f: &Fundef<Typed>,
    function: FunctionValue<'ctx>,
) {
    let builder = cx.context.create_builder();
    builder.position_at_end(cx.context.append_basic_block(function, "entry"));
    let slots = f
        .vars
        .iter_enumerated()
        .map(|(_, info)| {
            let ty = cx.value_type(&info.ty);
            let name = info.name.map_or("", |n| n.as_str());
            (ty, builder.build_alloca(ty, name).unwrap())
        })
        .collect();
    let mut g = FunGen {
        cx,
        udfs,
        vars: &f.vars,
        function,
        builder,
        slots,
    };
    for (param, value) in f.params.iter().zip(function.get_params()) {
        g.store(param.var, value);
    }
    g.block(&f.body);
    let result = g.load(f.body.ret);
    g.builder.build_return(Some(&result)).unwrap();
}

/// Emits one function's statements.
struct FunGen<'a, 'ctx> {
    cx: &'a Cx<'a, 'ctx>,
    udfs: &'a IndexVec<FundefId, Udf<'ctx>>,
    vars: &'a Vars<Typed>,
    function: FunctionValue<'ctx>,
    builder: Builder<'ctx>,
    /// The type and the entry-block alloca of every variable, by `VarId::index`.
    slots: Vec<(BasicTypeEnum<'ctx>, PointerValue<'ctx>)>,
}

impl<'ctx> FunGen<'_, 'ctx> {
    fn load(&self, v: VarId) -> BasicValueEnum<'ctx> {
        let (ty, slot) = self.slots[v.index()];
        self.builder.build_load(ty, slot, "").unwrap()
    }

    fn store(&self, v: VarId, value: BasicValueEnum<'ctx>) {
        self.builder
            .build_store(self.slots[v.index()].1, value)
            .unwrap();
    }

    /// The block's statements; its `ret` is left for the caller to load. `debug_print` emits
    /// nothing without `ctx.debug_print`.
    fn block(&mut self, b: &Block<Typed>) {
        for s in &b.stmts {
            match s {
                Stmt::Let(l) => self.let_(l.lhs, &l.rhs),
                Stmt::DebugPrint(_) if !self.cx.ctx.debug_print => {}
                Stmt::DebugPrint(_) => todo!("debug_print in CGL (S20)"),
            }
        }
    }

    /// Evaluates `rhs` and stores its value in `lhs`'s slot.
    fn let_(&mut self, lhs: VarId, rhs: &Expr<Typed>) {
        match rhs {
            Expr::Const(c) => self.store(lhs, self.constant(*c)),
            Expr::Call(c) => self.call(lhs, c),
            Expr::Cond(c) => self.cond(lhs, c),
            Expr::Prf(p) => self.store(lhs, self.prf(lhs, p)),
            Expr::Array(_) => todo!("array literals in CGL (S9)"),
            Expr::Tensor(_) => todo!("comprehensions in CGL (S11)"),
            Expr::Fold(_) => todo!("folds in CGL (S12)"),
            Expr::Tuple(_) | Expr::Proj(_) => todo!("tuples in CGL (S21)"),
        }
    }

    /// A signed constant is sign-extended, so `const_int` keeps its two's complement bits.
    fn constant(&self, c: Const) -> BasicValueEnum<'ctx> {
        let context = self.cx.context;
        match c {
            Const::Bool(b) => context.bool_type().const_int(b as u64, false).into(),
            Const::Usize(n) => self.cx.usize_t.const_int(n as u64, false).into(),
            Const::U32(n) => context.i32_type().const_int(n as u64, false).into(),
            Const::U64(n) => context.i64_type().const_int(n, false).into(),
            Const::I32(n) => context.i32_type().const_int(n as u64, true).into(),
            Const::I64(n) => context.i64_type().const_int(n as u64, true).into(),
            Const::F32(x) => context.f32_type().const_float(x as f64).into(),
            Const::F64(x) => context.f64_type().const_float(x).into(),
        }
    }

    /// A direct call of the callee's `.body`. A call through a dispatch wrapper is S13.
    fn call(&mut self, lhs: VarId, c: &Call<Typed>) {
        let udf = match c.callee {
            Callee::Udf { udf, .. } => udf,
            Callee::Wrapper(_) => todo!("dispatch wrappers in CGL (S13)"),
        };
        let args: Vec<BasicMetadataValueEnum> =
            c.args.iter().map(|&a| self.load(a).into()).collect();
        let call = self
            .builder
            .build_call(self.udfs[udf].body, &args, "")
            .unwrap();
        call.set_call_convention(FASTCC);
        self.store(lhs, call.try_as_basic_value().unwrap_basic());
    }

    /// Branches on `c.cond`; each branch stores its result in `lhs`'s slot and jumps to the
    /// join block, where emission continues.
    fn cond(&mut self, lhs: VarId, c: &Cond<Typed>) {
        let context = self.cx.context;
        let then_bb = context.append_basic_block(self.function, "then");
        let else_bb = context.append_basic_block(self.function, "else");
        let join_bb = context.append_basic_block(self.function, "join");
        let pred = self.load(c.cond).into_int_value();
        self.builder
            .build_conditional_branch(pred, then_bb, else_bb)
            .unwrap();
        for (bb, block) in [(then_bb, &c.then), (else_bb, &c.els)] {
            self.builder.position_at_end(bb);
            self.block(block);
            self.store(lhs, self.load(block.ret));
            self.builder.build_unconditional_branch(join_bb).unwrap();
        }
        self.builder.position_at_end(join_bb);
    }

    /// `v`'s base type.
    fn base(&self, v: VarId) -> &BaseType {
        match &self.vars[v].ty {
            ValueType::Array(ty) => &ty.base,
            ValueType::Tuple(_) => todo!("tuples in CGL (S21)"),
        }
    }

    /// The arithmetic class of `v`'s base type.
    fn kind(&self, v: VarId) -> Kind {
        Kind::of(self.base(v))
    }

    /// Invariant: the operands of a binary scalar primitive have the same base type, and
    /// those of `@andSxS`, `@orSxS` and `@notS` are `bool`. `TI` does not check either yet
    /// (TODO.md); without this, such a program would give wrong or undefined IR that passes
    /// `Module::verify`.
    fn check_operands(&self, prf: &Prf<VarId>) {
        use Prf::*;
        let name = prf.nameof();
        let bool_operand = |v: VarId| {
            let base = self.base(v);
            assert!(
                *base == BaseType::Bool,
                "invariant violated: `{name}` expects `bool` operands, got `{base}`"
            );
        };
        match *prf {
            AndSxS(x, y) | OrSxS(x, y) => {
                bool_operand(x);
                bool_operand(y);
            }
            NotS(a) => bool_operand(a),
            AddSxS(x, y)
            | SubSxS(x, y)
            | MulSxS(x, y)
            | DivSxS(x, y)
            | ModSxS(x, y)
            | LtSxS(x, y)
            | LeSxS(x, y)
            | GtSxS(x, y)
            | GeSxS(x, y)
            | EqSxS(x, y)
            | NeSxS(x, y) => {
                let (a, b) = (self.base(x), self.base(y));
                assert!(
                    a == b,
                    "invariant violated: `{name}` expects operands of one base type, got `{a}` and `{b}`"
                );
            }
            _ => {}
        }
    }

    /// The value of a scalar primitive whose result is `lhs` (D8). The first operand's base
    /// type picks the signed, unsigned or float instruction; `bool` is unsigned. Panics when
    /// the operands break `check_operands`'s invariant.
    fn prf(&self, lhs: VarId, prf: &Prf<VarId>) -> BasicValueEnum<'ctx> {
        use Prf::*;
        self.check_operands(prf);
        let b = &self.builder;
        match *prf {
            ToBool(a) | ToUsize(a) | ToU32(a) | ToU64(a) | ToI32(a) | ToI64(a) | ToF32(a)
            | ToF64(a) => self.convert(a, lhs, matches!(prf, ToBool(_))),
            DimA(_) | ShapeA(_) | SelVxA(..) | ReshapeVxA(..) => {
                todo!("array primitives in CGL (S9)")
            }
            NegS(a) if self.kind(a) == Kind::Float => b
                .build_float_neg(self.load(a).into_float_value(), "")
                .unwrap()
                .into(),
            NegS(a) => b
                .build_int_neg(self.load(a).into_int_value(), "")
                .unwrap()
                .into(),
            AddSxS(x, y) | SubSxS(x, y) | MulSxS(x, y) | DivSxS(x, y) | ModSxS(x, y) => {
                self.arith(prf, x, y)
            }
            AndSxS(x, y) => b
                .build_and(
                    self.load(x).into_int_value(),
                    self.load(y).into_int_value(),
                    "",
                )
                .unwrap()
                .into(),
            OrSxS(x, y) => b
                .build_or(
                    self.load(x).into_int_value(),
                    self.load(y).into_int_value(),
                    "",
                )
                .unwrap()
                .into(),
            NotS(a) => b
                .build_not(self.load(a).into_int_value(), "")
                .unwrap()
                .into(),
            LtSxS(x, y) | LeSxS(x, y) | GtSxS(x, y) | GeSxS(x, y) | EqSxS(x, y) | NeSxS(x, y) => {
                self.compare(prf, x, y)
            }
        }
    }

    /// `+`, `-`, `*`, `/`, `%`. Integers wrap (no `nsw`/`nuw`) and `/`, `%` truncate; a zero
    /// divisor and signed `MIN / -1` are undefined, so there is no guard (Q15, Q19).
    fn arith(&self, prf: &Prf<VarId>, x: VarId, y: VarId) -> BasicValueEnum<'ctx> {
        use Prf::*;
        let b = &self.builder;
        let kind = self.kind(x);
        if kind == Kind::Float {
            let (x, y) = (
                self.load(x).into_float_value(),
                self.load(y).into_float_value(),
            );
            let value = match prf {
                AddSxS(..) => b.build_float_add(x, y, ""),
                SubSxS(..) => b.build_float_sub(x, y, ""),
                MulSxS(..) => b.build_float_mul(x, y, ""),
                DivSxS(..) => b.build_float_div(x, y, ""),
                _ => b.build_float_rem(x, y, ""),
            };
            return value.unwrap().into();
        }
        let signed = kind == Kind::Signed;
        let (x, y) = (self.load(x).into_int_value(), self.load(y).into_int_value());
        let value = match prf {
            AddSxS(..) => b.build_int_add(x, y, ""),
            SubSxS(..) => b.build_int_sub(x, y, ""),
            MulSxS(..) => b.build_int_mul(x, y, ""),
            DivSxS(..) if signed => b.build_int_signed_div(x, y, ""),
            DivSxS(..) => b.build_int_unsigned_div(x, y, ""),
            _ if signed => b.build_int_signed_rem(x, y, ""),
            _ => b.build_int_unsigned_rem(x, y, ""),
        };
        value.unwrap().into()
    }

    /// `<`, `<=`, `>`, `>=`, `==`, `!=`. Float comparisons are ordered, so they are `false`
    /// with a NaN operand, except `!=` (`une`), which is `true`.
    fn compare(&self, prf: &Prf<VarId>, x: VarId, y: VarId) -> BasicValueEnum<'ctx> {
        use Prf::*;
        let b = &self.builder;
        let kind = self.kind(x);
        if kind == Kind::Float {
            let pred = match prf {
                LtSxS(..) => FloatPredicate::OLT,
                LeSxS(..) => FloatPredicate::OLE,
                GtSxS(..) => FloatPredicate::OGT,
                GeSxS(..) => FloatPredicate::OGE,
                EqSxS(..) => FloatPredicate::OEQ,
                _ => FloatPredicate::UNE,
            };
            let (x, y) = (
                self.load(x).into_float_value(),
                self.load(y).into_float_value(),
            );
            return b.build_float_compare(pred, x, y, "").unwrap().into();
        }
        let signed = kind == Kind::Signed;
        let pred = match prf {
            LtSxS(..) if signed => IntPredicate::SLT,
            LtSxS(..) => IntPredicate::ULT,
            LeSxS(..) if signed => IntPredicate::SLE,
            LeSxS(..) => IntPredicate::ULE,
            GtSxS(..) if signed => IntPredicate::SGT,
            GtSxS(..) => IntPredicate::UGT,
            GeSxS(..) if signed => IntPredicate::SGE,
            GeSxS(..) => IntPredicate::UGE,
            EqSxS(..) => IntPredicate::EQ,
            _ => IntPredicate::NE,
        };
        let (x, y) = (self.load(x).into_int_value(), self.load(y).into_int_value());
        b.build_int_compare(pred, x, y, "").unwrap().into()
    }

    /// `@toX(a)`, converted to `lhs`'s type. `@tobool` is `a != 0` (`une`, so NaN is `true`).
    /// Integers truncate, or extend by their source's signedness (`bool` zero-extends); floats
    /// to integers saturate like Rust's `as` (Q16).
    fn convert(&self, a: VarId, lhs: VarId, to_bool: bool) -> BasicValueEnum<'ctx> {
        let b = &self.builder;
        let x = self.load(a);
        let to = self.slots[lhs.index()].0;
        let (from_kind, to_kind) = (self.kind(a), self.kind(lhs));
        match (from_kind, to_kind) {
            (Kind::Float, _) if to_bool => {
                let x = x.into_float_value();
                let zero = x.get_type().const_zero();
                b.build_float_compare(FloatPredicate::UNE, x, zero, "")
                    .unwrap()
                    .into()
            }
            (_, _) if to_bool => {
                let x = x.into_int_value();
                let zero = x.get_type().const_zero();
                b.build_int_compare(IntPredicate::NE, x, zero, "")
                    .unwrap()
                    .into()
            }
            (Kind::Float, Kind::Float) => b
                .build_float_cast(x.into_float_value(), to.into_float_type(), "")
                .unwrap()
                .into(),
            (Kind::Float, _) => {
                let name = match to_kind {
                    Kind::Signed => "llvm.fptosi.sat",
                    _ => "llvm.fptoui.sat",
                };
                let sat = Intrinsic::find(name)
                    .and_then(|i| i.get_declaration(self.cx.module, &[to, x.get_type()]))
                    .unwrap_or_else(|| panic!("LLVM has no `{name}`"));
                let call = b.build_call(sat, &[x.into()], "").unwrap();
                call.try_as_basic_value().unwrap_basic()
            }
            (Kind::Signed, Kind::Float) => b
                .build_signed_int_to_float(x.into_int_value(), to.into_float_type(), "")
                .unwrap()
                .into(),
            (_, Kind::Float) => b
                .build_unsigned_int_to_float(x.into_int_value(), to.into_float_type(), "")
                .unwrap()
                .into(),
            (_, _) => b
                .build_int_cast_sign_flag(
                    x.into_int_value(),
                    to.into_int_type(),
                    from_kind == Kind::Signed,
                    "",
                )
                .unwrap()
                .into(),
        }
    }
}

/// How LLVM treats a scalar base type in arithmetic, comparisons and conversions.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `bool`, `usize`, `u32`, `u64`.
    Unsigned,
    /// `i32`, `i64`.
    Signed,
    /// `f32`, `f64`.
    Float,
}

impl Kind {
    fn of(base: &BaseType) -> Kind {
        match base {
            BaseType::Bool | BaseType::Usize | BaseType::U32 | BaseType::U64 => Kind::Unsigned,
            BaseType::I32 | BaseType::I64 => Kind::Signed,
            BaseType::F32 | BaseType::F64 => Kind::Float,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Phase,
        cg::llvm::test_jit::jit,
        driver::{Backend, Ctx},
        test_util::run_to_with,
    };

    fn ir(src: &str) -> String {
        let mut ctx = Ctx::new("IMPtest");
        ctx.backend = Backend::Llvm;
        run_to_with(src, Phase::CGL, ctx).unwrap_or_else(|d| panic!("{d:?}"))
    }

    #[test]
    fn thunk_and_body_of_a_scalar_udf() {
        let ir = ir("fn id(i32 x) -> i32 { x }");
        assert!(ir.contains("define i32 @IMP_id__i32_0(i32 %0)"), "{ir}");
        assert!(
            ir.contains("define internal fastcc i32 @IMP_id__i32_0.body(i32 %0)"),
            "{ir}"
        );
        assert!(
            ir.contains("call fastcc i32 @IMP_id__i32_0.body(i32 %0)"),
            "{ir}"
        );
    }

    /// Rust passes and returns `bool` as `i1 zeroext`; the body uses a plain `i1`.
    #[test]
    fn bool_is_zeroext_in_the_thunk_only() {
        let ir = ir("fn b(bool x) -> bool { x }");
        assert!(
            ir.contains("define zeroext i1 @IMP_b__bool_0(i1 zeroext %0)"),
            "{ir}"
        );
        assert!(
            ir.contains("define internal fastcc i1 @IMP_b__bool_0.body(i1 %0)"),
            "{ir}"
        );
    }

    #[test]
    fn constants_of_every_scalar_type() {
        let j = jit("
            fn b() -> bool { true }
            fn z() -> usize { 18446744073709551615 }
            fn u() -> u32 { 4294967295u32 }
            fn v() -> u64 { 18446744073709551615u64 }
            fn i() -> i32 { 2147483647i32 }
            fn l() -> i64 { 9223372036854775807i64 }
            fn f() -> f32 { 2.5f32 }
            fn d() -> f64 { 0.1f64 }
        ");
        unsafe {
            assert!(
                j.get::<unsafe extern "C" fn() -> bool>("IMP_b__void")
                    .call()
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> usize>("IMP_z__void")
                    .call(),
                usize::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> u32>("IMP_u__void").call(),
                u32::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> u64>("IMP_v__void").call(),
                u64::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i32>("IMP_i__void").call(),
                i32::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i64>("IMP_l__void").call(),
                i64::MAX
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> f32>("IMP_f__void").call(),
                2.5
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> f64>("IMP_d__void").call(),
                0.1
            );
        }
    }

    /// `-c` reaches `CGL` as one negative constant; the `i64` needs all 64 bits.
    #[test]
    fn negative_constants() {
        let j = jit("
            fn i() -> i32 { -2147483648i32 }
            fn l() -> i64 { -9223372036854775808i64 }
            fn m() -> i64 { -4294967297i64 }
        ");
        unsafe {
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i32>("IMP_i__void").call(),
                i32::MIN
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i64>("IMP_l__void").call(),
                i64::MIN
            );
            assert_eq!(
                j.get::<unsafe extern "C" fn() -> i64>("IMP_m__void").call(),
                -4294967297
            );
        }
    }

    #[test]
    fn conditional_nested_in_a_branch() {
        let j = jit("
            fn f(bool c, bool d, i32 a) -> i32 { if c { if d { a } else { 1i32 } } else { 2i32 } }
        ");
        unsafe {
            let f = j.get::<unsafe extern "C" fn(bool, bool, i32) -> i32>(
                "IMP_f__bool_0__bool_0__i32_0",
            );
            assert_eq!(f.call(true, true, 5), 5);
            assert_eq!(f.call(true, false, 5), 1);
            assert_eq!(f.call(false, true, 5), 2);
            assert_eq!(f.call(false, false, 5), 2);
        }
    }

    #[test]
    fn conditional_takes_either_branch() {
        let j = jit("
            fn pick(bool b, i32 x) -> i32 { if b { x } else { 7i32 } }
            fn not(bool b) -> bool { if b { false } else { true } }
        ");
        unsafe {
            let pick = j.get::<unsafe extern "C" fn(bool, i32) -> i32>("IMP_pick__bool_0__i32_0");
            assert_eq!(pick.call(true, 3), 3);
            assert_eq!(pick.call(false, 3), 7);
            let not = j.get::<unsafe extern "C" fn(bool) -> bool>("IMP_not__bool_0");
            assert!(!not.call(true));
            assert!(not.call(false));
        }
    }

    #[test]
    fn nested_calls_pass_arguments_in_order() {
        let j = jit("
            fn id(i32 x) -> i32 { x }
            fn second(i32 a, i32 b) -> i32 { b }
            fn swap(i32 a, i32 b) -> i32 { id(second(b, id(a))) }
            fn choose(bool c, i32 a, i32 b) -> i32 { if c { swap(a, b) } else { second(a, b) } }
        ");
        unsafe {
            let swap = j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_swap__i32_0__i32_0");
            assert_eq!(swap.call(1, 2), 1);
            let choose = j.get::<unsafe extern "C" fn(bool, i32, i32) -> i32>(
                "IMP_choose__bool_0__i32_0__i32_0",
            );
            assert_eq!(choose.call(true, 1, 2), 1);
            assert_eq!(choose.call(false, 1, 2), 2);
        }
    }

    /// Integer `+`, `-`, `*` and `@negS` wrap (D8).
    #[test]
    fn integer_arithmetic_wraps() {
        let j = jit("
            fn wrap(u32 a) -> u32 { @subSxS(a, 1u32) }
            fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
            fn mul(u64 a, u64 b) -> u64 { @mulSxS(a, b) }
            fn neg(i32 a) -> i32 { @negS(a) }
            fn negl(i64 a) -> i64 { @negS(a) }
        ");
        unsafe {
            let wrap = j.get::<unsafe extern "C" fn(u32) -> u32>("IMP_wrap__u32_0");
            assert_eq!(wrap.call(0), 4294967295);
            let add = j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_add__i32_0__i32_0");
            assert_eq!(add.call(i32::MAX, 1), i32::MIN);
            let mul = j.get::<unsafe extern "C" fn(u64, u64) -> u64>("IMP_mul__u64_0__u64_0");
            assert_eq!(mul.call(u64::MAX, 2), u64::MAX - 1);
            let neg = j.get::<unsafe extern "C" fn(i32) -> i32>("IMP_neg__i32_0");
            assert_eq!(neg.call(i32::MIN), i32::MIN);
            assert_eq!(neg.call(5), -5);
            let negl = j.get::<unsafe extern "C" fn(i64) -> i64>("IMP_negl__i64_0");
            assert_eq!(negl.call(i64::MIN), i64::MIN);
        }
    }

    /// Signed `/` and `%` truncate (Q19); unsigned ones treat the top bit as a value bit.
    #[test]
    fn division_truncates_and_follows_signedness() {
        let j = jit("
            fn div(i32 a, i32 b) -> i32 { @divSxS(a, b) }
            fn rem(i32 a, i32 b) -> i32 { @modSxS(a, b) }
            fn udiv(u32 a, u32 b) -> u32 { @divSxS(a, b) }
            fn urem(u32 a, u32 b) -> u32 { @modSxS(a, b) }
        ");
        unsafe {
            let div = j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_div__i32_0__i32_0");
            assert_eq!(div.call(-7, 2), -3);
            assert_eq!(div.call(7, -2), -3);
            let rem = j.get::<unsafe extern "C" fn(i32, i32) -> i32>("IMP_rem__i32_0__i32_0");
            assert_eq!(rem.call(-7, 2), -1);
            assert_eq!(rem.call(7, -2), 1);
            let udiv = j.get::<unsafe extern "C" fn(u32, u32) -> u32>("IMP_udiv__u32_0__u32_0");
            assert_eq!(udiv.call(u32::MAX, 2), 2147483647);
            let urem = j.get::<unsafe extern "C" fn(u32, u32) -> u32>("IMP_urem__u32_0__u32_0");
            assert_eq!(urem.call(u32::MAX, 10), 5);
        }
    }

    #[test]
    fn float_arithmetic() {
        let j = jit("
            fn div(f64 a, f64 b) -> f64 { @divSxS(@subSxS(a, b), @mulSxS(a, b)) }
            fn neg(f32 a) -> f32 { @negS(a) }
        ");
        unsafe {
            let div = j.get::<unsafe extern "C" fn(f64, f64) -> f64>("IMP_div__f64_0__f64_0");
            assert_eq!(div.call(3.0, 1.0), 2.0 / 3.0);
            assert!(div.call(1.0, 0.0).is_infinite());
            // `fneg`, not `0 - x`: the sign of zero flips.
            let neg = j.get::<unsafe extern "C" fn(f32) -> f32>("IMP_neg__f32_0");
            assert!(neg.call(0.0).is_sign_negative());
        }
    }

    /// Float to integer saturates like Rust's `as` (Q16).
    #[test]
    fn float_to_integer_saturates() {
        let j = jit("
            fn i(f64 x) -> i32 { @toi32(x) }
            fn u(f64 x) -> u32 { @tou32(x) }
            fn l(f32 x) -> i64 { @toi64(x) }
        ");
        unsafe {
            let i = j.get::<unsafe extern "C" fn(f64) -> i32>("IMP_i__f64_0");
            let u = j.get::<unsafe extern "C" fn(f64) -> u32>("IMP_u__f64_0");
            let l = j.get::<unsafe extern "C" fn(f32) -> i64>("IMP_l__f32_0");
            for x in [
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                1e10,
                -1e10,
                -1.5,
                2.9,
            ] {
                assert_eq!(i.call(x), x as i32, "{x}");
                assert_eq!(u.call(x), x as u32, "{x}");
                assert_eq!(l.call(x as f32), x as f32 as i64, "{x}");
            }
        }
    }

    /// Integers truncate or extend by the source's signedness; `bool` is 0 or 1.
    #[test]
    fn integer_and_float_conversions() {
        let j = jit("
            fn sext(i32 x) -> i64 { @toi64(x) }
            fn zext(u32 x) -> i64 { @toi64(x) }
            fn trunc(i64 x) -> u32 { @tou32(x) }
            fn bool_int(bool b) -> i32 { @toi32(b) }
            fn sitofp(i32 x) -> f64 { @tof64(x) }
            fn uitofp(u32 x) -> f64 { @tof64(x) }
            fn bool_float(bool b) -> f32 { @tof32(b) }
            fn narrow(f64 x) -> f32 { @tof32(x) }
            fn widen(f32 x) -> f64 { @tof64(x) }
            fn size(i32 x) -> usize { @tousize(x) }
        ");
        unsafe {
            let sext = j.get::<unsafe extern "C" fn(i32) -> i64>("IMP_sext__i32_0");
            assert_eq!(sext.call(-1), -1);
            let zext = j.get::<unsafe extern "C" fn(u32) -> i64>("IMP_zext__u32_0");
            assert_eq!(zext.call(u32::MAX), 4294967295);
            let trunc = j.get::<unsafe extern "C" fn(i64) -> u32>("IMP_trunc__i64_0");
            assert_eq!(trunc.call(-4294967297), u32::MAX);
            let bool_int = j.get::<unsafe extern "C" fn(bool) -> i32>("IMP_bool_int__bool_0");
            assert_eq!(bool_int.call(true), 1);
            assert_eq!(bool_int.call(false), 0);
            let sitofp = j.get::<unsafe extern "C" fn(i32) -> f64>("IMP_sitofp__i32_0");
            assert_eq!(sitofp.call(-1), -1.0);
            let uitofp = j.get::<unsafe extern "C" fn(u32) -> f64>("IMP_uitofp__u32_0");
            assert_eq!(uitofp.call(u32::MAX), 4294967295.0);
            let bool_float = j.get::<unsafe extern "C" fn(bool) -> f32>("IMP_bool_float__bool_0");
            assert_eq!(bool_float.call(true), 1.0);
            let narrow = j.get::<unsafe extern "C" fn(f64) -> f32>("IMP_narrow__f64_0");
            assert_eq!(narrow.call(0.1), 0.1f32);
            let widen = j.get::<unsafe extern "C" fn(f32) -> f64>("IMP_widen__f32_0");
            assert_eq!(widen.call(0.1), 0.1f32 as f64);
            let size = j.get::<unsafe extern "C" fn(i32) -> usize>("IMP_size__i32_0");
            assert_eq!(size.call(-1), -1i32 as usize);
        }
    }

    /// `usize` is the pointer-sized integer in both directions; same-width integer casts keep
    /// the bits.
    #[test]
    fn usize_and_same_width_conversions() {
        let j = jit("
            fn sat(f64 x) -> usize { @tousize(x) }
            fn float(usize x) -> f32 { @tof32(x) }
            fn to_size(u64 x) -> usize { @tousize(x) }
            fn to_u64(usize x) -> u64 { @tou64(x) }
            fn to_u32(i32 x) -> u32 { @tou32(x) }
            fn to_i32(u32 x) -> i32 { @toi32(x) }
        ");
        unsafe {
            let sat = j.get::<unsafe extern "C" fn(f64) -> usize>("IMP_sat__f64_0");
            for x in [f64::NAN, f64::INFINITY, -1.0, 1e30, 2.9] {
                assert_eq!(sat.call(x), x as usize, "{x}");
            }
            let float = j.get::<unsafe extern "C" fn(usize) -> f32>("IMP_float__usize_0");
            assert_eq!(float.call(usize::MAX), usize::MAX as f32);
            let to_size = j.get::<unsafe extern "C" fn(u64) -> usize>("IMP_to_size__u64_0");
            assert_eq!(to_size.call(u64::MAX), u64::MAX as usize);
            let to_u64 = j.get::<unsafe extern "C" fn(usize) -> u64>("IMP_to_u64__usize_0");
            assert_eq!(to_u64.call(usize::MAX), usize::MAX as u64);
            let to_u32 = j.get::<unsafe extern "C" fn(i32) -> u32>("IMP_to_u32__i32_0");
            assert_eq!(to_u32.call(-1), u32::MAX);
            let to_i32 = j.get::<unsafe extern "C" fn(u32) -> i32>("IMP_to_i32__u32_0");
            assert_eq!(to_i32.call(u32::MAX), -1);
        }
    }

    /// `@andSxS` on non-`bool`s is not rejected by `TI` yet; `CGL` panics instead of emitting
    /// a bitwise `and`.
    #[test]
    #[should_panic(expected = "invariant violated: `@andSxS` expects `bool` operands, got `i32`")]
    fn and_of_integers_panics() {
        ir("fn f(i32 a, i32 b) -> bool { @andSxS(a, b) }");
    }

    /// `@notS` on a non-`bool` would be a bitwise `not`.
    #[test]
    #[should_panic(expected = "invariant violated: `@notS` expects `bool` operands, got `u32`")]
    fn not_of_an_integer_panics() {
        ir("fn f(u32 a) -> bool { @notS(a) }");
    }

    /// Mixed signedness of one width would silently use the first operand's signedness.
    #[test]
    #[should_panic(
        expected = "invariant violated: `@ltSxS` expects operands of one base type, got `i32` and `u32`"
    )]
    fn comparison_of_mixed_base_types_panics() {
        ir("fn f(i32 a, u32 b) -> bool { @ltSxS(a, b) }");
    }

    /// `@tobool` is `x != 0`; NaN is `true`.
    #[test]
    fn to_bool() {
        let j = jit("
            fn f(f64 x) -> bool { @tobool(x) }
            fn i(i32 x) -> bool { @tobool(x) }
        ");
        unsafe {
            let f = j.get::<unsafe extern "C" fn(f64) -> bool>("IMP_f__f64_0");
            assert!(f.call(f64::NAN));
            assert!(f.call(0.5));
            assert!(!f.call(0.0));
            assert!(!f.call(-0.0));
            let i = j.get::<unsafe extern "C" fn(i32) -> bool>("IMP_i__i32_0");
            assert!(i.call(-2));
            assert!(!i.call(0));
        }
    }

    /// Float comparisons with a NaN operand are `false`, except `!=`.
    #[test]
    fn float_comparisons_with_nan() {
        let j = jit("
            fn lt(f64 a, f64 b) -> bool { @ltSxS(a, b) }
            fn le(f64 a, f64 b) -> bool { @leSxS(a, b) }
            fn gt(f64 a, f64 b) -> bool { @gtSxS(a, b) }
            fn ge(f64 a, f64 b) -> bool { @geSxS(a, b) }
            fn eq(f64 a, f64 b) -> bool { @eqSxS(a, b) }
            fn ne(f64 a, f64 b) -> bool { @neSxS(a, b) }
        ");
        let names = ["lt", "le", "gt", "ge", "eq", "ne"];
        let expect: [fn(f64, f64) -> bool; 6] = [
            |a, b| a < b,
            |a, b| a <= b,
            |a, b| a > b,
            |a, b| a >= b,
            |a, b| a == b,
            |a, b| a != b,
        ];
        let nan = f64::NAN;
        for (name, expect) in names.iter().zip(expect) {
            let f = unsafe {
                j.get::<unsafe extern "C" fn(f64, f64) -> bool>(&format!(
                    "IMP_{name}__f64_0__f64_0"
                ))
            };
            for (a, b) in [(nan, 1.0), (1.0, nan), (nan, nan), (1.0, 2.0), (2.0, 2.0)] {
                assert_eq!(unsafe { f.call(a, b) }, expect(a, b), "{name}({a}, {b})");
            }
        }
    }

    /// Signed and unsigned operands of the same width compare differently.
    #[test]
    fn integer_comparisons_follow_signedness() {
        let j = jit("
            fn s(i32 a, i32 b) -> bool { @ltSxS(a, b) }
            fn u(u32 a, u32 b) -> bool { @geSxS(a, b) }
            fn b(bool a, bool b) -> bool { @gtSxS(a, b) }
        ");
        unsafe {
            let s = j.get::<unsafe extern "C" fn(i32, i32) -> bool>("IMP_s__i32_0__i32_0");
            assert!(s.call(-1, 0));
            let u = j.get::<unsafe extern "C" fn(u32, u32) -> bool>("IMP_u__u32_0__u32_0");
            assert!(u.call(u32::MAX, 0));
            assert!(!u.call(0, 1));
            let b = j.get::<unsafe extern "C" fn(bool, bool) -> bool>("IMP_b__bool_0__bool_0");
            assert!(b.call(true, false));
            assert!(!b.call(false, true));
        }
    }

    #[test]
    fn logical_operators() {
        let j = jit("
            fn f(bool a, bool b) -> bool { @orSxS(@andSxS(a, @notS(b)), @andSxS(@notS(a), b)) }
        ");
        let f =
            unsafe { j.get::<unsafe extern "C" fn(bool, bool) -> bool>("IMP_f__bool_0__bool_0") };
        for (a, b) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(unsafe { f.call(a, b) }, a != b, "{a} xor {b}");
        }
    }
}
