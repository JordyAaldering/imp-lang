//! Compares the records of two source directories, and writes the texts about them in Markdown.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::measure::{Measured, Record};

/// The increase in percent above which a metric counts as a regression.
const LIMITS: &[(&str, u64)] = &[
    ("instructions", 1),
    ("estimated cycles", 1),
    ("allocations", 1),
    ("allocated bytes", 1),
];

/// The first line of a report, by which the comment of an earlier run is found.
const MARKER: &str = "<!-- imp-performance -->";

/// The status of a row, as the table shows it. Other rows have an empty one.
const REGRESSION: &str = "regression";
const NEW: &str = "new";
const REMOVED: &str = "removed";
const BASE_FAILED: &str = "base failed";

/// One line of the table. A count is `None` if that side has none.
#[derive(Clone, Debug)]
pub struct Row {
    benchmark: String,
    metric: &'static str,
    base: Option<u64>,
    head: Option<u64>,
    status: &'static str,
}

impl Row {
    /// The change in percent, or `None` without two counts or with a base of 0.
    fn change(&self) -> Option<f64> {
        let (base, head) = (self.base?, self.head?);
        (base != 0).then(|| (i128::from(head) - i128::from(base)) as f64 * 100.0 / base as f64)
    }

    /// Regressions come first, then other rows with two counts, then the rest.
    fn group(&self) -> u8 {
        match (self.base, self.head, self.status) {
            (None, _, _) | (_, None, _) => 2,
            (_, _, REGRESSION) => 0,
            _ => 1,
        }
    }
}

/// The sorted rows for the records of both sides. `base` is `None` if there is nothing to compare
/// with. Every record of `head` must have a value.
pub fn compare(base: Option<&Measured>, head: &[Record]) -> Vec<Row> {
    let by_name = |records: &[Record]| -> BTreeMap<_, _> {
        let entry = |r: &Record| ((r.benchmark.clone(), r.metric), r.value);
        records.iter().map(entry).collect()
    };
    let old = by_name(base.map_or(&[], |base| &base.records));
    let new = by_name(head);
    let removed = old.keys().filter(|key| !new.contains_key(key));
    let mut rows: Vec<_> = new
        .keys()
        .chain(removed)
        .map(|key| {
            let (benchmark, metric) = key.clone();
            let before = old.get(key).copied().flatten();
            let after = new.get(key).copied().flatten();
            let status = match (base, before, after) {
                (None, _, _) => "",
                (Some(_), _, None) => REMOVED,
                (Some(base), None, Some(_)) => {
                    let package = benchmark.split('/').next().unwrap();
                    let failed = base.failed_packages.iter().any(|failed| failed == package);
                    if failed || old.contains_key(key) {
                        BASE_FAILED
                    } else {
                        NEW
                    }
                }
                (Some(_), Some(before), Some(after)) if is_regression(metric, before, after) => {
                    REGRESSION
                }
                _ => "",
            };
            Row {
                benchmark,
                metric,
                base: before,
                head: after,
                status,
            }
        })
        .collect();
    // From the largest increase to the largest decrease, with a change that is not a number first.
    // The rows with at most one count all have no change, so they are sorted by name.
    let rank = |row: &Row| row.change().unwrap_or(f64::INFINITY);
    rows.sort_by(|a, b| {
        (a.group().cmp(&b.group()))
            .then(rank(b).total_cmp(&rank(a)))
            .then_with(|| (&a.benchmark, a.metric).cmp(&(&b.benchmark, b.metric)))
    });
    rows
}

/// In integers, so that the limit is exact. This also holds for a base of 0.
fn is_regression(metric: &str, base: u64, head: u64) -> bool {
    let (_, limit) = LIMITS.iter().find(|(name, _)| *name == metric).unwrap();
    (i128::from(head) - i128::from(base)) * 100 > i128::from(*limit) * i128::from(base)
}

/// The rows as a Markdown table.
pub fn table(rows: &[Row]) -> String {
    let mut table = "| Benchmark | Metric | Base | Head | Change | |\n\
                     |---|---|---:|---:|---:|---|\n"
        .to_string();
    for row in rows {
        let change = match row.change().map(|change| format!("{change:+.2}%")) {
            // A decrease that rounds to zero.
            Some(change) if change == "-0.00%" => "+0.00%".to_string(),
            Some(change) => change,
            None if row.base.is_some() && row.head.is_some() => "n/a".to_string(),
            None => String::new(),
        };
        let benchmark = format!("`{}`", row.benchmark);
        let [base, head] = [row.base, row.head].map(|count| count.map_or(String::new(), thousands));
        for cell in [&benchmark, row.metric, &base, &head, &change, row.status] {
            let space = if cell.is_empty() { "" } else { " " };
            write!(table, "|{space}{cell} ").unwrap();
        }
        table.push_str("|\n");
    }
    table
}

/// `1234567` as `1,234,567`.
fn thousands(count: u64) -> String {
    let digits = count.to_string();
    let groups: Vec<_> = digits.as_bytes().rchunks(3).rev().collect();
    String::from_utf8(groups.join(&b',')).unwrap()
}

/// The sentence that says from what increase a metric counts as a regression.
fn limit_sentence() -> String {
    let limits = LIMITS
        .iter()
        .map(|(name, limit)| format!("{limit}% in {name}"));
    let limits = limits.collect::<Vec<_>>().join(", ");
    format!("A regression is an increase of more than {limits}.\n")
}

fn commit_sentence(commit: Option<&str>) -> String {
    commit.map_or(String::new(), |commit| {
        format!("Measured for commit {commit}.\n\n")
    })
}

/// The text of `report.md`. `no_base` is a sentence that says why there is nothing to compare with.
pub fn report(rows: &[Row], commit: Option<&str>, no_base: Option<&str>) -> String {
    let commit = commit_sentence(commit);
    let no_base = no_base.map_or(String::new(), |reason| format!("{reason}\n\n"));
    let (limit, table) = (limit_sentence(), table(rows));
    format!("{MARKER}\n## Performance\n\n{commit}{no_base}{limit}\n{table}")
}

/// The text of `report.md` if head failed, with the benchmarks and packages that did.
pub fn failed_report(failed: &[String], commit: Option<&str>) -> String {
    let commit = commit_sentence(commit);
    let failed = if failed.is_empty() {
        "Head has no benchmarks.\n".to_string()
    } else {
        failed.iter().map(|name| format!("- `{name}`\n")).collect()
    };
    format!(
        "{MARKER}\n## Performance\n\n{commit}Measuring head failed. See the log of the job.\n\n{failed}"
    )
}

/// The text of `regression.md`, or `None` if nothing regressed.
/// Every run with a regression gives a new review comment, which has to be resolved again. If that is a
/// nuisance: give one only if a benchmark regressed that was not reported before, or if its increase is
/// more than 1 percentage point above the one last reported. This needs the earlier comments as input.
pub fn regression(rows: &[Row], commit: Option<&str>) -> Option<String> {
    let regressed = rows.iter().filter(|row| row.status == REGRESSION);
    let regressed: Vec<_> = regressed.cloned().collect();
    if regressed.is_empty() {
        return None;
    }
    let commit = commit_sentence(commit);
    let (limit, table) = (limit_sentence(), table(&regressed));
    Some(format!(
        "## Performance regression\n\n{commit}{limit}\n{table}\n\
         Resolve this thread to acknowledge the regression.\n"
    ))
}
