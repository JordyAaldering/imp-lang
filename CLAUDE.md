# IMP

IMP is a functional array language inspired by SaC. It deliberately cannot exist on its own:
an IMP module has no IO and no state. All effects live in the **host language**, currently Rust.
The compiler (`imp_lang`) emits LLVM IR, compiled in process to a native object, plus a Rust
FFI wrapper.
Read [docs/glossary.md](docs/glossary.md) for terminology. Use its terms exactly.

## Rules

- **Never write to git.** Read-only git commands only (status/diff/log/show/blame). Never
  commit, stage, stash, reset, or push. Do not offer to. The user reviews every change by hand.
- **Ask when unclear.** In any stage, ask the user about anything ambiguous in semantics, syntax,
  or design rather than guessing. Record the question in the feature's design doc (see below).
- **Push back.** Challenge the user's ideas when you see problems in semantics, usability,
  AST/traversal design, or implementation, and also in how we work together (stages, docs,
  scripts). Say so plainly, give the reason, and then accept the user's decision.
- Keep context small: use `scripts/phase-docs.sh`, `scripts/fn-doc.sh` and `scripts/section.sh` instead of reading
  whole files. Read a phase's full source only when you are changing or reviewing it.
- The project is not stable: broken examples and failing builds outside your change are
  expected. Do not fix unrelated problems. Add them to [TODO.md](TODO.md) instead.
- Type-pattern terminology is still settling. Suggest better terms when you see them.

## Layout

- `imp_lang/src/lib.rs`: the pipeline in `compile()`, one line per pass, in order.
- `imp_lang/src/driver.rs`: phase driver (runs a pass, validates, `-b`/`-d`, diagnostics).
- `imp_lang/src/phase.rs`: `Pass` enum, nested per phase (CLI `-b <pass-or-phase>` to break,
  `-d <pass-or-phase>` to trace, e.g. `-b typecheck`, `-b typecheck::type_infer`).
- `imp_lang/src/ast.rs` and `ast/`: the AST, every node in both its forms. The **parse form**
  (`ParseExpr`, ..., `parse` to `lower`) is not generic. The **flat form**
  (`Expr<I>`, ..., flat SSA, `lower` to codegen) is generic over an invariant
  (`Untyped` → `Typed` → `Counted`).
  `ast/node/`: one file per node, holding every form and its per-node operations. `ast/`: the node
  traits, traversal traits `Visit`, `VisitMut`, `Rebuild`, the printers and the validator.
- `imp_lang/src/common/`: leaves shared by both forms (names, spans, types, `IndexVec`).
- `imp_lang/src/prelude.rs`: the common imports, `use crate::prelude::*;` (see
  [docs/develop/conventions.md](docs/develop/conventions.md)).
- Phases (one module each, one file per pass): `parse/` scan-parse, `lower.rs` parse
  form to flat form, `typepattern/` type patterns, `typecheck/` intrinsics + overloads + type
  inference + dispatch, `optimise/` optimisations, `refcount.rs` reference counting,
  `codegen/` code generation.
- `imp/`: Rust runtime (`ImpArray`, and `rt` called from the IR) used by generated code.
  `stdlib/`, `examples/`: IMP sources compiled by `build.rs`.
- `doc/`: language notes that are not in the book.
- `docs/`: the mdBook, published by `.github/workflows/book.yml`. `docs/tutorial/` is the language
  tutorial. [docs/develop/architecture.md](docs/develop/architecture.md): AST and driver.
  `docs/design/<feature>.md`: one doc per feature, holding all stages. These are not chapters; see
  `docs/design/_index.md`. List every chapter in `docs/SUMMARY.md`. Build with `mdbook build docs`.
- `scripts/`: helpers, listed in [scripts/README.md](scripts/README.md).
- `tools/`: development tools in Rust. `tools/performance/` compares the instructions, estimated
  cycles and allocations of the benchmarks, see [docs/develop/performance.md](docs/develop/performance.md).
- [TODO.md](TODO.md): known problems we chose not to fix yet.

## Workflow stages

Work moves through **stages** ("phase" always means a compiler phase). Each stage starts with a
fresh context and reads only the feature's design doc and the files it names.

| Stage | Run as | Command | Output section | Reviewed by |
|---|---|---|---|---|
| design | main session, interactive | `/design <feature>` | Design | `reviewer` subagent |
| refine | main session, interactive | `/refine <feature>` | Plan | `reviewer` subagent |
| implement | `implementer` subagent, one step at a time | `/implement <feature>` | Implementation log | `checker` subagent, per step |
| check | `checker` subagent | `/check <feature>` | Check report | (is the review of the whole feature) |

Run `/clear` between stages. A later stage may send a feature back to an earlier one. The
reviewing subagents never see the conversation or the author's reasoning, only the docs and
the diff. At any point in design or refine, `/critique <feature> [section] [focus]` has a
`critic` subagent attack the current doc: what goes wrong, what is hard, unasked questions.
When the implementer gets stuck, `/implement` calls a `fixer` subagent (also available as
`/fix <feature> [step]`). The fixer decides how to proceed and asks the user only when the
choice is genuinely open.

**Short track:** `/quick <task>` handles small changes such as bug fixes, doc fixes, small
refactors, small language features, and TODO.md items. It has no design doc: plan in chat,
implement, then a `checker` review. It switches to the full track when a change leaves
language-level decisions open that one round of questions cannot settle, changes an invariant or
a traversal trait, restructures the AST, or is too large to review in one sitting.

## Conventions

- Every phase module starts with a `//!` header. Per-node details go in `///` docs on the
  overridden traversal methods (`visit_*`, `rebuild_*`). See [docs/develop/conventions.md](docs/develop/conventions.md).
- Formatting: rustfmt defaults (`rustfmt.toml`). A hook formats edited files that are clean in HEAD.
- Build/test: `scripts/test.sh`. Run a program to a pass: `scripts/run.sh <file> <pass>`.
- Papers in `resources/` are PDFs and expensive to read. Read one only when a stage needs it,
  and summarise what matters into the design doc so it never has to be read again.
