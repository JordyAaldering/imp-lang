//! # Dispatch resolution (`typecheck::resolve_dispatch`)
//!
//! Turns `Program<Untyped>` into `Program<Typed>` by applying what `typecheck::type_infer` stored
//! in the program: every `TypeState::Known` type becomes the variable's type, every `CallTarget`
//! becomes its resolved `Callee` (a UDF, or its family's dispatch wrapper), and the proven body
//! annotations are dropped. It decides nothing itself, so it cannot fail.
//!
//! **Runs:** after `typecheck::type_infer`, before `optimise::constant_fold`. **Input:**
//! `Program<Untyped>` for which `typecheck::type_infer` returned `Ok`.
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
//! // after typecheck::type_infer and after typecheck::resolve_dispatch, printed alike:
//! //     y: i32[3] = id@1(a);
//! // before typecheck::resolve_dispatch: TypeState::Known(i32[3]), CallTarget { resolved:
//! Some(id@1) }, and the //            annotation `y: i32[_]`
//! // after typecheck::resolve_dispatch:  ValueType i32[3], Callee id@1, no annotation
//! ```
//!
//! ## Edge cases
//!
//! - A type that is not `Known`, or a call `typecheck::type_infer` left unresolved: panics as a
//!   compiler bug. `typecheck::type_infer` stops the driver with diagnostics whenever it leaves
//!   one, so `typecheck::resolve_dispatch` never sees it.
//!
//! ## Implementation
//!
//! A `Rebuild<Untyped, Typed>` with only the required methods; the default walk does the
//! rest.
//!
//! ## Limitations
//!
//! - None.

use crate::common::ty::Never;
use crate::prelude::*;

pub fn resolve_dispatch(p: Program<Untyped>, _: &Ctx) -> Result<Program<Typed>, Vec<Diagnostic>> {
    Ok(ResolveDispatch.rebuild_program(p))
}

struct ResolveDispatch;

impl Rebuild<Untyped, Typed> for ResolveDispatch {
    /// Unwraps the type `typecheck::type_infer` inferred.
    fn rebuild_var_type(&mut self, var: VarId, ty: TypeState) -> ValueType {
        match ty {
            TypeState::Known(ty) => ty,
            TypeState::Unknown | TypeState::Error => {
                unreachable!("typecheck::type_infer types every variable, not {var:?}")
            }
        }
    }

    /// Unwraps the callee `typecheck::type_infer` resolved.
    fn rebuild_callee(&mut self, site: VarId, callee: CallTarget) -> Callee {
        callee.resolved.unwrap_or_else(|| {
            unreachable!("typecheck::type_infer resolves every call, not the one at {site:?}")
        })
    }

    /// Drops the annotations: `typecheck::type_infer` proved them, and later phases only make types
    /// more precise.
    fn rebuild_annotations(&mut self, _: Vec<Annotation>) {}

    /// Not inferred yet: `refcount` does.
    fn rebuild_ownership(&mut self, (): ()) {}

    fn rebuild_ref_count(&mut self, n: Never) -> Never {
        match n {}
    }
}
