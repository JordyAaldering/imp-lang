# Performance benchmarks

Every pull request that changes code is checked for performance regressions. A benchmark is one call
of one IMP function from a host, with fixed arguments. Its runtime is not measured, as that is too
noisy on shared machines. These metrics are, which are the same in every run of the same binary:

| Metric | Meaning |
|---|---|
| `instructions` | The number of instructions executed. |
| `estimated cycles` | The reads, writes and instruction fetches, weighted by where a simulated cache finds them: 1 for the first level, 5 for the last level, 35 for memory. |
| `allocations` | The number of heap allocations, also of memory that is freed again. |
| `allocated bytes` | The total size of these allocations, not the peak memory use. |

The first two come from Valgrind's Callgrind tool and the last two from its DHAT tool, through
[Gungraun](https://crates.io/crates/gungraun).

## Running the benchmarks

You need `valgrind`, and `gungraun-runner` in exactly the version of `gungraun` in `Cargo.lock`:

```sh
cargo install --locked gungraun-runner --version <version>
```

Building and testing IMP needs neither. To run the benchmarks of one example:

```sh
cargo bench -p matmul
```

This prints the counts of Callgrind, and compares them with those of the previous run. To also count
the allocations:

```sh
cargo bench -p matmul -- --tools=dhat
```

To compare two versions of the sources, as CI does, give their directories to the tool in
`tools/performance/`. From the root of the repository, this compares your working tree with `main`:

```sh
base=$(mktemp -d)
git archive main | tar -x -C "$base"
cargo run -p performance -- "$base" .
rm -rf "$base"
```

Each side is built in its own `target/` directory, which takes about 1 GB, so the first run of a new
directory builds everything. With `--out <dir>`, the tool also writes the texts that CI posts.

The counts depend on the installed Rust, LLVM and C library, for example through `malloc`. So only
compare counts from the same machine, and not your counts with those of CI.

## Adding a benchmark

Benchmarks live with their example, in `examples/<example>/benches/`. The tool and CI find every
example that has this directory, and expects its package to be named after the directory of the
example. [`matmul.rs`][matmul] is a complete one to copy.

An example that gets its first benchmark needs this in its `Cargo.toml`:

```toml
[[bin]]
name = "<example>"
bench = false      # otherwise `main.rs` is also run as a benchmark, which breaks the tool

[[bench]]
name = "<file in benches/, without .rs>"
harness = false

[dev-dependencies]
gungraun = "0.20"
```

It also needs this in its test module. Otherwise `cargo test`, which does not build the benchmarks,
warns that the dependency is unused:

```rust
use gungraun as _;
```

Follow these rules in the benchmark:

- **Include the generated wrapper** from `OUT_DIR` in a module, as the example is a binary crate
  whose `main.rs` cannot be imported.
- **Make the arguments in `setup`,** which is not counted. Do not make them random, and do not read
  files that are not in git.
- **Keep no other reference to an argument.** A clone shares its data, which prevents IMP from
  updating the array in place.
- **Unwrap the `Result`** of the call, so that a failed call does not show up as a low count.
- **Return the result,** so that dropping it is not counted. Freeing the arguments inside the call is
  counted.
- **Name it** after the IMP function, with the size of the arguments as its id, such as
  `#[bench::u30_v30_w30(...)]`. The report calls this `matmul/naive_matmul/u30_v30_w30`. The id is a
  Rust identifier, so it cannot start with a digit, and each name can occur only once in an example.
  When you change the size, change the name too.
- **List it** in `library_benchmark_group!`. A benchmark that is not listed is skipped without a
  warning.

[matmul]: https://github.com/JordyAaldering/imp-lang/blob/main/examples/matmul/benches/matmul.rs

## What CI does

The workflow `performance.yml` measures **base**, the target branch without the pull request, and
**head**, the target branch with the pull request merged into it. Both are measured in the same job,
each with its own sources: compiler, runtime, examples and benchmarks. Nothing is stored between
runs. It runs if the pull request changes a `.rs`, `.imp`, `.toml` or `.lock` file, or the workflow. A
benchmark that reads a file of another type needs that type added to the workflow.

A pull request from the repository itself gets one comment with the table, which is updated on every
push. A regression also opens a review thread, which you resolve to acknowledge it. Every later push
that still has a regression opens a new thread. A pull request from a fork gets the table only in the
summary of the job.

## Reading the report

| Benchmark | Metric | Base | Head | Change |
|---|---|---:|---:|---:|
| `matmul/naive_matmul/u30_v30_w30` | instructions | 100,000,000 | 103,000,000 | +3.00% |
| `stencil/stencil/arr64x64_w3x3` | instructions | 50,000,000 | 50,200,000 | +0.40% |
| `matmul/transpose_matmul/u30_v30_w30` | instructions | 100,000,000 | 80,000,000 | -20.00% |
| `stencil/wrapping_stencil/arr64x64_w3x3` | instructions | | 60,000,000 | |

Not shown, as they changed by less than 0.1%: 12 of 16 counts.

Regressions come first. A regression is an increase of more than 1% in the metric of that row. This is
tested on the exact counts, so a change shown as `+1.00%` can be a regression.

A row without a count of base is a new benchmark, and one without a count of head is a removed one.
If base says `failed`, the benchmark could not be built or run there, so there is nothing to compare
with.

Counts that changed by less than 0.1% are not shown, only how many there are. Unchanged code can show
such a change in `estimated cycles`, and sometimes in `instructions`, as base and head are built in
different directories. The largest seen was 0.07%.

A change of `n/a` means that the count of base is 0. If nothing in base can be compared, for example
because head uses another version of Gungraun, the report says why and shows only the counts of head.

A regression does not make the job fail. The job fails if a benchmark of head does not build, crashes
or hangs, or if head has no benchmarks. The comment then lists what failed, or only says that
measuring failed if the job stopped before the tool was done. The log of the job says why.

A run of one benchmark is stopped after 5 minutes. Building and listing the benchmarks of base, for
all examples together, is stopped after 8 minutes. The whole comparison has 20 minutes.

## What the counts do not show

- Most effects of memory bandwidth and instruction latency. `estimated cycles` only shows the effect
  of caches, in a simple model with a fixed cache size, and is not a runtime. Lower counts can be
  slower, so measure the runtime when that is what matters.
- The peak memory use. DHAT only gives it for the whole program, including `setup`.
- Functions and sizes without a benchmark.
- Small increases, each below the limit, that add up over several pull requests.
- Which part of the code caused a change. The counts include the generated code, the `imp` runtime,
  the dependencies and the memory allocator. A new version of a dependency counts like a change in
  the compiler. If a pull request changes both the compiler and an example, the report shows their
  combined effect.

Two things can leave the report out of date. Changing the target branch of a pull request does not
measure again until the next push. If a later push takes all matching changes out of a pull request,
the comment keeps the old table. It names the commit that it is about.
