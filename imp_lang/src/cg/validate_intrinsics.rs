//! # Validate intrinsics (`VI`)
//!
//! Checks every intrinsic declaration against LLVM, so that `CGL` can emit it without
//! failing: the LLVM operation exists, agrees with the declared signature, and is pure.
//! Each declaration is checked on its own, whether or not anything calls it.
//!
//! **Runs:** after `LOWER`, before `VO`. **Input:** `Program<I>`, any invariant.
//! **Establishes:** for every fundef with `Fundef::intrinsic()`: an instruction satisfies
//! `Instr::check`; an LLVM intrinsic `resolve`s (exists, unmangled name, signature agrees,
//! no `immarg`, `memory(none)` + `willreturn` + `nounwind`).
//!
//! ## Examples
//!
//! ```imp
//! intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";            // ok: llvm.sqrt.f64
//! intrinsic fn b(i32) -> i32 = "llvm.sqrt";               // error: signature does not agree
//! intrinsic fn e(u32, bool) -> u32 = "llvm.ctlz";         // error: immarg parameter
//! intrinsic fn r() -> u64 = "llvm.readcyclecounter";      // error: not pure
//! intrinsic fn d(i64) -> i32 = "zext";                    // error: zext must widen
//! ```
//!
//! ## Edge cases
//!
//! - `"llvm.sqrt.f64"`: rejected as mangled; the compiler adds the suffix (Q2).
//! - `usize` is the target's pointer width, as in `CGL`.
//! - Target-specific intrinsics pass; a target without them aborts inside LLVM (Q12).
//! - `i32` and `u32` are the same LLVM type, so `"add"` on `(i32, u32)` is accepted.
//!
//! ## Implementation
//!
//! No traversal: a loop over fundefs with `Fundef::intrinsic()`. Instructions use the pure
//! rules in `common::llvm_op`. Intrinsics use `cg::llvm_op::resolve`, which probes candidate
//! mangled names in scratch modules with LLVM's verifier, so a wrong overload type list never
//! reaches `get_declaration`. Both return only a reason; the message adds the declared IMP
//! types. Errors are at the fundef's span.
//!
//! ## Limitations
//!
//! - Assumes every overload slot of a scalar signature is one signature position (true for
//!   LLVM's scalar intrinsics); otherwise it falsely rejects, never crashes.
//! - The probe passes zero for every argument. An intrinsic whose verifier rejects 0 for an
//!   `immarg` gets "signature does not agree" instead of the `immarg` message.

use super::{llvm::target_machine, llvm_op::resolve};
use crate::{
    ast::{Inv, Program},
    common::{
        llvm_op::{LlvmOp, ScalarTy},
        ty::BaseType,
    },
    diag::Diagnostic,
    driver::Ctx,
};

