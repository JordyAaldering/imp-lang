# performance-regression

**Stage:** done
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

On a pull request, count the instructions that the examples execute with and without the change, and
report the difference. A regression must be acknowledged, but never prevents a merge: it may be a
trade-off, or the old program may have been fast because it was wrong. It is a tooling feature: no
new syntax and no change to the compiler. It starts with `matmul` and `stencil`, and with one
metric, and is designed so that others can be added.

## Questions

- Q1 [answered] Which metric? (asked in: design) → Not runtime, which is noisy on shared runners, but a consistent metric: the instruction count.
- Q2 [answered] Gungraun as the only benchmark tool, without Criterion and without runtime? (asked in: design) → Gungraun only.
- Q3 [answered] Which examples first? (asked in: design) → `matmul` and `stencil`.
- Q4 [answered] How is the result reported? (asked in: design) → A normal comment if nothing regressed, and a review comment that must be resolved if something did. "Require conversation resolution before merging" is turned on for the repository.
- Q5 [answered] From what increase is it a regression? (asked in: design) → More than 1% in any benchmark. Proposed with "unless you object"; no objection.
- Q6 [answered] Which sources does each side run, if a pull request changes an example or its benchmark? (asked in: design) → Each side its own.
- Q7 [answered] When does a later push to the same pull request open another review thread? (asked in: design) → On every push, but leave a comment that this can be improved if needed, by opening one only if a regression is new or worse.
- Q8 [answered] Measure base and head in one pipeline, or store the counts of `main` after every merge and measure only head? (asked in: design) → A single pipeline. Storing counts for a history is a possible later addition.
- Q9 [answered] Must the performance jobs have passed before a merge (required status checks)? (asked in: design review) → Required.
- Q10 [answered] If one benchmark of base fails, are the others still compared? (asked in: design review) → Compare the others.
- Q11 [answered] Do the jobs also run for pull requests that change only documentation? (asked in: design review) → Only if `examples`, `imp`, `imp_lang` or `stdlib` changed, as in `book.yml`; a manual list is fine. Later simplified to: only if a `.rs`, `.toml` or `.imp` file changed. (Checked by a job, not by `paths:`, because of Q9. `.lock` and the workflow file itself were added.)
- Q12 [answered] May the script be Python, with only its standard library? The other scripts are bash. (asked in: refine) → Python is fine.
- Q13 [answered] May Claude write the job that posts the comments, given the no-upload rule in the user's `CLAUDE.md`? (asked in: refine) → Yes: the user added an exception for workflow files with steps that post to the pull request they run for.
- Q14 [answered] What happens if a benchmark of base hangs? (asked in: implement) → A timeout on each benchmark run in `measure`, so that it becomes `base failed`.
- Q15 [answered] Must changing the target branch of a pull request measure again? (asked in: implement) → No, it is a limitation: it is rare, and the next push measures again.
- Q16 [answered] What happens to the comment if a later push takes all matching changes out of the pull request? (asked in: implement) → It keeps the old table. This is a limitation: it is rare, and the comment names its commit.
- Q17 [answered] What happens if building or listing the benchmarks of base hangs? (asked in: implement) → A timeout there too, with its own longer limit, so that they become `base failed`.
- Q18 [answered] Can the script be in Rust instead of Python? (asked in: implement) → Yes, in `tools/performance/`, if that is not much more code or complexity. Replaces Q12.

## Design

### Terms

- **Benchmark:** one call of one IMP function from a host, with fixed arguments.
- **Base:** the target branch of the pull request, normally `main`, without the pull request.
  **Head:** the same branch with the pull request merged into it.
- **Metric:** a number measured for a benchmark: `instructions`, `estimated cycles`, `allocations` or
  `allocated bytes`. At first only `instructions`; see "Other metrics".
- **Regression:** an increase of a metric from base to head above the limit of that metric.

### What is compared

GitHub checks out a pull request as a merge commit. Head is that commit and base is its first
parent, so the difference is exactly the pull request: commits that reached `main` in the meantime
are on both sides. The default checkout has no parents, so the job must fetch the first one too.

Both sides are always measured, in one CI job. The counts do not depend on the speed of the machine,
but they do depend on its software: in `transpose_matmul` (30x30), 53% of the instructions are
`malloc` and `free` in glibc. Nothing is stored between runs.

The count is exact, so each side runs once. Tried with Callgrind 3.28.1 on the release build of
`matmul` (30x30): three runs of the whole program gave 103,134,026 each, and three runs that counted
only `transpose_matmul` gave 101,861,380 each.

Each side runs its own sources: its own compiler, `imp`, examples and benchmarks. So both sides
build, also when the examples use syntax that is new in the pull request, and an example that became
slower is seen too. If one pull request changes both the compiler and an example, the report shows
their combined effect.

### Benchmarks

A benchmark belongs to its example, in `examples/<example>/benches/`. It calls the IMP function
directly, because the `main` of most examples opens a window or writes a GIF. The examples are
binary crates, so a benchmark cannot import from `main.rs`: it includes the generated wrapper from
`OUT_DIR` itself and makes its own arguments.

- **Counted:** the call, with everything IMP does in it, including freeing its arguments.
- **Not counted:** making the arguments and dropping the result.
- **Arguments** are made in the benchmark, never read from a file that is not in git (`*.postcard`
  is ignored) and never random. The benchmark holds the only reference to each of them: a clone
  shares its data, so keeping one would prevent updates in place.
- **Build:** the optimised `bench` profile, so `debug_assertions` and with it IMP's debug checks and
  counters are off, as for release users. Gungraun needs debug symbols, so the workspace gets a
  `[profile.bench]` with `debug = true` and without stripping.
- **Name:** `<example>/<function>/<size>`. Changing the size changes the name. The size is a Rust
  identifier, because Gungraun uses it as one, so it cannot start with a digit.

| Benchmark | Arguments |
|---|---|
| `matmul/naive_matmul/u30_v30_w30` | `f64[30,30]` twice, element `k` in row-major order is `k` |
| `matmul/transpose_matmul/u30_v30_w30` | the same |
| `stencil/stencil/arr64x64_w3x3` | `f64[64,64]`, element `k` in row-major order is `k`; a `f64[3,3]` kernel, all `1/9` |
| `stencil/wrapping_stencil/arr64x64_w3x3` | the same |

### The report

One table for all benchmarks, in this order: regressions, other benchmarks with a count on both
sides, and the rest. Within the first two, from the largest increase to the largest decrease, with
`n/a` first; within the last, by name. Counts that changed by less than 0.1% are left out, and a
sentence below the table says how many; if that is all of them, there is no table. This is above the
differences that building in another directory gives. Example, with invented numbers:

| Benchmark | Metric | Base | Head | Change |
|---|---|---:|---:|---:|
| `matmul/naive_matmul/u30_v30_w30` | instructions | 100,000,000 | 103,000,000 | +3.00% |
| `stencil/stencil/arr64x64_w3x3` | instructions | 50,000,000 | 50,200,000 | +0.40% |
| `matmul/transpose_matmul/u30_v30_w30` | instructions | 100,000,000 | 80,000,000 | -20.00% |
| `stencil/wrapping_stencil/arr64x64_w3x3` | instructions | | 60,000,000 | |

| Situation | Result |
|---|---|
| Increase of exactly 1% | no regression: the limit is "more than", tested on the exact counts. So 1.004% is a regression, although it is shown as +1.00% |
| Benchmark only in head, or only in base | the count of the other side is empty; never a regression |
| Base count is 0 | change shown as `n/a`; a regression if head is not 0 |
| One benchmark of base does not build, crashes, hangs, or gives a result that cannot be read | the count of base is shown as `failed`, so that it does not look new, and it is not a regression; the others are compared; the job succeeds |
| Nothing of base can be built or read | report without a base, saying why; the job succeeds |
| Base and head use different versions of Gungraun | report without a base, saying why: only the runner for head is installed |
| Head does not build, a benchmark of it crashes or hangs, or its results cannot be read | the job fails: this is an error, not a regression. The normal comment then says so, instead of showing an old table |
| Regression | the job succeeds |

A hang is stopped. The run of one benchmark may take 5 minutes, and building and listing the
benchmarks of base may take 8 minutes for all packages together. This leaves head its report within
the 20 minutes of the step. Packages of base that are not built and listed in that time are
`failed`, also those that come after the one that hung.

These limits assume that head takes under 7 minutes, that no more benchmarks of base hang than there
are CPUs, and that a normal build of base takes under 8 minutes. They are checked against the first CI
run that has a base, and then adjusted.

The first pull request, which adds the benchmarks, has no base: all its benchmarks are new.

### Where it is reported

- **Job summary:** always the table.
- **Normal comment:** one per pull request with the table, updated on every push, also if
  something regressed. It names the commit it is about, and the limit.
- **Review comment:** only for a regression. It states the limit and lists the regressions. It must belong to a file, so
  it is a file-level comment on the first changed file. Resolving it is the acknowledgement. Every
  push that still has a regression opens a new one, so the same regression may have to be resolved
  again. Earlier threads are left as they are.
- **Pull requests from forks** have a read-only token and get only the job summary.

Measuring and posting are separate jobs. The first runs code of the pull request and can only read.
The second has `pull-requests: write`, and neither checks out nor runs that code: it treats the
finished report as text.

The measuring job hands over two files:

- `report.md`: the normal comment. Its first line is `<!-- imp-performance -->`, by which the
  posting step finds the comment to update. Present even if the job fails.
- `regression.md`: the review comment. Present only if something regressed.

The review comment must be posted on the head commit of the pull request's own branch, not on the
merge commit that was measured.

### When it runs

On every pull request that changes one of these files, anywhere in the repository:

- `*.rs`, `*.imp`, `*.toml`
- `*.lock`, as `Cargo.lock` alone can change a dependency
- the workflow file, so that a change to it is tried out

This also matches files that cannot change a count, such as `docs/book.toml` and the golden cases.
That costs an unnecessary run, nothing else. A benchmark that reads a file of another type needs
that type in the list.

