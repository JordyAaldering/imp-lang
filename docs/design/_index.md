# Design docs

One doc per feature, `<feature>.md`, holding every stage of the work on it: the questions and their
answers, the design, the plan, the reviews, the implementation log and the check reports. New
docs start from [_template.md](_template.md) (`scripts/new-feature.sh <feature>`).
`scripts/status.sh` lists the stage of every feature.

These are working documents, not chapters of the book. For finished documentation, see the
[tutorial](../tutorial/index.md) and [Development](../develop/index.md).

## Language and code generation

Summary and Design are kept up to date.

| Doc | Subject |
|---|---|
| [atp-segments](atp-segments.md) | Type patterns with segments: matching, derivation, static and run-time checks |
| [closures](closures.md) | Closures as the function argument of `fold` and `while` |
| [fold-array](fold-array.md) | `fold` over any array, split into a frame and cells |
| [intrinsics](intrinsics.md) | `intrinsic fn` declarations for LLVM operations |
| [llvm-codegen](llvm-codegen.md) | The LLVM backend: arithmetic, run-time errors, `debug_print`, non-scalar cells |
| [modules](modules.md) | Importing functions from a module in another crate |
| [reference-counting](reference-counting.md) | Freeing arrays and updating them in place |
| [tensor-brackets](tensor-brackets.md) | The notation `[e : lb <= iv < ub]` |
| [tensor-partitions](tensor-partitions.md) | Comprehensions with several, prioritised partitions |
| [while](while.md) | The `while` construct and tuple patterns |

## Compiler internals and tooling

Historical: each describes a finished change, not the current code.

| Doc | Subject | Current state |
|---|---|---|
| [ast-refactor](ast-refactor.md) | The two forms of the AST, the driver and the traversals | [Architecture](../develop/architecture.md) |
| [ast-per-node](ast-per-node.md) | One file per node | [Architecture](../develop/architecture.md) |
| [scp-integration-tests](scp-integration-tests.md) | The golden test format, with `parse` as the pilot | [Testing](../develop/testing.md) |
| [integration-tests](integration-tests.md) | Golden cases for the other passes | [Testing](../develop/testing.md) |
| [memory-checking](memory-checking.md) | ASan and Valgrind for generated code | [Memory checking](../develop/memory-checking.md) |
| [thiserror](thiserror.md) | Typed error enums | the enums in the code |

## Old names

Plans, reviews, logs and check reports are records and are not updated. They use the names of their
time:

| Old | Now |
|---|---|
| `SCP`, `PARSE` | `parse` |
| `CTP`, `ATP` | `typepattern::validate`, `typepattern::analyse` |
| `LOWER` | `lower` |
| `VI`, `VO`, `SO` | `typecheck::validate_intrinsics`, `validate_overloads`, `sort_overloads` |
| `TI` (also `TC`), `DR` | `typecheck::type_infer`, `typecheck::resolve_dispatch` |
| `CF`, `DCR` | `optimise::constant_fold`, `optimise::dead_code_removal` |
| `CGL`, `CGRS` | `codegen::llvm`, `codegen::ffi` |
| `CGC`, `CGH` | the C backend, removed |
| `scp/`, `tp/`, `tc/`, `opt/`, `cg/` | `parse/`, `typepattern/`, `typecheck/`, `optimise/`, `codegen/` |
| `ir/`, IR | `ast/`, flat form |
| `doc/design/` | `docs/design/` |
| `doc/tutorial.md`, `doc/glossary.md` | [docs/tutorial/](../tutorial/index.md), [docs/glossary.md](../glossary.md) |
| `doc/architecture.md`, `doc/conventions.md` | [docs/develop/](../develop/index.md) |
| `doc/testing.md` | [Testing](../develop/testing.md) |
| foldfix, fixpoint | `while` |
| `{ e \| iv < ub }` | `[e : iv < ub]` |
| `let a, b = e;`, `let y: T = e;` | `let (a, b) = e;`, `let T y = e;` |

Other `doc/*.md` files that they cite, such as `doc/fold.md`, no longer exist.
