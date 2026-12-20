//! Resolving an intrinsic declaration's LLVM intrinsic against LLVM (shared by `VI` and `CGL`).
//!
//! [`resolve`] takes an unmangled LLVM intrinsic name (`llvm.sqrt`) and the declared scalar
//! signature, and finds the overload types that make LLVM's own verifier accept the
//! declaration. inkwell does not expose LLVM's signature matcher, and
//! `Intrinsic::get_declaration` reads out of bounds on a too-short type list, so a wrong list
//! must never reach it. Instead each candidate mangled name (`llvm.powi.f64.i32`) is probed in
//! a scratch module: a function of that name and the declared type, called once, then
//! `Module::verify`. Only a list that verified reaches `get_declaration`.
//!
//! The candidates are the subsequences of `[ret, arg0, ...]`, shortest first. This assumes
//! every overload slot of a scalar signature is one signature position (true for LLVM's scalar
//! intrinsics); otherwise it falsely rejects, never crashes. The probe passes zero for every
//! argument, so an `immarg` parameter is not the reason a probe fails; it is reported after
//! the signature agrees. Intrinsics with an `immarg` parameter, or that are not `memory(none)`,
//! `willreturn` and `nounwind`, are rejected.
//!
//! Errors name the reason only. The caller formats the declared types.
//!
//! [`build_instr`] emits an instruction of a declaration, mapping our opcode and predicate
//! enums to inkwell's. The operands are not checked again: `VI` ran `Instr::check`.

use inkwell::{
    FloatPredicate, IntPredicate,
    attributes::{Attribute, AttributeLoc},
    builder::Builder,
    context::{Context, ContextRef},
    intrinsics::Intrinsic as LlvmIntrinsic,
    module::Module,
    types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum},
    values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue, InstructionOpcode},
};

use crate::common::llvm_op::{BinOp, CastOp, FloatPred, Instr, IntPred, ScalarTy};

/// A declaration that LLVM accepted: the mangled name and the overload types to declare it with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// The LLVM intrinsic.
    pub id: LlvmIntrinsic,
    /// The full name, such as `llvm.fptosi.sat.i32.f64`.
    pub mangled: String,
    /// The list for `get_declaration`; empty for a non-overloaded intrinsic.
    pub overload_types: Vec<ScalarTy>,
}

/// The LLVM type of a scalar type.
pub fn llvm_type<'ctx>(ctx: ContextRef<'ctx>, t: ScalarTy) -> BasicTypeEnum<'ctx> {
    match t {
        ScalarTy::I1 => ctx.bool_type().into(),
        ScalarTy::I32 => ctx.i32_type().into(),
        ScalarTy::I64 => ctx.i64_type().into(),
        ScalarTy::F32 => ctx.f32_type().into(),
        ScalarTy::F64 => ctx.f64_type().into(),
    }
}

/// Resolves `name` (an unmangled LLVM intrinsic name) for the signature `args -> ret`.
pub fn resolve(name: &str, args: &[ScalarTy], ret: ScalarTy) -> Result<Resolved, String> {
    let id = LlvmIntrinsic::find(name).ok_or_else(|| format!("unknown LLVM intrinsic `{name}`"))?;
    let is_prefix = |end: usize| LlvmIntrinsic::find(&name[..end]) == Some(id);
    if let Some((i, _)) = name.match_indices('.').find(|&(i, _)| is_prefix(i)) {
        let base = &name[..i];
        return Err(format!(
            "`{name}` is mangled: write `{base}`; the compiler adds the type suffix"
        ));
    }

    let mut slots = vec![ret];
    slots.extend_from_slice(args);
    let candidates = if id.is_overloaded() {
        subsequences(&slots)
            .into_iter()
            .filter(|c| !c.is_empty())
            .collect()
    } else {
        vec![vec![]]
    };
    let mut tried = Vec::new();
    for overload_types in candidates {
        let mangled = overload_types
            .iter()
            .fold(name.to_string(), |n, t| format!("{n}.{t}"));
        if tried.contains(&mangled) {
            continue;
        }
        if probe(&mangled, args, ret) {
            let r = Resolved {
                id,
                mangled,
                overload_types,
            };
            check_pure(name, &r)?;
            return Ok(r);
        }
        tried.push(mangled);
    }
    Err(format!("the signature does not agree with `{name}`"))
}

/// Declares the resolved intrinsic in `module`, or returns its existing declaration.
pub fn declare<'ctx>(module: &Module<'ctx>, r: &Resolved) -> FunctionValue<'ctx> {
    if let Some(f) = module.get_function(&r.mangled) {
        return f;
    }
    let ctx = module.get_context();
    let types: Vec<_> = r
        .overload_types
        .iter()
        .map(|&t| llvm_type(ctx, t))
        .collect();
    r.id.get_declaration(module, &types)
        .expect("the overload types verified")
}

