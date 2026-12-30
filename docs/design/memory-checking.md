# memory-checking

**Stage:** done
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

Tools for people who work on IMP to find memory errors in generated code: AddressSanitizer
(ASan) for invalid accesses and leaks, and Valgrind for uninitialised reads. It is a
compiler-internal feature: no new syntax. Users of IMP do not need any of these tools, and the
code generated for them does not change. A "never reuse" mode, for wrong in-place updates, is
designed here but waits for static reuse.

How to run the tools and read their reports is described in
[Memory checking](../develop/memory-checking.md).

## Questions

- Q1 [answered] ASan or Valgrind first? → ASan first.
- Q2 [answered] Include a mode that never reuses an array? → Yes. Changed by Q9.
- Q3 [answered] What may normal users notice? → Nothing: no need to install ASan or Valgrind, no
  change in behaviour or performance.
- Q4 [answered] Do the native tests under ASan and Valgrind run with IMP's debug checks off, or
  both on and off? → Off only. With the checks on, an out-of-bounds selection stops at
  `imp_rt_fail` before the tool sees it.
- Q5 [answered] Does `scripts/memory-valgrind.sh` run one process per test or one per test binary?
  → One per test, several at a time.
- Q6 [answered] Does `scripts/memory-asan.sh` also run the tests of the `imp` crate? → Yes, with
  debug checks on and off.
- Q7 [answered] Is it enough to compare "never reuse" on programs written for JIT tests, or must
  the stdlib and examples also run in that mode? → JIT programs are enough. Reconsider with static
  reuse.
- Q8 [answered] Does `scripts/memory-valgrind.sh` have a time limit per test? → No, only the CI job
  has one.
- Q9 [answered] Build "never reuse" now, or with static reuse? Today `@setVxAxS` is the only
  operation that reuses memory, and existing tests already catch a wrong reuse there. → With static
  reuse.
- Q10 [answered] Does the ASan job run on every pull request from the start? → Yes, with a time
  limit. If the first runs are too slow, see Q11.
- Q11 [answered] If the ASan job is too slow on pull requests: one CI job per part, or nightly at
  once? → One job per part first, so that pull requests stay checked.
- Q12 [answered] If Ubuntu's Valgrind cannot run these binaries, is the script without a CI job
  enough? → Yes. A Valgrind built from source in CI costs more than it gives.
- Q13 [answered] Should the repository set the LLVM prefix in `.cargo/config.toml`? → No, remove the
  file; the user defines the prefix.
- Q14 [answered] Should CI keep the full logs of a failed ASan run? → Yes, upload them.
- Q15 [answered] Should CI pin a nightly (`IMP_NIGHTLY`)? → Pin it in `build.yml` only, so that CI
  stays consistent. Nothing else names the version: the script uses the installed `nightly`.
- Q16 [answered] Is Valgrind in CI a separate nightly workflow, or part of `build.yml`? → A job in
  `build.yml`, on every pull request, so that no second workflow repeats it.
- Q17 [answered] Do the jobs `asan` and `valgrind` need a time limit next to that of their test step?
  → No, the limit on the step is enough.

## Design

### Normal builds are unaffected

This is a requirement on every step:

- ASan is off by default. It is a field of `Ctx`, read when the object is made. A normal build
  contains no instrumentation, no calls to a sanitizer and no extra run-time tests.
- With it off, the IR and the object of every module are byte for byte what they were before.
- `imp` and `imp_lang` get no new dependencies and still build on stable Rust. Nightly,
  `-rdynamic` and `ASAN_OPTIONS` appear only in `scripts/memory-asan.sh`; Valgrind only in
  `scripts/memory-valgrind.sh`. `scripts/test.sh` needs none of them.
- `build_module` turns ASan on only if the host crate is itself compiled with it: the
  comma-separated list in `CARGO_CFG_SANITIZE`, which Cargo sets, contains `address`. Such a host
  already links the ASan runtime.

### What finds what

| Mistake | Found by |
|---|---|
| Unbalanced `retain` and `release` in the AST | the balance validator (exists) |
| Use after free, double free, access outside a buffer | ASan |
| Leak | `imp::stats` in JIT tests (exists), LeakSanitizer and Valgrind in native tests |
| Array overwritten while still needed | tests that check the result (exist) |
| Read of an uninitialised element that affects a branch, address or system call | Valgrind |

**Native tests** are those of the stdlib and the examples, which link an object made by
`build_module`. **JIT tests** are the `imp_lang` tests that load a module with MCJIT.

All but the first see only the paths that the tests run. Neither ASan nor Valgrind sees an invalid
access that O2 removes: ASan instruments after O2, and Valgrind runs the optimised object. ASan also
misses an access so far outside its array that it lands in another live allocation. JIT tests with
`Ctx::checks` cover the bounds of a selection.

### Choosing what to check

The tool is chosen by script, the scope by arguments, which both scripts pass on to Cargo as
package and test filters. Without arguments, a script runs everything it covers, as CI does.

```sh
scripts/memory-asan.sh                      # everything
scripts/memory-asan.sh -p matmul            # one example
scripts/memory-valgrind.sh -p stdlib prod   # matching stdlib tests
```

Without arguments, the scripts cover:

| Tests | ASan | Valgrind | `debug_assertions` | Leaks found by |
|---|---|---|---|---|
| native: stdlib, examples | yes | yes | off | LeakSanitizer, Valgrind |
| JIT: `imp_lang` | yes | no | on | `imp::stats` |
| `imp`, with its `serde` feature | yes | no | on and off | LeakSanitizer |

Two mistakes are errors, not a clean run: a package that the script does not cover, and filters
that match no test in the whole run. Cargo exits with 0 in the second case, so the script counts
the tests itself.

Both tools run every test in its own process, several at a time. A failure then has a name and a
log of its own, a leak belongs to a test, and one error does not hide the others: ASan ends the
process at the first error, and with it every other test in that process.

### Debug checks

The native tests (stdlib and examples) run with `debug_assertions` off under both tools, by
`CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false` in the scripts. This tests the IMP code that release
users run; the Rust code is still a dev build. All 169 tests pass this way without a tool. The
three matmul tests that read `imp::stats` do not exist then; `cargo test` still runs them in the
normal job. The tests of `imp` run both ways, because `imp` itself contains code that depends on
`debug_assertions`. The JIT tests keep `debug_assertions` on, because their harness reads
`imp::stats`; each test chooses `Ctx::checks` itself.

### ASan

LLVM's `asan` pass runs after O2, on the module that becomes the object or is loaded by the JIT.
The printed IR (`-b codegen::llvm`) does not change. Found with a prototype:

- The pass skips functions without the attribute `sanitize_address`, without a warning. The
  attribute is added to every defined function first.
- `cfg!(sanitize = "address")` is unstable, and in `imp_lang` would describe the build script.
  Hence `CARGO_CFG_SANITIZE`.
- ASan names functions in a report only if it finds a program `llvm-symbolizer`, on the `PATH` or in
  `ASAN_SYMBOLIZER_PATH`. It is part of LLVM, and `scripts/memory-asan.sh` requires it.
- Cargo needs `--target`: proc macros cannot be built with sanitizers.
- MCJIT finds the ASan runtime only if the test binary exports it (`-rdynamic`). It cannot resolve
  `__start_asan_globals` and `__stop_asan_globals`, which a linker defines, and then leaves every
  external call at address 0. The harness therefore deletes the only users of these symbols,
  `asan.module_ctor` and, in a module with globals, `asan.module_dtor`, together with `llvm.used`,
  `llvm.global_ctors` and `llvm.global_dtors`. Globals are then not checked in JIT tests; heap
  accesses are.
- `abort_on_error=1` is needed by the tests that expect an abort: by default ASan exits with
  status 1 instead. `allocator_may_return_null=1` is needed by `allocation_failure_aborts`. So the
  JIT tests run with
  `ASAN_OPTIONS=abort_on_error=1:allocator_may_return_null=1:detect_leaks=0`, and the native tests
  and those of `imp` with `ASAN_OPTIONS=abort_on_error=1:detect_leaks=1`.
- `imp_lang` has no build script, so its JIT harness cannot read `CARGO_CFG_SANITIZE`. It uses
  `--cfg imp_asan`, which only `scripts/memory-asan.sh` sets, together with the sanitizer. With the
  cfg but no sanitizer, the ASan runtime is missing and the run fails. With the sanitizer but no
  cfg, the code would be silently unchecked, so an unfiltered run of the script requires that a
  test that exists only under `imp_asan`, and reads outside an array on purpose, has run.
- The native tests need the same guard: if `build_module` stopped seeing the sanitizer, they would
  pass without checking any IMP code. So a test in `stdlib`, also only under `imp_asan`, writes
  outside an array through `set` in a child process and expects ASan's report from `IMP_set...`.
  All crates get their object from `build_module`, so one test is enough.
- Reports from JIT tests show IMP frames as `<unknown module>`, so they do not name the IMP
  function. Reports from native tests do.
- `boxed_scalar_is_freed` and `empty_array_is_freed` free twice on purpose and expect glibc's
  `double free`. ASan writes `double-free`.
- Leak detection is on for native tests and off for JIT tests, whose harness leaks LLVM contexts.

With these changes all `imp_lang` unit tests and golden cases, the 169 native tests with debug
checks off, and the tests of `imp` with them on and off passed without a report.

### Valgrind

Valgrind needs no change to the compiler. Tried with version 3.28.1 on the stdlib and example tests:

- Only leaks that are "definitely lost" may fail the run (`--errors-for-leak-kinds=definite`). By
  default "possibly lost" counts too, and Rust's test harness causes such a report in most runs.
- Valgrind runs the threads of a process one after the other, so with one process per test the
  run is also much faster.
- `--track-origins=yes` is off by default, because it is slow and only adds detail to a report. To
  get it, set `VALGRIND_OPTS`, which Valgrind reads itself.
- The script has no time limit per test. A test that is killed can report a false leak, because the
  only pointer to an array may be in a register. If the CI job is cancelled at its time limit, leak
  reports of the tests that were running mean nothing.

Run this way, one test per process, all native tests passed without an error, with debug checks on
(172 tests) and off (169). With them off, as the script runs them, the slowest test (potts) took 30
seconds and the whole run 45 seconds, 7 tests at a time. With them on, conway took almost 5 minutes.

### Later, with static reuse

Not part of this feature, but for the design of a phase that proves reuse at compile time:

- **Never reuse:** a mode of `Ctx`, with a flag of the `imp_lang` command, in which every operation
  that can reuse memory copies instead. The result of a program must not change. It finds an array
  that is overwritten while still needed, and old elements left in a reused buffer. Together with
  ASan it also turns a count that is too low into a use after free. It is worth building once a
  second operation reuses memory: for `@setVxAxS` alone, 11 existing tests fail if it always reuses.
  Decide then whether the stdlib and examples also run in it, since their results are not all known.
  A prototype took the copying path of `FunGen::set` out into a helper and ran small programs in
  both modes (alias, tuple component, capture, `fold` and `while` accumulators, recursion). Such a
  test must also check `imp::stats`, or a program that never reuses memory proves nothing.
- In debug builds, check that the count is 1 wherever the run-time test was left out.
- When checking with Valgrind, mark a reused buffer as uninitialised, if its new contents do not
  depend on the old ones.

### Rejected

- **Instrumenting always, or behind a run-time switch:** it would cost every user performance.
- **A Cargo feature for ASan or Valgrind:** Valgrind needs nothing compiled in. ASan also needs
  `-Zsanitizer=address`, nightly and `--target`, which a feature cannot set, so the two switches
  could disagree: a link error, or generated code that is silently unchecked. Cargo also unifies
  features across a build, and there is no dependency to make optional. Reconsider for an
  optional dependency, such as a crate for Valgrind's client requests.
- **MemorySanitizer instead of Valgrind:** needs an instrumented Rust standard library.
- **A separate leak job:** the native tests have no leaks, so the ASan job checks this too.

## Plan

Every step keeps `scripts/test.sh` passing on stable Rust. The compiler changes, both
self-checks and the runner were tried in a prototype; what is stated as a fact below was observed there.

### Decisions

- **No new pass, AST node or invariant.** The mode is a field of `Ctx`, as `checks` and `stats`
  are. Only `codegen::object` reads it.
- **One function optimises a module:** `codegen::object::optimise(module, machine, ctx)` runs
  `default<O2>` and then, with `ctx.address_sanitizer`, adds the attribute and runs `asan`.
  `object::emit` and the JIT harness both call it. Today the harness repeats the O2 call, so
  the two could drift apart.
- **The clean-up for MCJIT stays in the harness.** An object needs the constructor and destructor.
- **Script arguments are `[-p <package>]... [<test filter>]...`.** Any other option is an error, as
  is a package outside the script's list. Filters go to the test binaries after `--`; several
  filters mean "any of them".
- **Both scripts pass `--tests`,** so doctests do not run. There are none today.
- **`memory-asan.sh` runs three parts at once:** native, JIT, and `imp` (debug checks on, then
  off, as `imp-on` and `imp-off` in logs and results). They need different `RUSTFLAGS` or `ASAN_OPTIONS`, and separate target directories, as Cargo
  locks one. The three take about 1.6 GB, Valgrind's another 0.9 GB, all below `target/memory/`.
- **The script uses the toolchain `nightly`.** Only `build.yml` pins a version, which it makes
  available under that name. The script tests
  for it with `rustup run`, because `cargo +<toolchain>` tries to download a missing one.
