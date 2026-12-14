//! # Dispatch resolution (`DR`)
//!
//! Turns `Program<Untyped>` into `Program<Typed>` by applying what `TI` stored in the program:
//! every `TypeState::Known` type becomes the variable's type, every `CallTarget` becomes its
//! resolved `Callee` (a UDF, or its family's dispatch wrapper), and the proven body annotations are
//! dropped (Q32). It decides nothing itself, so it cannot fail.
//!
//! **Runs:** after `TI`, before `CF`. **Input:** `Program<Untyped>` for which `TI` returned `Ok`.
//! **Establishes:** `Program<Typed>`: every var has a `ValueType`, every call has a `Callee`, and
//! no body annotations remain. `VarId`s, `FundefId`s, statements and families are unchanged.
//!
//! ## Examples
//!
//! The printed program is the same before and after; only its representation changes. With
//! `fn id(i32 x)` and `fn id(i32[n] x)` in one family:
//!
//! ```imp
//! fn bar(i32[3] a) -> i32[_] {
//!     let y: i32[_] = id(a);  // source
//!     y
//! }
//! // after TI and after DR, printed alike:
//! //     y: i32[3] = id@1(a);
//! // before DR: TypeState::Known(i32[3]), CallTarget { resolved: Some(id@1) }, and the
//! //            annotation `y: i32[_]`
//! // after DR:  ValueType i32[3], Callee id@1, no annotation
//! ```
//!
//! ## Edge cases
//!
//! - A type that is not `Known`, or a call `TI` left unresolved: panics as a compiler bug. `TI`
//!   stops the driver with diagnostics whenever it leaves one, so `DR` never sees it.
//!
//! ## Implementation
//!
//! A `Rebuild<Untyped, Typed>` with only the three required methods; the default walk does the
//! rest.
//!
//! ## Limitations
//!
//! - None.

use crate::{
    ast::{Annotation, CallTarget, Callee, Program, Rebuild, TypeState, Typed, Untyped},
    common::{index_vec::VarId, ty::ValueType},
    diag::Diagnostic,
    driver::Ctx,
};

pub fn resolve_dispatch(p: Program<Untyped>, _: &Ctx) -> Result<Program<Typed>, Vec<Diagnostic>> {
    Ok(ResolveDispatch.rebuild_program(p))
}

struct ResolveDispatch;

impl Rebuild<Untyped, Typed> for ResolveDispatch {
    /// Unwraps the type `TI` inferred.
    fn rebuild_var_type(&mut self, var: VarId, ty: TypeState) -> ValueType {
        match ty {
            TypeState::Known(ty) => ty,
            TypeState::Unknown | TypeState::Error => {
                unreachable!("TI types every variable, not {var:?}")
            }
        }
    }

    /// Unwraps the callee `TI` resolved.
    fn rebuild_callee(&mut self, site: VarId, callee: CallTarget) -> Callee {
        callee
            .resolved
            .unwrap_or_else(|| unreachable!("TI resolves every call, not the one at {site:?}"))
    }

    /// Drops the annotations: `TI` proved them, and later phases only make types more precise.
    fn rebuild_annotations(&mut self, _: Vec<Annotation>) {}
}

#[cfg(test)]
mod tests {
    use crate::{Phase, test_util::run_to};

    fn run(src: &str, phase: Phase) -> String {
        match run_to(src, phase) {
            Ok(text) => text,
            Err(diags) => panic!("unexpected errors: {diags:?}"),
        }
    }

    #[test]
    fn annotations_are_dropped_and_callees_kept() {
        let src = "\
fn foo(i32[5] a) -> i32[5] { a }
fn foo(i32[n] a) -> i32[n] { a }
fn foo(i32[d:s] a) -> i32[d:s] { a }
fn bar(i32[n] a, i32[n] b) -> i32[n] { a }
fn g(i32[_] x) -> i32[_] {
    let y: i32[_] = foo(x);
    bar(x, x)
}";
        let ti = run(src, Phase::TI);
        let dr = run(src, Phase::DR);
        assert!(ti.contains("// annotation: y"), "{ti}");
        assert!(!dr.contains("annotation"), "{dr}");
        for call in ["y: i32[_] = foo@wrapper(x);", "= bar@3(x, x);"] {
            assert!(ti.contains(call), "{call} missing in TI:\n{ti}");
            assert!(dr.contains(call), "{call} missing in DR:\n{dr}");
        }
        // Everything but the annotation lines is unchanged.
        let without_annotations: String = ti
            .lines()
            .filter(|l| !l.contains("annotation"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(without_annotations.trim_end(), dr.trim_end());
    }
}
