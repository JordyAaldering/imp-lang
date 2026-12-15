//! The phase driver: runs one phase and does everything around it.
//!
//! A phase is a plain function of one of three shapes: in place (`Driver::run`), by value
//! (`Driver::run_into`, for a lowering or a `Rebuild`), or emit (`Driver::emit`, for a code
//! generator). Around each call the driver sets the current phase (for `phase_log!` and `-d`),
//! turns diagnostics into `Stop::Errors`, runs the representation's validator, and stops at the
//! `-b` breakpoint with the representation's `show` text. At the breakpoint, `show` is taken
//! before validating, and a validator failure is returned next to that text instead of
//! panicking (Q64).

use std::{
    fs, io,
    panic::{self, AssertUnwindSafe},
    path::Path,
};

use crate::{Phase, common::span::Span, diag::Diagnostic, phase::set_current_phase};

/// A program representation that phases pass along: the source text, the parse form, or the flat
/// form.
pub trait Repr {
    /// Panics, naming the broken rule, if the representation is malformed (a compiler bug).
    fn validate(&self);
    /// The text that `-b <phase>` prints.
    fn show(&self) -> String;
}

/// The source text, produced by `RD`.
impl Repr for String {
    fn validate(&self) {}

    fn show(&self) -> String {
        self.clone()
    }
}

/// The code generator at the end of the pipeline, until the C backend is removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Backend {
    #[default]
    C,
    Llvm,
}

/// Read-only context for phases: CLI options, the module name, the target, the source data
/// (`file`, `line_starts`), and the phase that runs. Phases only read it; `compile` fills
/// `line_starts` after `RD`, and the driver sets `phase`.
#[derive(Clone, Debug)]
pub struct Ctx {
    /// Keep `debug_print` statements in the generated code.
    pub debug_print: bool,
    /// Turn on the debug checks in the generated code: out-of-bounds selection, cell shape
    /// disagreement, and the `@reshapeVxA` element count.
    pub checks: bool,
    /// Run the validators even in a release build of the compiler.
    pub validate: bool,
    pub module_name: String,
    /// The source path as given, for source locations in the generated code.
    pub file: String,
    /// The target triple; `None` is the host.
    pub target: Option<String>,
    pub backend: Backend,
    /// The byte offset of every line start in the source, filled by `compile` after `RD`.
    pub line_starts: Vec<u32>,
    /// Set by the driver before each phase.
    pub phase: Phase,
}

impl Ctx {
    pub fn new(module_name: impl Into<String>) -> Self {
        Ctx {
            debug_print: false,
            checks: false,
            validate: false,
            module_name: module_name.into(),
            file: "<input>".to_owned(),
            target: None,
            backend: Backend::C,
            line_starts: Vec::new(),
            phase: Phase::RD,
        }
    }

    /// The 1-based source line on which `span` starts.
    pub fn line_of(&self, span: Span) -> usize {
        self.line_starts.partition_point(|&start| start <= span.lo)
    }
}

/// The byte offset of every line start in `src`: 0, and one past each `\n`.
pub fn line_starts(src: &str) -> Vec<u32> {
    let after_newlines = src.match_indices('\n').map(|(i, _)| i as u32 + 1);
    std::iter::once(0).chain(after_newlines).collect()
}

/// Why the pipeline stopped before producing output.
#[derive(Debug)]
pub enum Stop {
    /// `-b` named the phase that just ran.
    Breakpoint {
        /// The `show` text of the representation.
        text: String,
        /// The validator's panic message, if the representation is malformed (a compiler bug).
        validator_failed: Option<String>,
    },
    /// The phase reported user errors.
    Errors(Vec<Diagnostic>),
}

/// The generated code.
#[derive(Clone, Debug)]
pub struct Output {
    pub native: Native,
    pub rs: String,
}

/// The generated native code, per backend.
#[derive(Clone, Debug)]
pub enum Native {
    /// The C header and implementation.
    C { h: String, c: String },
    /// The LLVM IR text and the native object.
    Llvm { ir: String, obj: Vec<u8> },
}

