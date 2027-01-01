//! Measures the benchmarks of one source directory.

use std::io;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use crate::processes::run;

/// The time after which the run of one benchmark is stopped, so that a hanging one counts as failed
/// instead of using up the time of the job.
const TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The metrics: the name, and the Valgrind tool and its metric that Gungraun reports it as.
///
/// The peak memory use is not one of them. DHAT takes it at the peak of the whole program, which can
/// be in the `setup` of a benchmark, and is then 0.
const METRICS: &[(&str, &str, &str)] = &[
    ("instructions", "Callgrind", "Ir"),
    ("estimated cycles", "Callgrind", "EstimatedCycles"),
    ("allocations", "DHAT", "TotalBlocks"),
    ("allocated bytes", "DHAT", "TotalBytes"),
];

/// One measured value of a benchmark.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// `<package>/<function>/<size>`
    pub benchmark: String,
    pub metric: &'static str,
    /// `None` if the benchmark failed.
    pub value: Option<u64>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Measured {
    pub records: Vec<Record>,
    /// The packages that did not build or could not be listed, so that their benchmarks are unknown.
    pub failed_packages: Vec<String>,
}

struct Benchmark {
    name: String,
    package: String,
    /// The path by which Gungraun selects it.
    path: String,
}

/// The names of the example packages that have benchmarks. Fails if one is not a valid package name.
pub fn packages(side: &Path) -> io::Result<Vec<String>> {
    let examples = side.join("examples").read_dir().into_iter().flatten();
    let mut packages: Vec<_> = examples
        .flatten()
        .filter(|example| example.path().join("benches").is_dir())
        .map(|example| example.file_name().to_string_lossy().into_owned())
        .collect();
    packages.sort();
    // The names end up in Markdown, so nothing else is accepted.
    let is_name = |name: &str| {
        name.chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    };
    if let Some(name) = packages.iter().find(|name| !is_name(name)) {
        return Err(io::Error::other(format!(
            "not a valid package name in {}: {name:?}",
            side.join("examples").display()
        )));
    }
    Ok(packages)
}

