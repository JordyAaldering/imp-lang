# Tutorial

Human-readable explanations of IMP: the language, its features, and how the compiler is built.
The pages are written for people new to the project, and for Claude when it only needs the idea
of something rather than its implementation details.

## How this relates to the other docs

| Where | What | Detail |
|---|---|---|
| `tutorial/` | What a feature is and why, with examples | Low |
| `doc/*.md`, `doc/glossary.md` | Language notes, terminology | Medium |
| `doc/design/<feature>.md` | Full design, plan, and review history of one feature | High |
| `//!` and `///` docs in the code | How the compiler implements it | Highest |

When the tutorial and the code disagree, the code and the design docs are right, and the
tutorial page needs updating.

## Writing a page

- One topic per file, named in kebab-case (`type-patterns.md`, `overloading.md`).
- Start with the idea in a few sentences, then examples, then the rules. Leave out compiler
  internals unless the page is about the compiler.
- Use the glossary's terms, and link to the design doc for the details.
- A page is written or updated when a feature reaches `done`, as offered by the `/check` skill.

## Pages

- [Working with Claude Code](working-with-claude.md): how to use Claude on this project, per task.