- **One runner for both tools,** `scripts/memory-runner.sh`. Cargo builds the test binaries and calls
  it for each of them. The scripts set it with `--config 'target.<triple>.runner=["<path>"]'`: the
  environment variable would split a path at its spaces. It does not source `lib.sh`, which changes
  directory, because tests read files relative to their package. Totals come from its results file,
  not from libtest's `test result` lines, which are missing when a process dies.

### Header changes

`codegen::object`, first paragraph and a new edge case:

```rust
//! Parses `codegen::llvm`'s IR, optimises it with LLVM's `default<O2>` pipeline, and writes a
//! native object for `ctx.target` (the host when `None`), position independent. With
//! `ctx.address_sanitizer`, the optimised module is instrumented for AddressSanitizer.
//!
//! - With `ctx.address_sanitizer`, every defined function gets the attribute `sanitize_address`
//!   before LLVM's `asan` pass, which skips a function without it. The pass runs after O2, so an
//!   invalid access that O2 removes is not reported. The object needs the ASan runtime, which a
//!   host compiled with ASan links.
```

Its Implementation section adds: "`optimise` is shared with the JIT harness of `codegen::llvm`, so
tests run the code that an object holds."

`build.rs`, end of the first paragraph: "A host compiled with AddressSanitizer gets an instrumented
object." `test_jit.rs` describes `imp_asan` and the clean-up.

### Test plan

- S0: no new tests; the output is identical.
- S1: `object.rs`: the object of a program that reads an array contains the bytes `__asan_report_load`
  with the mode on and not with it off. `build.rs`: `has_address` on `address`, `address,leak`, `leak`,
  `hwaddress` and the empty string.
- S2: `asan_reports_an_invalid_read`, only under `imp_asan`: `sel_at(Ctx::new("IMPtest"), vec![2, 0])`
  expects `heap-buffer-overflow`.
- S2a: `asan_reports_an_invalid_write` in `test_stdlib.rs`, only under `imp_asan`: a child process
  calls `set_usize_i32_i32` with index 3 on 3 elements. Its stderr must contain
  `heap-buffer-overflow` and `in IMP_set`.
- S3, S7: the commands in their "Done when".

**Identical output** (S0, S1). Before the step, copy `target/debug/imp_lang` to the scratchpad.
After it, run the old and the new binary with `-o` on every `.imp` file in `examples/`,
`imp_lang/tests/codegen/llvm/` and `imp_lang/tests/refcount/`, and on the generated `stdlib.imp` below
`target/debug/build/`, once without flags and once with `--checks --stats --debug-print`. Use a
separate output directory per input and flag set, as `-o` names files after the source. Exit codes
and the `.ll`, `.o` and `.rs` files must be equal.

### Steps

S4 and S5 ("never reuse") were dropped; see Q9.

- [x] S0: Refactor, no change in output. Extract `optimise(module: &Module, machine: &TargetMachine,
  ctx: &Ctx)` from `object::emit` and call it in `test_jit::load`. Files: `codegen/object.rs`,
  `codegen/llvm/test_jit.rs`. Done when: the output is identical and `scripts/test.sh` passes.
- [x] S1: ASan for objects. `Ctx::address_sanitizer`; `optimise` adds the attribute to every function
  with a body and runs `asan` after O2; `build_module` sets the field with
  `has_address(list: &str) -> bool`, which splits `CARGO_CFG_SANITIZE` at commas and looks for exactly
  `address`. Files: `driver.rs`, `build.rs`, `codegen/object.rs`. Done when: its tests pass, the
  output with the mode off is identical, and matmul links and passes under ASan:
  `ASAN_OPTIONS=abort_on_error=1 RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/memory/asan-native
  cargo +nightly test --tests --target <host> -p matmul`.
- [x] S2: ASan for the JIT. `load` sets the field to `cfg!(imp_asan)`; then, after `optimise`, it
  deletes the globals `llvm.used`, `llvm.global_ctors` and `llvm.global_dtors`, and after those the
  functions `asan.module_ctor` and `asan.module_dtor`, each if present. `assert_data_freed` expects
  `double-free` under `imp_asan`. `Cargo.toml` gets
  `[lints.rust] unexpected_cfgs = { level = "warn", check-cfg = ['cfg(imp_asan)'] }`. Files:
  `codegen/llvm/test_jit.rs`, `codegen/llvm/fundef.rs`, `imp_lang/Cargo.toml`. Done when:
  `scripts/test.sh` passes without a new warning, and so do all `imp_lang` tests, including
  `asan_reports_an_invalid_read`, with the `jit` settings from the table in S3, given by hand.
- [x] S2a: The self-check for native tests, `asan_reports_an_invalid_write`, and the `[lints.rust]`
  entry of S2 in `stdlib/Cargo.toml`. Files: `stdlib/Cargo.toml`, `stdlib/src/test_stdlib.rs`. Done
  when: `scripts/test.sh` and `cargo test -p stdlib` pass without a new warning; and with the command
  of S1 for `-p stdlib`, plus `--cfg imp_asan` in `RUSTFLAGS` and
  `CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false`, the test passes, and fails with the field forced to
  false in `build_module` (undone afterwards).
- [x] S3: `scripts/memory-asan.sh` and the runner.

  The **runner** gets a test binary and its arguments from Cargo, and from the script, through the
  environment, the tool (`asan` or `valgrind`), the part's log directory and the number of processes.
  It lists the tests with `<binary> <args> --list --format terse`, and runs each as
  `<binary> <test> --exact` with `xargs -P`. Logs are `target/memory/logs/<part>/<binary>/<test>.log`,
  with `::` as `.`. It adds a line `pass <binary> <test>` or `fail <binary> <test> <log>` to
  `logs/<part>/results`. If listing fails, the line is `fail <binary> (listing) <log>`. A test whose process succeeds without
  `1 passed` in its output is not recorded if the log contains `1 ignored`, and fails otherwise. The
  exit status of a failed test is appended to its log. The runner exits with 1 if a test failed.

  The **script** runs, for each part,
  `cargo +nightly test --locked --no-fail-fast --tests --target <host>` with its own
  `CARGO_TARGET_DIR`, `target/memory/asan-<part>` (`imp-on` and `imp-off` share one). It empties the log directories of
  the parts it runs first. It takes the symbolizer from `ASAN_SYMBOLIZER_PATH` or else from the
  `PATH`, and stops with an error if there is none.

  | Part | Packages | `RUSTFLAGS` | `ASAN_OPTIONS` | `debug_assertions` |
  |---|---|---|---|---|
  | native | `stdlib` and every `examples/*/Cargo.toml` | `-Zsanitizer=address --cfg imp_asan` | `abort_on_error=1:detect_leaks=1` | off |
  | jit | `imp_lang` | as native, and `-Clink-arg=-rdynamic` | `abort_on_error=1:allocator_may_return_null=1:detect_leaks=0` | on |
  | imp | `imp --features imp/serde` | `-Zsanitizer=address` | as native | on, then off |

  Packages select the parts. Each part gets `nproc` divided by the number of selected parts, but
  at least 1, for `CARGO_BUILD_JOBS` and for its tests. The script prints:
  - the toolchain's `rustc --version`, so that a difference from CI is visible;
  - per part, the number of tests that passed and failed;
  - per failed test, its name, its log, and from the log every line that contains `ERROR:` or
    `panicked at`, `leak of`, `created by`, `freed by`, `allocated by` or starts with `READ of` or
    `WRITE of`, the three lines after `panicked at`, and frames `#0` to `#4` of each stack; if there are none, the last 10 lines;
  - for a part that failed without a recorded failure, such as a build error, Cargo's `error` lines
    or else the last 20 lines of its output.

  It fails if a part fails, if no test ran in any part, or if there was no filter and a self-check
  did not run: `asan_reports_an_invalid_read` when `imp_lang` was selected,
  `asan_reports_an_invalid_write` when `stdlib` was. `scripts/README.md` lists what the script needs
  (nightly, `llvm-symbolizer`) and says that CI pins its nightly in `build.yml`.

  Files: `scripts/memory-asan.sh`, `scripts/memory-runner.sh`, `scripts/README.md`. Done when: it passes; `-p matmul` runs only the
  native part; `-p nosuch`, `--release` and the filter `nosuchtest` are errors; without a
  nightly toolchain it says so and downloads nothing; without a
  symbolizer it says so; the time of a run from empty target directories on 4 cores
  (`taskset -c 0-3`) is in the Implementation log; and, each undone afterwards:
  - with the field forced to false in `build_module`, `asan_reports_an_invalid_write` fails;
  - with an extra `release` in the copying path of `FunGen::set`, it names every failed test, and
    passed and failed tests add up to the number in a clean run;
  - a test in stdlib that calls `std::mem::forget` on an `ImpArray` is named as a leak.
- [x] F1: Nits and fixes collected from the checks of S0 to S3 (see the Check report).
  - S1.1: `address_sanitizer_instruments_the_object` also passes when no function is instrumented,
    since `asan.module_ctor` always refers to `__asan_init`. Search for `__asan_report_load`
    instead of `__asan_`, and correct the test plan for S1.
  - S1.2: rustfmt `imp_lang/src/codegen/object.rs`.
  - S2.1: The doc comment of `asan_reports_an_invalid_read` in `codegen/llvm/fundef.rs` refers to
    "the same index" without naming one. Name `[2, 0]` and the shape `[2, 3]`.
  - S2.2: Rewrap the doc comment of `assert_data_freed` in `codegen/llvm/fundef.rs` (a line of 121
    characters) and line 2 of `codegen/llvm/test_jit.rs` (101 characters).
  - S2a.1: In `asan_reports_an_invalid_write` (`stdlib/src/test_stdlib.rs`), the assertion message is
    empty when the object is not instrumented. Add text that says there is no ASan report.
  - S3.1: `memory-runner.sh` drops a test that exits with 0 without printing `1 passed`. Drop it only
    if its log contains `1 ignored`; otherwise record `fail`. Correct the runner's text in S3 too.
  - S3.2: The excerpt of `memory-asan.sh` leaves out the cause. Print the lines after `panicked at`,
    and also match `freed by|allocated by|^(READ|WRITE) of`. Correct the script's text in S3 too.
  - S3.3: `memory-runner.sh` appends the exit status of a failed test to its log.
  - S3.4: `memory-asan.sh` rejects an empty argument, which now counts as a filter and so turns off
    the requirement that the self-checks ran.
  - S3.5: `memory-asan.sh` accepts a directory as `ASAN_SYMBOLIZER_PATH`; test `-f` as well.
- [x] F2: Nits from the check of F1 (see the Check report).
  - F1.1: The excerpt of `memory-asan.sh` drops the headers of leak and thread stacks. Also match
    `leak of|created by`, and correct the script's text in S3.
  - F1.2: `memory-asan.sh` accepts a relative `ASAN_SYMBOLIZER_PATH`, which then fails in the tests.
    Resolve it with `realpath -s`, which keeps the name of a symlink.
  - F1.3: `memory-runner.sh` starts a new line before `exit status` if the log does not end in one.
- [x] S6: ASan in pull-request CI: a job `asan` next to `build`, with the same checkout and LLVM steps,
  `dtolnay/rust-toolchain@master` with a pinned nightly, symlinked as the toolchain `nightly`,
  `ASAN_SYMBOLIZER_PATH=/usr/lib/llvm-23/bin/llvm-symbolizer`, and a time
  limit on the test step only (Q17). Pin the nightly that S3 passed with. A comment at the pin says
  to move it together with `rust-version` in `imp_lang/Cargo.toml`, which it may not fall below. Files:
  `.github/workflows/build.yml`. Done when: the file parses as YAML and the job `build` is unchanged.
  The user confirms on a pull request that the job passes, and judges its run time. If it is too slow,
  split it into one job per part (`-p`).
- [x] S6a: Refactor, no change in behaviour: move from `memory-asan.sh` to `scripts/lib.sh` what S7
  needs too: `memory_args` (packages and filters, rejecting other options), `memory_check_packages`
  (against a list of allowed ones) and `memory_summary` (counts and failures from the results files;
  how to shorten a log is an argument). Files: `scripts/lib.sh`, `scripts/memory-asan.sh`. Done when:
  a full run of `memory-asan.sh` passes with the same number of tests as before, and its argument
  errors from S3 are unchanged.
- [x] F3: Nits and fixes from the checks of S6 and S6a (see the Check report).
  - S6.2: `memory-asan.sh` finds no `^error` lines in CI, where `CARGO_TERM_COLOR=always`. Export
    `CARGO_TERM_COLOR=never` in the script, and print the `-->` lines too, for the file and line.
  - S6a.1: `memory_summary` relies on the caller to empty each part's log directory and create
    `results`. Move those lines from `memory-asan.sh` to a helper `memory_reset_logs <part>...` in
    `scripts/lib.sh`, which S7 uses too, and correct the comment on `MEMORY_LOGS`.
  - S6a.2: `memory_check_packages` accepts `-p "conway kmeans"` as one package. Compare with each
    allowed name instead of searching for a substring.
  - S6a.3: S7 needs the list of stdlib and example packages, which `memory-asan.sh` still builds
    itself. Move it to `scripts/lib.sh`.
  - S6.1: Delete `.cargo/config.toml` (user decision: a prefix for one system does not belong in the
    repository; the user defines it). Without it, `llvm-sys` looks for `llvm-config-23` or
    `llvm-config` on the `PATH`. Say in the README's build instructions, or in `docs/develop/` if it
    has none, that `LLVM_SYS_231_PREFIX` is needed when LLVM 23 is not on the `PATH`. Set it to
    `/usr/lib/llvm-23` for both jobs, at the workflow level of `build.yml`. Correct the sentence in
    `docs/design/llvm-codegen.md` that names the file.
  - S6.3: When the job `asan` fails, upload `target/memory/logs` with `actions/upload-artifact`
    (user decision).
  - S6.5: Remove `IMP_NIGHTLY` (user decision: the pinned version is named in `build.yml` only). The
    script always uses the toolchain `nightly`. `build.yml` keeps its pin and the comment on
    `rust-version`, and makes the pinned toolchain available to the script under the name `nightly`
    (for example with `rustup toolchain link`). Correct `scripts/README.md`, the Plan's decision on
    `IMP_NIGHTLY` and the text of S3 and S6.
  - Done when: `scripts/test.sh` passes with `LLVM_SYS_231_PREFIX` unset and `llvm-sys` rebuilt;
    a full run of `memory-asan.sh` passes with the same number of tests as before; `build.yml`
    parses as YAML; and `IMP_NIGHTLY` is left only in the reviews, log and reports.