/// Measures the benchmarks in the source directory `side`. Building and listing them is stopped after
/// `build_timeout` in total. Progress and the output of failures go to stderr.
///
/// Fails only if a package name is invalid, Cargo cannot be started or a signal stopped it.
pub fn measure(cargo: &str, side: &Path, build_timeout: Duration) -> io::Result<Measured> {
    let bench = |package: &str| {
        let mut command = Command::new(cargo);
        command
            .args(["bench", "--locked", "-p", package])
            .current_dir(side)
            .env("CARGO_TARGET_DIR", side.join("target"));
        command
    };

    let started = Instant::now();
    let mut benchmarks = Vec::new();
    let mut failed_packages = Vec::new();
    for package in packages(side)? {
        eprintln!("Building the benchmarks of {package} in {}", side.display());
        let mut build = bench(&package);
        build.arg("--no-run").stdout(io::stderr());
        let built = run(&mut build, build_timeout.saturating_sub(started.elapsed()))?;

        let listed = if succeeded(&built) {
            let mut list = bench(&package);
            list.args(["--", "--list", "--format", "terse"]);
            capture(&mut list);
            let listed = run(&mut list, build_timeout.saturating_sub(started.elapsed()))?;
            output_of(&listed).and_then(|output| read_list(&package, &output))
        } else {
            Err(failure(&built))
        };
        match listed {
            Ok(listed) => benchmarks.extend(listed),
            Err(error) => {
                eprintln!("{package}: {error}");
                failed_packages.push(package);
            }
        }
    }

    // A killed benchmark leaves its temporary files, which are then removed with `home`.
    let home = tempfile::tempdir()?;
    // Each benchmark runs on its own, as a panic ends the whole benchmark binary.
    let run_one = |benchmark: &Benchmark| {
        let mut command = bench(&benchmark.package);
        command
            .args(["--", "--output-format=json", "--tools=dhat"])
            // The estimated cycles need the cache simulation.
            .arg("--callgrind-args=--cache-sim=yes")
            // An allocation counts if the benchmark is on its call stack, which Valgrind cuts off
            // after 12 calls by default. This is the maximum.
            .arg("--dhat-args=--num-callers=500")
            .arg(format!("--home={}", home.path().display()))
            .arg(&benchmark.path)
            .env("TMPDIR", home.path());
        capture(&mut command);
        let finished = run(&mut command, TIMEOUT)?;
        let values = output_of(&finished).and_then(|output| read_values(&output));
        if let Err(error) = &values {
            eprintln!("{}: {error}", benchmark.name);
        }
        let values = values.ok();
        let record = |(i, (metric, _, _)): (usize, &(&'static str, _, _))| Record {
            benchmark: benchmark.name.clone(),
            metric,
            value: values.as_ref().map(|values| values[i]),
        };
        io::Result::Ok(METRICS.iter().enumerate().map(record).collect::<Vec<_>>())
    };

    // Other processes do not change the counts, so the benchmarks can run in parallel.
    let queue = Mutex::new(benchmarks.iter());
    let work = || {
        let mut records = Vec::new();
        loop {
            let Some(benchmark) = queue.lock().unwrap().next() else {
                return io::Result::Ok(records);
            };
            records.extend(run_one(benchmark)?);
        }
    };
    let records: Vec<_> = thread::scope(|scope| {
        let threads = thread::available_parallelism().map_or(1, |threads| threads.get());
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let records = workers.into_iter().map(|worker| worker.join().unwrap());
        records.collect::<io::Result<_>>()
    })?;
    let mut records = records.concat();
    records.sort_by(|a, b| a.benchmark.cmp(&b.benchmark));
    Ok(Measured {
        records,
        failed_packages,
    })
}

fn capture(command: &mut Command) {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
}

fn succeeded((output, _): &(Output, bool)) -> bool {
    output.status.success()
}

/// Why a command that did not succeed failed.
fn failure((output, expired): &(Output, bool)) -> String {
    if *expired {
        "stopped, as it took too long".to_string()
    } else {
        output.status.to_string()
    }
}

/// What a command wrote to stdout. If it failed, its output goes to stderr.
fn output_of(finished: &(Output, bool)) -> Result<String, String> {
    let stdout = String::from_utf8_lossy(&finished.0.stdout);
    if succeeded(finished) {
        return Ok(stdout.into_owned());
    }
    eprint!("{stdout}{}", String::from_utf8_lossy(&finished.0.stderr));
    Err(failure(finished))
}

/// The benchmarks in the output of `--list --format terse`, whose lines have the form
/// `<file>::<group>::<function>::<id>: benchmark`.
fn read_list(package: &str, output: &str) -> Result<Vec<Benchmark>, String> {
    // The names end up in Markdown, so nothing else is accepted.
    let is_name =
        |part: &&str| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '_');
    let mut benchmarks: Vec<Benchmark> = Vec::new();
    for line in output.lines() {
        let path = line.strip_suffix(": benchmark").unwrap_or_default();
        let parts: Vec<_> = path.split("::").collect();
        let [_, _, function, size] = parts[..] else {
            return Err(format!("cannot read the listed benchmark {line:?}"));
        };
        if !parts.iter().all(is_name) {
            return Err(format!("cannot read the listed benchmark {line:?}"));
        }
        let name = format!("{package}/{function}/{size}");
        if benchmarks.iter().any(|benchmark| benchmark.name == name) {
            return Err(format!("two benchmarks are named {name}"));
        }
        benchmarks.push(Benchmark {
            name,
            package: package.to_string(),
            path: path.to_string(),
        });
    }
    Ok(benchmarks)
}

/// The values of `METRICS`, in that order, in the output of one benchmark run with
/// `--output-format=json`.
fn read_values(output: &str) -> Result<Vec<u64>, String> {
    // A filter that matches nothing gives no line, and also succeeds.
    let lines: Vec<_> = output.lines().collect();
    let [line] = lines[..] else {
        return Err(format!("expected one line of results, got {}", lines.len()));
    };
    let result: serde_json::Value =
        serde_json::from_str(line).map_err(|error| format!("cannot read the result: {error}"))?;
    let read = |&(metric, tool, key): &(&str, &str, &str)| {
        let profiles = result["profiles"].as_array().into_iter().flatten();
        let profiles: Vec<_> = profiles.filter(|profile| profile["tool"] == tool).collect();
        let [profile] = profiles[..] else {
            return Err(format!("expected one {tool} profile in the result"));
        };
        profile["data"]["total"]["metrics"][key]["values"]["new"]
            .as_u64()
            .ok_or_else(|| format!("the result has no {metric}"))
    };
    METRICS.iter().map(read).collect()
}
