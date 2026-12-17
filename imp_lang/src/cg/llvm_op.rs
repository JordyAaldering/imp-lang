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

use inkwell::{
    attributes::{Attribute, AttributeLoc},
    context::{Context, ContextRef},
    intrinsics::Intrinsic as LlvmIntrinsic,
    module::Module,
    types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum},
    values::{BasicMetadataValueEnum, FunctionValue},
};

use crate::common::llvm_op::ScalarTy;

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

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn resolves_non_overloaded_intrinsic() {
        let r = resolve("llvm.x86.bmi.bzhi.32", &[I32, I32], I32).unwrap();
        assert_eq!(r.mangled, "llvm.x86.bmi.bzhi.32");
        assert!(r.overload_types.is_empty());
    }
}