- [x] F4: Nits from the check of F3 (see the Check report).
  - F3.1: The job `asan` keeps `timeout-minutes: 15` (user decision: it also installs LLVM and Rust).
    Overtaken by Q17: the job has no limit.
    Correct the rule in the text of S6.
  - F3.2: Put `timeout-minutes: 10` on the step "Test under AddressSanitizer" in `build.yml`. A step
    that times out counts as a failure, so the logs are still uploaded.
  - F3.3: Say in S8 that its workflow sets `LLVM_SYS_231_PREFIX: /usr/lib/llvm-23`, as `build.yml`
    does, and uploads its logs when it fails.
  - F3.4: `memory_summary` in `scripts/lib.sh` also prints the `-->` lines of warnings. Print only
    the first `-->` line after each `^error` line.
  - F3.5: Rewrap the lines over 100 characters in `scripts/memory-asan.sh`.
  - Done when: a fake `cargo.log` with a warning before an error shows only the error and its
    location; a log without `^error` lines still shows its last 20 lines; a full run of
    `memory-asan.sh` passes with the same number of tests as before; and `build.yml` parses as YAML.
- [x] S7: `scripts/memory-valgrind.sh`, on stable Rust, with
  `CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false`, `--locked --tests --no-fail-fast`, target directory
  `target/memory/valgrind` and the runner of S3, `nproc` tests at a time. For `valgrind` the runner
  puts `valgrind --quiet --error-exitcode=99 --leak-check=full --errors-for-leak-kinds=definite
  --show-leak-kinds=definite` in front of the binary, and `--num-callers=6` in front of the user's
  `VALGRIND_OPTS`. The script checks its arguments as S3's does
  (stdlib and examples only) and that `valgrind` exists. It reports as S3's does, but prints the first
  40 lines of a failed test's log. It uses the functions of S6a. Defects out of
  scope go to `TODO.md`. Files: the script, `scripts/memory-runner.sh`, `scripts/README.md`. Done
  when: `memory-asan.sh` still passes in full; all 169 tests pass or every report is classified;
  `-p stdlib prod` runs exactly 3 tests; `-p imp_lang` and the filter `nosuchtest` are errors; and a
  planted `fn bad(f64[n] a) -> f64 { @selVxA([n], a) }` in `matmul.imp`, called from a test, fails it
  with `Invalid read` (removed again afterwards).
- [x] S8: Valgrind in CI: a job `valgrind` in `.github/workflows/build.yml`, next to `asan`, on every
  pull request (user decision, after the check of S8: no separate workflow that repeats `build.yml`,
  so no nightly or manual run). It has the setup steps of the job `build`,
  `apt-get install valgrind`, `timeout-minutes: 10` on the test step (Q17), and uploads its logs
  when it fails. The artifacts are `asan-logs` and `valgrind-logs`, as names must be unique in a run.
  Done when: the file parses as YAML. The user confirms on a pull request that the job passes.
  Ubuntu's Valgrind may be older than the 3.28.1 used here and report differently. If it cannot run
  these binaries, drop the job and keep the script.
- [x] F5: Nits and fixes from the checks of S7 and S8 (see the Check report).
  - S7.1: `ulimit -c 0` in `scripts/memory-runner.sh`, before the test runs. Otherwise Valgrind
    writes a `vgcore.<pid>` file into the package's directory when a test dies from a signal.
  - S7.2: The 40 lines that `scripts/memory-valgrind.sh` prints of a failed test's log cut off the
    allocation stack. Shorten the stacks with `--num-callers` in the runner (user decision).
  - S8.1: Say in S8 that the user's manual run follows the merge: GitHub offers `workflow_dispatch`
    and runs `schedule` only for a workflow file on the default branch.
    Overtaken by Q16.
  - S8.2: Add to S9 that it documents this limit: GitHub disables scheduled workflows in a public
    repository after 60 days without activity, so the nightly check can stop unnoticed.
    Overtaken by Q16.
- [x] F6: Fixes from the check of F5 (see the Check report; user decisions).
  - F5.1: `--num-callers=6` instead of 8 in `scripts/memory-runner.sh`, so that the 40 printed lines
    reach the allocation site of a use after free that is read from the test itself. Correct the
    comment there.
  - F5.2: The runner passes this default in front of the user's `VALGRIND_OPTS`, not on the command
    line, so that the user's value wins. Say in the header of `scripts/memory-valgrind.sh` that
    `VALGRIND_OPTS=--num-callers=30` gives deeper stacks.
  - F5.3: Add the default to the runner's Valgrind command in the text of S7.
  - Done when: for a planted read after free in a test, the first 40 lines of the log show the
    test's own frame in the allocation stack (planted code removed again); with
    `VALGRIND_OPTS=--num-callers=30` the same log has deeper stacks; and full runs of
    `memory-valgrind.sh` and `memory-asan.sh` pass with the same number of tests as before.
- [x] S9: Rewrite `docs/develop/memory-checking.md` to describe what exists: what finds what, how to
  run the scripts, how to read a report, and the limits from the Design. Link it from
  `docs/develop/index.md`, and add the field to any list of `Ctx` fields in `docs/` and
  `README.md`. Done when: `mdbook build docs` passes and no text calls it a proposal.
  Also update the feature's row in `docs/design/_index.md`, which says "in design".
- [x] F7: Fixes from the check of S9 (see the Check report). Docs only, in
  `docs/develop/memory-checking.md` unless named otherwise.
  - S9.1: `<module>.ll` is the LLVM IR of a native test before optimisation and instrumentation, not
    the code that the test ran. Say so, and give the path pattern below `target/memory/`.
  - S9.2: Neither tool sees an invalid access that O2 removes: ASan instruments after O2, and
    Valgrind runs the optimised object. Correct this in the chapter and in the Design ("What finds
    what").
  - S9.3: Add `<binary>/(listing).log` to the table of logs. It has no exit status as last line.
  - S9.4: Say that `memory-asan.sh` prints an excerpt with shortened stacks, and that the full stacks
    are in the log.
  - S9.5: Wrap the chapter at 100 characters.
  - Done when: every statement above matches the scripts and the code, and `mdbook build docs` passes.
- [x] F8: Fixes from the check of the whole feature (see the Check report; user decision to include
  the links).
  - Feature.1: `export CARGO_TERM_COLOR=never` in `scripts/lib.sh`, with a comment that says why:
    colour codes stop the scripts' `error` patterns from matching, and `dtolnay/rust-toolchain` sets
    `always` in CI. Remove the export and its comment from `scripts/memory-asan.sh` and
    `scripts/memory-valgrind.sh`.
  - Feature.2: The README's section Testing is now the chapter `docs/develop/testing.md` (moved by
    the user). Point the links to the README's `#testing` there, and correct the text around them
    that names the README: `docs/glossary.md` (three), `docs/develop/conventions.md`,
    `docs/design/_index.md` (three), `docs/design/scp-integration-tests.md` and
    `docs/design/integration-tests.md`. Use relative links. Do not change the chapter or the README.
  - Feature.3: In `stdlib/src/test_stdlib.rs`, the child of `asan_reports_an_invalid_write` marks
    itself non-dumpable before the invalid write, with the same `prctl` call as `disable_core_dump`
    in `imp_lang/src/codegen/llvm/test_jit.rs`. That function is private to the tests of another
    crate, so repeat it.
  - Done when: with `CARGO_TERM_COLOR=always` set by the caller, `check.sh` prints a type error
    planted in `imp_lang`, and `test.sh` prints one planted in a test of `imp_lang` (planted code
    removed again); `grep -rn '#testing' docs README.md` finds only this document;
    `mdbook build docs` passes; `memory-asan.sh -p stdlib` passes and adds no entry to
    `coredumpctl`; and `test.sh` passes.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-30

Verdict: revise (the approach is sound; the gaps are in script scope and failure policy)

Checked against the code and with a toy crate on the installed nightly (1.103). I did not run the prototype or the IMP test suites under either tool.

Findings (most important first):
1. [gap] ASan: `abort_on_error=1` is missing from the prototype's requirements. ASan exits with status 1 by default (confirmed), but `assert_aborts` requires signal 6. Without the option, `boxed_scalar_is_freed` and `empty_array_is_freed` fail even with the `double-free` spelling accepted. Only the old proposal names it. Suggested change: list the full `ASAN_OPTIONS` for the native and the JIT run.
2. [gap] Choosing what to check: the tests of the `imp` crate (32, many on the unsafe code in `rt.rs` and `desc.rs`) are never mentioned. "Everything it covers" names no crates for ASan, and `imp` is neither "native (stdlib and examples)" nor "JIT". Suggested change: a table of crate against tool, debug checks and leak detection, including `imp` and its `serde` feature.
3. [gap] Choosing what to check: behaviour is undefined for a filter that matches nothing and for a package a script does not cover (`memory-valgrind.sh -p imp_lang`). Cargo exits 0 when nothing matches (confirmed), so a typo looks like a clean run. S3 makes it an error, but the design does not, and S7 does not mention it. The Valgrind runner sees one binary at a time, so only the outer script can detect it. Suggested change: make both cases errors over the whole run.
4. [gap] ASan: the design does not say how the JIT harness learns that ASan is on. `CARGO_CFG_SANITIZE` exists only in build scripts, and `imp_lang` has none. S2 uses `--cfg imp_asan`, a second switch beside `-Zsanitizer=address`. That is the "two switches could disagree" problem for which a Cargo feature is rejected. Suggested change: move the choice into Design, and say what catches a mismatch in each direction.
5. [ambiguity] Valgrind: "a test that is killed by a time limit" does not say whether the script has a limit, its value, or whether a timeout fails the run. Conway needs almost 5 minutes. Suggested change: state the limit (or "none") and that a timeout fails the run under its own message.
6. [gap] Never reuse: "a test compiles a program in both modes" does not say which programs. As the mode is unreachable from `build_module`, the stdlib and examples are never compared, only programs written for JIT tests. Suggested change: state this limit, and move S5's list (aliases, tuple components, captures, `fold` and `while` accumulators, recursion) into Design.
7. [gap] What finds what: the limits of ASan are missing. It runs after O2, so an invalid access that O2 removes is not reported. An index far outside its array can land in another live allocation, past the redzone, and is missed too. This matters because Q4 turns the bounds checks off. Suggested change: add both limits, and say that the JIT tests with `Ctx::checks` cover bounds.
8. [inconsistency] What finds what: the table gives leaks to `imp::stats` and LeakSanitizer only, while the Valgrind section also fails on "definitely lost". Suggested change: add Valgrind to the leak row.
9. [ambiguity] Normal builds: "only if the host crate is itself compiled with it" does not define the test on `CARGO_CFG_SANITIZE`. With `address,leak`, rustc reports two values, which Cargo joins with a comma. Suggested change: "if the comma-separated list contains `address`".
10. [risk] Debug checks: the design admits that the native tests have not run under ASan with checks off, which is the chosen configuration. Suggested change: run it before refine, or make it an explicit "Done when" of S3.
11. [nit] Debug checks: "the code that release users run" holds for the IMP object (always O2), not for the Rust side, which stays a dev build. Say "the IMP code".
12. [nit] "Native test", "JIT test" and "debug checks" are used as terms but are not in the glossary. Define them there or at first use.

Confirmed: `CARGO_CFG_SANITIZE` is set on nightly with the flag. The build script reruns when the sanitizer or `CARGO_PROFILE_DEV_DEBUG_ASSERTIONS` changes, even in a shared target directory. `FunGen::set` is the only place that overwrites an array in place, and its copying path releases the operand, as the design claims.

Questions for the user:
- Should the ASan script also run the tests of `imp`, and with debug checks on or off?
- Is comparing only hand-written JIT programs enough for "never reuse", or should the stdlib and examples also run in that mode through some internal route?
- Should `memory-valgrind.sh` have a time limit per test, and what value?

Files: /home/jordy/Documents/imp-lang/docs/design/memory-checking.md, /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/test_jit.rs (`assert_aborts`), /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs (`set`, `assert_data_freed`)

**Resolution:**

- 1, 3, 4, 7, 8, 9, 11: Design changed as suggested.
- 2: table added; `imp` runs under ASan with debug checks on and off (Q6).
- 5: no time limit (Q8).
- 6: list of programs added; the limit to JIT programs is stated and accepted (Q7).
- 10: explicit "Done when" of S3.
- 12: native and JIT tests defined at first use in Design, not in the glossary.

### Critique 2026-12-30

Section: Plan.

Most likely to sink it: the native ASan part can go green while no IMP code is instrumented, and nothing in S3 or S6 would notice.

