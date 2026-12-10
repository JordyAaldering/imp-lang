use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use clap::Parser;
use imp_lang::driver::{Ctx, Driver, Stop};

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

    /// Use the new pipeline (temporary, until it replaces the old one).
    #[arg(long("next"))]
    pub next: bool,

    /// Keep `debug_print` statements in the generated code (new pipeline only).
    #[arg(long("debug-print"))]
    pub debug_print: bool,

    /// Validate the program after every phase, also in a release build (new pipeline only).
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

    if options.next {
        return compile_next(&options);
    }

    let cpath = imp_lang::compile(options.b, &options.infile, options.outdir.as_ref());
    if let Some(cpath) = cpath {
        println!("Output written to: {}", cpath.display());
    }
    ExitCode::SUCCESS
}

fn compile_next(options: &Options) -> ExitCode {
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
    ctx.validate = options.validate;
    let mut d = Driver::new(ctx, options.b);

    match imp_lang::compile_next(&mut d, &src) {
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
        Err(Stop::Breakpoint { text, validator_failed }) => {
            report_breakpoint(&text, validator_failed.as_deref(), &mut io::stdout(), &mut io::stderr())
        }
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
        let msg = "validator failed after LOWER: IR validator: rule `use in scope` broken";
        let code = report_breakpoint("fn f@0() {}\n", Some(msg), &mut out, &mut err);
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(String::from_utf8(out).unwrap(), "fn f@0() {}\n");
        assert_eq!(String::from_utf8(err).unwrap(), format!("error: {msg}\n"));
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
