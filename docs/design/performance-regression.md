# performance-regression

**Stage:** refine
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
- Q11 [answered] Do the jobs also run for pull requests that change only documentation? (asked in: design review) → Only if `examples`, `imp`, `imp_lang` or `stdlib` changed, as in `book.yml`; a manual list is fine. Later simplified to: only if a `.rs`, `.toml` or `.imp` file changed. (Checked by a job, not by `paths:`, because of Q9. `.lock` and the two files of the feature itself were added.)
- Q12 [answered] May the script be Python, with only its standard library? The other scripts are bash. (asked in: refine) → Python is fine.
- Q13 [answered] May Claude write the job that posts the comments, given the no-upload rule in the user's `CLAUDE.md`? (asked in: refine) → Yes: the user added an exception for workflow files with steps that post to the pull request they run for.

## Design

### Terms

- **Benchmark:** one call of one IMP function from a host, with fixed arguments.
- **Base:** the target branch of the pull request, normally `main`, without the pull request.
  **Head:** the same branch with the pull request merged into it.
- **Metric:** a number measured for a benchmark. For now only `instructions`.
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
`n/a` first; within the last, by name. Example, with invented numbers:

| Benchmark | Metric | Base | Head | Change | |
|---|---|---:|---:|---:|---|
| `matmul/naive_matmul/u30_v30_w30` | instructions | 100,000,000 | 103,000,000 | +3.00% | regression |
| `stencil/stencil/arr64x64_w3x3` | instructions | 50,000,000 | 50,200,000 | +0.40% | |
| `matmul/transpose_matmul/u30_v30_w30` | instructions | 100,000,000 | 80,000,000 | -20.00% | |
| `stencil/wrapping_stencil/arr64x64_w3x3` | instructions | | 60,000,000 | | new |

| Situation | Result |
|---|---|
| Increase of exactly 1% | no regression: the limit is "more than", tested on the exact counts. So 1.004% is a regression, although it is shown as +1.00% |
| Benchmark only in head, or only in base | `new` or `removed`; never a regression |
| Base count is 0 | change shown as `n/a`; a regression if head is not 0 |
| One benchmark of base does not build, crashes, or gives a result that cannot be read | that row is marked `base failed`, never `new`, and is not a regression; the others are compared; the job succeeds |
| Nothing of base can be built or read | report without a base, saying why; the job succeeds |
| Base and head use different versions of Gungraun | report without a base, saying why: only the runner for head is installed |
| Head does not build, a benchmark of it crashes, or its results cannot be read | the job fails: this is an error, not a regression. The normal comment then says so, instead of showing an old table |
| Regression | the job succeeds |

The first pull request, which adds the benchmarks, has no base: all its benchmarks are `new`.

### Where it is reported

- **Job summary:** always the full table.
- **Normal comment:** one per pull request with the full table, updated on every push, also if
  something regressed. It names the commit it is about.
- **Review comment:** only for a regression. It lists the regressions. It must belong to a file, so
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
- the workflow file and the comparison script, so that a change to them is tried out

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
IMP needs neither. A script compares two source directories and prints the same table as CI, so the
CI job is little more than a call of that script.

### Fewer review threads later

If resolving the same regression after every push is a nuisance: open a thread only if a benchmark
regresses that was not reported before, or its increase is more than 1 percentage point above the
one last reported. The comparison then needs the earlier threads as input. A comment at the place
where the text of the review comment is made must mention this option.

### Other metrics later

Measuring and comparing are separate. Measuring gives records of benchmark, metric and value; the
comparison knows only these and a limit per metric. A new metric is a new source of records and a
limit.

| Metric | Possible source |
|---|---|
| Allocations, bytes allocated | DHAT, through Gungraun; works without `imp::stats`, which needs `debug_assertions` |
| LLVM instructions, AST nodes | the compiler's output for the `.imp` file, without running it |
| Runtime | another tool; needs repeated, alternating runs and a limit above the noise |

### History later

A separate job on `main` could store the counts after every merge, for a graph over time. It would
show small increases that add up, which a comparison with the current `main` does not. Pull requests
would still measure both sides; a new toolchain is then a step in the graph, not a false regression.