I ran experiments on a scratch copy of the planning session's prototype. The repository is untouched.

Findings (most damaging first):
1. [kind: breaks] S1/S3, native part: instrumentation depends only on `CARGO_CFG_SANITIZE` reaching `build_module`. If it does not (renamed, dropped by a new nightly, `has_address` regresses), the run passes. I forced `address_sanitizer = false` in `build_module` and kept `-Zsanitizer=address` and the planted `bad`. Result: `test_matmul::planted ... ok`, `7 passed; 0 failed`. The Design guards this for the JIT with `asan_reports_an_invalid_read`, but the native part has no equivalent. The planted `bad` in "Done when" runs once and is then removed. Of the three parts, only native tests the linked object that release users get. Confidence: high.
2. [kind: claim] S4/S5: "never reuse" catches nothing here that existing tests miss. I applied S5's own mutation (compare the count with itself). 11 tests outside `test_reuse.rs` failed, including six `update_counters` cases, `update_of_a_capture_copies` and `captured_init_is_copied_once`.
   - S5 also hard-codes the first array and the normal-mode counts, so its cases fail without the second mode. "Every case but `own` fails" therefore does not show that the mode works.
   - The mode only adds value on programs whose answer nobody wrote down, and Q7 excludes those (stdlib, examples).
   - The cost is a `Ctx` field, a CLI flag, a second path in `FunGen::set`, and an obligation on every later reuse optimisation. Confidence: high.
3. [kind: breaks] S3's failure summary ("the failed tests, the first ASan report"): with `abort_on_error=1`, an error kills the whole test binary, so libtest prints no `FAILED` and no `test result` line.
   - Extra `release` planted in the copy path, JIT part: 164 of 504 tests finished, the rest never ran, and the list of failed tests is empty. `--no-fail-fast` does not help within a binary. Each run shows one bug, and the passed count is wrong without saying so.
   - A leak looks different again: every test prints `ok`, then `7 passed; 0 failed`, then the process fails at exit. Its header is `ERROR: LeakSanitizer`, so a search for `AddressSanitizer` misses that line.
   - An abort without a report also occurs. Another mutant died in `imp_rt_fail` (`AllocOverflow`): no failed test, no ASan report, only a log path. Confidence: high.
4. [kind: cost] S3, "at most 40 lines" of report: in the JIT use-after-free above, the access trace alone took about 30 lines, mostly libtest and std frames. The cut falls inside "freed by", and "previously allocated by" is never shown. JIT frames print as `<unknown module>`, so the report does not name the IMP function. The test's name does appear, in frame 2. Confidence: high.
5. [kind: claim] Design table, "old elements left in a reused buffer | comparison with never reuse": no operation can make this mistake today. `@setVxAxS` in place overwrites one element of the same array, and the Design says it is the only operation that reuses memory. No S5 case covers it, so the row promises coverage for a future feature. Confidence: high.
6. [kind: hard] Step order: S1 is done without ever linking or running an instrumented native object; its tests only search for the bytes `__asan_`. S2's "Done when" needs "the JIT settings of S3", a script that does not exist yet. A linking or runtime problem in S1 surfaces two steps later, in the step that also introduces a large bash script. Confidence: medium.
7. [kind: assumption] S3/S6, nightly: CI pins a nightly, but the local default is whatever `nightly` is installed. When they differ, a CI-only failure does not reproduce with the documented command, and nothing tells the user to set `IMP_NIGHTLY`. No step says who moves the pin or when, although `imp_lang` has its own `rust-version` (1.100) that a stale pin will eventually fall below. Confidence: medium.
8. [kind: cost] S3/S7: the scripts hold the riskiest logic (argument parsing, three parallel jobs, counting from `test result` lines, Valgrind calling the script back as runner), and their only checks are manual, one-time "Done when" commands. By finding 3, the lines they count are missing exactly when something fails. Confidence: medium.

Stupid questions:
- What in a green native ASan log proves that the IMP object was instrumented?
- If S4 and S5 were dropped, which bug that exists or could exist today would go unnoticed?
- Why does Valgrind get one process per test, for a report that names the test, while ASan, which aborts on the first error, gets one process per binary?
- After an ASan abort, how does the reader learn that 340 tests did not run?
- Who sees a failed nightly Valgrind run, and what do they do with it?
- Why is the ASan job on every pull request from the start, before anyone knows its CI run time? The Plan gives none.

**Handling:**

- 1: a permanent self-check in `stdlib` (S3). In the prototype it fails when `build_module` does not
  turn ASan on.
- 2: agreed in part. S5 did show that the mode works, as it required no update in place. But it
  finds nothing new today, so S4 and S5 are dropped until static reuse (Q9).
- 3: one process per test under ASan too, with a runner shared with Valgrind. Totals no longer come
  from `test result` lines, and both ASan and LeakSanitizer headers are shown.
- 4: the summary shows the top frames of every stack instead of the first 40 lines. That JIT
  reports do not name the IMP function is stated as a limit.
- 5: the row is changed; the claim moved to "Later, with static reuse".
- 6: S1 runs matmul under ASan. S2 already had its settings in S3's table; it now says so.
- 7: the script prints its toolchain, and S3 and S6 say how to reproduce CI and when to move the pin.
- 8: accepted: one small shared runner, and "Done when" of S3 plants three failures.
- Questions: CI run time is unknown, so the user judges the first run (Q10).

### Plan review 2026-12-30

Verdict: revise (small edits; the approach, `Ctx` field, shared `optimise` and pass placement fit architecture.md)

I checked the plan against the code and ran one toy crate on the installed nightly. I did not run the prototype or the IMP test suites under either tool.

Findings (most important first):
1. [kind: risk] S3/S6, `asan_reports_an_invalid_write`: it requires `in IMP_set` in the report, but ASan prints function names only if a program called exactly `llvm-symbolizer` is on the PATH.
   - Confirmed with a toy crate: without it, frame `#0` is a bare address. `addr2line` alone does not help.
   - It works here because `/usr/bin/llvm-symbolizer` exists. In CI, apt.llvm.org normally installs `llvm-symbolizer-23`, with the plain name only in `/usr/lib/llvm-23/bin` (not checked on a runner). The self-check would then fail and other reports would lose their names.
   - Suggested change: the script finds a symbolizer, sets `ASAN_SYMBOLIZER_PATH`, and reports an error if there is none. S6 passes the LLVM 23 path. List it as a requirement in Design and `scripts/README.md`.
2. [kind: gap] S3, runner: "one log per test" does not define the log's name, and results lines hold only the test name. The `imp` part runs the same tests twice (debug checks on, then off), so the second run overwrites the first run's logs, and a failure does not say which run or package it came from. Suggested change: fix the scheme now, e.g. `logs/<part>/<binary>/<test>.log`, with separate parts `imp-on` and `imp-off`, and put part and binary in the results line.
3. [kind: gap] S7 "Done when": the step edits `memory-asan.sh` and the shared runner and moves code to `lib.sh`, but only Valgrind is run afterwards. Suggested change: make the move to `lib.sh` its own refactor step before S7, with `memory-asan.sh` passing and the same totals. Also require a clean ASan run at the end of S7, and name the shared functions (argument parsing, package check, summary).
4. [kind: ambiguity] S3, "Each part gets a third of `nproc`": below 3 cores this is 0. `CARGO_BUILD_JOBS=0` is invalid and `xargs -P 0` means no limit. `-p matmul` would also use a third of the machine although only one part runs. Suggested change: divide by the number of selected parts, with a minimum of 1.
5. [kind: gap] S3, step size: it combines a Rust self-check in `stdlib`, a runner, a three-part script and the README. Suggested change: move the self-check and the `[lints.rust]` entry to their own step after S2. It can be tested by hand with S1's command plus `--cfg imp_asan`, including "fails with the field forced to false". The script step then contains only shell code.
6. [kind: gap] S3, failure to list: a binary that cannot list its tests fails its part, but leaves no `fail` line and no Cargo build error, so none of the four printed items covers it. Suggested change: record `fail <binary> (listing) <log>`, and print the end of Cargo's output for any part that failed without a recorded failure.
7. [kind: risk] S6, time limit: on a 4-core runner each part gets one job, and the job makes three uncached nightly builds, including `imp_lang` with LLVM. 30 minutes is a guess, and a timeout looks like a failure. Suggested change: measure a cold run limited to 4 cores in S3's "Done when" and set the limit from it, or use a matrix with one job per part. Q10 already allows moving the job to nightly.
8. [kind: risk] S8: the plan notes that Ubuntu's Valgrind may be older than 3.28.1, but not what to do if it cannot handle these binaries. Suggested change: state the fallback, e.g. a pinned build from source, or dropping the CI job and keeping the script.
9. [kind: nit] Identical-output check: `-o` names files after the source stem, so equal stems in different directories overwrite each other. Use one output directory per input and flag set.
10. [kind: nit] S9: also update the `memory-checking` row in `docs/design/_index.md`, which says "in design".

The steps otherwise cover the Design, and nothing goes beyond it. S0 correctly separates the refactor from the behaviour change. The planned `//!` headers are drafted, except that the `test_jit.rs` text is only described.

Questions for the user:
- If the ASan job exceeds its limit on the first pull request, do you prefer one CI job per part, or moving it to nightly at once?
- If Ubuntu's Valgrind does not work, is a script without a CI job acceptable?

Files: /home/jordy/Documents/imp-lang/docs/design/memory-checking.md, /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/test_jit.rs, /home/jordy/Documents/imp-lang/scripts/lib.sh, /home/jordy/Documents/imp-lang/.github/workflows/build.yml

**Resolution** (approved by the user):

- 1, 2, 4, 6, 9, 10: Plan changed as suggested, and the symbolizer added to Design.
- 3, 5: new steps S6a (shared shell functions) and S2a (native self-check).
- 7: the time limit follows from a 4-core run measured in S3. Fallback: one job per part (Q11).
- 8: fallback: the script without a CI job (Q12).

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S0
Files: imp_lang/src/codegen/object.rs, imp_lang/src/codegen/llvm/test_jit.rs. Tests:
scripts/test.sh 588 passed, 0 failed. Output identical on 43 programs, with and without flags.
Deviations: `optimise` names its still unused parameter `_ctx` until S1, to avoid a warning. The
harness now panics with `codegen::object`'s message when the O2 pipeline fails. The sentence on
sharing `optimise` is already in `codegen::object`'s header.

### S1
Files: imp_lang/src/driver.rs, imp_lang/src/build.rs, imp_lang/src/codegen/object.rs. Tests:
scripts/test.sh 590 passed, 0 failed. Output identical on 43 programs, with and without flags.
matmul under ASan: 9 passed, and its object refers to `__asan_` symbols.
Deviations: none. The instrumentation is in its own function, `instrument_addresses`, called by
`optimise`.

### S2
Files: imp_lang/src/codegen/llvm/test_jit.rs, imp_lang/src/codegen/llvm/fundef.rs,
imp_lang/Cargo.toml. Tests: scripts/test.sh 590 passed, 0 failed, no warning in `imp_lang`.
`imp_lang` with the `jit` settings: 559 passed, 0 failed, including `asan_reports_an_invalid_read`.
Deviations: none. The clean-up is in its own function, `delete_asan_ctor_and_dtor`, called by
`load`.

### S2a
Files: stdlib/Cargo.toml, stdlib/src/test_stdlib.rs. Tests: scripts/test.sh 590 passed, 0 failed;
`cargo test -p stdlib` 28 passed, no warning. Under ASan: 29 passed, including
`asan_reports_an_invalid_write`, which fails with the field forced to false in `build_module`.
Deviations: none.

### S3
Files: scripts/memory-asan.sh, scripts/memory-runner.sh, scripts/README.md. Tests: scripts/test.sh
590 passed, 0 failed; memory-asan.sh: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed.
From empty target directories on 4 cores (`taskset -c 0-3`, Cargo registry filled): 2 min 33 s.
The planted defects were caught: field forced to false (`asan_reports_an_invalid_write` fails),
extra `release` in `FunGen::set` (12 jit tests named, 547 passed), `mem::forget` (named as a leak).
Deviations: the script stops the whole process group on an interrupt, as its background jobs
ignore one.

### F1
Files: imp_lang/src/codegen/object.rs, imp_lang/src/codegen/llvm/fundef.rs,
imp_lang/src/codegen/llvm/test_jit.rs, stdlib/src/test_stdlib.rs, scripts/memory-runner.sh,
scripts/memory-asan.sh. Tests: scripts/test.sh 590 passed, 0 failed; memory-asan.sh: native 170,
jit 559, imp-on 32, imp-off 31 passed, 0 failed. Planted and undone: without the attribute
`address_sanitizer_instruments_the_object` fails; a test calling `std::process::exit(0)` is named
as failed, an ignored one is not recorded, and a failed `assert_eq!` shows its message.
Deviations: none.

### F2
Files: scripts/memory-asan.sh, scripts/memory-runner.sh. Tests: scripts/test.sh 590 passed, 0 failed;
memory-asan.sh with a relative `ASAN_SYMBOLIZER_PATH`: native 170, jit 559, imp-on 32, imp-off 31
passed, 0 failed. With fake logs, the excerpt keeps both new headers and `exit status` is on its own
line.
Deviations: none.

### S6
Files: .github/workflows/build.yml. Tests: scripts/test.sh 590 passed, 0 failed; the file parses as
YAML and the job `build` is unchanged. Pinned `nightly-2026-12-25` (rustc 33686a574 2026-12-24),
with `timeout-minutes: 10`. The job has not run on a pull request yet.
Deviations: none.

