---
name: fix
description: Unstick the implementation of a plan step. An independent fixer subagent diagnoses the problem and proposes a solution, and the user is asked only when the right choice is unclear. /implement uses this automatically when the implementer gets stuck. Use when the user runs /fix <feature> [step] [problem].
argument-hint: <feature> [step] [problem...]
disable-model-invocation: true
---

# Fix: $ARGUMENTS

1. Parse `$ARGUMENTS` as `<feature> [step] [problem...]`. Without a step, take the first
   unticked step of the Plan: `scripts/section.sh <feature> Plan | grep -m1 -- '- \[ \]'`.
   Without a problem description, use the implementer's last report if this session has
   one. Otherwise use the output of `scripts/check.sh`.
2. Start the `fixer` agent with the prompt
   `Feature: <feature>. Step: <step>. Problem: <problem>.` Pass the problem as reported, not
   your own theory of it.
3. **No decision needed:** record the solution in the Questions section as
   `- Qn [answered] <the problem> → <the solution> (decided by fixer, asked in: implement)`.
   This gives the checker a recorded reason for the deviation. Then pass the solution to the
   implementer: continue the stuck agent with SendMessage if it is still available in this
   session, otherwise start the `implementer` with
   `Feature: <feature>. Step: <step>. Apply the solution recorded in Qn.`
   Tell the user in one or two lines what was stuck and what was decided. Do not wait for
   approval: the user reviews the result in the step's diff.
4. **Decision needed:** add the question as `[open]`, then ask the user with AskUserQuestion.
   Give the fixer's options, recommendation first, with their trade-offs. Record the answer and
   continue as in step 3.
5. **Plan or design impact:** a new step goes into the Plan with the user's knowledge. A design
   change always goes to the user first. If the design must change substantially, stop the step
   and suggest `scripts/set-stage.sh <feature> design`.
6. **Loop guard:** if the same step has been sent to the fixer twice and is still stuck, stop.
   Summarise for the user what was tried and why it failed, and ask how to proceed.