/// Emits `instr` on `args`, with no flags. `ret` is the declared result type, the target of a
/// cast. The operands must satisfy `Instr::check`.
pub fn build_instr<'ctx>(
    b: &Builder<'ctx>,
    instr: Instr,
    args: &[BasicValueEnum<'ctx>],
    ret: BasicTypeEnum<'ctx>,
) -> BasicValueEnum<'ctx> {
    let built = match instr {
        Instr::Bin(op) => b.build_binop(bin_opcode(op), args[0], args[1], ""),
        Instr::FNeg => b
            .build_float_neg(args[0].into_float_value(), "")
            .map(Into::into),
        Instr::Cast(op) => b.build_cast(cast_opcode(op), args[0], ret, ""),
        Instr::ICmp(p) => {
            let (x, y) = (args[0].into_int_value(), args[1].into_int_value());
            b.build_int_compare(int_pred(p), x, y, "").map(Into::into)
        }
        Instr::FCmp(p) => {
            let (x, y) = (args[0].into_float_value(), args[1].into_float_value());
            (b.build_float_compare(float_pred(p), x, y, "")).map(Into::into)
        }
        Instr::Select => b.build_select(args[0].into_int_value(), args[1], args[2], ""),
    };
    built.expect("builder is positioned")
}

fn bin_opcode(op: BinOp) -> InstructionOpcode {
    use InstructionOpcode as O;
    match op {
        BinOp::Add => O::Add,
        BinOp::Sub => O::Sub,
        BinOp::Mul => O::Mul,
        BinOp::UDiv => O::UDiv,
        BinOp::SDiv => O::SDiv,
        BinOp::URem => O::URem,
        BinOp::SRem => O::SRem,
        BinOp::FAdd => O::FAdd,
        BinOp::FSub => O::FSub,
        BinOp::FMul => O::FMul,
        BinOp::FDiv => O::FDiv,
        BinOp::FRem => O::FRem,
        BinOp::Shl => O::Shl,
        BinOp::LShr => O::LShr,
        BinOp::AShr => O::AShr,
        BinOp::And => O::And,
        BinOp::Or => O::Or,
        BinOp::Xor => O::Xor,
    }
}

fn cast_opcode(op: CastOp) -> InstructionOpcode {
    use InstructionOpcode as O;
    match op {
        CastOp::Trunc => O::Trunc,
        CastOp::ZExt => O::ZExt,
        CastOp::SExt => O::SExt,
        CastOp::FPTrunc => O::FPTrunc,
        CastOp::FPExt => O::FPExt,
        CastOp::FPToUI => O::FPToUI,
        CastOp::FPToSI => O::FPToSI,
        CastOp::UIToFP => O::UIToFP,
        CastOp::SIToFP => O::SIToFP,
        CastOp::BitCast => O::BitCast,
    }
}

fn int_pred(p: IntPred) -> IntPredicate {
    use IntPredicate as P;
    match p {
        IntPred::Eq => P::EQ,
        IntPred::Ne => P::NE,
        IntPred::Ugt => P::UGT,
        IntPred::Uge => P::UGE,
        IntPred::Ult => P::ULT,
        IntPred::Ule => P::ULE,
        IntPred::Sgt => P::SGT,
        IntPred::Sge => P::SGE,
        IntPred::Slt => P::SLT,
        IntPred::Sle => P::SLE,
    }
}

fn float_pred(p: FloatPred) -> FloatPredicate {
    use FloatPredicate as P;
    match p {
        FloatPred::False => P::PredicateFalse,
        FloatPred::Oeq => P::OEQ,
        FloatPred::Ogt => P::OGT,
        FloatPred::Oge => P::OGE,
        FloatPred::Olt => P::OLT,
        FloatPred::Ole => P::OLE,
        FloatPred::One => P::ONE,
        FloatPred::Ord => P::ORD,
        FloatPred::Uno => P::UNO,
        FloatPred::Ueq => P::UEQ,
        FloatPred::Ugt => P::UGT,
        FloatPred::Uge => P::UGE,
        FloatPred::Ult => P::ULT,
        FloatPred::Ule => P::ULE,
        FloatPred::Une => P::UNE,
        FloatPred::True => P::PredicateTrue,
    }
}

/// Every subsequence of `slots`, in order, shortest first.
fn subsequences(slots: &[ScalarTy]) -> Vec<Vec<ScalarTy>> {
    let mut all: Vec<Vec<ScalarTy>> = (0..1u32 << slots.len())
        .map(|mask| {
            (slots.iter().enumerate())
                .filter(|&(i, _)| mask >> i & 1 == 1)
                .map(|(_, &t)| t)
                .collect()
        })
        .collect();
    all.sort_by_key(|c| c.len());
    all
}

