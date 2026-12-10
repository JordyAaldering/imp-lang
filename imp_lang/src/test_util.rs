//! Test helpers: run an IMP snippet through the new pipeline up to a phase.

use crate::{
    Phase, compile_next,
    diag::Diagnostic,
    driver::{Ctx, Driver, Stop},
};

/// Runs `src` to `phase` with validation on, and returns the `show` text at that phase, or the
/// diagnostics of the phase that failed. Panics if the validator fails.
pub fn run_to(src: &str, phase: Phase) -> Result<String, Vec<Diagnostic>> {
    let mut ctx = Ctx::new("IMPtest");
    ctx.validate = true;
    let mut d = Driver::new(ctx, Some(phase));
    match compile_next(&mut d, src) {
        Err(Stop::Breakpoint {
            text,
            validator_failed: None,
        }) => Ok(text),
        Err(Stop::Breakpoint {
            validator_failed: Some(msg),
            ..
        }) => panic!("{msg}"),
        Err(Stop::Errors(diags)) => Err(diags),
        Ok(_) => panic!("the pipeline did not stop at {phase:?}"),
    }
}

/// The messages of the diagnostics that running `src` to `phase` reports.
pub fn errors(src: &str, phase: Phase) -> Vec<String> {
    match run_to(src, phase) {
        Ok(text) => panic!("expected errors, got:\n{text}"),
        Err(diags) => diags.into_iter().map(|d| d.message).collect(),
    }
}
