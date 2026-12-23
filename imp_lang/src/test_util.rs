//! Test helpers: run an IMP snippet through the pipeline up to a pass.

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
