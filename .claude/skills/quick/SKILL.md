---
name: quick
description: Short track for small, well-understood changes (bug fixes, doc fixes, small refactors, small language features, TODO.md items) with no design doc. Plan in chat, implement, then an independent checker review. Use when the user runs /quick <task>.
argument-hint: <task description or TODO.md item>
disable-model-invocation: true
---

# Short track: $ARGUMENTS

For changes too small to need a design doc. The rules of the full track still apply: ask when
something is unclear, push back, never write to git, and the user reviews every line.

## 1. Scope

Find the cause or the place to change with as little reading as possible: `scripts/phases.sh`,
`scripts/phase-docs.sh`, `scripts/fn-doc.sh`, then the relevant lines.

**Switch to the full track** (`/design` or `/refine`) and stop here if any of these hold:

- the change leaves language-level decisions (syntax, semantics, typing, overloading rules) open
  that one round of questions in chat cannot settle;
- it changes an invariant (`Inv`) or a traversal trait (`Visit`, `VisitMut`, `Rebuild`), or
  restructures existing AST nodes;
- it is too large to review in one sitting: more than about 400 changed lines of compiler code,
  not counting tests and docs.

Say which one applies and why. These are fine on the short track: a small language feature whose
syntax and semantics the user has given, a new AST node or field, and a change that touches many
files with a few lines each.

## 2. Plan in chat

Give a short plan of at most 10 lines: the problem, the cause, the fix, the files, and how it
will be tested. Ask about anything unclear, and wait for the user's approval.

## 3. Implement

Implement it in this session, following docs/develop/conventions.md. Update the `//!` header if the
phase's behaviour changes, and add a unit test when the fix is testable. Run
`scripts/test.sh`. Failures in code you did not touch are expected and not yours to fix.

## 4. Independent check

Start the `checker` agent with the prompt `Task: <the task and the approved plan, in at most
10 lines>`. Do not include your reasoning or your opinion of the result. Report its verdict and
findings to the user with your own view on them, and fix what the user agrees to.

## 5. Finish

If the task came from TODO.md, tick it there. Tell the user the diff is ready for review
(`git diff`), and list the changed files.