/// Writes `out` to `dir` as `<module_name>.h` and `.c`, or `.ll` and `.o`, and `.rs`.
pub fn write_output(out: &Output, dir: &Path, module_name: &str) -> io::Result<()> {
    let path = dir.join(module_name);
    match &out.native {
        Native::C { h, c } => {
            fs::write(path.with_extension("h"), h)?;
            fs::write(path.with_extension("c"), c)?;
        }
        Native::Llvm { ir, obj } => {
            fs::write(path.with_extension("ll"), ir)?;
            fs::write(path.with_extension("o"), obj)?;
        }
    }
    fs::write(path.with_extension("rs"), &out.rs)
}

pub struct Driver {
    pub ctx: Ctx,
    pub breakpoint: Option<Phase>,
}

impl Driver {
    pub fn new(ctx: Ctx, breakpoint: Option<Phase>) -> Self {
        Driver { ctx, breakpoint }
    }

    /// Runs an in-place phase on `p`.
    pub fn run<R: Repr>(
        &mut self,
        phase: Phase,
        p: &mut R,
        f: impl FnOnce(&mut R, &Ctx) -> Result<(), Vec<Diagnostic>>,
    ) -> Result<(), Stop> {
        self.enter(phase);
        f(p, &self.ctx).map_err(Stop::Errors)?;
        self.leave(phase, p)
    }

    /// Runs a phase that consumes `a` and produces a new representation.
    pub fn run_into<A, B: Repr>(
        &mut self,
        phase: Phase,
        a: A,
        f: impl FnOnce(A, &Ctx) -> Result<B, Vec<Diagnostic>>,
    ) -> Result<B, Stop> {
        self.enter(phase);
        let b = f(a, &self.ctx).map_err(Stop::Errors)?;
        self.leave(phase, &b)?;
        Ok(b)
    }

    /// Runs a code generator on `p` and returns the generated text.
    pub fn emit<R>(
        &mut self,
        phase: Phase,
        p: &R,
        f: impl FnOnce(&R, &Ctx) -> Result<String, Vec<Diagnostic>>,
    ) -> Result<String, Stop> {
        self.enter(phase);
        let text = f(p, &self.ctx).map_err(Stop::Errors)?;
        if self.breakpoint == Some(phase) {
            return Err(Stop::Breakpoint {
                text,
                validator_failed: None,
            });
        }
        Ok(text)
    }

    fn enter(&mut self, phase: Phase) {
        self.ctx.phase = phase;
        set_current_phase(phase);
    }