A first job checks the changed files of the whole pull request (base to head), and the other two
jobs are skipped if none match. `book.yml` does this with `paths:` on the workflow, but
a required check of a workflow that is filtered out stays pending, so a pull request that changes
only documentation could never be merged. A skipped job counts as passed.

All three jobs are required checks, turned on by the user in the settings of the repository:

- The first, because if it fails, the others are skipped and would count as passed.
- Measuring, so that a pull request cannot be merged before it is measured. A regression passes; a
  benchmark of head that does not build or crashes blocks the merge.
- Posting, because without the review comment there is nothing to resolve. It also runs if measuring
  failed. For a pull request from a fork it is skipped.

### Use by developers

`cargo bench -p matmul` runs the benchmarks of one example and compares them with the previous run.
It needs `valgrind` and `gungraun-runner`, in the same version as the library. Building and testing
IMP needs neither. A tool compares two source directories and prints the same table as CI, so the
CI job is little more than a call of that tool.

### Fewer review threads later

If resolving the same regression after every push is a nuisance: open a thread only if a benchmark
regresses that was not reported before, or its increase is more than 1 percentage point above the
one last reported. The comparison then needs the earlier threads as input. A comment at the place
where the text of the review comment is made must mention this option.

### Other metrics

Measuring and comparing are separate. Measuring gives records of benchmark, metric and value; the
comparison knows only these and a limit per metric. A new metric is a new source of records and a
limit.

Added after the first version, each with a limit of 1%. The tool turns them on with options of
Gungraun, not in the benchmarks, so that a base from before this change also has them:

| Metric | Source |
|---|---|
| `estimated cycles` | Callgrind's cache simulation: L1 hits + 5 * last-level hits + 35 * memory accesses. The cache sizes are fixed by Gungraun |
| `allocations`, `allocated bytes` | DHAT; works without `imp::stats`, which needs `debug_assertions` |

Left out: cache misses, as many benchmarks have only a few, so that one more is a large percentage,
and the estimated cycles include them; and the peak memory use, as DHAT takes it at the peak of the
whole program, and gives 0 for a benchmark if that is in its `setup`.

Possible later:

| Metric | Possible source |
|---|---|
| LLVM instructions, AST nodes | the compiler's output for the `.imp` file, without running it |
| Runtime | another tool; needs repeated, alternating runs and a limit above the noise |

### History later

A separate job on `main` could store the counts after every merge, for a graph over time. It would
show small increases that add up, which a comparison with the current `main` does not. Pull requests
would still measure both sides; a new toolchain is then a step in the graph, not a false regression.

### Limitations

- The counts do not show most effects of memory bandwidth and instruction latency, and those of caches
  only in a simple model. Lower counts can be slower.
- Only functions and sizes with a benchmark are seen.
- Small increases below the limit, one pull request after another, are never reported.
- Both sides use the same installed Rust and LLVM. A pull request that moves to another major version
  of LLVM cannot build its base, so it gets a report without one.
- A change in Rust code of `imp`, or a new version of a dependency, counts like one in the compiler.
- Changing the target branch of a pull request does not measure again until the next push.
- If a later push takes all matching changes out of a pull request, the normal comment keeps the old
  table. It names the commit that it is about.

### Rejected

- **The pull request's examples on both sides:** isolates the effect of the compiler, but fails
  whenever they use something that the compiler of `main` does not have yet.
- **One review thread per pull request, edited in place:** a regression that gets worse after it was
  resolved is easily missed.
- **Runtime with Criterion:** too noisy on shared runners to find small regressions, and it would
  need alternating runs of both sides, which Criterion does not do.
- **Criterion with an instruction counter:** needs hardware counters, which reportedly do not work on
  GitHub's hosted runners. Repeated sampling adds nothing to an exact count.
- **A second pipeline that stores the counts of `main` after every merge**, so that a pull request
  measures only itself: the runner image, Rust and LLVM can change between the two runs without a
  commit, which looks like a regression or hides one. The counts of exactly the base commit may also
  be missing, because that run failed or has not finished. Measuring again in those cases needs the
  single pipeline anyway, and the saving is one build and one run of the benchmarks.
- **Gungraun's own limits (`--callgrind-limits`)** for the decision: they make the run fail, and know
  nothing of new or removed benchmarks or of metrics from another source.
- **A check that turns red but is not required:** visible and needs no write permission, but nobody
  has to acknowledge it. The fallback if review comments turn out to be a nuisance.
- **Annotations, labels and neutral checks:** easy to overlook.

## Plan

No compiler phase, AST node or header changes. Every step keeps `scripts/test.sh` and
`scripts/test-stdlib.sh` passing. The benchmarks and the way they are run were tried in a prototype
with Gungraun 0.20.2 and Valgrind 3.28.1; what is stated as a fact below was observed there.

### Decisions

- **Gungraun 0.20.2**, a dev-dependency of each example with benchmarks. `gungraun-runner` must have
  exactly the version in `Cargo.lock`.
- **The counts can be compared across directories.** The same sources built in two directories with
  paths of different length gave the same four counts, so an unchanged program shows +0.00%. With all
  examples and metrics, allocations are still equal, but `estimated cycles` differs by up to 0.07%, and
  `instructions` of `perlin` by up to 0.04%. Both are far below the limit.
- **The result is not in the count:** returning it or passing it to `mem::forget` differs by at most
  2 instructions. So a benchmark returns it, and needs no teardown.
- **Benchmark source:** the generated wrapper is included in a module `module` with
  `#[allow(dead_code)]`, as a benchmark function has the name of the IMP function it calls, and most
  of the wrapper is unused. The group is called `benches`. A benchmark unwraps the `Result` of the call,
  so that a failed call panics instead of giving a low count.
- **`bench = false` on the binary** of an example with benchmarks. Otherwise `cargo bench` also
  builds `main.rs` with libtest, which rejects Gungraun's options.
- **Each benchmark is run on its own.** A panic ends the whole Gungraun binary, so the benchmarks
  after it would have no count. The tool lists them with `--list --format terse` and runs each with
  its full path as the filter. Gungraun does not promise a stable `--list` format, but the version is
  pinned, and a line that cannot be parsed is an error. They run in parallel, one per CPU, since
  other processes do not change the count. A run that takes longer than `TIMEOUT`, 5 minutes, has
  its process group killed and counts as failed. An interrupt, SIGTERM or SIGHUP also kills the
  process groups of everything that is running, and ends the tool. A signal that is ignored, as
  SIGHUP under `nohup`, stays ignored. `TMPDIR` of a run is its `--home`, so that what a killed run
  leaves is removed with it.
- **Each package is built on its own,** as `cargo bench` has no `--keep-going`. If one of base does
  not build, all its benchmarks in head are `failed` in base, as their names in base are unknown.
  Building and listing all packages of base share `BUILD_TIMEOUT`, 8 minutes.
- **The value** of `instructions` is `profiles[] | select(.tool == "Callgrind")`,
  `.data.total.metrics.Ir.values.new`, and likewise for the other metrics (`METRICS` in `measure.rs`), in
  the output of `--output-format=json`. `values.old` is a previous run and is never read; the tool
  also uses a new temporary `--home`. Exit status 0 with no or several lines of output is a failure:
  a filter that matches nothing also exits with 0.
- **Names:** the path `<file>::<group>::<function>::<id>` in package `<p>` becomes
  `<p>/<function>/<id>`. Two benchmarks with the same name are an error.
- **One tool, the crate `tools/performance/`** (see Q18), a member of the workspace. Measuring and
  comparing are separate modules that share only the records.
- **The head's tool measures both sides.** It takes two directories, so base needs no tool.
  The two sides build one after the other, each in its own `target/`.
- **CI makes base with `git archive HEAD^1`** into an empty directory, after a checkout with
  `fetch-depth: 2`.
- **CI builds the runner** with `cargo install --locked gungraun-runner` in the version of
  `Cargo.lock`. This took 33 s on 16 cores. A cache or a prebuilt binary can come later.
- **Reports hold no compiler or benchmark output,** only names and fixed sentences. Output goes to the
  job log, so that text from a pull request is not posted by a job that can write.

### The tool

`cargo run -p performance -- <base> <head> [--out <dir>] [--commit <sha>]`

Prints the table. With `--out` it also writes `report.md` and, if something regressed,
`regression.md`; it removes an old `regression.md` first. `--commit` is the commit that the texts name.
Exit status: 0 if head was measured, also with a regression; 1 if head failed; 2 for wrong usage,
if `valgrind` or the right runner is missing, or on another error. It finds the runner as Gungraun does, in `GUNGRAUN_RUNNER` or on the
`PATH`, and rejects a relative path, as Cargo runs in the directory of each side. Head is measured before
base, and base is not built if head failed. A directory in `examples/` with benchmarks whose name is not a
valid package name is an error (status 2), as the names end up in Markdown.

| Part | Content |
|---|---|
| `measure.rs` | `Record`: benchmark, metric, value (`None` if it failed). `measure` gives the records of a directory, and the packages that did not build or could not be listed. Packages are the `examples/*/` with a `benches/` directory; each is built, listed and run as above |
| `compare.rs` | `LIMITS`, in percent, by metric. `compare` gives the rows, sorted, and uses only records, failed packages and `LIMITS`. `table`, `report`, `failed_report` and `regression` give the texts |
| `processes.rs` | `run` starts a command in its own process group, with a time limit. `stop_on_signals` starts the thread that kills these groups on a signal, after which every `run` fails |
| `main.rs` | the arguments, the checks for `valgrind` and the runner, and when base has no usable result |

- **Regression:** `(head - base) * 100 > limit * base`, in integers. This also gives the right answer for
  a base of 0. The percentage is rounded only for display.
- **Status:** not a column. Regressions come first, and a count of base that failed is shown as
  `failed`.
- **Calling Cargo:** building, listing and running all go through `cargo bench --locked -p <package>`, with
  the side as working directory and the same environment, in which `CARGO_TARGET_DIR` is set to
  `<side>/target`. `GUNGRAUN_RUNNER`, if set, is passed on to all of them, as Gungraun reads it while
  compiling. Each side has its own temporary `--home`.
