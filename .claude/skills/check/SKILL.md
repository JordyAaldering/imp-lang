---
name: check
description: Check stage of an IMP feature. After all steps are implemented (each already checked on its own), an independent read-only checker reviews the feature as a whole against its design and plan. Use when the user runs /check <feature>.
argument-hint: <feature>
disable-model-invocation: true
---

# Check stage: $ARGUMENTS

Every step was already checked on its own during implement. This stage looks at the feature as
a whole: do the steps add up to the Design, and do they fit together? The review runs in the
`checker` subagent, which starts cold and has never seen the implementer's reasoning.

1. Start the `checker` agent with the prompt `Feature: $ARGUMENTS. Review the whole feature.`
   Do not add your own opinions or summaries: they would bias it.
2. Append its report verbatim under `## Check report` in `docs/design/$ARGUMENTS.md` as
   `### Feature <date>`.
3. Show the user the verdict and the findings. Give your own view where you disagree with a
   finding.
4. Let the user decide what happens next:
   - **pass**: `scripts/set-stage.sh $ARGUMENTS done`. Offer to write or update a page in
     `docs/tutorial/`, and to move findings that were deferred into TODO.md.
   - **changes needed**: with the user's agreement, add fix steps `- [ ] F1: ...` to the
     Plan's Steps, run `scripts/set-stage.sh $ARGUMENTS implement`, then `/clear` and
     `/implement $ARGUMENTS`.
   - **back to design**: add the open questions, then
     `scripts/set-stage.sh $ARGUMENTS design`.
