# memory-checking

**Stage:** implement
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

Tools for people who work on IMP to find memory errors in generated code: AddressSanitizer
(ASan) for invalid accesses and leaks, and Valgrind for uninitialised reads. It is a
compiler-internal feature: no new syntax. Users of IMP do not need any of these tools, and the
code generated for them does not change. A "never reuse" mode, for wrong in-place updates, is
designed here but waits for static reuse.

The rough proposal that started this is [memory-checking](../develop/memory-checking.md). Where
the two differ, this document holds.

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

All but the first see only the paths that the tests run. ASan also misses:

- An invalid access that O2 has removed, because the pass runs after O2.
- An access so far outside its array that it lands in another live allocation. JIT tests with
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
- **`IMP_NIGHTLY` names the toolchain** (default `nightly`), so that CI can pin one. The script tests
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
- S1: `object.rs`: the object of a program that reads an array contains the bytes `__asan_` with the
  mode on and not with it off. `build.rs`: `has_address` on `address`, `address,leak`, `leak`,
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

- [ ] S0: Refactor, no change in output. Extract `optimise(module: &Module, machine: &TargetMachine,
  ctx: &Ctx)` from `object::emit` and call it in `test_jit::load`. Files: `codegen/object.rs`,
  `codegen/llvm/test_jit.rs`. Done when: the output is identical and `scripts/test.sh` passes.
- [ ] S1: ASan for objects. `Ctx::address_sanitizer`; `optimise` adds the attribute to every function
  with a body and runs `asan` after O2; `build_module` sets the field with
  `has_address(list: &str) -> bool`, which splits `CARGO_CFG_SANITIZE` at commas and looks for exactly
  `address`. Files: `driver.rs`, `build.rs`, `codegen/object.rs`. Done when: its tests pass, the
  output with the mode off is identical, and matmul links and passes under ASan:
  `ASAN_OPTIONS=abort_on_error=1 RUSTFLAGS=-Zsanitizer=address CARGO_TARGET_DIR=target/memory/asan-native
  cargo +nightly test --tests --target <host> -p matmul`.
- [ ] S2: ASan for the JIT. `load` sets the field to `cfg!(imp_asan)`; then, after `optimise`, it
  deletes the globals `llvm.used`, `llvm.global_ctors` and `llvm.global_dtors`, and after those the
  functions `asan.module_ctor` and `asan.module_dtor`, each if present. `assert_data_freed` expects
  `double-free` under `imp_asan`. `Cargo.toml` gets
  `[lints.rust] unexpected_cfgs = { level = "warn", check-cfg = ['cfg(imp_asan)'] }`. Files:
  `codegen/llvm/test_jit.rs`, `codegen/llvm/fundef.rs`, `imp_lang/Cargo.toml`. Done when:
  `scripts/test.sh` passes without a new warning, and so do all `imp_lang` tests, including
  `asan_reports_an_invalid_read`, with the `jit` settings from the table in S3, given by hand.
- [ ] S2a: The self-check for native tests, `asan_reports_an_invalid_write`, and the `[lints.rust]`
  entry of S2 in `stdlib/Cargo.toml`. Files: `stdlib/Cargo.toml`, `stdlib/src/test_stdlib.rs`. Done
  when: `scripts/test.sh` and `cargo test -p stdlib` pass without a new warning; and with the command
  of S1 for `-p stdlib`, plus `--cfg imp_asan` in `RUSTFLAGS` and
  `CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false`, the test passes, and fails with the field forced to
  false in `build_module` (undone afterwards).
