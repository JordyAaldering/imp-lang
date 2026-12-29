# Scripts

Small helpers for working on IMP, used by both humans and Claude. Run them from anywhere; path
arguments are relative to the current directory. Each script starts with a usage comment. Output
is kept short because agents read it.

## Design docs (`docs/design/<feature>.md`)

| Script | Description |
|---|---|
| `new-feature.sh <feature>` | Create a design doc from the template. |
| `status.sh` | Stage and number of open questions of every feature. |
| `questions.sh [<feature>]` | List open questions of one or all features. |
| `section.sh <feature> <section>` | Print one section of a design doc (`Design`, `Plan`, ...). |
| `set-stage.sh <feature> <stage>` | Set a feature's stage (`design`, `refine`, `implement`, `check`, `done`). |

## Code documentation

| Script | Description |
|---|---|
| `phases.sh` | Compiler passes in pipeline order, with their module and one-line purpose. |
| `phase-docs.sh <name>...` | Full `//!` header of the given passes or phases (e.g. `typecheck::type_infer typecheck`). |
| `file-doc.sh <file-or-dir>...` | `//!` module docs of the given files, or of every `.rs` file in a directory. |
| `fn-doc.sh <name> [<file-or-dir>]` | `///` docs and signature of every function with this name (default: `imp_lang/src`). |

## Build and run

| Script | Description |
|---|---|
| `check.sh` | `cargo check` of the compiler crates, printing errors only. |
| `test.sh` | Tests of `imp_lang` and `imp` (unit tests and golden cases), printing a summary and failures only. |
| `run.sh <file.imp> [<pass>]` | Compile a program and print the AST or code after a pass, or after the last pass of a phase (default `codegen::llvm`, the LLVM IR). Applies the `//@ flags` directives. |
| `snapshot.sh <dir>` | `-b` output, stderr and exit code of every program (stdlib, examples and the golden cases that have an `.out` file) for every pass, with and without `--debug-print`, one file each, into an empty `<dir>`. Compare with `diff -r`. |
| `allocs.sh [<file.imp>...]` | `malloc` and `calloc` calls per function in the `opt -O2` IR (default: the matmul and stencil examples). |
| `changes.sh` | Uncommitted changes relative to `HEAD` (read-only git). |

`lib.sh` holds shared helpers and is sourced by the other scripts, not run directly.
