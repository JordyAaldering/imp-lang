//! # Validate intrinsics (`typecheck::validate_intrinsics`)
//!
//! Checks every intrinsic declaration against LLVM, so that `codegen::llvm` can emit it without
//! failing: the LLVM operation exists, agrees with the declared signature, and is pure.
//! Each declaration is checked on its own, whether or not anything calls it.
//!
//! **Runs:** after `lower`, before `typecheck::validate_overloads`. **Input:** `Program<I>`, any
//! invariant.
//! **Establishes:** for every fundef with `Fundef::intrinsic()`: an instruction satisfies
//! `Instr::check`; an LLVM intrinsic `resolve`s (exists, unmangled name, signature agrees,
//! no `immarg`, `memory(none)` + `willreturn` + `nounwind`).
//!
//! ## Examples
//!
//! ```imp
//! intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";            // ok: llvm.sqrt.f64
//! intrinsic fn b(i32) -> i32 = "llvm.sqrt";               // error: no overload of this type
//! intrinsic fn e(u32, bool) -> u32 = "llvm.ctlz";         // error: immarg parameter
//! intrinsic fn r() -> u64 = "llvm.readcyclecounter";      // error: not pure
//! intrinsic fn d(i64) -> i32 = "zext";                    // error: zext must widen
//! ```
//!
//! ## Edge cases
//!
//! - `"llvm.sqrt.f64"`: rejected as mangled; the compiler adds the suffix.
//! - `usize` is the target's pointer width, as in `codegen::llvm`.
//! - Target-specific intrinsics pass; a target without them aborts inside LLVM.
//! - `i32` and `u32` are the same LLVM type, so `"add"` on `(i32, u32)` is accepted.
//!
//! ## Implementation
//!
//! No traversal: a loop over fundefs with `Fundef::intrinsic()`. Instructions use the pure
//! rules in `common::llvm_op`. Intrinsics use `codegen::llvm_op::resolve`, which probes candidate
//! mangled names in scratch modules with LLVM's verifier, so a wrong overload type list never
//! reaches `get_declaration`. Both return only a reason; the message adds the operation and
//! the declared IMP types: ``invalid intrinsic `zext` of type `(i64) -> i32`: it must widen an
//! integer``. Errors are at the fundef's span.
//!
//! ## Limitations
//!
//! - Assumes every overload slot of a scalar signature is one signature position (true for
//!   LLVM's scalar intrinsics); otherwise it falsely rejects, never crashes.
//! - The probe passes zero for every argument. An intrinsic whose verifier rejects 0 for an
//!   `immarg` gets "no overload of this type" instead of the `immarg` message.

use crate::codegen::{llvm::target_machine, llvm_op::resolve};
use crate::common::llvm_op::{LlvmOp, ScalarTy};
use crate::prelude::*;

pub fn validate_intrinsics<I: Inv>(p: &mut Program<I>, ctx: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let mut diags = Vec::new();
    let mut usize_bits = None;
    for f in p.fundefs.iter() {
        let Some(i) = f.intrinsic() else {
            continue;
        };
        let bits = match usize_bits {
            Some(bits) => bits,
            None => {
                let machine = target_machine(ctx).map_err(|d| vec![d])?;
                *usize_bits.insert(machine.get_target_data().get_pointer_byte_size(None) * 8)
            }
        };
        let params: Vec<BaseType> = f.params.iter().map(|p| p.ty.base.clone()).collect();
        let args: Vec<ScalarTy> = params.iter().map(|b| ScalarTy::of(b, bits)).collect();
        let ret = ScalarTy::of(&i.ret, bits);
        let checked = match &i.op {
            LlvmOp::Instr(instr) => instr.check(&args, ret).map_err(|e| e.to_string()),
            LlvmOp::Intrinsic(name) => (resolve(name.as_str(), &args, ret))
                .map(drop)
                .map_err(|e| e.to_string()),
        };
        if let Err(reason) = checked {
            let shown: Vec<String> = params.iter().map(|b| b.to_string()).collect();
            diags.push(Diagnostic::error(
                f.span,
                format!(
                    "invalid intrinsic `{}` of type `({}) -> {}`: {reason}",
                    i.op,
                    shown.join(", "),
                    i.ret
                ),
            ));
        }
    }
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}
