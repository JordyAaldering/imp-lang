use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use clap::{CommandFactory, Parser, ValueEnum, error::ErrorKind};
use imp_lang::{
    Phase,
    driver::{Backend, Ctx, Driver, Stop},
};

#[derive(Parser)]
pub struct Options {
    /// Stop at the given [`imp_lang::Phase`].
    #[arg(short('b'), long("break"), ignore_case(true))]
    pub b: Option<imp_lang::Phase>,

    /// Print debug information for the given [`imp_lang::Phase`].
    #[arg(short('d'), long("debug"), value_delimiter(','), ignore_case(true))]
    pub d: Vec<imp_lang::Phase>,

    #[arg(short('o'), long("out"))]
    pub outdir: Option<PathBuf>,

    /// Keep `debug_print` statements in the generated code.
    #[arg(long("debug-print"))]
    pub debug_print: bool,

    /// Turn on the debug checks in the generated code (bounds, cell shapes, reshape counts).
    #[arg(long("checks"))]
    pub checks: bool,

    /// The code generator to use. Without it, a `-b` on a backend's phase selects that
    /// backend, and otherwise the default backend is used.
    #[arg(long("backend"), value_enum, ignore_case(true))]
    pub backend: Option<Backend>,

    /// Validate the program after every phase, also in a release build.
    #[arg(long("validate"))]
    pub validate: bool,

    pub infile: PathBuf,
}

fn init_logger(d: &[imp_lang::Phase]) {
    let mut builder = env_logger::Builder::from_env(env_logger::Env::default());

    for phase in d {
        builder.filter_module(phase.log_target(), log::LevelFilter::Trace);
    }

    builder.init();
}

fn main() -> ExitCode {
    let options = Options::parse();

    init_logger(&options.d);

    log::debug!("Hello, world");

    let backend = resolve_backend(options.backend, options.b).unwrap_or_else(|msg| {
        Options::command()
            .error(ErrorKind::ArgumentConflict, msg)
            .exit()
    });

    compile(&options, backend)
}

/// The backend that runs: the explicit `--backend`, else the one whose phase `-b` names, else the
/// default. An explicit backend that does not run the `-b` phase is an error, so that a
/// breakpoint never silently prints nothing.
fn resolve_backend(explicit: Option<Backend>, b: Option<Phase>) -> Result<Backend, String> {
    let needed = match b {
        Some(Phase::CGH | Phase::CGC) => Some(Backend::C),
        Some(Phase::CGL | Phase::OBJ) => Some(Backend::Llvm),
        _ => None,
    };
    match (explicit, needed) {
        (Some(e), Some(n)) if e != n => Err(format!(
            "phase {} does not run with --backend {}",
            b.unwrap().name().to_uppercase(),
            e.to_possible_value().unwrap().get_name()
        )),
        (Some(backend), _) | (None, Some(backend)) => Ok(backend),
        (None, None) => Ok(Backend::default()),
    }
}

fn compile(options: &Options, backend: Backend) -> ExitCode {
    let file_name = options.infile.display().to_string();
    let src = match fs::read_to_string(&options.infile) {
        Ok(src) => src,
        Err(e) => {
            eprintln!("error: cannot read {file_name}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let stem = options.infile.file_stem().unwrap().to_string_lossy();
    let mut ctx = Ctx::new(format!("IMP{stem}"));
    ctx.debug_print = options.debug_print;
    ctx.checks = options.checks;
    ctx.file = file_name.clone();
    ctx.backend = backend;
    ctx.validate = options.validate;
    let mut d = Driver::new(ctx, options.b);

    match imp_lang::compile(&mut d, &src) {
        Ok(out) => {
            if let Some(dir) = &options.outdir {
                if let Err(e) = imp_lang::driver::write_output(&out, dir, &d.ctx.module_name) {
                    eprintln!("error: cannot write output to {}: {e}", dir.display());
                    return ExitCode::FAILURE;
                }
                println!("Output written to: {}", dir.display());
            }
            ExitCode::SUCCESS
        }
        Err(Stop::Breakpoint {
            text,
            validator_failed,
        }) => report_breakpoint(
            &text,
            validator_failed.as_deref(),
            &mut io::stdout(),
            &mut io::stderr(),
        ),
        Err(Stop::Errors(diags)) => {
            eprint!("{}", imp_lang::diag::render(&diags, &file_name, &src));
            ExitCode::FAILURE
        }
    }
}

/// Prints the breakpoint's `show` text to `out`. A validator failure is a compiler bug: it goes
/// to `err` and the exit status is 1 (Q64).
fn report_breakpoint(
    text: &str,
    validator_failed: Option<&str>,
    out: &mut impl Write,
    err: &mut impl Write,
) -> ExitCode {
    let _ = write!(out, "{text}");
    match validator_failed {
        Some(msg) => {
            let _ = writeln!(err, "error: {msg}");
            ExitCode::FAILURE
        }
        None => ExitCode::SUCCESS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validator_failure_at_breakpoint_exits_1_with_failure_on_stderr() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let msg = "validator failed after LOWER: AST validator: rule `use in scope` broken";
        let code = report_breakpoint("fn f@0() {}\n", Some(msg), &mut out, &mut err);
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(String::from_utf8(out).unwrap(), "fn f@0() {}\n");
        assert_eq!(String::from_utf8(err).unwrap(), format!("error: {msg}\n"));
    }

    #[test]
    fn break_on_a_backend_phase_selects_that_backend() {
        assert_eq!(resolve_backend(None, Some(Phase::CGL)), Ok(Backend::Llvm));
        assert_eq!(resolve_backend(None, Some(Phase::OBJ)), Ok(Backend::Llvm));
        assert_eq!(resolve_backend(None, Some(Phase::CGC)), Ok(Backend::C));
        assert_eq!(resolve_backend(None, Some(Phase::CGH)), Ok(Backend::C));
    }

    #[test]
    fn without_a_backend_phase_the_explicit_or_default_backend_runs() {
        assert_eq!(resolve_backend(None, None), Ok(Backend::default()));
        assert_eq!(
            resolve_backend(None, Some(Phase::TI)),
            Ok(Backend::default())
        );
        let llvm = Some(Backend::Llvm);
        assert_eq!(resolve_backend(llvm, Some(Phase::CGRS)), Ok(Backend::Llvm));
        assert_eq!(resolve_backend(llvm, Some(Phase::OBJ)), Ok(Backend::Llvm));
    }

    #[test]
    fn explicit_backend_that_skips_the_break_phase_is_an_error() {
        let err = resolve_backend(Some(Backend::C), Some(Phase::CGL)).unwrap_err();
        assert_eq!(err, "phase CGL does not run with --backend c");
        assert!(resolve_backend(Some(Backend::Llvm), Some(Phase::CGC)).is_err());
    }

    #[test]
    fn clean_breakpoint_exits_0() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = report_breakpoint("text", None, &mut out, &mut err);
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(String::from_utf8(out).unwrap(), "text");
        assert!(err.is_empty());
    }
}
