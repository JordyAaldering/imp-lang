---
name: implement
description: Implement stage of an IMP feature. Runs the next unticked plan step (or a given step) in an isolated implementer subagent. Use when the user runs /implement <feature> [step].
argument-hint: <feature> [step]
disable-model-invocation: true
---

# Implement stage: $ARGUMENTS

The work runs in the `implementer` subagent so that this session stays small. Do not read the
Design or Plan yourself, beyond what is needed below.

1. Parse `<feature> [step]` from `$ARGUMENTS`. If no step is given, find the first unticked one:
   `scripts/section.sh <feature> Plan | grep -m1 -- '- \[ \]'`. If none are left, run
   `scripts/set-stage.sh <feature> check`, tell the user to `/clear` then `/check <feature>`, and
   stop.
2. Check `scripts/questions.sh <feature>`. If any are open, ask the user before continuing.
3. Start the `implementer` agent with the prompt `Feature: <feature>. Step: <step>.` and nothing
   else. It reads what it needs itself.
4. When it returns:
   - **`STUCK:`**: follow the `/fix` skill (.claude/skills/fix/SKILL.md) with this feature,
     step, and the report as the problem. The fixer decides, and you ask the user only when
     the fixer says a decision is needed. Then the implementer continues.
   - **Open questions about the plan:** start the `fixer` for these as well, since many have
     an answer that follows from the Design and the Summary's priorities. Ask the user only
     when the fixer escalates. Write the answers into the Questions section
     (`[answered] ... → ...`), then continue the same agent with SendMessage, passing only the
     answers.
5. When the step is done, start the `checker` agent with the prompt
   `Feature: <feature>. Review only step <step>.` Pass on nothing from the implementer: the
   checker must judge the diff on its own. Append its report verbatim under `## Check report`
   as `### <step> <date>`.
6. Tell the user, in a few lines, what the implementer did and what the checker found. Give
   your own view on the findings. The step's diff is ready for review (`git diff`).
7. Do not start the next step until the user says so. If the checker's findings need fixes
   and the user agrees, add a fix step (`- [ ] F1: ...`) after the current step and run it the
   same way.

One step per review keeps diffs small. Never run more than one step without the user's go-ahead.
