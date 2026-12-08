# Working with Claude Code on IMP

A practical guide to how we work together on this project. It assumes no earlier experience
with Claude Code.

## The basics

You talk to Claude in a **session**, either in the terminal (`claude`) or in the VS Code panel.
Everything in a session (your messages, the files Claude read, command output) fills its
**context**. A fuller context is slower, more expensive, and makes Claude more likely to lose
track of details. That is why this project is organised around small, separate sessions, with
decisions stored in files rather than in the conversation.

Each session starts by loading `CLAUDE.md` (the project rules) and Claude's memory of you.
Nothing else from earlier sessions is remembered unless it was written to a file.

Useful controls:

| What | How |
|---|---|
| Start over with an empty context (do this between tasks) | `/clear` |
| See how full the context is | `/context` |
| Shrink a long session while keeping a summary | `/compact` |
| Continue an earlier session | `/resume` |
| Stop Claude mid-action, for example when it is heading the wrong way | `Esc` |
| Go back to an earlier message, and optionally undo the file changes made since | `Esc Esc` or `/rewind` |
| Point Claude at a file | Type `@` and the path, such as `@imp_lang/src/trav.rs` |
| Run a shell command yourself, with its output visible to Claude | Start the message with `!` |
| Cycle modes: normal, auto-accept edits, and plan mode (Claude proposes before it acts) | `Shift+Tab` |
| List all commands | `/help` |

In VS Code, the text you select in the editor is shared with Claude automatically, so "explain
this" or "why does this panic?" works on the selection.

## Which command for which task

| Task | What to do |
|---|---|
| A new language feature, or a large change such as the AST refactor | The full track: `/design <name>`, then `/refine`, `/implement`, `/check` (below). |
| A bug fix, a doc fix, a small refactor, an item from TODO.md | `/quick <description>` |
| A question about the code or the language | Just ask. Claude reads the docs and scripts first. |
| Reviewing what Claude changed | `git diff` yourself, or ask Claude to walk you through a file. |
| A new idea that is not for now | Ask Claude to add it to TODO.md, or to a design doc's Questions. |
| Changing terminology | Ask Claude to update doc/glossary.md, and the code and docs that use the term. |
| Reading a paper | Ask Claude to summarise the relevant part into the design doc, so it is read once. |

### The full track

Each stage runs in a fresh session. Type `/clear` before each command. The stages hand over
only through `doc/design/<feature>.md`.

1. **`/design <feature>`**: a conversation about the language-level design. Claude asks a lot
   of questions and pushes back. The design is written into the doc as you go. At the end, a
   `reviewer` subagent reads the doc cold and reports gaps and inconsistencies. You decide
   what to change, then approve.
   Whenever you want the design attacked rather than improved, run
   **`/critique <feature> [section] [focus]`**, for example
   `/critique ast-refactor Design the Fold trait`. A `critic` subagent looks for what will go
   wrong, what will be hard to implement, and the naive questions nobody asked. It works in the
   middle of a stage too.
2. **`/refine <feature>`**: Claude turns the design into a compiler plan: AST changes, phases,
   and small numbered steps. It asks about the choices that matter. A `reviewer` checks the plan.
   You approve.
3. **`/implement <feature>`**: runs one step. An `implementer` subagent writes the code, then a
   `checker` subagent reviews it independently. If the implementer gets stuck, a `fixer`
   subagent diagnoses the problem and picks a solution. You are only asked when the right
   choice is unclear, such as when it would change the design or trade your priorities against
   each other. You can also run **`/fix <feature> [step] [problem]`** yourself. You review the diff, then run `/implement`
   again for the next step. Nothing happens between steps without your go-ahead.
4. **`/check <feature>`**: a final independent review of the whole feature. On a pass, Claude
   offers to write a page in `tutorial/`.

`scripts/status.sh` shows which stage every feature is in, and `scripts/questions.sh` shows
the open questions.

### The short track

`/quick fix the DCR bug from TODO.md`: Claude finds the cause, proposes a plan of a few lines,
and waits for your approval. It then implements the change and has a `checker` review it. If the
task turns out to need a design decision, Claude stops and suggests the full track.

## Habits that work well

- **One task per session.** `/clear` when switching topics. Old context costs tokens on every
  message, and it can mislead.
- **Decisions go into files.** When something is settled in conversation, make sure it ends up
  in a design doc, the glossary, or TODO.md. Otherwise the next session will not know about it.
- **Be specific.** "Fix the bug in `DCR::trav_tensor` where outer uses are dropped" works better
  than "DCR is broken".
- **Interrupt early.** If Claude starts reading half the codebase or heads the wrong way, press
  `Esc` and redirect it. That is cheaper than letting it finish.
- **Disagree.** Claude is told to push back, and it should accept your decision afterwards. If it
  agrees too easily, ask it for the strongest argument against your idea.
- **You own git.** Claude never stages, commits, or pushes, and the hooks enforce this. Commit
  when you are happy with a reviewed step.

## What is where

| File | Purpose |
|---|---|
| `CLAUDE.md` | Rules and layout Claude loads in every session. Keep it short. |
| `.claude/skills/` | The `/design`, `/refine`, `/implement`, `/check`, `/quick`, `/critique`, `/fix` commands. |
| `.claude/agents/` | The `implementer`, `checker`, `reviewer`, `critic`, and `fixer` subagents. |
| `.claude/hooks/` | `guard.sh` (blocks git writes and uploads), `rust-after-edit.sh` (format and check). |
| `.claude/settings.json` | Permissions and hook registration. |
| `doc/design/` | One doc per feature, with every stage's output. |
| `scripts/` | Helpers used by both of us. See scripts/README.md. |
| `TODO.md` | Known problems to look at later. |

To change how Claude works, edit these files, or ask Claude to propose a change. Claude may not
edit `.claude/settings.json` itself, so it will ask you to apply such changes.