### S6a
Files: scripts/lib.sh, scripts/memory-asan.sh. Tests: scripts/test.sh 590 passed, 0 failed;
memory-asan.sh: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, as before. The argument
errors of S3 print the same text as before.
Deviations: `memory_check_packages` also selects all allowed packages without `-p`. It runs after
`memory_args`, so with both an unknown package and an unknown option the option is now reported.

### F3
Files: scripts/lib.sh, scripts/memory-asan.sh, scripts/README.md, .github/workflows/build.yml,
.cargo/config.toml (deleted), docs/develop/index.md, docs/design/llvm-codegen.md. Tests:
scripts/test.sh 590 passed, 0 failed, with `LLVM_SYS_231_PREFIX` unset and `llvm-sys` rebuilt;
memory-asan.sh: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, as before. The job
`asan` has not run on a pull request.
Deviations: `rustup toolchain link` refuses the name `nightly`, so `build.yml` symlinks the pinned
toolchain's directory under that name (tried locally with a separate `RUSTUP_HOME`). The build
instructions are in `docs/develop/index.md`, as the README has none.

### F4
Files: .github/workflows/build.yml, scripts/lib.sh, scripts/memory-asan.sh. Tests: scripts/test.sh
590 passed, 0 failed; memory-asan.sh: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed,
as before. With fake logs, the summary shows each error and its location but no warning's, and the
last 20 lines without an `error` line. `build.yml` parses as YAML.
Deviations: none.

### S7
Files: scripts/memory-valgrind.sh, scripts/memory-runner.sh, scripts/README.md. Tests:
scripts/test.sh 590 passed, 0 failed; memory-asan.sh: native 170, jit 559, imp-on 32, imp-off 31
passed, 0 failed, as before; memory-valgrind.sh: 169 passed, 0 failed, so no report to classify.
`-p stdlib prod` ran 3 tests; `-p imp_lang` and `nosuchtest` are errors. The planted `bad` in
matmul failed its test with `Invalid read of size 8` (removed again).
Deviations: none.

### S8
Files: .github/workflows/memory-valgrind.yml. Tests: scripts/test.sh 590 passed, 0 failed; the file
parses as YAML. The workflow has not run yet.
Deviations: of the build job's steps it takes only the setup (checkout, Rust, LLVM), as the script
builds and runs the tests itself. The step "Test under Valgrind" also has `timeout-minutes: 25`, as a
job that times out is cancelled and then uploads no logs.
Later (user decision): the workflow is now the job `valgrind` in `build.yml`, and
`memory-valgrind.yml` is removed. This also overtakes S8.1 and S8.2 of F5.
The jobs `asan` and `valgrind` have no time limit of their own any more, only their test steps (Q17).

### F5
Files: scripts/memory-runner.sh, docs/design/memory-checking.md. Tests: scripts/test.sh 590 passed,
0 failed; memory-asan.sh: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, as before;
memory-valgrind.sh: 169 passed, 0 failed. With `--num-callers=8`, the 40 printed lines of a planted
invalid read reach its allocation stack (removed again). A test binary that aborts left no `vgcore`
file.
Deviations: none.

### F6
Files: scripts/memory-runner.sh, scripts/memory-valgrind.sh, docs/design/memory-checking.md. Tests:
scripts/test.sh 590 passed, 0 failed; memory-asan.sh: native 170, jit 559, imp-on 32, imp-off 31
passed, 0 failed, as before; memory-valgrind.sh: 169 passed, 0 failed. For planted reads after free
in matmul tests (a host array and an IMP array), the test's own frame in the allocation stack was on
lines 36 and 32 of the logs, and on lines 73 and 67 with `VALGRIND_OPTS=--num-callers=30` (planted
code removed again).
Deviations: none.

### S9
Files: docs/develop/memory-checking.md, docs/develop/index.md, docs/develop/architecture.md,
docs/design/_index.md, docs/design/memory-checking.md. Tests: scripts/test.sh 590 passed, 0 failed;
`mdbook build docs` passes.
Deviations: the Summary of this doc called the chapter a proposal; that sentence now points to the
chapter. `README.md` has no list of `Ctx` fields. The limit of scheduled workflows (S8.2) is left
out, as no workflow is scheduled (Q16).

### F7
Files: docs/develop/memory-checking.md, docs/design/memory-checking.md. Tests: scripts/test.sh 590
passed, 0 failed; `mdbook build docs` passes.
Deviations: none.

### F8
Files: scripts/lib.sh, scripts/memory-asan.sh, scripts/memory-valgrind.sh, docs/glossary.md,
docs/develop/conventions.md, docs/design/_index.md, docs/design/scp-integration-tests.md,
docs/design/integration-tests.md, stdlib/src/test_stdlib.rs, docs/design/memory-checking.md. Tests:
scripts/test.sh 590 passed, 0 failed; `memory-asan.sh -p stdlib` 29 passed, 0 failed, with no new
`coredumpctl` entry; `mdbook build docs` passes.
Deviations: none.

### Outside the Plan
Made by the user together with Claude, outside the steps, and confirmed by the user after the check
of S9: `scripts/test-stdlib.sh` and its use in the `build` job and `README.md`, and `--locked` in
`check.sh`, `run.sh`, `snapshot.sh` and `test.sh`.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S0 2026-12-30

Verdict: pass
Tests: `scripts/test.sh`: 588 passed, 0 failed. `cargo check --tests -p imp_lang` gives no warnings and `cargo fmt --check` is clean.

"Done when" criteria, checked independently:
- Identical output: I built `imp_lang` from `git archive HEAD` in the scratchpad and compared it with the working-tree binary. This covered 43 `.imp` files (examples, `tests/codegen/llvm`, `tests/refcount`, and one generated `stdlib.imp`), each without flags and with `--checks --stats --debug-print`. All 86 runs exited 0 with both binaries. Every `.ll`, `.o` and `.rs` file is byte-identical.
- `optimise` is extracted with the planned signature. `emit` and `test_jit::load` both call it, and it now holds the only `run_passes` call in `imp_lang`.
- Only the two planned source files changed, plus the design doc's S0 checkbox and log entry.
- The `//!` headers of both files match the code, and the comments stand alone.

Findings:
1. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/object.rs:62: the parameter is named `_ctx`, not the plan's `ctx`, because nothing reads it yet. This avoids an unused-variable warning. Rename it in S1, when `address_sanitizer` is read. No action in S0.

