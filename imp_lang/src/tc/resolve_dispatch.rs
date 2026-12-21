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
//!     let i32[_] y = id(a);  // source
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