- **Base without a usable result** is decided in this order:
  1. No `examples/*/benches/` in base: not a failure, everything is `new`.
  2. The Gungraun versions in the two `Cargo.lock` files differ: report without a base, and base is not built.
  3. No package of base could be built and listed, or no benchmark of it gave a value: report without a
     base.

  In a report without a base, `Base`, `Change` and the status are empty, and a sentence above the table
  gives the reason.
- **Display:** a change that rounds to zero is `+0.00%`, also if it is a decrease. Without
  `--commit`, the texts leave out the sentence about the commit.
- **Head failed:** the other benchmarks still run, so that the log shows every failure. `report.md` has
  the marker, the commit, and the names of the benchmarks and packages that failed, without a table.
  There is no `regression.md`. A head without any benchmark is also a failure.
- `report.md` starts with the line `<!-- imp-performance -->`. `regression.md` has the rows that regressed,
  and says that resolving the thread acknowledges them. A comment at `regression()` describes the
  option under "Fewer review threads later".

### The workflow

`.github/workflows/performance.yml`, on `pull_request`, with `contents: read` and a concurrency group
per pull request that cancels older runs, as in `build.yml`.

| Job | What it does |
|---|---|
| `changes` | Checkout with `fetch-depth: 2`. `git diff --name-only HEAD^1 HEAD` with the list in the Design as pathspecs. Sets the output `run` to `true` if that names a file |
| `measure` | `needs: changes`, if `run` is `true`. See below |
| `post` | `needs: measure`, with `pull-requests: write` as its only permission. Posts the two files. See below |

Steps of `measure`:

1. Write a `report.md` with the marker, the commit and "measuring failed", so that there is one if a
   later step fails or times out. The tool overwrites it. It is in a directory below `$RUNNER_TEMP`,
   as the checkout empties the workspace; base is extracted there too.
2. Checkout, Rust, LLVM and Valgrind, as in `build.yml`; then the runner, in the version
   that `cargo pkgid` reads from `Cargo.lock`.
3. Extract base, and run the tool with `--commit ${{ github.event.pull_request.head.sha }}`. The time
   limit, 20 minutes, is on this step.
4. With `if: always()`: append `report.md` to the job summary, and upload `report.md` and
   `regression.md` as the artifact `performance`. This artifact stays within the workflow run, as the
   logs in `build.yml` do.

The job `post` runs if `!cancelled()`, `needs.measure.result != 'skipped'`, and
`github.event.pull_request.head.repo.full_name == github.repository`: also after a failed `measure`, but
not for a fork. It has no checkout. Its steps:

1. Download the artifact `performance`. If there is none, the job fails, which blocks the merge.
2. Normal comment: list the comments of the pull request, all pages, and take the first by
   `github-actions[bot]` whose body starts with the marker. Update it with `report.md`, or create one
   if there is none. The author is checked because anyone can write the marker.
3. Only if `regression.md` exists: create a review comment with `subject_type=file`, on the first file
   in the pull request's file list, with `pull_request.head.sha` as `commit_id`.

- **`gh api` in bash,** which is installed on the runner, so no third-party action gets the token that
  can write. Bodies are read from the files (`-F body=@<path>`).
- **Values of the event go through `env:`,** never through `${{ }}` inside a `run:` script. The file name
  in step 3 comes from the pull request, so it is quoted and passed with `-f`, which does not interpret a
  leading `@`.
- Running the job again updates the normal comment and opens another review comment, as a push does.

### Test plan

- **The tool has no automated tests.** The user removed them on purpose after the check of the feature.
  Changes to it are checked by hand.
- **By hand,** in copies of the repository outside the working tree, as listed under S3. Build output is about 1 GB per
  copy, so delete each copy's `target/` after its case: `/tmp` has a quota.
- **The scripts of `post`,** locally, with a fake `gh` first on the `PATH` that records its arguments and
  returns prepared answers. Nothing is posted. The fake and a Python driver are files in the scratchpad,
  made with the Write tool. The driver takes the `run:` blocks from the workflow with PyYAML and runs them
  with an environment of its own: an empty `GH_CONFIG_DIR`, a dummy `GH_TOKEN` and a repository that does
  not exist. It first checks that `command -v gh` gives the fake, and stops otherwise. If the guard hook
  blocks this test, stop and ask the user.
- **Valid YAML** is checked with PyYAML, which is installed on the development machine.
- **The workflow** as a whole cannot be tested locally. The pull request that adds it is its first test.
  Everything is `new` there, so the first real review comment comes with a later regression.

### Steps

- [x] S1: Benchmarks for `matmul` and `stencil`, as in the Design, and
  `[profile.bench]` with `debug = true` and `strip = false`. Each of the two manifests gets the
  dev-dependency, a `[[bench]]` with `harness = false`, and a `[[bin]]` with `bench = false`. Needs the
  runner: `cargo install --locked --root <scratchpad>/tools gungraun-runner --version 0.20.2`, with
  `GUNGRAUN_RUNNER` set to `<scratchpad>/tools/bin/gungraun-runner`. Files: `Cargo.toml`, `Cargo.lock`,
  `examples/{matmul,stencil}/Cargo.toml`, `examples/matmul/benches/matmul.rs`,
  `examples/stencil/benches/stencil.rs`. Done when: `cargo bench -p matmul -p stencil` prints four counts
  without a warning; two runs give the same counts; they are close to those of the prototype
  (70,614,257, 101,861,951, 39,126,870 and 81,517,299); and `scripts/test-stdlib.sh`,
  `scripts/memory-asan.sh -p matmul` and `scripts/memory-valgrind.sh -p matmul` pass without
  `gungraun-runner` on the `PATH` and with `GUNGRAUN_RUNNER` unset.
- [x] S2: Comparing and the texts: `LIMITS`, `Record`, `compare`, `table`, `report`, `regression`, and
  their unit tests. Files: `scripts/performance.py`, `scripts/test_performance.py`. Done when:
  `python3 scripts/test_performance.py` passes.
- [x] S3: Measuring and the command line. Files: the same, and `scripts/README.md`. Done when: the unit
  tests pass, and with copies of the repository as base and head:
  - unchanged: four rows with +0.00%, exit status 0;
  - `naive_matmul` in head made slower: a regression, `regression.md` exists, exit status 0;
  - one benchmark of base panics: that row is `base failed`, the other three are compared;
  - `matmul.imp` of base does not compile: both `matmul` rows are `base failed`;
  - base without `benches/`: four `new` rows;
  - another Gungraun version in base's `Cargo.lock`: a report without a base;
  - one benchmark of head panics: exit status 1, and `report.md` names it.
- [x] S4: The workflow, up to and including `measure`. Files: `.github/workflows/performance.yml`. Done
  when: it is valid YAML, and the commands of `changes` and of extracting base work locally on an existing
  merge commit or, if there is none, on `HEAD`.
- [x] S5: The job `post`. Files: `.github/workflows/performance.yml`. Done when: it is valid YAML, and with
  the fake `gh`: without an earlier comment one is created; with one it is updated, also if it is on the
  second page; a comment with the marker by another author is ignored; a review comment is created only if
  `regression.md` exists, also on a file whose name has spaces or starts with `@`.
- [x] F1: Fixes and nits collected from the checks of S1 to S5. Done when: every item below is fixed, or
  rejected with a reason in the log.
  - S1.1 (nit): the headers of `matmul.rs` and `stencil.rs` in `benches/` also say that dropping the result is
    not counted, which is why each benchmark returns it.
  - S1.2 (nit): one sentence in "Benchmark source" in the Plan that a benchmark unwraps the call's `Result`, and
    the S1 log calls it a clarification.
  - S2.1 (test): `test_regression_has_only_regressed_rows` also checks the sentence "Resolve this thread to
    acknowledge the regression."
  - S2.2 (nit, adds to the Design): the report and `regression.md` state the limit, in a sentence made from
    `LIMITS`.
  - S3.1 (bug): a relative `GUNGRAUN_RUNNER` passes `missing_tool` but fails in every `cargo bench`, which
    runs in the directory of its side, so a setup mistake is reported as a failed head (status 1, not 2).
    Pass on the resolved absolute path, or reject a relative one in `missing_tool`.
  - S3.2 (test): `measure_base` with temporary directories and a patched `measure`: no `benches/`, different
    versions, all values `None`, and some values `None`. Also `missing_tool` for S3.1.
  - S4.1 (design, Q14): a base that hangs fails the job through the 20 minute limit. Add a timeout on each
    benchmark run in `measure`, so that it becomes `base failed`, and add this to the Design.
  - S4.2 (design, Q15): add to Limitations that changing the target branch of a pull request does not measure
    again until the next push.
  - S4.3 (nit, adds to the Design): a change to only `scripts/test_performance.py` also runs the workflow. Add
    it to the Design's list and to the pattern in `changes`.
  - S5.1 (design, Q16): add to Limitations that the comment keeps the old table if a later push takes all
    matching changes out of the pull request.
  - S5.2 (nit): remove `shell: bash` from both steps of `post`, and the comment "For `pipefail`" there, as
    neither has a pipeline.
- [x] F2: Fixes from the check of F1. Files: `scripts/performance.py`, `scripts/test_performance.py`, and this
  document. Done when: every item below is fixed, and the unit tests pass.
  - F1.1 (design, Q17): a timeout on building and listing the benchmarks of base, with its own longer limit, so
    that a hanging compiler gives `base failed`. Together with the timeout of a run it must leave room within
    the 20 minute limit of the step. Add this to the Design.
  - F1.2 (nit): rewrap the long line in the module docstring of `performance.py`, and write that
    `GUNGRAUN_RUNNER` must not be a relative path.
  - F1.3 (nit): the log of S3 names what it covered instead of "F1 item S2.3", which is not in the list: the
    error for duplicate names, and accepting only identifier characters in names.
