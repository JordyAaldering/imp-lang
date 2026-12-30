# Memory checking

This is a proposal for adding memory-error checks to development and CI. IMP's generated code
uses raw pointers and explicit reference counting, so the normal Rust checks do not cover every
memory-safety risk. In particular, a safe-looking Rust call can enter an IMP-generated native
object that contains an invalid access or an incorrect release.

The proposed setup uses two complementary tools:

- **Valgrind** checks ordinary test executables without requiring a special build.
- **AddressSanitizer (ASan)** instruments both the host-side Rust code and the IMP-generated LLVM
  code, and gives faster feedback at the cost of a separate build.

Neither tool replaces the existing reference-counting counters in `imp::stats`. The counters are
deterministic ownership assertions and are especially useful in the compiler's JIT tests. ASan
and Valgrind find a different class of errors, such as out-of-bounds accesses, use-after-free,
double frees, and allocator misuse.

## Why both compilation paths matter

An IMP module compiled by a host crate's `build.rs` crosses two compilation boundaries:

```text
IMP source
  -> compiler passes
  -> LLVM IR
  -> codegen::object
  -> native object linked into the Rust test executable
```

Rust sanitizer flags affect the Rust crates, but not this native object. Similarly, running a
sanitized compiler does not automatically instrument the object it emits. A complete ASan setup
must therefore instrument:

1. Rust code, including `imp` and the generated Rust wrapper;
2. the LLVM module emitted by `codegen::object`;
3. the same LLVM module when it is loaded by the MCJIT test harness.

Checking only the first two would leave the compiler's many JIT tests outside ASan coverage.
Checking only the Rust process would still allow uninstrumented IMP code to access invalid
memory.

## Valgrind

Valgrind should be the first addition because it works with the normal build and can validate the
complete native executable without changes to IMP's compiler pipeline.

Add a `scripts/memory-valgrind.sh` wrapper that runs the standard library and example test
binaries through Valgrind. Cargo can select the runner through the target runner environment
variable, so the script can use the usual Cargo test command instead of discovering executables
under `target/`.

The runner should enable at least:

- `--error-exitcode=1`, so CI fails on a Valgrind error;
- `--leak-check=full`;
- `--track-origins=yes`;
- `--show-leak-kinds=all`, initially useful while classifying results.

The first target set should be:

```text
stdlib and examples
```

These packages execute IMP code in ordinary, statically linked test executables and therefore
cover the Rust wrapper, the runtime, and the generated native object. The compiler's MCJIT suite
can be added later if it produces useful reports and acceptable run times.

Valgrind is considerably slower than the normal suite. It should be available on demand during
development and as a nightly or manually triggered CI job, not as a prerequisite for every pull
request.

## AddressSanitizer

ASan should be a separate CI mode. It should not change normal Cargo profiles or the ordinary
development commands.

### Rust

Use nightly Rust with AddressSanitizer enabled:

```sh
RUSTFLAGS="-Zsanitizer=address" \
RUSTDOCFLAGS="-Zsanitizer=address" \
cargo +nightly test
```

ASan requires nightly Rust, while this use of ASan does not require a separately sanitized copy
of the standard library. A dedicated script should set `ASAN_OPTIONS` and keep the exact command
in one place.

### Generated IMP code

Add an `address_sanitizer` field to `Ctx`. `build::build_module` should set it when the host is
being compiled with:

```rust
cfg!(sanitize = "address")
```

The field belongs in `Ctx`, like `checks`, `stats`, and the target, instead of reading environment
variables inside a later pass. It describes how the current compilation is being performed.

When it is enabled, `codegen::object` should run LLVM's AddressSanitizer pass after the normal O2
pipeline. The resulting instrumentation will reference the ASan runtime that the sanitized Rust
executable links. The same conditional pass must be used when
`codegen::llvm::test_jit::load` prepares a module for the JIT.

Instrumenting the shared IR generation directly is not necessary: applying the pass to the module
in the object and JIT paths keeps the sanitizer mode local to native code generation and leaves
printed LLVM IR unchanged. A test should verify that enabling the mode emits the expected ASan
instrumentation and that the normal mode does not.

### Leak detection

ASan's address checks and LeakSanitizer are related but should be controlled separately:

- Out-of-bounds access, use-after-free, and double-free reports should be fatal in every ASan run.
- Leak checking should initially be enabled for the standard library and example executables.
- The `imp_lang` JIT suite should start with `detect_leaks=0`.

The JIT harness deliberately leaks LLVM `Context` values by boxing them with a static lifetime.
Those contexts also contain state that is intentionally reused for the life of the test process.
Enabling LeakSanitizer for this suite before removing that design assumption would mix compiler
harness leaks with IMP object leaks. The existing `imp::stats` assertions continue to check the
IMP allocations in JIT tests, while ASan checks invalid accesses.

If the JIT ownership is later redesigned to remove the leaked contexts, the compiler suite can
enable leak detection too.

## Error policy

Memory-checking runs should fail on the first report:

```text
ASAN_OPTIONS=abort_on_error=1:halt_on_error=1
```

Do not demote reports to warnings or add broad suppressions. A reproducible report caused by a
known limitation belongs in the runner with a narrow, documented suppression and a linked TODO
item. The normal result must be a clear process failure.

Crashes without a useful report should preserve the normal test output and the compiler's IR.
For example, a failing native object can be compared with the `<module>.ll` written into its
`OUT_DIR`.

## CI rollout

Add memory checks as separate jobs rather than extending the existing `build` job:

1. **Valgrind, nightly or manual:** standard library and examples under the Valgrind runner.
2. **ASan, pull-request CI:** compiler/runtime tests plus standard library and examples, initially
   with leak detection disabled for the compiler JIT suite.
3. **Optionally, LeakSanitizer, nightly:** native standard library and example tests with full leak
   reporting after expected host and toolchain behaviour has been classified.

The ordinary commands remain unchanged:

- `scripts/check.sh` for a quick compiler check;
- `scripts/test.sh` for compiler and runtime tests;
- the workspace test command for standard library and example integration tests.

This keeps the fast feedback loop while making the memory checks a supported and repeatable part
of development.

## First implementation step

The smallest useful first step is Valgrind only:

1. add `scripts/memory-valgrind.sh`;
2. document it in `scripts/README.md`;
3. run it on the standard library and examples;
4. classify any reports and add only defects that are in scope to the TODO list;
5. add the script as a nightly CI job.

ASan can then be added independently. That stage changes the compiler's object-generation path
and needs focused tests for both normal and instrumented builds.
