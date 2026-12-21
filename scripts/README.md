# Scripts

Small helpers for working on IMP, used by both humans and Claude. Run them from anywhere. Each
script starts with a usage comment. Output is kept short because agents read it.

## Design docs (`doc/design/<feature>.md`)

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
| `phases.sh` | Compiler phases in pipeline order, with their module and one-line purpose. |
| `phase-docs.sh <PHASE>...` | Full `//!` header of the given phases (e.g. `TI DR`). |
| `file-doc.sh <file-or-dir>...` | `//!` module docs of the given files, or of every `.rs` file in a directory. |
| `fn-doc.sh <name> [<file-or-dir>]` | `///` docs and signature of every function with this name (default: `imp_lang/src`). |

## Build and run

| Script | Description |
|---|---|
| `check.sh` | `cargo check` of the compiler crates, printing errors only. |
| `test.sh` | Unit tests and the examples/basics and examples/cells programs, printing a summary and failures only. |
| `run.sh <file.imp> [<PHASE>]` | Compile a program and print the AST or code after a phase (default `CGL`, the LLVM IR). Applies the `//@ flags` directives. |
| `snapshot.sh <dir>` | `-b` output, stderr and exit code of every program (stdlib, examples and the golden cases that have an `.out` file) for every phase, with and without `--debug-print`, one file each, into an empty `<dir>`. Compare with `diff -r`. |
| `changes.sh` | Uncommitted changes relative to `HEAD` (read-only git). |

`lib.sh` holds shared helpers and is sourced by the other scripts, not run directly.