- [x] F3: Fixes from the check of F2. Files: `scripts/performance.py`, `scripts/test_performance.py`, and this
  document. Done when: every item below is fixed, and the unit tests pass.
  - F2.1 (design): state in the Design what the time limits assume: head takes under 7 minutes, no more
    benchmarks of base hang than there are CPUs, and a normal build of base takes under 8 minutes. The limits
    are checked against the first CI run, and then adjusted.
  - F2.2 (bug): an interrupt (Ctrl-C) while base builds or runs leaves Cargo running. Stop the whole process
    group on both a timeout and an interrupt, for example with `Popen(start_new_session=True)` and
    `os.killpg`.
  - F2.3 (test): also test a build that succeeds with a listing that hangs, and assert that the time limit
    was really reached.
  - F2.4 (nit): `BUILD_TIMEOUT` comes first in the import list of the test, with the constants.
- [x] F4: Simplify the workflow, as the user asked. Files: `.github/workflows/performance.yml`, and this
  document (the table of jobs and the condition of `post` in the Plan). Done when: it is valid YAML, and the
  items below hold.
  - F4.1: `changes` has no temporary file and no `grep`. Git filters the paths:
    `files=$(git diff --name-only HEAD^1 HEAD -- '*.rs' '*.imp' '*.toml' '*.lock' <the three files>)`, and
    `run` is `true` if `files` is not empty. A failing `git diff` must still fail the step. Compare the
    result with that of the old commands on earlier commits, and try a file in a subdirectory, a renamed
    file, and a revision that does not exist.
  - F4.2: `post` has only `needs: measure`, and its condition tests `needs.measure.result != 'skipped'`
    instead of the output of `changes`. It still runs after a failed `measure`, and not if `changes` fails or
    gives `false`.
- [x] F5: Fixes from the check of F3. Files: `scripts/performance.py`, `scripts/test_performance.py`, and this
  document. Done when: every item below is fixed, and the unit tests pass.
  - F3.1 (design): the time limits are checked against the first CI run that has a base, as the first pull
    request has none.
  - F3.2 (bug): SIGTERM (`kill`) and SIGHUP (closing the terminal) also stop Cargo and everything it started,
    as an interrupt does. Test both.
  - F3.3 (nit): the test that patches `sys.stderr` uses an open `os.devnull` instead of a mock.
  - F3.4 (docs): the Plan says that the process group is also killed on an interrupt or one of these signals,
    not only on a timeout.
- [x] S6: Documentation: a chapter on running the benchmarks, adding one, reading the report, and what
  the count does not show. Files: `docs/develop/performance.md`, `docs/SUMMARY.md`,
  `docs/develop/index.md`. Done when: `mdbook build docs` passes.
- [x] F6: Fixes from the checks of F5 and S6. Files: `docs/develop/performance.md`, `scripts/performance.py`,
  `scripts/test_performance.py`, and this document. Done when: every item below is fixed, the unit tests
  pass, and `mdbook build docs` passes. The findings are in the Check report, under F5 and S6.
  - F5.1 (test): the signal test goes through `main()`, so that it fails if `main()` does not call
    `exit_on_signals()`.
  - F5.2 (nit): in `Processes.run`, `self.running.add(process)` is inside the `try`.
  - F5.3 (nit): a killed benchmark leaves no `gungraun.tmp*` directory behind: `TMPDIR` of the benchmark runs
    is inside the temporary directory of the script.
  - S6.1 (docs): a rule that a benchmark must be listed in `library_benchmark_group!`, as one that is not
    listed is skipped without a warning.
  - S6.2 (docs): the local comparison says that a side takes about 1 GB, and removes its directory or uses a
    fixed one.
  - S6.3 (docs): the right reason for `bench = false`: the script breaks without it, not plain `cargo bench`.
  - S6.4 (docs): the comment lists what failed, or only says that measuring failed if the job stopped before
    the script was done.
  - S6.5 (nit): an empty status means no regression, or that nothing was compared.
  - S6.6 (nit): the 8 minutes are for building and listing base, for all examples together.
  - S6.7 (nit): a package must be named after its directory.
- [x] S7: The tool in Rust instead of Python, as the user asked (Q18). Files: `tools/performance/`,
  `Cargo.toml`, `Cargo.lock`, `.github/workflows/performance.yml`, `docs/develop/performance.md`, `README.md`,
  and this document; removes `scripts/performance.py` and `scripts/test_performance.py`. Steps and reviews above and
  below that name these files are about the Python version. Done when: the tests of the tool pass, and both
  versions write the same files for real sources.

For the user, after S5: make the three jobs required checks, and turn on "Require conversation
resolution before merging" if it is not on yet.

## Reviews

### Design review 2027-01-01

Verdict: revise (the approach is sound and the single pipeline is well argued; the gaps below need decisions in the doc)

Findings (most important first):
1. [gap] "Where it is reported": nothing makes acknowledgement happen if the PR is merged before the job finishes, or if posting fails. Until the review comment exists there is no thread to resolve. Suggested change: say whether the measuring and posting jobs are required status checks. If so, decide whether a broken head benchmark may block the merge, and do not use workflow path filters (a required workflow skipped by a filter stays pending).
2. [gap] "Use by developers" / "What is compared": `gungraun-runner` must have the library's version, but each side builds with its own `Cargo.lock`. A PR that bumps Gungraun then needs two runners; with one, a side fails. Suggested change: install a runner per side from that side's lock file, or state that such a PR is reported without a base.
3. [ambiguity] Situation table, base failures: "report without a base" covers both "base does not build" and "a benchmark of it crashes". If one base benchmark crashes, are the others still compared? Are the affected rows `new`, or marked differently? `new` would hide a failure. Suggested change: decide per benchmark, with a distinct status such as `base failed`.
4. [gap] Situation table, head failures: unreadable head results are missing (only base has that case). It is also unstated whether a failed head still posts or updates the comment; otherwise the old table stays and looks current. Suggested change: unreadable head fails the job; define what happens to the existing comment.
5. [inconsistency] "The report": "regressions first, then by size of the change" does not say signed or absolute. The example puts +0.40% above -20.00%, so it is signed descending, while "size" suggests absolute. The place of `new`, `removed` and `n/a` rows is unstated. Suggested change: give the exact sort key.
6. [gap] "Benchmarks", names: Gungraun ids are written `#[bench::short(...)]`, so they must be Rust identifiers; `30x30x30` and `64x64_3x3` start with a digit. (From its docs; I did not compile it.) Suggested change: define the mapping, e.g. id `s30x30x30` with the prefix stripped, or change the naming scheme.
7. [gap] "Division of work": the contract between Claude's part and the user's posting step is undefined. Suggested change: list the output files (table, review comment text, regression yes/no), how the normal comment is found again (e.g. a hidden marker), and that the review comment needs the PR's head commit, not the merge commit that was measured.
8. [ambiguity] "Base: `main`": `build.yml` runs on every `pull_request`, including one that targets another branch; the first parent is then that branch. Suggested change: define base as the target branch, or restrict the job to `main`. Also note that the default checkout is shallow, so the first parent must be fetched.
9. [gap] "Benchmarks": `matmul` and `stencil` are binary crates, so a bench cannot import from `main.rs`, including the `matrix` helper. Suggested change: state that a bench includes the generated wrapper from `OUT_DIR` itself and makes its own arguments. Also give the formula for the element values of the `stencil` array and kernel; only shapes are given.
10. [risk] "Limitations": CI has one LLVM and Rust installation for both sides. A PR that moves to a new LLVM major version probably cannot build its base, so the upgrade most worth measuring gets no comparison. Suggested change: list this as a limitation.
11. [nit] "Build": Gungraun's docs ask for `debug = true` and no stripping in `[profile.bench]`; the root `Cargo.toml` has no such profile. Mention it.
12. [nit] Regression limit: say it is tested on the exact counts. An increase of 1.004% prints as +1.00% and is still a regression.
13. [nit] Q4 says a normal comment "if nothing regressed"; the Design always posts one. Align the answer or note the change.

Checked: no benchmark tooling exists in the repo yet; codegen targets the `generic` CPU; IMP's debug checks follow the host's `debug_assertions`, as the doc says. I did not re-measure the instruction counts or the 53%.

Questions for the user:
- Should the measuring and posting jobs be required checks, so that a PR cannot merge before its regressions are reported?
- If one base benchmark fails, should the others still be compared?
- Should the job also run for PRs that change only docs, at the cost of two full builds?

**Resolved:**

- 1: all jobs are required, see Q9 and "When it runs".
- 3: decided per benchmark, with the status `base failed`, see Q10.
- Third question: only if a file of a listed type changed, see Q11.
- 2: such a pull request is reported without a base.
- 4: unreadable head results fail the job, and the normal comment is replaced by the failure.
- 5: the sort order is given in full.
- 6: the sizes are now identifiers, such as `u30_v30_w30`, so no mapping is needed.
- 7: the two files and the marker are defined under "Where it is reported".
- 8: base is the target branch; the first parent must be fetched.
- 9: stated, with the element values.
- 10: listed as a limitation.
- 11, 12: stated.
- 13: the normal comment is always posted, because it holds the full table. This extends the answer
  to Q4.

### Plan review 2027-01-01

Verdict: revise. The plan covers the whole design and adds nothing outside it. The approach holds up against the prototype output and the Gungraun 0.20.2 source. What is left is a handful of decisions and small gaps; no step needs redesigning.

Findings (most important first):
1. [risk] S5, test with a fake `gh`: two problems.
   - If the `PATH` override is wrong, the real `gh` runs with the user's login and posts. Suggested change: require an empty `GH_CONFIG_DIR`, a dummy `GH_TOKEN` and a fake repository name, and check that `command -v` resolves to the fake before running anything.
   - `.claude/hooks/guard.sh` blocks any Bash command whose text contains `gh ` plus a non-read-only subcommand. It blocked even a harmless `which` of mine. Suggested change: say that the fake and the test driver are files made with Write, and how the `run:` blocks get out of the YAML (or move them to a script file; but `post` has no checkout).
