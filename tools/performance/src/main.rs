//! Compares the instructions, estimated cycles and allocations of the benchmarks of two source
//! directories, base and head, and writes the results as Markdown.
//!
//! Needs `valgrind`, and `gungraun-runner` in the version of head's `Cargo.lock`, found on the `PATH`
//! or in `GUNGRAUN_RUNNER`, which must not be a relative path. Exit status: 0 if head was measured,
//! also with a regression; 1 if head failed; 2 for wrong usage, a missing tool or another error. An
//! interrupt, SIGTERM or SIGHUP also stops everything that the program started.

mod compare;
mod measure;
mod processes;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use clap::Parser;

use crate::compare::{compare, failed_report, regression, report, table};
use crate::measure::{Measured, measure, packages};

/// The time that building and listing the benchmarks of base may take, for all packages together, so
/// that a compiler that hangs there leaves head its report.
const BUILD_TIMEOUT: Duration = Duration::from_secs(8 * 60);

/// Compares the metrics of the benchmarks of two source directories, and prints a table.
#[derive(Parser)]
struct Args {
    #[arg(value_parser = directory)]
    base: PathBuf,
    #[arg(value_parser = directory)]
    head: PathBuf,
    /// Directory for `report.md` and, if something regressed, `regression.md`
    #[arg(long)]
    out: Option<PathBuf>,
    /// The commit that the texts name
    #[arg(long)]
    commit: Option<String>,
}

fn directory(path: &str) -> Result<PathBuf, String> {
    match fs::canonicalize(path) {
        Ok(path) if path.is_dir() => Ok(path),
        Ok(_) => Err("not a directory".to_string()),
        Err(error) => Err(error.to_string()),
    }
}

fn main() -> ExitCode {
    let args = Args::parse();
    let result = processes::stop_on_signals().and_then(|()| performance(&args));
    match (result, processes::stopped_by()) {
        (Ok(status), _) => status,
        (Err(_), Some(signal)) => ExitCode::from(128 + signal as u8),
        (Err(error), None) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn performance(args: &Args) -> io::Result<ExitCode> {
    if let Some(out) = &args.out {
        fs::create_dir_all(out)?;
        // The file of an earlier run must not survive a run without a regression.
        if let Err(error) = fs::remove_file(out.join("regression.md"))
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error);
        }
    }

    let version = gungraun_version(&args.head);
    check_tools(version.as_deref())?;

    let commit = args.commit.as_deref();
    let head = measure("cargo", &args.head, Duration::MAX)?;
    let mut failed = head.failed_packages;
    let without_value = head.records.iter().filter(|record| record.value.is_none());
    failed.extend(without_value.map(|record| record.benchmark.clone()));
    // A failed benchmark has a record without a value for each metric.
    failed.dedup();

    let (status, text, regressed) = if !failed.is_empty() || head.records.is_empty() {
        let text = failed_report(&failed, commit);
        print!("{text}");
        (ExitCode::FAILURE, text, None)
    } else {
        let base = measure_base(&args.base, version)?;
        let no_base = base.as_ref().err().copied();
        let rows = compare(base.as_ref().ok(), &head.records);
        if let Some(reason) = no_base {
            println!("{reason}");
        }
        print!("{}", table(&rows));
        let text = report(&rows, commit, no_base);
        (ExitCode::SUCCESS, text, regression(&rows, commit))
    };

    if let Some(out) = &args.out {
        fs::write(out.join("report.md"), text)?;
        if let Some(regressed) = regressed {
            fs::write(out.join("regression.md"), regressed)?;
        }
    }
    Ok(status)
}

/// Measures base, or gives the sentence that says why there is nothing to compare with.
fn measure_base(
    base: &Path,
    head_version: Option<String>,
) -> io::Result<Result<Measured, &'static str>> {
    // Not a failure: all benchmarks of head are new.
    if packages(base)?.is_empty() {
        return Ok(Ok(Measured::default()));
    }
    // Only the runner for head is installed.
    if gungraun_version(base) != head_version {
        return Ok(Err(
            "No comparison: base and head use different versions of Gungraun.",
        ));
    }
    let measured = measure("cargo", base, BUILD_TIMEOUT)?;
    if measured.records.iter().all(|record| record.value.is_none()) {
        return Ok(Err(
            "No comparison: no benchmark of base could be built and run.",
        ));
    }
    Ok(Ok(measured))
}

/// The version of Gungraun in the `Cargo.lock` of `side`, if it has one.
fn gungraun_version(side: &Path) -> Option<String> {
    let lock = fs::read_to_string(side.join("Cargo.lock")).ok()?;
    let lock: toml::Table = lock.parse().ok()?;
    let packages = lock.get("package")?.as_array()?;
    let gungraun = packages
        .iter()
        .find(|package| package.get("name").and_then(|name| name.as_str()) == Some("gungraun"))?;
    Some(gungraun.get("version")?.as_str()?.to_string())
}

/// Fails if the benchmarks cannot run on this machine. `version` is that of Gungraun in head.
fn check_tools(version: Option<&str>) -> io::Result<()> {
    let fail = |reason: String| Err(io::Error::other(reason));
    if version_of(Path::new("valgrind"))?.is_none() {
        return fail("valgrind was not found".to_string());
    }
    let Some(version) = version else {
        return Ok(());
    };
    let runner = std::env::var_os("GUNGRAUN_RUNNER").unwrap_or("gungraun-runner".into());
    let runner = Path::new(&runner);
    let shown = runner.display();
    // Cargo runs in the directory of each side, where a relative path names another file.
    if runner.is_relative() && runner.components().count() > 1 {
        return fail(format!(
            "GUNGRAUN_RUNNER must not be a relative path: {shown}"
        ));
    }
    let needed = format!("gungraun-runner {version}");
    match version_of(runner)? {
        Some(found) if found == needed => Ok(()),
        Some(found) => fail(format!("{needed} is needed, but {shown} is: {found}")),
        None => fail(format!(
            "{needed} was not found, on the PATH or in GUNGRAUN_RUNNER"
        )),
    }
}

/// What `tool --version` prints, or `None` if it cannot be started.
fn version_of(tool: &Path) -> io::Result<Option<String>> {
    let mut command = Command::new(tool);
    command.arg("--version").stdout(Stdio::piped());
    match processes::run(&mut command, Duration::MAX) {
        Ok((output, _)) => Ok(Some(
            String::from_utf8_lossy(&output.stdout).trim().to_string(),
        )),
        Err(error) if processes::stopped_by().is_some() => Err(error),
        Err(_) => Ok(None),
    }
}
