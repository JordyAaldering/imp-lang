use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use clap::Parser;
use imp_lang::Selection;
use imp_lang::driver::{Ctx, Driver, Stop};

#[derive(Parser)]
pub struct Options {
    /// Stop after the given pass (`typecheck::type_infer`), or after the last pass of the given
    /// phase (`typecheck`).
    #[arg(short('b'), long("break"))]
    pub b: Option<Selection>,

    /// Print debug information for the given pass, or for every pass of the given phase.
    #[arg(short('d'), long("debug"), value_delimiter(','))]
    pub d: Vec<Selection>,

    #[arg(short('o'), long("out"))]
    pub outdir: Option<PathBuf>,

    /// Keep `debug_print` statements in the generated code.
    #[arg(long("debug-print"))]
    pub debug_print: bool,

    /// Turn on the debug checks in the generated code (bounds, cell shapes, reshape counts).
    #[arg(long("checks"))]
    pub checks: bool,

    /// Count arrays in `imp::stats`; the host needs `debug_assertions`.
    #[arg(long("stats"))]
    pub stats: bool,

    /// Validate the program after every phase, also in a release build.
    #[arg(long("validate"))]
    pub validate: bool,

    pub infile: PathBuf,
}

fn init_logger(d: &[Selection]) {
    let mut builder = env_logger::Builder::from_env(env_logger::Env::default());

    for pass in d.iter().flat_map(Selection::passes) {
        builder.filter_module(&pass.log_target(), log::LevelFilter::Trace);
    }

    builder.init();
}

fn main() -> ExitCode {
    let options = Options::parse();
    init_logger(&options.d);
    compile(&options)
}

fn compile(options: &Options) -> ExitCode {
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
    ctx.stats = options.stats;
    ctx.file = file_name.clone();
    ctx.validate = options.validate;
    let mut d = Driver::new(ctx, options.b.as_ref().map(Selection::last));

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
/// to `err` and the exit status is 1.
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