2. [ambiguity] "Report without a base": on the first pull request, base has no Gungraun in `Cargo.lock`, so "the versions differ" could apply. S3 expects four `new` rows there. Suggested change: fix the order: first "base has no `benches/`" (everything `new`), then the version check, then building.
3. [gap] "The script", how it calls Cargo. Not stated:
   - whether each benchmark runs through `cargo bench` or by starting the built binary. The binary needs `CARGO_PKG_NAME` and a working directory inside that side, as the runner calls `cargo metadata`;
   - whether `--locked` is used, as the other scripts do;
   - that `CARGO_TARGET_DIR` must be overridden. If the caller has set it, "each in its own `target/`" is false;
   - whether the temporary `--home` is per side or per run.
4. [gap] S1, prerequisites: "Done when" needs `gungraun-runner`, which is not on the `PATH`. The only copy I found is the prototype's, in a session scratchpad. Suggested change: give the install command, or name it as a user prerequisite, and use `GUNGRAUN_RUNNER` or a `PATH` prefix.
5. [gap] S1, `Cargo.toml` changes: `[[bench]]` with `harness = false` is never mentioned, though the prototype has it. `bench = false` on the binary is in Decisions but not in the step. The prototype manifest I read lacks it, so it may be untested. Suggested change: list both in S1.
6. [risk] S1, other CI jobs: the new dev-dependency is also compiled by `scripts/memory-asan.sh` and `scripts/memory-valgrind.sh`, which `build.yml` runs. S1 only checks `test-stdlib.sh`. I did not test this. Suggested change: add both scripts, with `-p matmul`, to "Done when".
7. [gap] S4, undecided values: the time limit has no number, and how CI reads the runner version from `Cargo.lock` is not given (Python's `tomllib` would do).
8. [nit] `changes`: `git diff --name-only` quotes paths with non-ASCII characters, so `"...\303\251.rs"` does not end in `.rs`. Use `-z`.
9. [nit] Display: Python formats -0.001% as `-0.00%`. Say whether that is wanted and add a unit test. Also say what the texts show when `--commit` is not given.
10. [nit] S4 and S5, "valid YAML": name the check. Python's standard library has no YAML parser.

Checked:
- The filter is a wildcard match on the full path, so `stencil` does not also match `wrapping_stencil`.
- The `jq` path for the count is right. The prototype's saved output gives the four counts in S1, identical in a second directory. I did not re-run the benchmarks.
- `GUNGRAUN_RUNNER` is read at compile time (`option_env!`), so the script must set it, if used, when building too.
- The exception of Q13 is in the user's `CLAUDE.md`, and covers workflow files only. A posting script outside `.github/workflows/` may not be covered, which matters for finding 1.

Questions for the user:
- What time limit should the measuring step have?
- May the posting commands live in a separate script file, which is easier to test, or must they stay inside the workflow file?

**Resolved** (proposed, for the user to approve):

- 1: accepted, see the test plan. The commands stay inside the workflow file: the exception of Q13 covers
  only those, and `post` has no checkout. This also answers the second question.
- 2: the order is fixed as suggested.
- 3: stated under "The script".
- 4: S1 gives the command.
- 5: both are in S1. `bench = false` was tested, in a later version of the prototype than the one read.
- 6: added to S1. Both scripts passed on the prototype with `-p matmul`.
- 7: 20 minutes, which also answers the first question; the version is read with `tomllib`.
- 8: `-z`.
- 9: shown as `+0.00%`; without `--commit` the sentence about the commit is left out.
- 10: PyYAML, which is installed on the development machine.

## Implementation log

### S1
Files: `Cargo.toml`, `Cargo.lock`, `examples/{matmul,stencil}/Cargo.toml`,
`examples/matmul/benches/matmul.rs`, `examples/stencil/benches/stencil.rs`. Tests: `scripts/test.sh`
590 passed, `scripts/test-stdlib.sh` 185 passed, ASan and Valgrind on `matmul` 6 passed each.
`cargo bench` counted 70,614,251, 101,861,945, 39,126,864 and 81,517,295 instructions.
Deviations: none. As a clarification, each benchmark unwraps the `Result` of the call and returns the array, so that a failed
call panics instead of giving a low count.

### S2
Files: `scripts/performance.py`, `scripts/test_performance.py`. Tests:
`python3 scripts/test_performance.py` 15 passed, `scripts/test.sh` 590 passed.
Deviations: none. The tests of reading `--list` and JSON lines come with S3, which adds the reading.

### S3
Files: `scripts/performance.py`, `scripts/test_performance.py`, `scripts/README.md`. Tests:
`python3 scripts/test_performance.py` 20 passed, `scripts/test.sh` 590 passed. By hand, all cases of
the step gave the expected rows, files and exit status, as did a missing runner, a wrong runner and a
missing directory (status 2). For the slower `naive_matmul`, an added row sum per element gave
+26.66%; one more multiplication per element is only +0.04%.
Deviations: head is measured before base, and base is not built if head failed, as the report then
has no table. Two benchmarks with one name make their package one that could not be listed, so head
fails and base gives `base failed`. This step also added the error for two benchmarks with one name,
and accepts only identifier characters in names.

### S4
Files: `.github/workflows/performance.yml`. Tests: `scripts/test.sh` 590 passed. The YAML loads with
PyYAML. Locally on `HEAD`, which is not a merge commit, the commands of `changes` gave `run=false` for
its one changed document, extracting base gave the tree, and the version of the runner was read. The
file pattern matched sample names as intended.
Deviations: none.

### S5
Files: `.github/workflows/performance.yml`. Tests: `scripts/test.sh` 590 passed. The YAML loads with
PyYAML. The `run:` blocks of `post`, run against a fake command line client of GitHub, passed all 10
cases: those of the step, and a failing listing, which posts nothing. Nothing was posted.
Deviations: none.

### F1
Files: `scripts/performance.py`, `scripts/test_performance.py`, `.github/workflows/performance.yml`,
and this document. Tests: `python3 scripts/test_performance.py` 25 passed, `scripts/test.sh` 590
passed. The YAML loads with PyYAML. By hand, with a copy of the repository whose `wrapping_stencil`
benchmark loops forever and a `TIMEOUT` of 40 seconds, that benchmark had no value, the other one was
measured, and no process was left. `post` was not run again.
Deviations: S1.1 is rejected: the headers of the two benchmark files were removed by hand while this
step ran, so they were not restored. S3.1 rejects a relative `GUNGRAUN_RUNNER` instead of resolving
it. The timeout is the `timeout` command of coreutils, which stops the whole process group.

### F2
Files: `scripts/performance.py`, `scripts/test_performance.py`, and this document. Tests:
`python3 scripts/test_performance.py` 26 passed, `scripts/test.sh` 590 passed. The new test of a hanging
build uses a fake `cargo`.
Deviations: none. The longer limit of F1.1 is 8 minutes for building and listing all packages of base
together, not for each, so that more examples do not use up the step.

### F3
Files: `scripts/performance.py`, `scripts/test_performance.py`, and this document. Tests:
`python3 scripts/test_performance.py` 28 passed, `scripts/test.sh` 590 passed. The new tests of a hanging
listing and of an interrupt, while building and while running, use a fake `cargo`. Nothing was run
with the real Cargo.
Deviations: F2.2 replaces the `timeout` command of coreutils, for all calls of Cargo, as it made a
process group of its own that an interrupt did not reach. The Plan says so too.

### F4
Files: `.github/workflows/performance.yml`, and this document. Tests: `scripts/test.sh` 590 passed.
The YAML loads with PyYAML. The new commands of `changes` gave the same output as the old file pattern
on all 590 earlier first-parent commits, and a missing revision failed with status 128. Nested files
matched. A rename with only one side in the pathspecs was listed by that name, without `--no-renames`.
The new condition of `post` was not run.
Deviations: none.

### F5
Files: `scripts/performance.py`, `scripts/test_performance.py`, and this document. Tests:
`python3 scripts/test_performance.py` 29 passed, `scripts/test.sh` 590 passed. The test of the three
signals, while building and while running, uses a fake `cargo`.
Deviations: a signal that is ignored when the script starts stays ignored, so that `nohup` keeps
working. The Plan says so too.

### S6
Files: `docs/develop/performance.md`, `docs/SUMMARY.md`, `docs/develop/index.md`. Tests:
`mdbook build docs` passed, `scripts/test.sh` 590 passed. The commands in the chapter were not run
again.
Deviations: none.

### F6
Files: `docs/develop/performance.md`, `scripts/performance.py`, `scripts/test_performance.py`, and this
document. Tests: `python3 scripts/test_performance.py` 30 passed, `scripts/test.sh` 590 passed,
`mdbook build docs` passed. The signal test fails if `main()` does not call `exit_on_signals()`.
Deviations: none.

### S7
Files: `tools/performance/` (new), `Cargo.toml`, `Cargo.lock`, `.github/workflows/performance.yml`,
`docs/develop/performance.md`, `scripts/README.md`, `README.md` and this document; `scripts/performance.py` and
`scripts/test_performance.py` are removed. Tests: `cargo test -p performance` 27 passed. On real sources, the
Python and the Rust version wrote identical files: with equal counts, and with two regressions and a
benchmark of base that panics.
Deviations: an interrupt gives exit status 130, where Python was killed by the signal. An error such as a
file that cannot be written gives 2. The workflow reads the version of the runner with `cargo pkgid`.
`signal-hook` is a new dependency; the others were in `Cargo.lock` already.

### Fixes after the check of the feature
The findings of the feature check, fixed directly as the user agreed. Files:
`.github/workflows/performance.yml` (the step that tested the tool is removed),
`tools/performance/src/measure.rs`, `tools/performance/src/main.rs`, `CLAUDE.md` and this document.
The user then removed all tests of the tool on purpose, so `scripts/test-stdlib.sh` and
`scripts/README.md` need no change for finding 1. The numbers of tests in the logs and reports are from
before that.

## Check report

### S1 2027-01-01

Verdict: pass
Tests: `scripts/test.sh`: 590 passed, 0 failed. With `GUNGRAUN_RUNNER` unset and no runner on the `PATH`: `scripts/test-stdlib.sh` 185 passed, 0 failed; `scripts/memory-asan.sh -p matmul` 6 passed; `scripts/memory-valgrind.sh -p matmul` 6 passed. No pre-existing failures seen.

"Done when", all met:
- `cargo bench -p matmul -p stencil` exits 0, prints four counts, and no warnings.
- The counts are 70,614,251 / 101,861,945 / 39,126,864 / 81,517,295. They were identical in every run, and when each package was benched on its own, as the S3 script will do. They are within 6 instructions of the prototype.
- Only the planned files changed, plus the design doc. `Cargo.lock` only gains packages; no existing version moved.
- rustfmt and clippy report nothing for the two bench files.
- Arguments, names and sizes match the Design's table. Setup moves the arrays into the call, so the benchmark holds the only reference.
- S3 assumptions I tried on `matmul`: `--list --format terse` prints `<file>::<group>::<function>::<id>: benchmark`, and the full path as filter with `--output-format=json` gives a JSON record.

Findings (most severe first):
1. [severity: nit] /home/jordy/Documents/imp-lang/examples/matmul/benches/matmul.rs:1 and /home/jordy/Documents/imp-lang/examples/stencil/benches/stencil.rs:1: the header says only that making the arguments is not counted. The Design also excludes dropping the result, and that is why each function returns its array. Someone adding a benchmark could drop the array inside and count it. Suggested fix: "Only the call is counted, not making its arguments or dropping its result, which is why each benchmark returns it."
2. [severity: nit] /home/jordy/Documents/imp-lang/docs/design/performance-regression.md, Implementation log S1: the `unwrap()` is listed as a deviation without a matching answered question. I do not think it needs one: the Design already has a crash of head fail the job, and without `unwrap()` a shape mismatch would return `Err` and look like a large improvement. Suggested fix: call it a clarification, or add one sentence to "Benchmark source" in the Plan so that later benchmarks do the same.

Neither blocks S2; both can go to F1.

Not checked: that the result's drop is outside the count (I relied on the Plan's prototype measurement), and counts across two directories (S3 covers that).

