---
name: design
description: Design stage of an IMP language feature, worked out interactively with the user at language level. Use when the user runs /design <feature>.
argument-hint: <feature>
disable-model-invocation: true
---

# Design stage: $ARGUMENTS

The goal is a language-level design for **$ARGUMENTS** that the user approves: syntax,
semantics, typing, and examples. No Rust and no compiler internals yet; those belong to refine.
Most of this stage is a conversation with the user. They are the domain expert (type
patterns, dynamic adaptation), and your job is to make every decision explicit.

If this session already contains another stage's work, ask the user to `/clear` first.

## Start

1. If `doc/design/$ARGUMENTS.md` is missing, run `scripts/new-feature.sh $ARGUMENTS`. Otherwise read
   its Summary, Questions, and Design sections with `scripts/section.sh`.
2. Read doc/glossary.md and only the doc/*.md notes that relate to the feature. Do not read
   compiler source in this stage unless the user asks you to check what exists.

**Compiler-internal features** (the Summary says so, as for `ast-refactor`): here the design
*is* the compiler's internal API. Rust sketches of types, traits, and a few example phases
written against the proposed API are the equivalent of `imp` examples. Read
doc/architecture.md and the relevant source (`ast/node/`, `ast/` with its traversal traits, and two or three
phases of different kinds), and compare alternatives by writing the same small phase in each. Leave the
step-by-step migration to refine.

## Conversation

- Ask at most four questions at a time. Use AskUserQuestion when the answers are discrete
  options, and put your recommended option first. Ask in plain text when an answer needs prose.
- Work through this checklist, skipping what does not apply:
  - Syntax and how it reads to someone who knows SaC, and to someone who does not.
  - Semantics, including evaluation order and what is static versus dynamic.
  - Typing and shape rules. Interaction with type patterns, overloading, dispatch, and shape
    knowledge (AKS/AKD/AUD).
  - The host-language boundary: what the host sees, how failures and runtime errors reach it,
    and what runtime support `imp_core` needs. This shapes the design for C now and LLVM later.
  - Edge cases: rank 0, empty arrays, unknown rank, non-matching shapes.
  - Performance model: what the user can expect to be fast, and what could block optimisations.
  - Examples with their expected results, which the check stage will run.
  - Alternatives considered, and why each was rejected.
- **Push back** when something is hard to use, hard to implement, inconsistent with existing
  features, or under-specified. Make your case once with reasons, then accept the user's call.
  Record any disagreement in the doc.
- Write as you go: each question as `- Qn [open] ...` and each answer as `[answered] ... → ...`.
  Extend the Design section in prose plus `imp` code blocks. New terms go into
  doc/glossary.md once the user agrees on them.

The user may run `/critique $ARGUMENTS` at any time. Keep the Design section up to date
as you go, so a critique sees the current state.

## Finish

1. When there are no `[open]` questions and the user considers the Design complete, start the
   `reviewer` agent with the prompt `Feature: $ARGUMENTS. Review: design.` and nothing else.
2. Append its report verbatim under `## Reviews` as `### Design review <date>`.
3. Go through the findings with the user. Give your own view, and disagree with the reviewer
   where it is wrong. Update the Design and Questions, and note under the review how each
   finding was resolved. If the changes are substantial, ask whether to run the review again.
4. Once the user approves, run `scripts/set-stage.sh $ARGUMENTS refine` and tell the user:
   review the doc, then `/clear` and `/refine $ARGUMENTS`.
