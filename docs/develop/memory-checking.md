# Memory checking

IMP's generated code uses raw pointers and explicit reference counting, so Rust's checks do not
cover it: a safe-looking Rust call can enter native code that reads outside an array or releases it
once too often. Two scripts run the tests under tools that find such errors, **AddressSanitizer**
(ASan) and **Valgrind**. Normal builds, `scripts/test.sh` and the users of IMP need neither.

## What finds what

| Mistake | Found by |
|---|---|
| Unbalanced `retain` and `release` in the AST | the balance check of the AST validator |
| Use after free, double free, access outside a buffer | ASan, Valgrind |
| Leak | `imp::stats` in JIT tests, LeakSanitizer and Valgrind in native tests |
| Array overwritten while still needed | tests that check the result |
| Read of an uninitialised element that affects a branch, address or system call | Valgrind |

**Native tests** are those of the stdlib and the examples, which link an object made by
`build_module` in their build script. **JIT tests** are the tests of `imp_lang` that load a module
with MCJIT.

## Running the scripts

```sh
scripts/memory-asan.sh                      # everything it covers
scripts/memory-asan.sh -p matmul            # one example
scripts/memory-valgrind.sh -p stdlib prod   # matching stdlib tests
```

Both take `[-p <package>]... [<test filter>]...`. A test runs if it matches any of the filters.
Without arguments a script runs everything it covers, as CI does. A package that the script does
not cover is an error, and so is a run in which no test matches.

| Tests | ASan | Valgrind | `debug_assertions` |
|---|---|---|---|
| native: stdlib, examples | yes | yes | off |
| JIT and other tests of `imp_lang` | yes | no | on |
| `imp`, with its `serde` feature | yes | no | on, then off |

The native tests run with `debug_assertions` off, so the IMP code has no debug checks and is what
release users run. With the checks on, an out-of-bounds selection would stop in `imp_rt_fail`
before the tool could see it. The Rust code is still a dev build.

`memory-asan.sh` needs the `nightly` toolchain and `llvm-symbolizer`, on the `PATH` or in
`ASAN_SYMBOLIZER_PATH`. It sets `RUSTFLAGS` and `ASAN_OPTIONS` itself.

`memory-valgrind.sh` needs `valgrind` and works on stable Rust. On Ubuntu, also install
`libc6-dbg`. Valgrind reads `VALGRIND_OPTS`:

- `VALGRIND_OPTS=--track-origins=yes` shows where an uninitialised value comes from, but is slow.
- `VALGRIND_OPTS=--num-callers=30` gives deeper stacks. The default is 6 frames.

Build output and logs are below `target/memory/`, which takes a few gigabytes.

## Reading a report

Every test runs in a process of its own. A failure then has a name and a log, a leak belongs to a
test, and an error that ends the process does not hide the results of other tests.

A script prints the number of tests that passed and failed, per part: `native`, `jit`, `imp-on`
and `imp-off` for ASan, and `valgrind`. Each failed test follows with its name, the path of its log
and an excerpt of it. It exits with 0 only if everything passed.

The logs are in `target/memory/logs/<part>/`:

| File | Content |
|---|---|
| `<binary>/<test>.log` | the output of one test, with `::` in its name written as `.` |
| `<binary>/(listing).log` | why a test binary could not list its tests |
| `results` | a `pass` or `fail` line per test |
| `cargo.log` | the output of Cargo, to look at after a build error |

A test also fails here if it fails without the tool, for example on a wrong result. The last line
of the log of a failed test is its exit status, except in `(listing).log`.

**ASan** starts its report with `ERROR: AddressSanitizer: <kind>`, such as `heap-buffer-overflow`,
`heap-use-after-free` or `attempting double-free`, and LeakSanitizer with
`ERROR: LeakSanitizer: detected memory leaks`. Stacks follow: that of the access or leak, and where
they apply, where the memory was freed and allocated. In native tests, frames in IMP code name the
function, such as `IMP_set...`. In JIT tests they show as `<unknown module>`; use the name of the
test to find the program. The excerpt that `memory-asan.sh` prints holds only selected lines, with
frames `#0` to `#4` of each stack. The full stacks are in the log.

**Valgrind** reports lines such as `Invalid read of size 8`,
`Conditional jump or move depends on uninitialised value(s)` or `... are definitely lost`, each
followed by a stack. The excerpt is the first 40 lines of the log, which hold the first report. An
exit status of 99 means that Valgrind found an error.

`<module>.ll` holds the LLVM IR of a native test before optimisation and instrumentation, so it is
not the code that the test ran. It is at:

- ASan: `target/memory/asan-native/<host>/debug/build/<package>/<hash>/out/<module>.ll`
- Valgrind: `target/memory/valgrind/debug/build/<package>/<hash>/out/<module>.ll`

With several `<hash>` directories, take the newest file. `scripts/run.sh <file.imp>` prints this IR
for a single program.

`memory-asan.sh` without filters also requires that its **self-checks** ran. These are tests that
read or write outside an array on purpose and expect ASan to report it:
`asan_reports_an_invalid_read` for the JIT and `asan_reports_an_invalid_write` for native code.
They exist only under `--cfg imp_asan`, and show that the code under test is really instrumented.

## In CI

Every pull request runs the jobs `asan` and `valgrind` of `.github/workflows/build.yml`. Each runs
its script without arguments, and uploads `target/memory/logs` as `asan-logs` or `valgrind-logs`
if it fails. The step that runs the script has a time limit of 10 minutes.

`asan` uses the nightly pinned in the workflow, so a local run with another nightly may differ.
Move the pin together with `rust-version` in `imp_lang/Cargo.toml`, which it may not fall below.

## How it works

`build_module` sets `Ctx::address_sanitizer` when the host crate is compiled with ASan, which it
reads from `CARGO_CFG_SANITIZE`. `codegen::object` then runs LLVM's `asan` pass after O2. The JIT
harness does the same under `--cfg imp_asan`, which only `memory-asan.sh` sets. The printed LLVM IR
does not change, and with the mode off the object does not either. Valgrind needs nothing from the
compiler.

## Limitations

- Except for the balance check, only the paths that the tests run are checked.
- Neither tool sees an invalid access that O2 removes: ASan instruments after O2, and Valgrind
  runs the optimised object.
- ASan misses an access so far outside its array that it lands in another live allocation. JIT
  tests with `Ctx::checks` cover the bounds of a selection.
- Under ASan, JIT tests check heap accesses but not globals, and do not look for leaks, as their
  harness leaks LLVM contexts. `imp::stats` checks their leaks.
- Valgrind does not run the tests of `imp_lang` and `imp`, so uninitialised reads are found only in
  native tests.
- Only a leak that Valgrind calls "definitely lost" fails a test, as Rust's test harness often
  causes a "possibly lost" report.
- Tests that need `debug_assertions`, such as those of matmul that read `imp::stats`, do not exist
  in the native runs. `cargo test` runs them.
- There is no time limit per test. If a run is stopped, a leak report of a test that was still
  running means nothing.
- A wrong in-place update is found only by a test that checks the result.