Logged deviations: there are three (`_ctx`, the harness's new panic message if O2 fails, and the header sentence on sharing `optimise` added early). None has a matching answered question. All are harmless and none changes the design, so I see no reason for a new question. The user should just see them, since the log template asks for the user's approval of deviations.

S0 adds no tests, as the plan says. The existing JIT tests and `object.rs` tests both go through `optimise`.

### S1 2026-12-30

Verdict: changes needed (one test that cannot fail for the main risk, plus formatting; the feature code itself is correct)
Tests: `scripts/test.sh`: 590 passed, 0 failed. `cargo check --tests -p imp_lang` gives no warnings. No pre-existing failures seen.

Findings:
1. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/object.rs:~105 (`address_sanitizer_instruments_the_object`): the test still passes when no function is instrumented. In a scratch copy I disabled the `function.add_attribute(...)` line and the test passed. The `asan` pass always adds `asan.module_ctor`, which refers to `__asan_init`, so the bytes `__asan_` are present anyway. The Design names exactly this silent failure ("The pass skips functions without the attribute, without a warning").
   Fix: search for `__asan_report_load`. In the mutated object that symbol was absent; in the correct one `__asan_report_load4` and `__asan_report_load8` were present. The Plan's test plan for S1 prescribes `__asan_`, so correct it there too. The self-checks of S2 and S2a would catch this later, but only under nightly, not in `scripts/test.sh`.
2. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/object.rs:81: `cargo fmt --check` fails on the `for function in module.get_functions().filter(...)` line; rustfmt wants the chain split over several lines. It is the only diff, and `imp_lang` in HEAD is clean. Fix: run rustfmt on the file.

"Done when" criteria, checked independently:
- Identical output with the mode off: met. I compared a binary built from `git archive HEAD` with one from the working tree, on 42 `.imp` files (examples, `tests/codegen/llvm`, `tests/refcount`) and the current generated `stdlib.imp`. Each ran without flags and with `--checks --stats --debug-print`. Exit codes and all `.ll`, `.o` and `.rs` files are equal.
- matmul links and passes under ASan: met, 9 passed, and `matmul.o` holds `__asan_` symbols. I ran the Plan's command with a scratch target directory, `rustup run nightly` and `--offline`.
- Its tests pass: met, but see finding 1.

Also checked:
- With `debug_assertions` off and `detect_leaks=1`, matmul (6) and stdlib (28) pass under ASan without a report, and both objects are instrumented. I did not get results for the other examples: that build hit my scratch disk quota.
- Switching the sanitizer on and off in one target directory (with `--target`) gives separate build-script outputs, so no stale object is linked.
- `has_address` matches exactly and covers the five planned cases. An unset `CARGO_CFG_SANITIZE` gives off.
- Only the planned source files changed for S1; the `test_jit.rs` change belongs to S0. The headers match the code and the comments stand alone.
- The log lists no deviations for S1, and I found none. The helper `instrument_addresses` is harmless.

I changed nothing in the repository and removed my scratch builds.

### S2 2026-12-30

Verdict: pass (two doc-comment nits, suitable for F1)
Tests: `scripts/test.sh`: 590 passed, 0 failed. No pre-existing failures seen. `imp_lang` under ASan with the `jit` settings from S3's table: 559 passed (499 unit, 60 golden), 0 failed, 0 ignored. That includes `asan_reports_an_invalid_read`, `boxed_scalar_is_freed`, `empty_array_is_freed` and `allocation_failure_aborts`.

Findings (most severe first):
1. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs:2662: the doc comment of `asan_reports_an_invalid_read` says "the same index", but nothing before it names an index. It means `[2, 0]`, used by `out_of_bounds_selection_aborts`, which comes after it. The comment does not stand alone. Fix: "Without `ctx.checks`, the index `[2, 0]` reads past the data of a `[2, 3]` array, which ASan reports."
2. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs:2610: the edited doc comment of `assert_data_freed` was not rewrapped and has a line of 121 characters. rustfmt does not catch this. Fix: rewrap the paragraph. (`test_jit.rs:2` is also 101 characters, from S0.)

"Done when" criteria, checked independently:
- `scripts/test.sh` passes. A stable `cargo check --tests -p imp_lang` in a fresh target directory gives no warnings, so the `[lints.rust]` entry works. The nightly ASan build gives none either.
- All `imp_lang` tests pass with the `jit` settings, using a scratch target directory.

Mutations, each in a scratch copy:
- With `ctx.address_sanitizer` forced to false in `load`, only `asan_reports_an_invalid_read` fails (498 of 499 unit tests pass), with "did not abort". So the self-check detects uninstrumented JIT code.
- Without the call to `delete_asan_ctor_and_dtor`, the run crashes with a SEGV at address 0, as the Design predicts. The clean-up is needed.

Also checked:
- The clean-up follows the Plan's order: the three globals first, then the two functions, each only if present. It also runs without `imp_asan`; nothing else in `imp_lang/src` mentions `llvm.used` or the ctor/dtor lists, so it should have nothing to delete there.
- `load` overrides the field on a clone of `Ctx`, so the caller's `Ctx` is unchanged.
- The `test_jit.rs` header describes `imp_asan`, `-rdynamic` and the unchecked globals, and matches the code.
- Only the three planned files changed for S2. rustfmt is clean on `test_jit.rs` and `fundef.rs`.
- The log lists no deviations. It mentions the helper `delete_asan_ctor_and_dtor`, which is harmless. I found no unlisted deviations.

I found no new design-level problems in this step. I changed nothing in the repository and removed my scratch builds.

### S2a 2026-12-30

Verdict: pass (one optional nit, suitable for F1)
Tests: `scripts/test.sh`: 590 passed, 0 failed. `cargo test -p stdlib` on stable: 28 passed, no warnings. No pre-existing failures seen. stdlib under ASan (S1's command plus `--cfg imp_asan`, debug assertions off): 29 passed, including `asan_reports_an_invalid_write`.

Findings:
1. [severity: nit] /home/jordy/Documents/imp-lang/stdlib/src/test_stdlib.rs:164: if the object is not instrumented, the child prints nothing to stderr. The assertion message is then empty (`panicked at stdlib/src/test_stdlib.rs:164:5:` and a blank line). This is the one failure the test exists to catch, and S3's summary would show only that `panicked at` line. Suggested fix: add text to the message, e.g. `"no ASan report, is the object instrumented? stderr:\n{stderr}"`.

"Done when" criteria, checked independently in a scratch copy with its own target directory:
- The test passes with the prescribed settings, and also with `detect_leaks=1`, which S3 will use.
- With `ctx.address_sanitizer` forced to false in `build_module`, only this test fails (28 passed, 1 failed). The forced value is undone in the working tree.
- The report is the intended one: `WRITE of size 4`, with frame `#0 ... in IMP_set__usize_0__i32_n__i32_0`. So the `in IMP_set` match comes from instrumented IMP code, not from an interceptor or an allocation stack.

Also checked:
- Without `llvm-symbolizer` on the `PATH`, the test fails at line 165, because frames have no names. The Design already makes the symbolizer a requirement of the script.
- With `debug_assertions` on, the test fails, because `imp_rt_fail` stops the write first ("index [3] out of bounds for shape [3]"). This agrees with Q4 and the test's doc comment. S3 must therefore keep debug assertions off for the native part, as its table says.
- The child runs only this test (`--exact`), and `IMP_ABORT_CHILD` prevents recursion.
- The `[lints.rust]` entry is identical to the one in `imp_lang/Cargo.toml`. Its comment names `scripts/memory-asan.sh`, which arrives in S3.
- Only the two planned source files belong to this step. rustfmt is clean on `test_stdlib.rs`, and the comments stand alone.
- The log lists no deviations for S2a, and I found none.

I found no new design-level problems in this step. I changed no repository files and removed my scratch builds.

### S3 2026-12-30

Verdict: pass (five small findings, suitable for F1; 1 and 2 matter most)
Tests: `scripts/test.sh`: 590 passed, 0 failed, no pre-existing failures seen. `scripts/memory-asan.sh`: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, exit 0.

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/scripts/memory-runner.sh:33: a test whose process exits 0 without printing `1 passed` is assumed to be ignored and is dropped silently. I planted a test that calls `std::process::exit(0)`: `-p stdlib planted_exit prod` printed "3 passed, 0 failed" and exited 0, with no mention of it. The code follows the Plan, but a test that ends early looks like a clean run. Fix: drop a test only if its log contains `1 ignored`; otherwise record `fail`. The Plan's runner text needs the same change.
2. [severity: design] /home/jordy/Documents/imp-lang/scripts/memory-asan.sh:112 (`excerpt`): the excerpt follows the Plan, but often leaves out the cause.
   - Panics: only `panicked at <file>:178:22:` is printed. Rust puts the message (`left`/`right`, "did not abort") on the next lines.
   - ASan reports: the access, free and allocation stacks run together, each starting again at `#0`, because the lines `freed by` and `previously allocated by` are dropped.
   Fix: print a line or two after `panicked at`, and also match `freed by|allocated by|^(READ|WRITE) of`.
3. [severity: nit] /home/jordy/Documents/imp-lang/scripts/memory-runner.sh:31: the exit status of a failed test is not logged. A planted test that died of SIGILL was reported with only "running 1 test". Fix: append `exit status N` to the log on failure. This would also help S7, where Valgrind's 99 would tell a Valgrind error from a test failure.
4. [severity: nit] /home/jordy/Documents/imp-lang/scripts/memory-asan.sh:26: an empty filter (`memory-asan.sh ""`) runs all tests but counts as a filter, so the self-checks are not required. A CI variable that expands to nothing would lose that guard. Fix: reject an empty argument.
5. [severity: nit] /home/jordy/Documents/imp-lang/scripts/memory-asan.sh:41: `-x` also accepts a directory. `ASAN_SYMBOLIZER_PATH=/usr/bin` passes the check and then fails as a `(listing)` failure. Fix: test `-f` as well.

"Done when" criteria, checked independently:
- `-p matmul` runs only the native part (6 tests). `-p nosuch`, `--release`, a bare `-p` and the filter `nosuchtest` are errors with exit 1.
- `IMP_NIGHTLY=nightly-2099-01-01` names the missing toolchain, and `rustup toolchain list` shows nothing was installed.
- Missing symbolizer: I tested only `ASAN_SYMBOLIZER_PATH` set to a missing file, which gives the right error. I did not test a `PATH` without `llvm-symbolizer`.
- Time from empty target directories with `taskset -c 0-3`: 2 min 13 s here, 2 min 33 s in the log. Either gives `timeout-minutes: 10` in S6. The target directories take 1.6 GB, as planned.
- Planted defects, in a scratch copy:
  - Field forced to false in `build_module`: only `asan_reports_an_invalid_write` fails (28 passed, 1 failed).
  - Extra `release` in the copying path of `FunGen::set`: 12 jit tests named, 547 passed, which adds up to 559. No native test fails.
  - `mem::forget` on an `ImpArray`: named, with a LeakSanitizer report.

Also checked:
- A build error prints Cargo's `error` lines and exits 1. The self-check message then appears too, which is harmless.
- Several filters mean "any of them".
- SIGINT sent to the script stopped all 20 processes in its group.
- Only the three planned files changed for S3. The script headers match the code and the comments stand alone.
- `scripts/README.md` refers to a nightly pinned in `build.yml`, which exists only after S6.

Logged deviation: stopping the process group on an interrupt has no matching answered question. It is harmless and I found it useful. One side effect: `kill 0` also stops a calling script in the same process group.

I changed no source file in the repository. My runs rewrote `target/memory/`, and I removed the scratch copy.

### F1 2026-12-30

Verdict: pass (three optional nits, none blocking)
Tests: `scripts/test.sh`: 590 passed, 0 failed, no pre-existing failures seen. `scripts/memory-asan.sh`: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, exit 0. `cargo fmt --check` is clean for `imp_lang` and `stdlib`.

Findings (most severe first):
1. [severity: nit] /home/jordy/Documents/imp-lang/scripts/memory-asan.sh (`excerpt`): two stack headers are still dropped, which leaves part of S3.2's problem.
   - `Direct leak of N byte(s)` / `Indirect leak of ...`: a planted `mem::forget` of an `ImpArray` printed two allocation stacks run together, without leak sizes.
   - `Thread T1 created by`: in a planted use after free, the `pthread_create` stack appears to belong to `previously allocated by`.
   Fix: also match `leak of|created by`, and update the S3 text in the Plan.
2. [severity: nit] /home/jordy/Documents/imp-lang/scripts/memory-asan.sh (symbolizer check): a relative `ASAN_SYMBOLIZER_PATH` can pass the new `-f`/`-x` test, but the run then fails as `(listing)` with "isn't a known symbolizer". I reproduced this with a symlink `sym` in the repository root of a scratch copy. This is the same late failure that S3.5 set out to avoid. Fix: require an absolute path or resolve it with `realpath`. S6 uses an absolute path, so CI is not affected.
3. [severity: nit] /home/jordy/Documents/imp-lang/scripts/memory-runner.sh (`exit status` line): if a test ends in the middle of an output line, the status is glued to it (`test nonl ... exit status 0`, seen with a fake test binary). It is still readable. Fix, if wanted: print a newline first.

F1 items, checked independently (planted defects only in a scratch copy, now removed):
- S1.1: met. With the attribute never added, `address_sanitizer_instruments_the_object` now fails. The test plan for S1 is corrected.
- S1.2: met.
- S2.1, S2.2: met. The comment names `[2, 0]` and `[2, 3]`, and both paragraphs are rewrapped. The three lines over 100 characters left in `fundef.rs` are already in HEAD.
- S2a.1: met. With an uninstrumented object, the summary shows "no ASan report, is the object instrumented?".
- S3.1: met. A test calling `std::process::exit(0)` is reported as failed, and an `#[ignore]` test is not recorded. The runner's text in S3 matches.
- S3.2: met as written. A failed `assert_eq!` shows its message and both values; a use after free shows `READ of`, `freed by` and `previously allocated by`. The script's text in S3 matches. See finding 1 for what remains.
- S3.3: met. Statuses 0 and 101 appear at the end of the logs.
- S3.4: met. `""` and `-p matmul ""` give "empty argument", exit 1.
- S3.5: met. `ASAN_SYMBOLIZER_PATH=/tmp` gives the "no llvm-symbolizer" error, exit 1.

Also checked: `--release` and `-p nosuch` are still errors. The changed comments stand alone. I found no unplanned changes. The log lists no deviations for F1, and I found none.

I changed no source file in the repository; my runs rewrote `target/`, including `target/memory/`.

### S6 2026-12-30

Verdict: changes needed (one likely CI blocker, inherited from outside this step; the S6 job itself matches the plan)

Tests: `scripts/test.sh` 590 passed, 0 failed, no pre-existing failures. I ran `scripts/memory-asan.sh` in a scratch copy, from an empty target directory, with `taskset -c 0-3`, `CARGO_TERM_COLOR=always` and `CARGO_INCREMENTAL=0`. Results: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, in 2 min 5 s. The job has not run on GitHub.

Checked and correct:
- The file parses as YAML, and the job `build` is identical to HEAD.
- The checkout and LLVM steps are the same as in `build`.
- The pin `nightly-2026-12-25` is the installed nightly S3 used (manifest date 2026-12-25, rustc 33686a574 2026-12-24). At 1.103 it is above `rust-version` 1.100. The pin comment is present.
- `timeout-minutes: 10` follows the rule: twice the logged 2 min 33 s is 5 min 6 s, rounded up to 10.
- Both new scripts are executable on disk. They are untracked, so that mode must survive when the user adds them.
- The S6 log lists no deviations, and I found none.

Findings (most severe first):

1. [severity: bug, pre-existing cause] `/home/jordy/Documents/imp-lang/.cargo/config.toml:2` with `/home/jordy/Documents/imp-lang/.github/workflows/build.yml:39`: the tracked config sets `LLVM_SYS_231_PREFIX = "/usr/lib64/llvm23"`, a Fedora path.
   - Why it matters: apt.llvm.org installs to `/usr/lib/llvm-23`. llvm-sys looks only below the prefix when it is set, so it will not find `llvm-config-23` on the `PATH`. The `asan` job should then fail while building `llvm-sys`, before any test. The existing `build` job has the same problem.
   - Evidence: in the scratch copy I pointed the config at a missing directory, and the build failed with "No suitable version of LLVM was found". Setting the variable in the environment overrode the config, and the build succeeded. I did not test on Ubuntu and could not see past CI runs (`gh` is not installed).
   - Suggested fix: add `LLVM_SYS_231_PREFIX: /usr/lib/llvm-23` to the `env` of the `asan` job. The `build` job needs it too, but S6 says that job stays unchanged. So ask the user, or whether `build` already passes on a pull request. If it does, this finding is wrong.

2. [severity: bug, minor] `/home/jordy/Documents/imp-lang/scripts/memory-asan.sh`, `grep -E '^error'` on `cargo.log`: this never matches in CI.
   - Why it matters: `dtolnay/rust-toolchain` exports `CARGO_TERM_COLOR=always` (read in its `action.yml`), so the lines start with an escape code. The script falls back to the last 20 lines, which can miss the first error.
   - Evidence: reproduced with a planted compile error. `always` printed the coloured tail, `never` printed the `error` lines.
   - Suggested fix: export `CARGO_TERM_COLOR=never` in the script. The matched lines also carry no file or line number, so print the `-->` lines too. This fits the next collection of nits.

3. [severity: design, minor] `/home/jordy/Documents/imp-lang/.github/workflows/build.yml:59`: when the job fails, only the script's excerpt survives, because `target/memory/logs/` is lost with the runner.
   - Why it matters: a failure that appears only in CI cannot be examined further.
   - Suggested fix: an `actions/upload-artifact` step with `if: failure()` on `target/memory/logs`. The plan does not ask for it, so this is the user's choice.

4. [severity: nit] `/home/jordy/Documents/imp-lang/.github/workflows/build.yml:42`: the 10 minutes also cover installing LLVM and the toolchain and downloading crates. The S3 measurement excluded these (registry filled, faster machine). It follows the plan, but the user should look at the margin in the first pull-request run.

### S6a 2026-12-30

Verdict: pass (two optional nits, suitable for F3)
Tests: `scripts/test.sh`: 590 passed, 0 failed, no pre-existing failures seen. `scripts/memory-asan.sh`: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, exit 0. These are the counts logged for S3, F1 and F2.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/scripts/lib.sh:52-54 (comment on `MEMORY_LOGS`): it says `results` is written by `memory-runner.sh`. `memory_summary` in fact relies on the calling script to empty each part's directory and create `results` first (`memory-asan.sh:47-51`).
   - Why it matters: S7 will reuse the function. If its script skips the creation, `memory_summary` prints "x:  passed,  failed" and dies with "No such file or directory" (reproduced). If it skips the emptying, results of an earlier run are counted, since the runner only appends (from reading the code).
   - Fix: state this in the comment, or move those five lines into a fourth helper such as `memory_reset_logs <part>...`, which S7 needs anyway.
2. [severity: nit] /home/jordy/Documents/imp-lang/scripts/lib.sh:78 (`memory_check_packages`): the substring test accepts one argument that holds two neighbouring names. `-p "conway kmeans"` runs both packages (17 tests) instead of being an error. It is harmless, and I could not tell whether it predates S6a, because `memory-asan.sh` is untracked. Fix, if wanted: compare with each allowed name in a loop.

"Done when" criteria, checked independently:
- Full run with the same number of tests: met.
- Argument errors: `-p nosuch`, `--release`, a bare `-p`, `""`, `-p ""`, a missing toolchain, a directory as symbolizer and the filter `nosuchtest` all give a clear error and exit 1. I could not compare the text with the version before S6a, for the same reason as in finding 2.
- `-p matmul` runs only the native part (6 tests), and `-p stdlib prod` runs exactly 3.

Also checked:
- `memory_summary` with fake logs: it names a failed test and a `(listing)` failure, prints Cargo's `error` lines or else the last 20 lines for a part without recorded failures, sets `rc=1`, and dies with "no test ran" when nothing ran.
- End to end with a real failure (`ASAN_SYMBOLIZER_PATH=/usr/bin/true`): the listing failure is named, its `ERROR:` line is shown, exit 1.
- I planted no failing test, so the shortened log of a failed test was not checked end to end in this step.
- The three functions have the planned names and roles, and the excerpt function is an argument, so S7 can pass one that prints 40 lines. The self-checks stay in `memory-asan.sh`, which fits, as they are specific to ASan.
- The comments stand alone. I saw no unplanned change that belongs to S6a.

Logged deviations: there are two, neither with a matching answered question. Both are harmless.
- `memory_check_packages` also selects all packages without `-p`; its comment says so.
- With both an unknown package and an unknown option, the option is now reported. This is a small exception to "no change in behaviour", so the user should see it.

I changed no source file in the repository; my runs rewrote `target/`, including `target/memory/`. Its logs now hold only the last run, `-p stdlib prod`, for the native part, and empty results for the others.

### F3 2026-12-30

Verdict: pass (no bugs; one mismatch with the plan to settle, the rest are nits)

Tests: `scripts/test.sh`: 590 passed, 0 failed, with `LLVM_SYS_231_PREFIX` unset. `scripts/memory-asan.sh`: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, the same counts as before. No pre-existing failures. The `asan` job has not run on GitHub, so the workflow is checked only by reading, YAML parsing and local trials.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/.github/workflows/build.yml:44: `timeout-minutes` is 15.
   - Why it matters: the S6 rule (twice the 4-core time, rounded up to 10) gives 10. The S6 log and check report both say 10, and the F3 log lists no change. More margin is reasonable, since the measurement excluded installing LLVM and the toolchain, but nothing records it. I cannot tell whether the user made this edit.
   - Fix: confirm the value with the user, then correct the rule in S6 and the log, or restore 10.
2. [severity: design, minor] build.yml:70: `if: failure()` does not cover the job's own time limit. GitHub treats that as cancelled, so a hanging test leaves no logs (from knowledge of Actions, not tested).
   - Fix: put a shorter `timeout-minutes` on the step "Test under AddressSanitizer". A step that times out counts as a failure, so the upload then runs.
3. [severity: design, minor] /home/jordy/Documents/imp-lang/docs/design/memory-checking.md, step S8: it plans a separate workflow with "the build job's steps". `LLVM_SYS_231_PREFIX` is now set at the workflow level of `build.yml`, so copying only the steps loses it, and `llvm-sys` would not find LLVM if it is not on the `PATH`.
   - Fix: name the variable in S8. Also decide there whether that workflow uploads its logs.
4. [severity: nit] /home/jordy/Documents/imp-lang/scripts/lib.sh, `memory_summary`, `grep -E '^error|^ *--> '`: it also prints the `-->` lines of warnings and notes, without their message. With a fake `cargo.log`, `--> src/w.rs:3:9` from a warning appeared above the first error and reads as if it belonged to it.
   - Fix: print only the first `-->` after each `^error` line, for example with awk.
5. [severity: nit] /home/jordy/Documents/imp-lang/scripts/memory-asan.sh:6 (130 characters), :21 (119) and :82 (102) are over 100 characters. Rewrap at least the usage comment on line 6.

F3 items, all met:
- S6.2: `CARGO_TERM_COLOR=never` is exported, and `error` and `-->` lines are printed (see finding 4).
- S6a.1, S6a.3: `memory_reset_logs` and `memory_native_packages` are in `lib.sh` and used by the script. The `MEMORY_LOGS` comment is correct.
- S6a.2: `-p "conway kmeans"` is now an error.
- S6.1: `.cargo/config.toml` is gone. The workflow-level prefix is set for both jobs. `docs/develop/index.md` matches the lookup in `llvm-sys`'s `build.rs`, and the README has no build instructions. The sentence in `llvm-codegen.md` is corrected.
- S6.3: the upload step is present.
- S6.5: the pinned version is named in no other workflow, script or user doc. `IMP_NIGHTLY` remains only in the design doc: the reviews and reports, Q15, and the text of F3 itself.

Also checked:
- The symlink, with a separate `RUSTUP_HOME`: `rustup toolchain link nightly` is refused, as the comment says. After `ln -sT`, `rustup run nightly` and `cargo +nightly` work, and `memory-asan.sh -p matmul` passes (6 tests).
- The pin `nightly-2026-12-25` is the same build as the installed nightly (manifest date 2026-12-25).
- A missing nightly gives a clear error and downloads nothing. `-p nosuch`, `--release`, a bare `-p`, `""` and the filter `nosuchtest` all exit 1.
- I did not force a rebuild of `llvm-sys` myself; that part of "Done when" rests on the log.

Logged deviations: the symlink instead of `rustup toolchain link`, and the build instructions in `docs/develop/`. The step text allows both, so neither needs a question. The time limit in finding 1 is not logged.

I changed no source file in the repository; my runs rewrote `target/`. The logs in `target/memory/logs` are now from the run with the filter `nosuchtest`.

### F4 2026-12-30

Verdict: pass

Tests: `scripts/test.sh`: 590 passed, 0 failed (`LLVM_SYS_231_PREFIX` unset). `scripts/memory-asan.sh`, full run: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed, the same counts as before. No pre-existing failures.

Findings: none that need a change.

F4 items, all met:
- F3.1: `/home/jordy/Documents/imp-lang/.github/workflows/build.yml` keeps `timeout-minutes: 15` on the job `asan`. The S6 text now gives a rule that fits it: more than twice the 4-core time, which the log records as 2 min 33 s.
- F3.2: the step "Test under AddressSanitizer" has `timeout-minutes: 10`, about 4 times the measured time. This leaves 5 minutes of the job's limit for installing Rust and LLVM and uploading the logs. The comment gives the reason.
- F3.3: S8 names `LLVM_SYS_231_PREFIX: /usr/lib/llvm-23` and the upload of logs on failure.
- F3.4: `memory_summary` in `/home/jordy/Documents/imp-lang/scripts/lib.sh` prints each `^error` line with only its first `-->` line.
- F3.5: no line in `memory-asan.sh`, `memory-runner.sh` or `lib.sh` is over 100 characters.

"Done when", checked independently:
- A fake `cargo.log` with a warning before the error, a note with its own `-->`, and a warning after it shows only the errors and the one error location. Real `cargo build` output with two errors also gives the right two locations.
- A log without `^error` lines shows its last 20 lines. The summary sets `rc=1` in all these cases.
- `build.yml` parses as YAML, with the limits on the intended job and step.

Not verified: the workflow has not run on GitHub. That a timed-out step counts as a failure, so that `if: failure()` uploads the logs, is from knowledge of Actions, not a test.

Logged deviations: none, and I found none unlogged.

I changed no source file in the repository. My runs rewrote `target/`, and `/home/jordy/Documents/imp-lang/target/memory/logs` now holds the full clean run. My fake logs are in `/tmp/claude-1000/s/098333947429/scratchpad/f4`.

### S7 2026-12-30

Verdict: pass (one small fix and one nit, both fit F5)

Tests:
- `scripts/test.sh`: 590 passed, 0 failed.
- `memory-asan.sh`, full: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed. An earlier run had one jit failure, `build::tests::archive_holds_the_object`, with "Disk quota exceeded". My own scratch build had filled `/tmp`; it passed once I freed the space.
- `memory-valgrind.sh`, full: 169 passed, 0 failed, in 71 s on 16 cores with some of the build already cached.

"Done when" criteria:
- `-p stdlib prod` runs exactly 3 tests.
- `-p imp_lang`, `nosuchtest`, `--release`, a bare `-p` and an empty argument all exit with 1 and a clear message. So does a missing `valgrind`.
- A build error (here, the full disk) is reported from Cargo's `error` lines, exit 1.
- Planted `bad`: checked, but not through the full script, as there was no room for a second build tree. I compiled the planted `matmul.imp` with `target/debug/imp_lang`, linked it into a small test binary and ran `memory-runner.sh` on it with the `valgrind` tool. It fails with `Invalid read of size 8` at `IMP_bad__f64_n`.
- The same binary also showed that a `mem::forget` leak, a branch on an uninitialised value, a failed assertion, an abort and `exit(0)` are each recorded as `fail`. An ignored test is not recorded.
- `VALGRIND_OPTS=--track-origins=yes` is accepted (matmul and pi pass).

The log lists no deviations, and I found none. The files changed match the Plan.

Findings:
1. [severity: bug, minor] `/home/jordy/Documents/imp-lang/scripts/memory-runner.sh:31`: when a test dies from a signal (abort, segfault) and the core limit is not 0, Valgrind writes `vgcore.<pid>` to the current directory. The limit is `unlimited` on this machine. I reproduced it: 10 MB per crash, for both `abort()` and a segfault.
   Why it matters: Cargo runs tests in their package's directory, so the file would land in `stdlib/` or `examples/<x>/`. `.gitignore` only has `/target`, so it shows up as untracked and could be committed. The script header says that output is below `target/memory/`.
   Suggested fix: `ulimit -c 0` in the runner, before the test is run. I confirmed that Valgrind then writes no file and the exit status is still 134.
2. [severity: nit, from the Plan] `/home/jordy/Documents/imp-lang/scripts/memory-valgrind.sh:35`: 40 lines do not hold one whole use-after-free report. The Rust test harness adds about 25 lines to each stack. In my sample, "free'd" was at line 31 and "Block was alloc'd at" at line 58, so the allocation site is cut off. For the planted invalid read, the allocation stack was cut partway.
   The log path is printed, so nothing is lost. Suggested fix: `--num-callers=8` or so in the runner, or an excerpt that keeps the headers and the first frames of each stack, as `memory-asan.sh` does.

I changed no tracked files; `git status` is the same before and after. I removed my scratch files, and also `/tmp/imp_build_test_915282`, left by the test that hit the quota. `matmul.imp.bak` and `test_matmul.rs.bak` in the shared scratchpad are not mine, so I left them. `/tmp` is close to its user quota (about 5.2 of 5.4 GB, nearly all in `/tmp/claude-1000`), so later runs may hit the same error.

### S8 2026-12-30

Verdict: pass (nothing to fix in the file; the user should know finding 1 before planning the manual run)

Tests:
- `scripts/test.sh`: 590 passed, 0 failed. No pre-existing failures.
- `scripts/memory-valgrind.sh`, the command the workflow runs: 169 passed, 0 failed. It took 1 min 8 s on all cores and 1 min 44 s with `taskset -c 0-3`, both with Valgrind 3.28.1 and a warm build.
- The workflow has not run on GitHub. I checked it by reading, by parsing the YAML and by running its script locally. `actionlint` is not installed here.

Findings (most severe first):
1. [severity: design, minor] /home/jordy/Documents/imp-lang/.github/workflows/memory-valgrind.yml:4-7: GitHub offers `workflow_dispatch` and runs `schedule` only for a workflow file that is on the default branch (from knowledge of Actions, not tested).
   - Why it matters: the last "Done when" item, a manual run by the user, cannot be done from the branch `memory-checking` or on its pull request. The open question whether Ubuntu's Valgrind can run these binaries therefore stays open until after the merge.
   - Suggested fix: say in S8 that the confirmation follows the merge. To know earlier, the user could temporarily add a `pull_request:` trigger and remove it again before merging.
2. [severity: docs, nit] Plan S8, last sentence, and the coming S9: GitHub also disables scheduled workflows in a public repository after 60 days without activity (same basis). The nightly check could then stop unnoticed. Suggested fix: add this to the limits that S9 documents.

"Done when" criteria:
- The file parses as YAML: met. It has both triggers, the job limit of 30 minutes, `apt-get install -y valgrind`, `LLVM_SYS_231_PREFIX: /usr/lib/llvm-23` and the log upload on failure.
- Manual run by the user: open, see finding 1.

Also checked:
- The checkout, Rust and LLVM steps are identical to those of the job `build`, and the `env` block matches `build.yml`.
- `permissions` is read-only, and the scripts the workflow needs are executable.
- The step limit of 25 minutes leaves 5 for setup, so a hanging test still gets its logs uploaded unless setup takes longer than that.
- 25 minutes looks ample. The 4-core test run is above. I did not measure a cold build: my attempt filled the scratch disk, and I removed it. The nearest figure is the log's 2 min 33 s for the whole ASan script from empty target directories on 4 cores.
- IMP objects are built for the CPU `generic` (`imp_lang/src/codegen/llvm.rs:256`), so the runner's CPU does not add instructions that an older Valgrind might not know.
- No log path from the full run contains a character that I know `upload-artifact` to reject.
- The comments stand alone, and I saw no unplanned change that belongs to S8.

Logged deviations: there are two, neither with a matching answered question. Both are harmless.
- Only the setup steps of the build job are taken. This is sensible, as the script builds and runs the tests itself.
- The extra step limit of 25 minutes follows the pattern of F4.2 in `build.yml`.

I changed no source file in the repository. My runs rewrote `target/`, including `target/memory/`.

### F5 2026-12-30

Verdict: changes needed (one number or the excerpt; the rest of F5 is fine)

Tests:
- `scripts/test.sh`: 590 passed, 0 failed. No pre-existing failures.
- `scripts/memory-valgrind.sh`, full: 169 passed, 0 failed (66 s).
- `scripts/memory-asan.sh`, full: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed.
- 10 planted faults, run through `memory-runner.sh` with the `valgrind` tool: all recorded as `fail`. I linked a small test binary by hand (planted `matmul.imp` plus the prebuilt `imp`), because a second build tree hit the `/tmp` quota. So I applied the script's 40-line cut to the logs myself.

Findings (most severe first):
1. [severity: bug, minor] /home/jordy/Documents/imp-lang/scripts/memory-runner.sh:25-27: `--num-callers=8` does not fix S7.2 for a use after free that is read from the test itself, the kind of report S7.2 cites. The 40 printed lines still end before the allocation site. Valgrind prints inlined frames as extra lines, so 8 callers in the test harness take about 25 lines. The comment on line 25 is therefore not true in general. The F5 log tried only an invalid read, which does fit.

   Line of the "alloc'd" header / line of the test's own frame in the allocation stack:

   | `--num-callers` | read after free, IMP array | read after free, host array | out-of-bounds read, host array | double free |
   |---|---|---|---|---|
   | 8 (current) | 39 / 44 | 40 / 48 | 21 / 29 | 23 / 28 |
   | 6 | 28 / 33 | 29 / 37 | 12 / 20 | 18 / 23 |
   | 5 | 25 / 30 | 26 / 34 | 10 / 18 | 16 / 21 |

   Suggested fix: `--num-callers=6`, the largest value I tried that fits all four (I did not try 7). It keeps the user's choice of `--num-callers`. The cost is that deeper IMP call chains lose their outer frames, also in the full log. The alternative keeps full stacks in the log and shortens only the excerpt, by printing the headers and first frames of each stack as `memory-asan.sh` does. That departs from the user's decision, so ask first.
2. [severity: docs, nit] same line: an option on the command line beats `VALGRIND_OPTS`, so a user cannot get deeper stacks that way. With `VALGRIND_OPTS=--num-callers=30` the report stayed short (53 lines, against 97 without the runner's option). This matters because the log now holds only short stacks, and the header of `memory-valgrind.sh` recommends `VALGRIND_OPTS` for more detail. Suggested fix: say so in that header, or have the runner put its default in front of the user's `VALGRIND_OPTS` instead of on the command line.
3. [severity: docs, nit] /home/jordy/Documents/imp-lang/docs/design/memory-checking.md, Plan S7: the runner's Valgrind command is listed without `--num-callers`. Earlier fix steps also corrected the text of the step they changed.

F5 items:
- S7.1: met. With the core limit `unlimited`, a planted abort and a segfault left no `vgcore` file. `ulimit -c 0` runs before the test, in the per-test process only. It also applies to ASan runs, which is harmless.
- S7.2: partly met, see finding 1. Leaks, the invalid reads outside a buffer and the double free do show the allocation site within 40 lines.
- S8.1: met, S8 says the manual run follows the merge and why.
- S8.2: met, S9 names the 60-day limit.

Logged deviations: none, and I found none unlogged.

I changed no tracked files. My runs rewrote `target/`, and I removed my own scratch files. `/tmp` is still close to its user quota (nearly all in `/tmp/claude-1000`, from other work), so another full build there will fail.

### F6 and revised S8 2026-12-30

Verdict: pass (F6 and the revised S8; the findings are nits, and the CI job is unproven until it runs on GitHub)

Tests:
- `scripts/test.sh`: 590 passed, 0 failed. No pre-existing failures.
- `scripts/memory-valgrind.sh`, full: 169 passed, 0 failed (66 s, 16 cores, Valgrind 3.28.1, warm build).
- `scripts/memory-asan.sh`, full: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed. Same counts as before.
- Planted faults (read after free of a host array, leak, abort) in a small standalone test binary, run through `memory-runner.sh` with the `valgrind` tool: all recorded as `fail`, and a clean test as `pass`. I did not repeat the matmul/IMP-array case: a second build tree hit the scratch disk quota.

Findings (most severe first):
1. [design, minor, not verified] /home/jordy/Documents/imp-lang/.github/workflows/build.yml:91-92: only `valgrind` is installed explicitly. On Debian and Ubuntu, `libc6-dbg` is a recommended package, not a required one. If the runner image skips recommended packages, Valgrind may stop at startup because it cannot redirect functions in a stripped `ld.so`. Every test would then fail, which looks like "Ubuntu's Valgrind cannot run these binaries", and S8 says to drop the job in that case. Suggested fix: install `valgrind libc6-dbg`, or at least rule this out before dropping the job.
2. [docs, nit] /home/jordy/Documents/imp-lang/docs/design/memory-checking.md, Plan F5: S8.1 and S8.2 are ticked, but describe a scheduled workflow that no longer exists, and S8 and S9 no longer contain what they ask for. Only the log of S8 says they are overtaken. Suggested fix: mark both "overtaken by the revised S8" in the Plan.
3. [docs, nit] Same file, Questions: moving Valgrind into `build.yml`, on every pull request and without a nightly run, is recorded as a user decision in S8 and the log, but has no question. Q10 covers only the ASan job. Suggested fix: add an answered question.

F6 "Done when":
- First 40 lines reach the test's own allocation frame: met. In my read after free it is on line 35, and the "alloc'd" header on line 27. The margin is about 5 lines, so a test with more inlined frames can still be cut off. The full log keeps the frame unless it is more than 6 callers deep.
- `VALGRIND_OPTS=--num-callers=30` gives deeper stacks: met. The log grows from 43 to 100 lines, with the allocation frame on line 70. `VALGRIND_OPTS=--track-origins=yes` keeps the short default, as intended.
- Full runs with unchanged counts: met.
- F5.1 to F5.3 are all done: the runner's comment, the header of `memory-valgrind.sh` and the text of S7 match the code. The abort left no `vgcore` file.

S8 "Done when":
- Parses as YAML: met. The jobs are `build`, `asan` and `valgrind`, triggered by `pull_request` only, and `memory-valgrind.yml` is gone.
- The setup steps equal those of `build`, `LLVM_SYS_231_PREFIX` comes from the workflow level, the limits are 15 and 10 minutes, and the artifact names differ. The steps of `build` are unchanged.
- IMP objects are built for the CPU `generic`, so the runner's CPU adds no instructions that an older Valgrind might not know.
- Open: the user confirms on a pull request that the job passes. I checked the workflow only by reading, parsing and running its script locally. I did not measure a cold build on 4 cores, so whether 10 minutes is enough is also open.

Logged deviations: F6 has none, and I found none unlogged. For S8, see finding 3.

I changed no file in the repository except build output and logs below `target/`, and removed my scratch files.

### S9 2026-12-30

Verdict: pass (no bugs; a few docs fixes are worth making)
Tests: scripts/test.sh: 590 passed, 0 failed, no pre-existing failures. `mdbook build docs` passes (I built into my scratch directory). I also ran these:
- `memory-asan.sh -p matmul`: only the native part ran, 6 passed.
- `memory-valgrind.sh -p stdlib prod`: 3 passed.
- `memory-valgrind.sh -p stdlib nosuch`: "no test ran", exit 1, as the chapter says.
I did not run either script in full. These runs replaced the `native` and `valgrind` logs in target/memory/logs with their own.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/docs/develop/memory-checking.md:87: "To see the code that a test ran, look at `<module>.ll`" is inaccurate.
   - Why: `<module>.ll` is the output of `codegen::llvm`, before O2 and before the `asan` pass. The matmul.ll of the ASan build has no `asan` in it. A reader who compares a report with this file may look for an access that O2 moved or removed.
   - Also, "the `OUT_DIR` of its package" is hard to find: each part has its own target directory, e.g. target/memory/asan-native/<host>/debug/build/matmul/<hash>/out/matmul.ll.
   - Fix: say "the LLVM IR of a native test before optimisation and instrumentation", and give the path pattern below target/memory/.
2. [severity: docs] /home/jordy/Documents/imp-lang/docs/develop/memory-checking.md:115: the limit on O2 is given for ASan only.
   - Why: `codegen::object` always runs O2, so Valgrind cannot see an access that O2 removed either. As written, a reader may expect Valgrind to catch what ASan misses here. The Design has the same gap.
   - Fix: "Neither tool sees an invalid access that O2 removes: ASan instruments after O2, and Valgrind runs the optimised object."
3. [severity: nit] /home/jordy/Documents/imp-lang/docs/develop/memory-checking.md:72-73: "The last line of the log of a failed test is its exit status" does not hold for `(listing).log`. The runner writes that log when a test binary cannot list its tests, and adds no status line. The file is also missing from the table at line 66. Fix: add a table row for `<binary>/(listing).log`.
4. [severity: nit] /home/jordy/Documents/imp-lang/docs/develop/memory-checking.md:55-85: the Valgrind excerpt is described, the ASan one is not. It prints selected lines and only frames #0 to #4 of each stack, so the full stacks are only in the log. Fix: add one sentence.
5. [severity: nit] /home/jordy/Documents/imp-lang/docs/develop/memory-checking.md:90: the line has 105 characters; the rest of the chapter wraps at 100. Fix: rewrap.

"Done when" and scope:
- All S9 criteria are met: the chapter describes what exists, no text calls it a proposal, and it is linked from docs/develop/index.md and docs/SUMMARY.md. docs/develop/architecture.md names `address_sanitizer`, and the row in docs/design/_index.md is updated.
- README.md has no list of `Ctx` fields, as the log says.
- I compared the chapter's commands, part names, log paths, self-checks, CI jobs, artifact names and time limits with the scripts, build.yml and the code. Apart from the findings above, they match.
- Both logged deviations are sound. Leaving out the scheduled-workflow limit follows from Q16. The Summary edit was needed for "no text calls it a proposal".

Outside S9, for the review of the whole feature: neither the Plan nor the Implementation log mentions scripts/test-stdlib.sh, its use in the `build` job and README.md, or the `--locked` added to check.sh, run.sh, snapshot.sh and test.sh. S6 requires the job `build` to be unchanged. If these are the user's own edits or a separate task, nothing is needed; otherwise log them.

### Feature 2026-12-30

Verdict: changes needed (one small CI fix, finding 1; the compiler and memory-checking parts pass)

Tests: all pass, and I saw no pre-existing failures.
- `scripts/test.sh`: 590 passed, 0 failed. `scripts/test-stdlib.sh`: 171 passed, 0 failed. `scripts/check.sh`: ok.
- `scripts/memory-asan.sh`, full: native 170, jit 559, imp-on 32, imp-off 31 passed, 0 failed (29 s, warm build).
- `scripts/memory-valgrind.sh`, full: 169 passed, 0 failed (73 s).
- Argument errors behave as planned: unknown package, `--release`, `-p` without a value, a filter that matches nothing, a directory as symbolizer. `-p matmul` runs only `native`; `-p stdlib prod` runs 3 tests.
- `mdbook build docs` passes; rustfmt is clean on the four Rust files I checked (object.rs, build.rs, test_jit.rs, test_stdlib.rs).

Findings (most severe first):
1. [severity: bug] /home/jordy/Documents/imp-lang/.github/workflows/build.yml:35,38 with /home/jordy/Documents/imp-lang/scripts/check.sh:10 and /home/jordy/Documents/imp-lang/scripts/test.sh:14: compile errors are hidden in CI.
   - Cause: `dtolnay/rust-toolchain` sets `CARGO_TERM_COLOR=always` unless it is already set. The colour codes then stop both scripts' `error` greps from matching.
   - Reproduced for `check.sh` in a scratch copy with a planted type error: with `always` it exits 1 and prints nothing; with `never` it prints the error. `test.sh` printed only `tests: FAILED` with `always`, but that run also hit a full disk. Its `^(error|...` pattern has the same flaw.
   - Impact: the earlier `cargo build` step still shows errors in non-test code. An error in test code only leaves no reason in the log. The job used to run plain `cargo`, so this is a regression. F3 (S6.2) fixed the same problem in the memory scripts only.
   - Fix: `export CARGO_TERM_COLOR=never` once in `scripts/lib.sh`, and drop the two copies in the memory scripts.
2. [severity: docs] /home/jordy/Documents/imp-lang/README.md: its Testing section was moved to `docs/develop/testing.md` while I was reviewing (17:30, not by me). It may be unfinished or a separate task. These still link to the README's `#testing`: `docs/develop/conventions.md:100`, `docs/glossary.md:308,314,317`, `docs/design/_index.md:35,36,60`, `docs/design/scp-integration-tests.md:6`, `docs/design/integration-tests.md:6`. Fix: point them to the new chapter. I did not review the move beyond this.
3. [severity: nit] /home/jordy/Documents/imp-lang/stdlib/src/test_stdlib.rs:148: the child process of `asan_reports_an_invalid_write` aborts on purpose without marking itself non-dumpable. Each run therefore leaves a SIGABRT entry in `coredumpctl` (seen here), and a desktop crash reporter may show it. `ulimit -c 0` does not prevent this when `core_pattern` is a pipe. The JIT harness avoids it with `disable_core_dump`. Fix: do the same `prctl` call in the child.

Design against code:
- `address_sanitizer` is off by default and read only in `codegen::object::optimise`, after O2. The JIT harness shares that function. I did not repeat the byte-for-byte comparison of S0 and S1.
- Building matmul in one target directory with and without `-Zsanitizer=address` gives separate build directories, so toggling does not reuse a stale object.
- Both self-checks ran in the full ASan run. The `//!` headers and comments match the code and stand alone.
- The chapter matches the scripts and the workflow. The feature changes no AST node, traversal or invariant.

Logged deviations:
- "Outside the Plan" (`test-stdlib.sh`, its use in the job `build`, `--locked`) is logged as confirmed by the user, but has no answered question. It also overrides S6's "the job `build` is unchanged". Finding 1 comes from this change.
- The toolchain symlink instead of `rustup toolchain link` (F3) has no question either. It is a sound technical necessity and is explained in `build.yml`.

Not verified:
- The jobs `asan` and `valgrind` have not run on GitHub, according to the log. Whether 10 minutes is enough for a cold build there, and whether Ubuntu's Valgrind handles these binaries, stays open until a pull request.
- I did not repeat the planted memory faults of S3 and S7; I rely on the log for those.

I changed no repository files; my runs only rewrote build output and logs below `target/`. My first full runs, in a scratch copy, filled the `/tmp` quota, so I deleted that copy and reran them in the repository. `/tmp` still has little room for a second build tree.