My bench runs wrote only to the ignored `target/` and to my scratchpad; `git status` is unchanged.

### S2 2027-01-01

Verdict: pass
Tests: `python3 scripts/test_performance.py`: 15 passed, also when run from `/`, and it leaves no `__pycache__`. `scripts/test.sh`: 590 passed, 0 failed. No pre-existing failures.

I made 14 small mutations of `performance.py` in the scratchpad. The tests caught 11, including the limit, the sign of zero, the order and `base failed`. Of the other three, two only removed sentences from the texts (finding 1). The third replaced the integer limit test with a float one, which gives the same result at realistic counts.

Findings (most severe first):
1. [severity: test] /home/jordy/Documents/imp-lang/scripts/test_performance.py:141: no test checks the sentence "Resolve this thread to acknowledge the regression." The Plan requires `regression.md` to say this, and deleting the sentence leaves all tests green. Suggested fix: one `assertIn` in `test_regression_has_only_regressed_rows`.
2. [severity: nit, design-level] /home/jordy/Documents/imp-lang/scripts/performance.py:111 and :136: neither text states the limit. Two rows can both show `+1.00%` with only one marked `regression`, and the reader cannot tell why. The Design does not ask for this. Suggested fix: a sentence made from `LIMITS`, such as "A regression is an increase of more than 1%."

The S2 log lists no deviations. It does say that the tests for reading `--list` and JSON lines move to S3. That matches the step split, because S2 contains no reading code, so no question is needed.

For S3 (not S2 findings):
- `compare` builds dicts, so a duplicate (benchmark, metric) pair is silently overwritten. The duplicate-name error that the Plan requires must therefore be raised in `measure`.
- `report` and `table` put names into Markdown unescaped. The `--list` parser should accept only identifier characters, since that output comes from pull request code.

### S3 2027-01-01

Verdict: pass (one small bug and one test gap, both suitable for F1)

Tests: `scripts/test.sh`: 590 passed, 0 failed. `python3 scripts/test_performance.py`: 20 passed. No pre-existing failures seen.

