---
name: refine
description: Refine stage of an IMP feature, turning an approved design into a reviewed, step-by-step compiler plan together with the user. Use when the user runs /refine <feature>.
argument-hint: <feature>
disable-model-invocation: true
---

# Refine stage: $ARGUMENTS

Turn the approved Design of **$ARGUMENTS** into a Plan the implementer can follow without
making decisions of its own. You see the design fresh, which is the point of this stage: check
it critically before you plan.

If this session already contains another stage's work, ask the user to `/clear` first.

## Read (in this order, and only as much as needed)

1. `scripts/section.sh $ARGUMENTS Design` and `scripts/section.sh $ARGUMENTS Questions`.
2. `scripts/phases.sh` for the pipeline, then `scripts/phase-docs.sh <PHASE>...` for the
   phases the feature touches.
3. The source you need to make concrete decisions: usually `doc/architecture.md`, the relevant
   `ast/` or `ir/` nodes and traversal traits, and the touched phases. Prefer Grep and line ranges to whole files.

## Review the design first

If the design is ambiguous, contradicts existing behaviour, or cannot be implemented as
written, say so. Add `[open]` questions, and if the design must change, run
`scripts/set-stage.sh $ARGUMENTS design` and stop.

## Decide with the user

Raise every compiler-level choice that has real alternatives, with a recommendation:

- AST shape: new node, or an extension of an existing one? Which IR invariant (`Inv` slot) carries
  the new information? Does a new associated type pay for itself?
- Phase placement: a new phase, or an extension of an existing one? Name and abbreviation,
  position, input and output invariants, and what it establishes for later phases.
- Traversal: which trait (`Visit`, `VisitMut`, `Rebuild`) and which `visit_*`/`rebuild_*`
  methods to override, what state to keep, and what it returns.
- Runtime and host interface: changes to `imp_core`, generated C, and generated Rust FFI.
  Keep a later LLVM backend in mind: flag decisions that tie the design to C.

Feel free to propose restructuring existing code when the feature fits badly. Make it its own
step.

## Write the Plan section

- Decisions, each with a short reason.
- A draft `//!` header for each new phase (doc/conventions.md format), and the change to the
  header of each phase whose behaviour changes.
- A test plan: unit tests per step, plus `.imp` examples taken from the Design.
- `### Steps`: `- [ ] S1: <title>. Files: <paths>. Done when: <observable result>.`
  Each step is a reviewable diff (aim for under ~200 lines), compiles, and passes tests on its
  own. Put pure refactors in their own steps, before the feature steps.

The user may run `/critique $ARGUMENTS Plan` at any time. Keep the Plan section up to date
as you go, so a critique sees the current state.

## Finish

1. When there are no `[open]` questions and the user considers the Plan complete, start the
   `reviewer` agent with the prompt `Feature: $ARGUMENTS. Review: plan.` and nothing else.
2. Append its report verbatim under `## Reviews` as `### Plan review <date>`.
3. Go through the findings with the user. Give your own view, and disagree with the reviewer
   where it is wrong. Update the Plan, and note under the review how each finding was
   resolved. If the changes are substantial, ask whether to run the review again.
4. Once the user approves, run `scripts/set-stage.sh $ARGUMENTS implement` and tell the user:
   `/clear`, then `/implement $ARGUMENTS`.