- [ ] S3: `scripts/memory-asan.sh` and the runner.

  The **runner** gets a test binary and its arguments from Cargo, and from the script, through the
  environment, the tool (`asan` or `valgrind`), the part's log directory and the number of processes.
  It lists the tests with `<binary> <args> --list --format terse`, and runs each as
  `<binary> <test> --exact` with `xargs -P`. Logs are `target/memory/logs/<part>/<binary>/<test>.log`,
  with `::` as `.`. It adds a line `pass <binary> <test>` or `fail <binary> <test> <log>` to
  `logs/<part>/results`. If listing fails, the line is `fail <binary> (listing) <log>`. A test whose output lacks `1 passed`
  although its process succeeded was ignored and is not recorded. It exits with 1 if a test failed.

  The **script** runs, for each part,
  `cargo +$IMP_NIGHTLY test --locked --no-fail-fast --tests --target <host>` with its own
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
    `panicked at`, and frames `#0` to `#4` of each stack; if there are none, the last 10 lines;
  - for a part that failed without a recorded failure, such as a build error, Cargo's `error` lines
    or else the last 20 lines of its output.

  It fails if a part fails, if no test ran in any part, or if there was no filter and a self-check
  did not run: `asan_reports_an_invalid_read` when `imp_lang` was selected,
  `asan_reports_an_invalid_write` when `stdlib` was. `scripts/README.md` lists what the script needs
  (nightly, `llvm-symbolizer`) and describes `IMP_NIGHTLY`: set it to the version
  pinned in `build.yml` to reproduce a failure in CI.

  Files: `scripts/memory-asan.sh`, `scripts/memory-runner.sh`, `scripts/README.md`. Done when: it passes; `-p matmul` runs only the
  native part; `-p nosuch`, `--release` and the filter `nosuchtest` are errors; with
  `IMP_NIGHTLY=nightly-2099-01-01` it names the missing toolchain and downloads nothing; without a
  symbolizer it says so; the time of a run from empty target directories on 4 cores
  (`taskset -c 0-3`) is in the Implementation log; and, each undone afterwards:
  - with the field forced to false in `build_module`, `asan_reports_an_invalid_write` fails;
  - with an extra `release` in the copying path of `FunGen::set`, it names every failed test, and
    passed and failed tests add up to the number in a clean run;
  - a test in stdlib that calls `std::mem::forget` on an `ImpArray` is named as a leak.
- [ ] S6: ASan in pull-request CI: a job `asan` next to `build`, with the same checkout and LLVM steps,
  `dtolnay/rust-toolchain@master` with a pinned nightly, `IMP_NIGHTLY` set to it,
  `ASAN_SYMBOLIZER_PATH=/usr/lib/llvm-23/bin/llvm-symbolizer`, and `timeout-minutes` at twice the
  4-core time measured in S3, rounded up to 10. Pin the nightly that S3 passed with. A comment at the pin says to move it
  together with `rust-version` in `imp_lang/Cargo.toml`, which it may not fall below. Files:
  `.github/workflows/build.yml`. Done when: the file parses as YAML and the job `build` is unchanged.
  The user confirms on a pull request that the job passes, and judges its run time. If it is too slow,
  split it into one job per part (`-p`).
- [ ] S6a: Refactor, no change in behaviour: move from `memory-asan.sh` to `scripts/lib.sh` what S7
  needs too: `memory_args` (packages and filters, rejecting other options), `memory_check_packages`
  (against a list of allowed ones) and `memory_summary` (counts and failures from the results files;
  how to shorten a log is an argument). Files: `scripts/lib.sh`, `scripts/memory-asan.sh`. Done when:
  a full run of `memory-asan.sh` passes with the same number of tests as before, and its argument
  errors from S3 are unchanged.
- [ ] S7: `scripts/memory-valgrind.sh`, on stable Rust, with
  `CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false`, `--locked --tests --no-fail-fast`, target directory
  `target/memory/valgrind` and the runner of S3, `nproc` tests at a time. For `valgrind` the runner
  puts `valgrind --quiet --error-exitcode=99 --leak-check=full --errors-for-leak-kinds=definite
  --show-leak-kinds=definite` in front of the binary. The script checks its arguments as S3's does
  (stdlib and examples only) and that `valgrind` exists. It reports as S3's does, but prints the first
  40 lines of a failed test's log. It uses the functions of S6a. Defects out of
  scope go to `TODO.md`. Files: the script, `scripts/memory-runner.sh`, `scripts/README.md`. Done
  when: `memory-asan.sh` still passes in full; all 169 tests pass or every report is classified;
  `-p stdlib prod` runs exactly 3 tests; `-p imp_lang` and the filter `nosuchtest` are errors; and a
  planted `fn bad(f64[n] a) -> f64 { @selVxA([n], a) }` in `matmul.imp`, called from a test, fails it
  with `Invalid read` (removed again afterwards).
- [ ] S8: Valgrind in CI: a workflow with `schedule` (nightly) and `workflow_dispatch`, the build
  job's steps, `apt-get install valgrind`, and `timeout-minutes: 30`. Files:
  `.github/workflows/memory-valgrind.yml`. Done when: the file parses as YAML. The user confirms with
  a manual run; Ubuntu's Valgrind may be older than the 3.28.1 used here and report differently.
  If it cannot run these binaries, drop the workflow and keep the script.
  GitHub notifies only the last person who changed the schedule of a failed nightly run.
- [ ] S9: Rewrite `docs/develop/memory-checking.md` to describe what exists: what finds what, how to
  run the scripts, how to read a report, and the limits from the Design. Link it from
  `docs/develop/index.md`, and add the field to any list of `Ctx` fields in `docs/` and
  `README.md`. Done when: `mdbook build docs` passes and no text calls it a proposal.
  Also update the feature's row in `docs/design/_index.md`, which says "in design".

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

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->