pub fn validate_intrinsics<I: Inv>(p: &mut Program<I>, ctx: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let mut diags = Vec::new();
    let mut usize_bits = None;
    for f in p.fundefs.iter() {
        let Some(i) = f.intrinsic() else {
            continue;
        };
        let bits = *usize_bits.get_or_insert_with(|| {
            let machine = target_machine(ctx);
            machine.get_target_data().get_pointer_byte_size(None) * 8
        });
        let params: Vec<BaseType> = f.params.iter().map(|p| p.ty.base.clone()).collect();
        let args: Vec<ScalarTy> = params.iter().map(|b| ScalarTy::of(b, bits)).collect();
        let ret = ScalarTy::of(&i.ret, bits);
        let checked = match &i.op {
            LlvmOp::Instr(instr) => instr.check(&args, ret),
            LlvmOp::Intrinsic(name) => resolve(name.as_str(), &args, ret).map(|_| ()),
        };
        if let Err(reason) = checked {
            let shown: Vec<String> = params.iter().map(|b| b.to_string()).collect();
            let op = match &i.op {
                LlvmOp::Instr(instr) => format!(" for `{instr}`"),
                LlvmOp::Intrinsic(_) => String::new(),
            };
            diags.push(Diagnostic::error(
                f.span,
                format!(
                    "invalid intrinsic: {reason} (declared `({}) -> {}`{op})",
                    shown.join(", "),
                    i.ret
                ),
            ));
        }
    }
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

#[cfg(test)]
mod tests {
    use crate::{Phase, test_util::errors};

    #[test]
    fn good_declarations_pass() {
        let src = r#"
intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";
intrinsic fn lt(u32, u32) -> bool = "icmp ult";
intrinsic fn tou(f64) -> u32 = "llvm.fptoui.sat";
intrinsic fn ext(bool) -> u64 = "zext";
intrinsic fn pick(bool, f32, f32) -> f32 = "select";
"#;
        assert!(crate::test_util::run_to(src, Phase::VI).is_ok());
    }

    #[test]
    fn bad_declarations_are_reported_at_the_declaration() {
        let cases = [
            (
                r#"intrinsic fn a(f64) -> f64 = "llvm.nonexistent";"#,
                "invalid intrinsic: unknown LLVM intrinsic `llvm.nonexistent` \
                 (declared `(f64) -> f64`)",
            ),
            (
                r#"intrinsic fn b(i32) -> i32 = "llvm.sqrt";"#,
                "invalid intrinsic: the signature does not agree with `llvm.sqrt` \
                 (declared `(i32) -> i32`)",
            ),
            (
                r#"intrinsic fn e(u32, bool) -> u32 = "llvm.ctlz";"#,
                "invalid intrinsic: parameter 1 of `llvm.ctlz` is `immarg`, which \
                 is not supported (declared `(u32, bool) -> u32`)",
            ),
            (
                r#"intrinsic fn r() -> u64 = "llvm.readcyclecounter";"#,
                "invalid intrinsic: `llvm.readcyclecounter` is not \
                 pure: it lacks `memory(none)` (declared `() -> u64`)",
            ),
            (
                r#"intrinsic fn m(f64) -> f64 = "llvm.sqrt.f64";"#,
                "invalid intrinsic: `llvm.sqrt.f64` is mangled: write \
                 `llvm.sqrt`; the compiler adds the type suffix (declared `(f64) -> f64`)",
            ),
            (
                r#"intrinsic fn c(i32, i32) -> i32 = "icmp ult";"#,
                "invalid intrinsic: a comparison returns `bool` \
                 (declared `(i32, i32) -> i32` for `icmp ult`)",
            ),
            (
                r#"intrinsic fn d(i64) -> i32 = "zext";"#,
                "invalid intrinsic: `zext` must widen an integer \
                 (declared `(i64) -> i32` for `zext`)",
            ),
        ];
        for (src, expected) in cases {
            let diags = crate::test_util::run_to(src, Phase::VI).unwrap_err();
            assert_eq!(diags.len(), 1, "{src}");
            assert_eq!(diags[0].message, expected);
            assert_eq!(&src[diags[0].span.range()], src);
        }
    }

    #[test]
    fn an_uncalled_bad_declaration_is_reported_among_good_ones() {
        let src = "intrinsic fn ok(f64) -> f64 = \"llvm.sqrt\";\n\
                   intrinsic fn bad(i32) -> i32 = \"llvm.sqrt\";\n\
                   fn main() -> i32 { 1i32 }";
        let diags = crate::test_util::run_to(src, Phase::VI).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(
            &src[diags[0].span.range()],
            "intrinsic fn bad(i32) -> i32 = \"llvm.sqrt\";"
        );
    }

    #[test]
    fn a_mixed_family_gives_the_vo_error() {
        let src = "intrinsic fn sqrt(f64) -> f64 = \"llvm.sqrt\";\n\
                   fn sqrt(f64[d>0:shp] a) -> i32[d>0:shp] { 0i32 }";
        let errs = errors(src, Phase::VO);
        assert_eq!(errs.len(), 1);
        assert!(
            errs[0].starts_with("inconsistent result base types"),
            "{errs:?}"
        );
    }
}