/// Whether LLVM's verifier accepts a function `mangled: args -> ret` that is called once.
fn probe(mangled: &str, args: &[ScalarTy], ret: ScalarTy) -> bool {
    let ctx = Context::create();
    let module = ctx.create_module("probe");
    let ctx = module.get_context();
    let params: Vec<BasicMetadataTypeEnum> =
        args.iter().map(|&t| llvm_type(ctx, t).into()).collect();
    let callee = module.add_function(mangled, llvm_type(ctx, ret).fn_type(&params, false), None);
    let host = module.add_function("probe", llvm_type(ctx, ret).fn_type(&[], false), None);
    let builder = ctx.create_builder();
    builder.position_at_end(ctx.append_basic_block(host, "entry"));
    let zeros: Vec<BasicMetadataValueEnum> = args
        .iter()
        .map(|&t| llvm_type(ctx, t).const_zero().into())
        .collect();
    let call = builder
        .build_call(callee, &zeros, "r")
        .expect("builder is positioned");
    let v = call.try_as_basic_value().unwrap_basic();
    builder
        .build_return(Some(&v))
        .expect("builder is positioned");
    module.verify().is_ok()
}

/// Rejects `immarg` parameters, and a declaration that is not `memory(none)`, `willreturn` and
/// `nounwind`, in a declaration made the way `CGL` makes it.
fn check_pure(name: &str, r: &Resolved) -> Result<(), String> {
    let ctx = Context::create();
    let module = ctx.create_module("purity");
    let ctx = module.get_context();
    let types: Vec<_> = r
        .overload_types
        .iter()
        .map(|&t| llvm_type(ctx, t))
        .collect();
    let f =
        r.id.get_declaration(&module, &types)
            .expect("the overload types verified");
    assert_eq!(f.get_name().to_str(), Ok(r.mangled.as_str()));

    let immarg = Attribute::get_named_enum_kind_id("immarg");
    for k in 0..f.count_params() {
        if f.get_enum_attribute(AttributeLoc::Param(k), immarg)
            .is_some()
        {
            return Err(format!(
                "parameter {k} of `{name}` is `immarg`, which is not supported"
            ));
        }
    }
    let has = |attr: &str| {
        f.get_enum_attribute(
            AttributeLoc::Function,
            Attribute::get_named_enum_kind_id(attr),
        )
    };
    let mut lacks = Vec::new();
    if has("memory").map(|a| a.get_enum_value()) != Some(0) {
        lacks.push("`memory(none)`".to_string());
    }
    for attr in ["willreturn", "nounwind"] {
        if has(attr).is_none() {
            lacks.push(format!("`{attr}`"));
        }
    }
    if lacks.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "`{name}` is not pure: it lacks {}",
            lacks.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ScalarTy::*;

    fn mangled(name: &str, args: &[ScalarTy], ret: ScalarTy) -> String {
        resolve(name, args, ret).unwrap().mangled
    }

    #[test]
    fn mangles_overloads() {
        assert_eq!(mangled("llvm.sqrt", &[F64], F64), "llvm.sqrt.f64");
        assert_eq!(mangled("llvm.sqrt", &[F32], F32), "llvm.sqrt.f32");
        assert_eq!(
            mangled("llvm.fptosi.sat", &[F64], I32),
            "llvm.fptosi.sat.i32.f64"
        );
        assert_eq!(mangled("llvm.powi", &[F64, I32], F64), "llvm.powi.f64.i32");
        assert_eq!(mangled("llvm.scmp", &[I32, I32], I32), "llvm.scmp.i32.i32");
        assert_eq!(mangled("llvm.umax", &[I64, I64], I64), "llvm.umax.i64");
        assert_eq!(mangled("llvm.pow", &[F64, F64], F64), "llvm.pow.f64");
    }

    #[test]
    fn declares_with_verified_types() {
        let ctx = Context::create();
        let module = ctx.create_module("m");
        let r = resolve("llvm.powi", &[F64, I32], F64).unwrap();
        assert_eq!(r.overload_types, vec![F64, I32]);
        let f = declare(&module, &r);
        assert_eq!(f.get_name().to_str(), Ok("llvm.powi.f64.i32"));
        assert_eq!(declare(&module, &r), f);
    }

    #[test]
    fn declaration_is_memory_none() {
        let ctx = Context::create();
        let module = ctx.create_module("m");
        let f = declare(&module, &resolve("llvm.sqrt", &[F64], F64).unwrap());
        let memory = Attribute::get_named_enum_kind_id("memory");
        let attr = f
            .get_enum_attribute(AttributeLoc::Function, memory)
            .unwrap();
        assert_eq!(attr.get_enum_value(), 0);
    }

    #[test]
    fn rejects_bad_declarations() {
        let err = |name, args: &[ScalarTy], ret| resolve(name, args, ret).unwrap_err();
        assert_eq!(
            err("llvm.nosuch", &[F64], F64),
            "unknown LLVM intrinsic `llvm.nosuch`"
        );
        assert_eq!(
            err("llvm.sqrt", &[I32], I32),
            "the signature does not agree with `llvm.sqrt`"
        );
        assert_eq!(
            err("llvm.sqrt.f64", &[F64], F64),
            "`llvm.sqrt.f64` is mangled: write `llvm.sqrt`; the compiler adds the type suffix"
        );
        assert_eq!(
            err("llvm.ctlz", &[I32, I1], I32),
            "parameter 1 of `llvm.ctlz` is `immarg`, which is not supported"
        );
        assert_eq!(
            err("llvm.readcyclecounter", &[], I64),
            "`llvm.readcyclecounter` is not pure: it lacks `memory(none)`"
        );
        assert_eq!(
            err("llvm.sqrt", &[F64, F64], F64),
            "the signature does not agree with `llvm.sqrt`"
        );
    }

    /// Emits every opcode and predicate of the parse tables through `build_instr`, each in its
    /// own function, and checks that the function's IR holds the instruction's `Display` string
    /// followed by its operand type (`udiv i32`). Swapped map arms therefore fail.
    #[test]
    fn builds_every_instruction() {
        use crate::common::llvm_op::{BIN_OPS, CAST_OPS, FLOAT_PREDS, INT_PREDS};
        use inkwell::values::AnyValue;

        // The operand and result types of each cast, keyed by opcode.
        let cast_types = [
            (CastOp::Trunc, I64, I32),
            (CastOp::ZExt, I32, I64),
            (CastOp::SExt, I32, I64),
            (CastOp::FPTrunc, F64, F32),
            (CastOp::FPExt, F32, F64),
            (CastOp::FPToUI, F64, I32),
            (CastOp::FPToSI, F64, I32),
            (CastOp::UIToFP, I32, F64),
            (CastOp::SIToFP, I32, F64),
            (CastOp::BitCast, F32, I32),
        ];
        assert_eq!(cast_types.len(), CAST_OPS.len());

        // (instruction, parameter types, result type)
        let mut table: Vec<(Instr, Vec<ScalarTy>, ScalarTy)> = vec![
            (Instr::FNeg, vec![F64], F64),
            (Instr::Select, vec![I1, F64, F64], F64),
        ];
        for &(name, op) in &BIN_OPS {
            let t = if name.starts_with('f') { F64 } else { I32 };
            table.push((Instr::Bin(op), vec![t, t], t));
        }
        for &(_, op) in &CAST_OPS {
            let &(_, from, to) = cast_types.iter().find(|c| c.0 == op).unwrap();
            table.push((Instr::Cast(op), vec![from], to));
        }
        for &(_, p) in &INT_PREDS {
            table.push((Instr::ICmp(p), vec![I32, I32], I1));
        }
        for &(_, p) in &FLOAT_PREDS {
            table.push((Instr::FCmp(p), vec![F64, F64], I1));
        }

        let ctx = Context::create();
        let module = ctx.create_module("m");
        let ctx = module.get_context();
        let builder = ctx.create_builder();
        for (i, (instr, args, ret)) in table.iter().enumerate() {
            let params: Vec<BasicMetadataTypeEnum> =
                args.iter().map(|&t| llvm_type(ctx, t).into()).collect();
            let ret_ty = llvm_type(ctx, *ret);
            let f = module.add_function(&format!("f{i}"), ret_ty.fn_type(&params, false), None);
            builder.position_at_end(ctx.append_basic_block(f, "entry"));
            let vals: Vec<_> = f.get_param_iter().collect();
            let v = build_instr(&builder, *instr, &vals, ret_ty);
            builder.build_return(Some(&v)).unwrap();
            let ty = llvm_type(ctx, args[0]).print_to_string();
            let expected = format!("{instr} {}", ty.to_str().unwrap());
            let ir = AnyValue::print_to_string(&f).to_string();
            assert!(
                ir.contains(&expected),
                "`{expected}` is missing from:\n{ir}"
            );
        }
        module.verify().unwrap();
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn resolves_non_overloaded_intrinsic() {
        let r = resolve("llvm.x86.bmi.bzhi.32", &[I32, I32], I32).unwrap();
        assert_eq!(r.mangled, "llvm.x86.bmi.bzhi.32");
        assert!(r.overload_types.is_empty());
    }
}
