---
name: critique
description: Adversarial review of a design or plan in docs/design/<feature>.md by an independent critic subagent, which looks for what will go wrong, what will be hard to implement, and unquestioned assumptions. Can be run at any point in design or refine. Use when the user runs /critique <feature> [section] [focus].
argument-hint: <feature> [section] [focus...]
disable-model-invocation: true
---

# Critique: $ARGUMENTS

An independent `critic` subagent attacks the current state of a design doc. It complements the
`reviewer` at the end of each stage: the reviewer checks completeness and suggests fixes, while
the critic only looks for problems. Use it whenever you want a design challenged, including
halfway through the design stage.

1. Parse `$ARGUMENTS` as `<feature> [section] [focus...]`. The section is `Design` (the default)
   or `Plan`. Any remaining words are a focus, such as "the Fold trait" or "lifetimes".
2. If this session has discussed design decisions that are not yet in the doc, write them into
   the doc first. The critic only sees the doc.
3. Start the `critic` agent with the prompt
   `Feature: <feature>. Section: <section>.`, plus `Focus: <focus>.` if one was given.
   Do not add your own summary, opinions, or defence of the design.
4. Append its report verbatim under `## Reviews` in `docs/design/<feature>.md` as
   `### Critique <date>`, with the section and focus if given.
5. Go through the findings with the user, most damaging first. Say which ones you think are real,
   which are wrong and why, and which need a decision. Push back on the critic where it is wrong,
   but do not dismiss a finding just because the design already went that way. Turn findings
   the user wants to act on into `[open]` questions or Design changes, and note under the
   critique how each was handled.
