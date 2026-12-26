//! Test helpers: run an IMP snippet through the pipeline up to a pass, get its typed `Program`
//! or one of its families, or record the `VarId`s a walk meets.

use crate::prelude::*;
use crate::{
    compile,
    driver::{Driver, Stop},
};

/// Runs `src` to `pass` with validation on, and returns the `show` text after that pass, or the
/// diagnostics of the pass that failed. Panics if the validator fails.
pub fn run_to(src: &str, pass: Pass) -> Result<String, Vec<Diagnostic>> {
    run_to_with(src, pass, Ctx::new("IMPtest"))
}

/// `run_to` with `ctx` (for example, with `checks` on); validation is turned on.
pub fn run_to_with(src: &str, pass: Pass, mut ctx: Ctx) -> Result<String, Vec<Diagnostic>> {
    ctx.validate = true;
    let mut d = Driver::new(ctx, Some(pass));
    match compile(&mut d, src) {
        Err(Stop::Breakpoint {
            text,
            validator_failed: None,
        }) => Ok(text),
        Err(Stop::Breakpoint {
            validator_failed: Some(msg),
            ..
        }) => panic!("{msg}"),
        Err(Stop::Errors(diags)) => Err(diags),
        Ok(_) => panic!("the pipeline did not stop at {pass}"),
    }
}

/// `src` lowered and typed by the real pipeline (`crate::typed`), through
/// `typecheck::resolve_dispatch`. Panics on a diagnostic.
pub fn typed(src: &str) -> Program<Typed> {
    let mut d = Driver::new(Ctx::new("IMPtest"), None);
    match crate::typed(&mut d, src) {
        Ok(p) => p,
        Err(Stop::Errors(diags)) => panic!("{diags:?}"),
        Err(Stop::Breakpoint { .. }) => unreachable!("no breakpoint is set"),
    }
}

/// `typed(src)` after `refcount`, without the optimisations between them.
pub fn counted(src: &str) -> Program<Counted> {
    crate::refcount::refcount(typed(src), &Ctx::new("IMPtest")).unwrap()
}

/// The family named `name`; panics unless there is exactly one.
pub fn family<I: Inv>(p: &Program<I>, name: &str) -> FamilyId {
    let mut ids = (p.families.keys().enumerate()).filter(|(_, (n, _))| n.as_str() == name);
    let (i, _) = ids.next().unwrap_or_else(|| panic!("no family {name}"));
    assert!(ids.next().is_none(), "several families named {name}");
    FamilyId::new(i)
}

/// Every `VarId` field a walk meets, in order, `true` for a def.
#[derive(Default)]
pub struct Fields(pub Vec<(bool, VarId)>);

impl<I: Inv> Visit<I> for Fields {
    fn visit_use(&mut self, v: VarId) {
        self.0.push((false, v));
    }

    fn visit_def(&mut self, v: VarId) {
        self.0.push((true, v));
    }
}