### Limitations

- Instruction counts do not show most effects of caches, memory bandwidth and instruction latency.
  Fewer instructions can be slower.
- Only functions and sizes with a benchmark are seen.
- Small increases below the limit, one pull request after another, are never reported.
- Both sides use the same installed Rust and LLVM. A pull request that moves to another major version
  of LLVM cannot build its base, so it gets a report without one.
- A change in Rust code of `imp`, or a new version of a dependency, counts like one in the compiler.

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
  paths of different length gave the same four counts, so an unchanged program shows +0.00%.
- **The result is not in the count:** returning it or passing it to `mem::forget` differs by at most
  2 instructions. So a benchmark returns it, and needs no teardown.
- **Benchmark source:** the generated wrapper is included in a module `module` with
  `#[allow(dead_code)]`, as a benchmark function has the name of the IMP function it calls, and most
  of the wrapper is unused. The group is called `benches`.
- **`bench = false` on the binary** of an example with benchmarks. Otherwise `cargo bench` also
  builds `main.rs` with libtest, which rejects Gungraun's options.
- **Each benchmark is run on its own.** A panic ends the whole Gungraun binary, so the benchmarks
  after it would have no count. The script lists them with `--list --format terse` and runs each with
  its full path as the filter. Gungraun does not promise a stable `--list` format, but the version is
  pinned, and a line that cannot be parsed is an error. They run in parallel, one per CPU, since
  other processes do not change the count.
- **Each package is built on its own,** as `cargo bench` has no `--keep-going`. If one of base does
  not build, all its benchmarks in head are `base failed`, as their names in base are unknown.
- **The value** is `profiles[] | select(.tool == "Callgrind")`, `.data.total.metrics.Ir.values.new` in
  the output of `--output-format=json`. `values.old` is a previous run and is never read; the script
  also uses a new temporary `--home`. Exit status 0 with no or several lines of output is a failure:
  a filter that matches nothing also exits with 0.
- **Names:** the path `<file>::<group>::<function>::<id>` in package `<p>` becomes
  `<p>/<function>/<id>`. Two benchmarks with the same name are an error.
- **One script, `scripts/performance.py`** (see Q12), using only Python's standard library.
  Measuring and comparing are separate functions that share only the records.
- **The head's script measures both sides.** It takes two directories, so base needs no script.
  The two sides build one after the other, each in its own `target/`.
- **CI makes base with `git archive HEAD^1`** into an empty directory, after a checkout with
  `fetch-depth: 2`.
- **CI builds the runner** with `cargo install --locked gungraun-runner` in the version of
  `Cargo.lock`. This took 33 s on 16 cores. A cache or a prebuilt binary can come later.
- **Reports hold no compiler or benchmark output,** only names and fixed sentences. Output goes to the
  job log, so that text from a pull request is not posted by a job that can write.

### The script

`scripts/performance.py <base> <head> [--out <dir>] [--commit <sha>]`

Prints the table. With `--out` it also writes `report.md` and, if something regressed,
`regression.md`; it removes an old `regression.md` first. `--commit` is the commit that the texts name.
Exit status: 0 if head was measured, also with a regression; 1 if head failed; 2 for wrong usage,
or if `valgrind` or the right runner is missing. It finds the runner as Gungraun does, in `GUNGRAUN_RUNNER` or on the
`PATH`.

| Part | Content |
|---|---|
| `LIMITS` | `{"instructions": 1}`, in percent, by metric |
| `Record` | benchmark, metric, value (`None` if it failed) |
| `measure(dir)` | records, and the packages that did not build or could not be listed. Packages are the `examples/*/` with a `benches/` directory; each is built, listed and run as above |
| `compare(base, head)` | rows, sorted. Uses only records, failed packages and `LIMITS` |
| `table(rows)`, `report(...)`, `regression(...)` | the texts |

- **Regression:** `(head - base) * 100 > limit * base`, in integers. This also gives the right answer for
  a base of 0. The percentage is rounded only for display.