    /// Validates `p` and stops at the breakpoint. At the breakpoint, `show` runs first and a
    /// validator panic is caught and returned in `validator_failed`, so `-b` still shows a
    /// malformed representation (Q63, Q64). Catching the panic needs `panic = "unwind"`: a
    /// Cargo profile with `panic = "abort"` would abort here instead.
    fn leave<R: Repr>(&self, phase: Phase, p: &R) -> Result<(), Stop> {
        let validate = cfg!(debug_assertions) || self.ctx.validate;
        if self.breakpoint != Some(phase) {
            if validate {
                p.validate();
            }
            return Ok(());
        }
        let text = p.show();
        let mut validator_failed = None;
        if validate {
            let res = panic::catch_unwind(AssertUnwindSafe(|| p.validate()));
            if let Err(payload) = res {
                let msg = payload
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "(no message)".to_owned());
                validator_failed = Some(format!("validator failed after {phase:?}: {msg}"));
            }
        }
        Err(Stop::Breakpoint {
            text,
            validator_failed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::span::Span;

    /// A representation whose validator panics on negative numbers.
    struct Dummy(i32);

    impl Repr for Dummy {
        fn validate(&self) {
            assert!(self.0 >= 0, "dummy: negative value");
        }

        fn show(&self) -> String {
            format!("dummy {}", self.0)
        }
    }

    fn incr(p: &mut Dummy, ctx: &Ctx) -> Result<(), Vec<Diagnostic>> {
        assert_eq!(ctx.phase, Phase::CF);
        p.0 += 1;
        Ok(())
    }

    #[test]
    fn run_stops_at_breakpoint_with_show_text() {
        let mut d = Driver::new(Ctx::new("IMPtest"), Some(Phase::CF));
        d.ctx.validate = true;
        let mut p = Dummy(1);
        match d.run(Phase::CF, &mut p, incr) {
            Err(Stop::Breakpoint {
                text,
                validator_failed,
            }) => {
                assert_eq!(text, "dummy 2");
                assert_eq!(validator_failed, None);
            }
            other => panic!("expected a breakpoint, got {other:?}"),
        }
    }

    #[test]
    fn run_continues_without_breakpoint() {
        let mut d = Driver::new(Ctx::new("IMPtest"), Some(Phase::DCR));
        let mut p = Dummy(1);
        assert!(d.run(Phase::CF, &mut p, incr).is_ok());
        assert_eq!(p.0, 2);
    }

    #[test]
    fn run_into_returns_errors() {
        let mut d = Driver::new(Ctx::new("IMPtest"), None);
        let err = Diagnostic::error(Span::new(0, 1), "bad");
        let res = d.run_into(Phase::LOWER, (), |(), _| Err::<Dummy, _>(vec![err.clone()]));
        match res {
            Err(Stop::Errors(diags)) => assert_eq!(diags, vec![err]),
            Err(Stop::Breakpoint { .. }) => panic!("expected errors, got a breakpoint"),
            Ok(_) => panic!("expected errors"),
        }
    }

    #[test]
    #[should_panic(expected = "dummy: negative value")]
    fn run_validates_after_phase() {
        let mut d = Driver::new(Ctx::new("IMPtest"), None);
        d.ctx.validate = true;
        let _ = d.run_into(Phase::LOWER, (), |(), _| Ok(Dummy(-1)));
    }

    #[test]
    fn breakpoint_reports_validator_failure_with_show_text() {
        let mut d = Driver::new(Ctx::new("IMPtest"), Some(Phase::LOWER));
        d.ctx.validate = true;
        match d.run_into(Phase::LOWER, (), |(), _| Ok(Dummy(-1))) {
            Err(Stop::Breakpoint {
                text,
                validator_failed,
            }) => {
                assert_eq!(text, "dummy -1");
                let msg = validator_failed.expect("validator failure");
                assert!(msg.contains("after LOWER"), "{msg}");
                assert!(msg.contains("dummy: negative value"), "{msg}");
            }
            Err(Stop::Errors(_)) => panic!("expected a breakpoint, got errors"),
            Ok(_) => panic!("expected a breakpoint"),
        }
    }

    #[test]
    #[should_panic(expected = "dummy: negative value")]
    fn validator_panics_without_breakpoint() {
        let mut d = Driver::new(Ctx::new("IMPtest"), Some(Phase::CF));
        d.ctx.validate = true;
        let _ = d.run_into(Phase::LOWER, (), |(), _| Ok(Dummy(-1)));
    }

    #[test]
    fn line_of_counts_from_one() {
        let mut ctx = Ctx::new("IMPtest");
        ctx.line_starts = line_starts("ab\n\ncd\n");
        assert_eq!(ctx.line_starts, vec![0, 3, 4, 7]);
        assert_eq!(ctx.line_of(Span::new(0, 1)), 1);
        assert_eq!(ctx.line_of(Span::new(2, 2)), 1); // the newline itself
        assert_eq!(ctx.line_of(Span::new(3, 3)), 2); // an empty line
        assert_eq!(ctx.line_of(Span::new(5, 6)), 3);
        assert_eq!(ctx.line_of(Span::new(7, 7)), 4); // end of input after a final newline
    }

    #[test]
    fn line_starts_of_empty_source() {
        assert_eq!(line_starts(""), vec![0]);
    }

    #[test]
    fn emit_stops_at_breakpoint_with_text() {
        let mut d = Driver::new(Ctx::new("IMPtest"), Some(Phase::CGC));
        match d.emit(Phase::CGC, &Dummy(0), |_, ctx| {
            Ok(format!("// {}", ctx.module_name))
        }) {
            Err(Stop::Breakpoint {
                text,
                validator_failed,
            }) => {
                assert_eq!(text, "// IMPtest");
                assert_eq!(validator_failed, None);
            }
            other => panic!("expected a breakpoint, got {other:?}"),
        }
    }
}