All seven "Done when" cases were run on two copies of the working tree, with `--out` and `--commit`. Each gave the expected rows, files and exit status:
- Unchanged: four rows with +0.00%, exit 0.
- `naive_matmul` slower in head: +49.71% (a different edit from the log's), `regression.md` written, exit 0.
- One benchmark of base panics: that row is `base failed`, the other three are compared.
- `matmul.imp` of base does not compile: both `matmul` rows are `base failed`.
- No `benches/` in base: four `new` rows.
- Another Gungraun version in base: report without a base, with the reason.
- One benchmark of head panics: exit 1, and `report.md` names it. The old `regression.md` was not left behind in any case.

Two extra cases also behaved correctly:
- Every benchmark of base panics: report without a base, with the reason.
- One benchmark id is a prefix of another (`u30_v30_w3` and `u30_v30_w30`): the filter still selects exactly one.

Findings (most severe first):
1. [severity: bug, minor] /home/jordy/Documents/imp-lang/scripts/performance.py:275: a relative `GUNGRAUN_RUNNER` passes the check in `missing_tool`, which resolves it against the caller's directory. It then fails in every `cargo bench`, because those run with `cwd=side`; Gungraun's own message asks for an absolute path. Reproduced with `GUNGRAUN_RUNNER=tools/bin/gungraun-runner`: exit 1 and a report that `matmul` and `stencil` of head failed. The Plan promises exit 2 if the right runner is missing, so a setup mistake is reported as a broken head. Suggested fix: pass the resolved absolute path on in the environment of `measure` when the variable is set, or return an error from `missing_tool` if it is not absolute.
2. [severity: test, minor] /home/jordy/Documents/imp-lang/scripts/test_performance.py: nothing covers `packages`, `gungraun_version`, `missing_tool` or `measure_base`. The order of the three "base without a usable result" rules, and the exit statuses, are therefore only checked by hand. The Plan's test list does not ask for more, but these need no Cargo. Suggested fix: test `measure_base` with temporary directories and a patched `measure`: no `benches/`, different versions, all values `None`, and some values `None`.

Log check: the listed deviations (head measured first, base skipped if head failed, duplicate names fail the package) have no matching question. They fit the Design and the Plan's failure rules, and do not change a promised result, so I see no need for one. F1 item S2.3 is indeed covered: `read_list` rejects duplicates and accepts only word characters in names, and both are tested.

Scope: no unplanned changes for S3. The `scripts/README.md` text and the module header match the behaviour. My copies of the repository have been deleted, and the working tree has the same changed files as before.

### S4 2027-01-01

Verdict: pass
Tests: `scripts/test.sh` 590 passed, 0 failed. `python3 scripts/test_performance.py` 20 passed. No pre-existing failures.

What I ran for S4, with the `run:` blocks taken from the YAML via PyYAML:
- **`changes`:** run on the last 39 first-parent commits. `run` matched an independent check of the file list every time. A bad revision fails the step (status 128) instead of giving `run=false`. Sample names also behaved as designed with GNU grep, including a space in the name, `.rs.md` and `a/scripts/performance.py`.
- **Extracting base:** the `git archive HEAD^1` tree has exactly the files of `git ls-tree -r HEAD^1`.
- **First report:** the marker is the first line and the commit is named.
- **Runner version:** the script reads 0.20.2 from `Cargo.lock`. I did not run the install.
- **Not run:** the workflow as a whole (GitHub only). `actionlint` is not installed, so the Actions expressions were checked by reading only.

The log lists no deviations for S4, and I found none. No finding blocks the step.

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/.github/workflows/performance.yml, step "Compare with the target branch" (`timeout-minutes: 20`), with `main()` in /home/jordy/Documents/imp-lang/scripts/performance.py: the limit covers both sides, and `report.md` is written only after base is finished. If base hangs or is too slow, the job fails and the comment says only "Measuring failed", although head was measured. The Design says a failing base never fails the job, but does not mention a hang. Suggested fix: a timeout on each benchmark run in `measure`, so that a hanging base benchmark becomes `base failed`; or state this as a limitation.
2. [severity: design] same file, `on: pull_request:`: the default event types leave out `edited`, so changing the target branch of a pull request does not measure again. The old result against the old base then still counts as the required check. Suggested fix: add `types: [opened, synchronize, reopened, edited]` (this also runs on title edits), or list it under Limitations.
3. [severity: nit] same file, file pattern in `changes`: a pull request that changes only `scripts/test_performance.py` skips `measure`, the only job in this workflow that runs those tests. This follows the Design's list. Suggested fix: add the file to the Design and the pattern, or accept it.

### S5 2027-01-01

Verdict: pass (two optional items for F1)
Tests: scripts/test.sh: 590 passed, 0 failed. scripts/test_performance.py: 20 passed. No failures, pre-existing or otherwise. /home/jordy/Documents/imp-lang/.github/workflows/performance.yml loads with PyYAML.

I wrote my own fake `gh` and driver for the `run:` blocks of `post`. They ran without network, with a dummy token and a nonexistent repository, and nothing was posted. All "Done when" criteria of S5 hold:
- No earlier comment: one is created.
- Own comment on page 2: it is updated. With two matches, the first is taken.
- Marker by another author, or by a deleted account (`user: null`): ignored. A bot comment without the marker at the start is ignored too.
- Review comment: created only if `regression.md` exists, with the pull request's head commit as `commit_id`. File names with spaces, a leading `@`, quotes or `$(...)` arrive unchanged.
- A failing list or create call fails the job, so the merge stays blocked.

By reading: the fork condition, the run after a failed `measure`, the single `pull-requests: write` permission, the absence of a checkout, and event values going through `env:` all match the Plan. The S5 log lists no deviations, and I found none.

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/.github/workflows/performance.yml:108 (`post`, through the output of `changes`): if a later push takes all matching changes out of the pull request, `run` becomes `false` and `post` is skipped. The normal comment then keeps the old table, possibly with a regression that is gone. The Design says it is "updated on every push", so the two disagree. This is rare, and the comment names its commit, so it misleads only mildly. Suggested fix: add it to Limitations (recommended). Updating the comment from a job that also runs when `run` is `false` is not worth the complexity.
2. [severity: nit] same file:129-130 and 148: the comment "For `pipefail`" is wrong in `post`, as neither of its two scripts has a shell pipeline (the `|` is inside the `--jq` program). The default `bash -e` already stops on a failing `ids=$(...)` or `file=$(...)`. The comment is right at line 87, where `git archive | tar` needs it. Suggested fix: remove `shell: bash` from both steps, and the comment at line 129.

Not testable locally: GitHub's real permission checks, the artifact handover between jobs, and whether GitHub accepts a file-level comment on every kind of first file (for example a deleted or binary one). The Plan already says the first pull request is the test of the workflow. Everything is `new` there, so the review comment stays untried until a real regression.

Note: the guard hook blocked one of my commands, a tool lookup whose text looked like a `gh` command. I dropped the lookup. The fake-`gh` test itself was not blocked. I changed no repository files, and I deleted my scratch files.

### F1 2027-01-01

Verdict: pass (one design gap to decide on, two nits)
Tests: `scripts/test.sh` 590 passed, 0 failed. `python3 scripts/test_performance.py` 25 passed. No pre-existing failures seen.

I also checked these by hand, in scratch copies that I have since deleted:
- **Hanging base (S4.1):** base's `naive_matmul` looped forever, with `TIMEOUT` set to 20 s. The log said "stopped after 20 seconds", the exit status was 0, both stencil rows were compared, and no `callgrind` or runner process was left.
- **Base package that does not build:** both of its rows were `base failed`, and the others showed +0.00%.
- **Relative `GUNGRAUN_RUNNER` (S3.1):** rejected with exit status 2.
- **Changed-file pattern (S4.3):** it matches `scripts/test_performance.py`, and does not match `xtest_performance.py` or `.pyc`.
- **Workflow:** it loads as YAML, and no step of `post` has `shell:` any more (S5.2). I did not run `post` against a fake `gh`.

Every F1 item is fixed or rejected with a reason in the log. S1.1 is the rejected one: the log says the bench headers were removed by hand, and the files have none. Q14 to Q16 match the changes to the Design.

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/scripts/performance.py:233 and 236: only the run of a benchmark has a timeout, not the build or the `--list` call. If base's IMP compiler hangs in `build.rs`, the 20 minute step limit still fails the required `measure` job. That would block the very pull request that fixes the hang, while the Design says a base that cannot be built never fails the job. Q14 only asked for a timeout on the run, so the code follows its answer. Suggested fix: put the same `timeout` prefix, with its own longer limit, on the build and listing of base, or add this case to Limitations.
2. [severity: nit] /home/jordy/Documents/imp-lang/scripts/performance.py:8: the docstring line is 129 characters after the S3.1 edit, where the surrounding text wraps at about 100. "which is not a relative path" also reads as a fact rather than a requirement. Suggested fix: rewrap, and write "`GUNGRAUN_RUNNER`, which must not be a relative path".
3. [severity: nit] /home/jordy/Documents/imp-lang/docs/design/performance-regression.md, log of S3: "This also covers F1 item S2.3" refers to an item that is not in the F1 list. Suggested fix: remove the sentence or name what it covered.

### F2 2027-01-01

Verdict: pass (F1.1, F1.2 and F1.3 are met; the findings below are minor)
Tests: `scripts/test.sh` 590 passed, 0 failed; `python3 scripts/test_performance.py` 26 passed. No pre-existing failures.

I also ran `measure` against a fake `cargo`:
- Without a hang, both packages were measured.
- With a hang while listing `p`, `p` failed, `q` was still measured, and no process was left.
- With a hang while building, both packages failed and no process was left.

I did not test a real hanging compiler or the CI timings.

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/docs/design/performance-regression.md:112-114 and /home/jordy/Documents/imp-lang/scripts/performance.py:34-36: the claim that the limits leave "head its report within the 20 minutes" is conditional.
   - Base may use 8 + 5 minutes, which leaves head 7 minutes to build, list and run. Base alone gets 8 minutes for just building and listing much the same code.
   - The 5 minutes is also per benchmark, not in total. They run one per CPU, so if more benchmarks hang than there are CPUs, the runs of base take 10 minutes or more.
   - If the limits do not fit, the step times out and the job fails, which is what F1.1 was meant to prevent.
   - Conversely, a normal base build of more than 8 minutes on a runner would always give `base failed`.
   - Suggested fix: state the assumption in the Design (head takes under 7 minutes, and no more benchmarks hang than there are CPUs). Check it against the first CI run, then adjust the limits. One deadline for all of base would remove the second assumption.
2. [severity: bug, minor, local use only] /home/jordy/Documents/imp-lang/scripts/performance.py, `stopped_after`/`prepare`: Ctrl-C while base builds leaves the build running.
   - `timeout` puts itself in its own process group, so the terminal's interrupt does not reach Cargo. Python then kills only `timeout`. I reproduced this: the child survived after the script exited.
   - A later run can then wait on the lock of that `target/`. Benchmark runs have used the same prefix since F1, but I did not test an interrupt there. CI is not affected.
   - Suggested fix: use `Popen(start_new_session=True)` and call `os.killpg` on both timeout and interrupt. `timeout --foreground` is not a fix, as it would no longer stop the grandchildren.
3. [severity: test] /home/jordy/Documents/imp-lang/scripts/test_performance.py, `test_hanging_build`: it covers a hanging build only.
   - Listing goes through a separate call, so the test would still pass if that call lost its limit.
   - It would also pass if the fake `cargo` failed at once, as it checks only an upper bound on the time.
   - Suggested fix: add a case where `--no-run` succeeds and `--list` hangs, and assert that at least 1 second passed.
4. [severity: nit] /home/jordy/Documents/imp-lang/scripts/test_performance.py, import list: `BUILD_TIMEOUT` comes after `Record`. Put it first, with the constants.

Implementation log: F2 lists no deviations. Its choice of 8 minutes for all packages together is in the Design and is consistent with Q17, which asks for a separate, longer limit.

### F3 2027-01-01

Verdict: pass (F2.1 to F2.4 are met; the findings below are minor and optional)
Tests: `scripts/test.sh` 590 passed, 0 failed. `scripts/test_performance.py` 28 passed, and passed again in 5 repeated runs.

Checked beyond the tests:
- **Real Cargo (the log says this was not done).** In a scratch copy with the real runner and Valgrind:
  - A normal `measure` gave the four counts in the S1 log (70,614,251 / 101,861,945 / 39,126,864 / 81,517,295).
  - With `wrapping_stencil` looping forever and `TIMEOUT` at 15 s, that benchmark got `None` and the other three were measured. No process was left.
  - SIGINT during a real benchmark run, and during a real build with `rustc` active, both exited with status 130. No cargo, rustc, valgrind or runner process was left.
- **The new tests catch breakage.** `test_interrupt` fails without `processes.stop()`, and also without the kill on interrupt in `Processes.run`. With only the leader killed instead of the group, the tests did not finish within 110 s.
- **Time budget.** 7 + 8 + 5 = 20 minutes, which matches the workflow step and the constants.

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/docs/design/performance-regression.md:118: the limits are to be "checked against the first CI run", but that run has no base (line "The first pull request ... has no base"). Base's build and hang limits are therefore not exercised there. Only head's time is seen, as an estimate for base's build. Suggested fix: say "the first CI runs, including the first with a base", or say that head's build time stands in for base's. F2.1 itself asked for this wording, so the code is not at fault.
2. [severity: nit] /home/jordy/Documents/imp-lang/scripts/performance.py:244: only an interrupt is handled. SIGTERM (`kill`) or SIGHUP (closing the terminal) ends the script and leaves Cargo running in its own session. I reproduced both with a fake `cargo`. The effect is the one F2.2 describes: a later run can wait on the lock of that `target/`. Suggested fix: in `main()`, turn both signals into an exception, e.g. `signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))`, and the same for SIGHUP. Or accept it, as F2.2 only asked for timeout and interrupt.
3. [severity: nit] /home/jordy/Documents/imp-lang/scripts/test_performance.py:225: `patch("sys.stderr")` puts a `MagicMock` where `measure` passes `stdout=sys.stderr` to `Popen`. This works only because a mock's `fileno()` converts to 1, so the fake build writes to the test's real stdout. Suggested fix: patch it with an open `os.devnull` file.
4. [severity: docs] /home/jordy/Documents/imp-lang/docs/design/performance-regression.md:639: the log says "The Plan says so too", but the Plan (line 263) mentions killing the process group only for a timeout, not for an interrupt. Suggested fix: add "or is interrupted" to the Plan, or drop the sentence.

The one deviation in the F3 log (replacing coreutils `timeout`) is what F2.2 asked for, so it needs no question. I saw no unplanned change, but the feature is uncommitted, so I could not diff F3 separately from the earlier steps. I removed my scratch copies and changed nothing in the repository.

### F4 2027-01-01

Verdict: pass
Tests: `scripts/test.sh`: 590 passed, 0 failed. `python3 scripts/test_performance.py`: 28 passed. No pre-existing failures.

Findings: none.

**F4.1, `changes` in /home/jordy/Documents/imp-lang/.github/workflows/performance.yml**
- The YAML loads with PyYAML. `actionlint` is not installed here, so the expressions were not linted.
- I rebuilt the old `grep` pattern from the Design's list and compared it with the new pathspecs on all 590 first-parent commits that have a parent. The file lists were identical every time; 72 of those commits give `run=false`. This confirms the log's claim.
- The docs-only commit a787031 gives an empty list and `git diff` exits 0, so `run` would be `false`.
- Under `bash -e`, a revision that does not exist stops the script at the assignment with status 128. The comment above the script is therefore accurate.
- Every `.rs`, `.imp`, `.toml` and `.lock` path in those commits matched, so subdirectories are covered.
- History has no rename that changes a file's extension, and I did not build one. That case rests on the log's own test. It fits how Git works, as it applies pathspecs before it looks for renames.

**F4.2, `post`**
- It has only `needs: measure`, and the condition tests `needs.measure.result != 'skipped'`.
- If `changes` fails or gives `false`, `measure` is skipped, so `post` is skipped too. If `measure` fails, `!cancelled()` still lets `post` run. Pull requests from forks are still excluded.
- This is from reading the condition only. It cannot be run locally, and the log says the same.

**Documents**
- The table of jobs and the condition of `post` in the Plan match the workflow. The Design's "When it runs" still holds.
- The F4 log lists no deviations, and I found none.
- The feature is uncommitted, so I could not diff F4 separately from the earlier steps to rule out unplanned changes.

### F5 2027-01-01

Verdict: pass (one test gap and two nits, none blocking)
Tests: `scripts/test.sh` 590 passed, 0 failed. `python3 scripts/test_performance.py` 29 passed, three times in a row (2.6 s each). No pre-existing failures.

All four F5 items are met:
- F3.1: the Design says the time limits are checked against the first CI run that has a base.
- F3.2: I ran the real command line with a fake `cargo` and sent SIGINT, SIGTERM and SIGHUP, both while building and with 3 benchmarks running. Every time the script ended within 0.5 s, no process was left, and its temporary `--home` was removed. Exit statuses were killed-by-SIGINT, 143 and 129. I also sent SIGTERM to a real run in a copy of the repository, with real Cargo, Gungraun and Valgrind. It ended at once and nothing was left running.
- F3.3: the test uses an open `os.devnull`.
- F3.4: the Plan describes killing the process groups on an interrupt or signal, and that an ignored signal stays ignored.

Findings (most severe first):
1. [severity: test] /home/jordy/Documents/imp-lang/scripts/test_performance.py:241 (`test_stopping_signals`): the test calls `performance.exit_on_signals()` itself, and nothing tests that `main()` does. I removed the call from `main()` in a copy: all tests still passed, but SIGTERM and SIGHUP again left Cargo's processes running. So the test would not notice if F3.2 broke for users. Suggested fix: have the subprocess call `performance.main()` with `sys.argv` set to two directories. Without a `Cargo.lock` in them, `missing_tool` needs only a `valgrind` on the `PATH`, which can be a fake next to the fake `cargo`.
2. [severity: nit] /home/jordy/Documents/imp-lang/scripts/performance.py:245-247 (`Processes.run`): `self.running.add(process)` is between `Popen` returning and the `try`. If a signal is handled there, nothing kills the process, and `Popen.__exit__` waits for it to end. I simulated this with `sleep 5`: the script ended only after 5 s. With a hanging head build, which has no timeout, it would wait until a second signal. The window is tiny, and it matters only on the main thread (building and listing). Suggested fix: move the `add` inside the `try`. A signal inside the `Popen` constructor remains possible and is not worth handling.
3. [severity: nit] /home/jordy/Documents/imp-lang/scripts/performance.py:226 (`kill_group`): SIGKILL gives Gungraun no chance to clean up, so each killed benchmark leaves a `gungraun.tmp*` directory in `$TMPDIR` (4 after my real run). This also happens on a timeout. It is harmless in CI, but they accumulate in a developer's `/tmp`. Suggested fix: accept it, or set `TMPDIR` to the script's temporary `home` for the benchmark runs.

Log: its one deviation (an ignored signal stays ignored, for `nohup`) has no matching question. It is stated in the Plan and is the usual behaviour, so I see no need to ask one.

I did not modify the repository, and I deleted my scratch files.

### S6 2027-01-01

Verdict: changes needed (documentation only; finding 1 matters, the rest are small)

Tests: `scripts/test.sh` 590 passed, 0 failed. `scripts/test_performance.py` 29 passed. `mdbook build docs` passes without warnings (built into my scratch directory). No pre-existing failures.

Also tried in scratch copies, since deleted:
- `cargo bench -p matmul` works as the chapter says.
- `performance.py` on two identical copies gave four rows with +0.00% and exit status 0. I used copies, not the chapter's `git archive main`, as `main` has no benchmarks yet.

"Done when" is met. S6 changes only its three planned files, and its log lists no deviations. The links, `SUMMARY.md` entry and index entry are fine. Apart from the findings below, the chapter agrees with the Design, script and workflow.

Findings (most severe first):

1. [docs] /home/jordy/Documents/imp-lang/docs/develop/performance.md:60-74: the rules never say that a new benchmark must be added to the `benchmarks = [...]` list of `library_benchmark_group!`. I added a `#[library_benchmark]` function without listing it. It compiled without a warning, and was missing from both the `cargo bench` output and `--list`. CI would therefore never measure it, and nothing would report that. This is the likeliest mistake when adding a second benchmark to an existing file. Fix: add a rule such as "**List it** in `library_benchmark_group!`. A benchmark that is not listed is skipped without a warning."

2. [docs] performance.md:28-35: the recipe builds base inside `mktemp -d`, normally under `/tmp`, and never mentions size or cleanup. One side took 961 MB. `/tmp` is a 6.8 GB tmpfs here, and the Plan itself warns about its quota. Each repeat makes a new directory, so it also rebuilds everything and leaves another 1 GB behind. Fix: say that a side takes about 1 GB, and add `rm -rf "$base"` or suggest a fixed directory.

3. [docs] performance.md:50: the comment "otherwise `cargo bench` also runs `main.rs` with a harness that fails" is wrong for the command the chapter teaches. Without `bench = false`, plain `cargo bench -p matmul` succeeded: libtest listed 6 ignored tests, then the benchmarks ran. It is the script that breaks: the libtest lines end up in the `--list` output, which `read_list` rejects, and by the Plan libtest also rejects Gungraun's options. Someone who tests this by hand would conclude the line is unnecessary, and CI would then fail. Fix: "otherwise `main.rs` is also run as a benchmark, with a harness that does not know the options of the script".

4. [docs] performance.md:113-115: "The comment then lists what failed" does not always hold. If the 20-minute limit is hit (for example, head's build hangs, which has no limit of its own) or a setup step fails, the comment is the workflow's fallback "Measuring failed. See the log of the job.", without names. Fix: "The comment then lists what failed, or only says that measuring failed if the job stopped before the script was done."

5. [nit] performance.md:108: "empty | No regression." is wrong for a report without a base, where every status is empty although nothing was compared. Fix: "No regression, or nothing was compared (see below)."

6. [nit] performance.md:117-118: "building the benchmarks of base after 8 minutes" omits that the 8 minutes also cover listing and are shared by all examples. With more examples, a reader may take it as a limit per example. Fix: "building and listing those of base, for all examples together, after 8 minutes".

7. [nit] performance.md:42-43: the script passes the directory name to `cargo bench -p`, so the package must be named after its directory. This holds for all current examples, but is not stated. Half a sentence is enough.

### Feature 2027-01-01

Verdict: pass (only nits; none has to block)

Tests: `scripts/test.sh` 590 passed, 0 failed. `cargo test -p performance` 27 passed. `scripts/test-stdlib.sh` 212 passed (it now includes the tool's 27). `scripts/check.sh`, clippy and rustfmt on the tool, `mdbook build docs` and YAML loading are all clean. No pre-existing failures seen.

Run by hand with real Cargo, Valgrind and gungraun-runner 0.20.2, in scratch copies outside the repository:
- HEAD against the working tree, in directories with different path lengths: four rows, all +0.00%, exit 0. The counts are those in the S1 log. Took 54 s on 16 threads, about 8 CPU minutes.
- `naive_matmul` called twice in head, and `stencil` sizes renamed: one `regression`, two `new` and two `removed` rows in the designed order. `regression.md` holds only the regressed row. Exit 0.
- A head benchmark that panics: exit 1, `report.md` names it, and the old `regression.md` is removed.
- Base without benchmarks: all rows `new`. Ids `u3` and `u30` in one function are measured separately, so the filter does not match prefixes.
- `cargo pkgid --locked gungraun` ends in `@0.20.2`, as the workflow expects.
- The `run:` blocks of `post` with a fake `gh`: creates a comment without an earlier one, updates the first match otherwise, and passes a file name with a leading `@` and a space intact.

Not verified: the workflow on GitHub itself (permissions, the jq filter on real comments, the file-level review comment, the time limits on a hosted runner). The memory scripts do not cover `tools/`, and I did not run them.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/scripts/test-stdlib.sh:3: the header says "the stdlib and the examples", but `--workspace` now also runs the tests of `tools/performance`. /home/jordy/Documents/imp-lang/scripts/README.md:32 says the same. A failing tool test will look like an example failure. `build.yml` therefore also runs these tests, so the step "Test the comparison tool" in `performance.yml` is a duplicate. Fix: mention the tool in both texts, and drop that step or keep it knowingly.
2. [severity: docs] /home/jordy/Documents/imp-lang/docs/design/performance-regression.md, log of S3: two behaviours listed as deviations have no answered question and are not in the Design or Plan: head is measured before base, and base is not built if head failed. Both are sensible. Fix: add one sentence to the Plan under "The tool".
3. [severity: nit] /home/jordy/Documents/imp-lang/tools/performance/src/measure.rs:45 (`packages`): directory names go unchecked into `failed_report`, while `read_list` accepts only identifier characters because "the names end up in Markdown". A directory name with a backtick or newline would reach the posted comment. Impact is small, as forks are never posted. Fix: report an invalid package name as an error, or escape it.
4. [severity: nit] /home/jordy/Documents/imp-lang/CLAUDE.md, Layout: `tools/` is missing, though README.md lists it. Fix: add one line.
5. [severity: nit] /home/jordy/Documents/imp-lang/docs/design/performance-regression.md: README.md is changed but is not in the files of S7 or its log. Q11 still says "the two files of the feature itself were added" to the trigger list, which is now only the workflow file. Fix: correct both.

Design-level note, no change needed: renaming a benchmark's id, or a base benchmark that fails, gives a row without a review thread, so a slowdown in the same pull request needs no acknowledgement. The Design chooses this explicitly, and the row still shows in the comment.