- **Status:** `regression`, `new`, `removed`, `base failed` or empty. A benchmark that failed in base
  and is not in head is `removed`.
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
- **Display:** a change that rounds to zero is `+0.00%`, also if it is a decrease (format `+z.2f`). Without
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
| `changes` | Checkout with `fetch-depth: 2`. `git diff --name-only --no-renames -z HEAD^1 HEAD`, so a renamed file counts under both names and no name is quoted. Sets the output `run` to `true` if a path matches the list in the Design |
| `measure` | `needs: changes`, if `run` is `true`. See below |
| `post` | `needs: [changes, measure]`, with `pull-requests: write` as its only permission. Posts the two files. See below |

Steps of `measure`:

1. Write a `report.md` with the marker, the commit and "measuring failed", so that there is one if a
   later step fails or times out. The script overwrites it. It is in a directory below `$RUNNER_TEMP`,
   as the checkout empties the workspace; base is extracted there too.
2. Checkout, Rust, LLVM and Valgrind, as in `build.yml`; then the runner, in the version
   that Python's `tomllib` reads from `Cargo.lock`.
3. Run the unit tests of the script.
4. Extract base, and run the script with `--commit ${{ github.event.pull_request.head.sha }}`. The time
   limit, 20 minutes, is on this step.
5. With `if: always()`: append `report.md` to the job summary, and upload `report.md` and
   `regression.md` as the artifact `performance`. This artifact stays within the workflow run, as the
   logs in `build.yml` do.

The job `post` runs if `!cancelled()`, `needs.changes.outputs.run == 'true'`, and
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

- **Unit tests,** `scripts/test_performance.py`, with `unittest` and without Cargo:
  - every row of the situation table in the Design that is about comparing, including exactly 1%,
    1.004%, a decrease of 0.001%, and a base of 0 with a head of 0 and of 1;
  - the example table of the Design, character for character, from its counts;
  - the order, with `n/a`, `new`, `removed` and `base failed` rows;
  - reading a `--list` line and a JSON line, and rejecting a malformed one, no line and two lines;
  - the texts: marker first, the commit, and no `regression.md` without a regression.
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

- [ ] S1: Benchmarks for `matmul` and `stencil`, as in the Design, and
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
- [ ] S2: Comparing and the texts: `LIMITS`, `Record`, `compare`, `table`, `report`, `regression`, and
  their unit tests. Files: `scripts/performance.py`, `scripts/test_performance.py`. Done when:
  `python3 scripts/test_performance.py` passes.
- [ ] S3: Measuring and the command line. Files: the same, and `scripts/README.md`. Done when: the unit
  tests pass, and with copies of the repository as base and head:
  - unchanged: four rows with +0.00%, exit status 0;
  - `naive_matmul` in head made slower: a regression, `regression.md` exists, exit status 0;
  - one benchmark of base panics: that row is `base failed`, the other three are compared;
  - `matmul.imp` of base does not compile: both `matmul` rows are `base failed`;
  - base without `benches/`: four `new` rows;
  - another Gungraun version in base's `Cargo.lock`: a report without a base;
  - one benchmark of head panics: exit status 1, and `report.md` names it.
- [ ] S4: The workflow, up to and including `measure`. Files: `.github/workflows/performance.yml`. Done
  when: it is valid YAML, and the commands of `changes` and of extracting base work locally on an existing
  merge commit or, if there is none, on `HEAD`.
- [ ] S5: The job `post`. Files: `.github/workflows/performance.yml`. Done when: it is valid YAML, and with
  the fake `gh`: without an earlier comment one is created; with one it is updated, also if it is on the
  second page; a comment with the marker by another author is ignored; a review comment is created only if
  `regression.md` exists, also on a file whose name has spaces or starts with `@`.
- [ ] S6: Documentation: a chapter on running the benchmarks, adding one, reading the report, and what
  the count does not show. Files: `docs/develop/performance.md`, `docs/SUMMARY.md`,
  `docs/develop/index.md`. Done when: `mdbook build docs` passes.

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

## Check report
