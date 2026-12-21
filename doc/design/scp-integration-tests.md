# scp-integration-tests

**Stage:** refine
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

**Compiler-internal / tooling feature.** The "language" being designed is the test format,
not IMP.

Most tests in `imp_lang/src/scp.rs` are integration tests: they run a snippet through the
lexer and parser together and compare printed output or diagnostics, rather than testing
one function's internal logic (as `scp/lexer.rs`'s `spans_are_byte_offsets` does). This
feature sets up golden-file integration tests in `imp_lang/tests/<phase>/`: a `.imp` case
next to its expected `.out` (printed output) or `.err` (diagnostics). `SCP` is migrated as
the pilot. Tests that only re-check basic parsing, which the system tests (`examples/`,
`stdlib/`) already cover, are deleted, and AST-internal checks become unit tests in
`scp/parser.rs` and `scp/lexer.rs`. Other phases follow once the setup has proven itself.
`cucumber` was considered and rejected (Q2).

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] Where do the tests live? The root `Cargo.toml` is a virtual workspace
  manifest, so a root `tests/` belongs to no crate. (asked in: design) → `imp_lang/tests/`,
  Cargo's standard integration-test location.
- Q2 [answered] `cucumber` (Gherkin) or golden files (`.imp` + expected output)? (asked in:
  design) → Golden files. Claude argued that almost every test is "source → printed output
  or diagnostic", which golden files express directly, without cucumber's async runtime,
  `harness = false`, or Gherkin's `|` clashing with IMP closures. cucumber's advantage (scenario
  names as a spec) is recovered by descriptive file names and a leading comment (see Q7).
- Q3 [answered] Integration tests see only `imp_lang`'s public API: the `show` text at a phase
  and `Diagnostic`s. What happens to tests that inspect parse-form internals (spans of
  expressions, `Rank::Var.min`)? (asked in: design) → They stay as unit tests, moved to
  `scp/parser.rs`, since they check the state the parser builds.
- Q4 [answered] Migrate all 45 `syntax_errors` cases or trim? (asked in: design) → Trim to
  one per category.
- Q5 [answered] `.err` holds the full rendered diagnostic, or just the message and the span
  text? (asked in: design) → Message + span text. Claude pointed out that span text alone is
  ambiguous (`a < b < c`) and that diagnostics have labels, so: the message, then
  `  at <line>:<col> `<text>``, then one `  label at ...: <message>` line per label.
  Rendering is already unit-tested in `diag.rs` (`render_shows_line_and_label`).
- Q6 [answered] Should the runner also check that `.out` at `SCP` parses back to itself (the
  old round-trip checks)? (asked in: design) → No. The runner stays phase-generic.
- Q7 [answered] Is the leading comment required, and enforced by the runner? (asked in:
  design) → Convention only, and write it as `//!`.
- Q8 [answered] Several cases per `.out` file (one rule per file), or one case per file?
  (asked in: design) → One rule per file.
- Q9 [answered] Keep a golden case for plain operator precedence? (asked in: design, design
  review F9) → Yes, one `precedence` case with the whole operator table.
- Q10 [answered] Which `Ctx` do golden cases use, and can a directory or case set flags?
  (asked in: design, design review F6) → Defaults only for now: `validate` on, `checks` and
  `debug_print` off. Flags are designed when a later phase needs them.
- Q11 [answered] `imp_lang/tests/` already holds `cli.rs` and `snapshot/`. Nest the cases
  under `golden/`? (asked in: design, design review F2) → No. Keep `imp_lang/tests/<phase>/`
  and remove `cli.rs` and `snapshot/`. `scripts/snapshot.sh` scans the golden cases instead.
- Q12 [answered] Should the runner have a bless mode that rewrites expected files? (asked
  in: design, after the design review) → No. The user's reason: it doesn't work for, and
  isn't needed by, expected files that hold only part of the output. Claude noted that a
  `.out` currently holds the full `show` text, so bless would technically work there.
  Writing expected files by hand keeps each expectation deliberate, and the files are small.
- Q13 [answered] Does a `.out` hold the whole output, compared exactly, or fragments? (asked
  in: design) → Fragments, each of which must appear. Use regex to make the checks better
  without hard-coding conventions such as fresh-name numbering.
- Q14 [answered] Pattern syntax? (asked in: design) → FileCheck-style. Use a crate if one is
  available and the implementation is non-trivial. The syntax may still be adapted. Later
  adapted (Q17): FileCheck's `[[N]]` clashes with IMP's `[[`, so every pattern lives in `{{ }}`.
- Q15 [answered] Ordering and whitespace of `.out` fragments? (asked in: design) → In order,
  each fragment a block of consecutive lines. Leading and trailing whitespace is ignored and
  runs of whitespace collapse to one space.
- Q16 [answered] Do `.err` files use patterns too? (asked in: design) → The same syntax,
  matched against the whole summary, so every diagnostic must be listed, in order.
- Q17 [answered] IMP output contains `[[` (nested arrays and comprehensions), which clashes
  with FileCheck's `[[N:regex]]`. Change the syntax? (asked in: design) → Yes: `{{regex}}`,
  `{{$N:regex}}` to capture, and `{{$N}}` to repeat a capture. `[[` stays literal, and `{{` does
  not occur in IMP. An off-the-shelf FileCheck crate is then less likely to fit as is.
- Q18 [answered] Does a `.out` fragment line match a whole output line or a substring of
  one? (asked in: design, second review F1) → A substring, as in FileCheck.
- Q19 [answered] Two dropped constructs appear nowhere in `examples/` or `stdlib/`: `i32[]`
  and typed tuple-pattern elements. Keep them? (asked in: design, second review F5) → Add a
  `.out` case for each.

## Design

### What counts as an integration test here

- **Unit test** (stays in `src/`): one function or type, checks internal logic or state.
  Example: `scp/lexer.rs::spans_are_byte_offsets`.
- **Integration test** (moves to `tests/`): a source snippet goes through one phase (here
  `SCP`, so lexer and parser together) and the test checks what the phase is observably
  responsible for. That is behaviour the system tests *cannot* reach: diagnostics, since a
  system test only compiles valid programs, and the phase's documented contract
  (the "Establishes" part of its `//!` header), such as desugarings.
- **System test** (`examples/`, `stdlib/`): whole programs, compiled and run from Rust.
  These already cover "this valid syntax parses".

### Classification of the current `scp.rs` tests (draft)

| Test | Kind | Proposal |
|---|---|---|
| `round_trip` (22 snippets) | basic parsing | drop |
| `tuples_are_expressions`, `projections`, `brackets_without_colon_are_arrays`, `one_element_parens_are_grouping`, `comprehension_with_several_partitions`, `stencil_comprehension`, `let_with_several_names_is_a_tuple_pattern` | basic parsing | drop |
| `operators_are_calls` | precedence + the `fold`/`while` operator-to-closure desugar | keep: the `precedence` and `fold_while_operator_arguments` cases (Q9) |
| `brackets_with_colon_are_comprehensions` | comprehension vs array rule | keep one or two scenarios for the disambiguation rule |
| `index_vector_expands` | desugar (header contract) | keep |
| `intrinsic_declarations_desugar` | desugar (header contract) | keep the printed part |
| `negative_literals_are_constants`, `binary_minus_is_subtraction`, `other_prefix_minus_is_negation`, `binary_minus_unsigned_is_subtraction` | lexer/parser interplay on `-` | keep, rephrased via printed output (`x - -1i32` → `sub(x, -1i32)`) |
| `syntax_errors` (45), `integer_overflow_…`, `negated_unsigned_literal_…`, `signed_literal_out_of_range_…`, `missing_let_…`, `result_before_comma_…`, `tuple_index_with_leading_zero_…`, `bad_intrinsic_declarations`, `intrinsic_is_not_an_identifier` | diagnostics | keep: system tests cannot reach them |
| `syntax_error_renders_with_span` | diagnostic rendering | drop: covered by `diag.rs::render_shows_line_and_label` (Q5) |
| `expression_spans_cover_the_source`, `grouped_spans_start_at_the_paren`, `tuple_span_covers_the_parentheses`, `ret_span_covers_the_return_type`, `tuple_pattern_spans`, `index_vector_spans`, `rank_bound_is_minimum_axis_count` | parse-form internals | see Q3 |
| `keywords_are_whole_words` | lexer only | move to `scp/lexer.rs` as a unit test |
| `nested_parentheses_parse_in_one_pass` | performance regression of the parser | move to `scp/parser.rs` as a unit test |

### Golden-file tests

**Layout.** `imp_lang/tests/<phase>/<case>.imp`, starting with `tests/scp/`. The directory
names the phase the case is compiled up to. It is the lowercase phase name, exactly as
`-b` accepts it (`scp` is `Phase::SCP`). Nothing else lives directly in `imp_lang/tests/`
apart from the runner: the old `cli.rs` and `snapshot/` are removed (Q11), and a directory
whose name is not a phase is a runner error, so a typo is never silently skipped. Next to each
`<case>.imp` is exactly one expected file:

- `<case>.out`: compilation stops at the phase without errors. The file holds one or more
  **fragments** of the `show` text at that phase, separated by blank lines (Q13). See
  Matching below.
- `<case>.err`: compilation fails at or before the phase. For each diagnostic, in order:
  the message on its own line, then `  at <line>:<col> `<text>``, where line and column are
  1-based (columns count characters, as `codespan` does) and `<text>` is the source the span
  covers, with newlines written as `\n`. Then comes one line per secondary label:
  `  label at <line>:<col> `<text>`: <label message>`. A blank line separates diagnostics.
  This is independent of `codespan`'s layout (rendering is unit-tested in `diag.rs`), and
  the position disambiguates repeated text such as the second `<` in `a < b < c`.
  Escaping in `<text>`: `\\` for a backslash, `\n` for a newline, `\t` for a tab, and
  `` \` `` for a backtick. An empty span prints as ` `` `, at its position. A span at the
  end of input is at the position just past the last character: the line after a final
  newline, column 1.

**Naming as specification.** The file name states the rule, in the style of the old test
names (`while_takes_three_arguments.imp`, `index_vector_expands.imp`). By convention (not
enforced, Q7), each `.imp` starts with a `//!` comment of one or two sentences stating the
behaviour it pins down, much like a module's `//!` header. This gives back the "executable
spec" quality cucumber would have given. `//!` is an ordinary comment to the lexer today.
If IMP ever gives `//!` a meaning (module docs), these headers already fit it.

**One rule per file.** A `.out` case may hold several fundefs that show the same rule (for
example, all forms of index-vector expansion). An `.err` case holds one error, because `SCP`
stops at the first one.

**Matching** (Q13–Q16). Expected files are patterns, in a FileCheck-style syntax:
- Text is literal.
- `{{regex}}` matches a regex inline.
- `{{$N:regex}}` matches a regex and captures the text as `N`. A later `{{$N}}` in the same
  file must match exactly the captured text.
- Everything outside `{{ }}` is literal, including `[[` (Q17). `{{` does not occur in IMP
  source or output, so it needs no escape.
- Whitespace: on both sides, leading and trailing whitespace of each line is ignored, and
  runs of whitespace collapse to one space. Indentation is a printer convention, not
  part of a case.

For a `.out`, each fragment (a block of non-blank lines) must match consecutive lines of the
output. Each fragment line matches a **substring** of its output line, as in FileCheck
(Q18), so `fold(0, |..| .., a)` matches inside `let s = fold(..);`. There are no line
anchors for now. The fragments match in order, each starting after the line where the
previous fragment ended, and output between and around fragments is ignored. For a `.err`,
the whole file matches the whole diagnostic summary line by line, each line a whole-line
match, so an extra or missing diagnostic fails the case.

Further rules:
- **Search:** the earliest match wins and is never revisited (no backtracking), as in
  FileCheck. Within a line, too, the first match position is taken.
- **Captures:** a name is bound once per file. Binding it again (`{{$A:..}}` when `A` is
  bound) is an error in the case. Using an unbound `{{$A}}` is an error in the case as well.
- **Whitespace and regexes:** both the output and the expected file are normalised before
  matching, so a regex sees single spaces: `\s{2}` never matches. `{{$` always starts a
  capture or a use. A regex cannot start with `$`, which is meaningless mid-line anyway.
- **Blank lines:** blank lines only separate fragments. Leading and trailing blank lines and
  the final newline do not matter, in `.out` and `.err` alike. Because leading whitespace is
  ignored, the two-space indentation of `at`/`label at` in `.err` is a convention, not
  required. A crate
that implements this is preferred when one fits, and the syntax may be adapted to it (refine).

**Configuration.** Every case is compiled with `Ctx::new(..)` with `validate = true` set
(`Ctx::new` leaves it off), and with `checks` and `debug_print` at their defaults, off (Q10). A failed validator fails the case, with the validator
message, rather than panicking the whole run.

**Running.** A single `#[test]` named `golden` walks every phase directory, runs every
case, reports every failing case, and then fails. A later phase only adds a directory. An
environment variable (draft name `IMP_CASE`) limits the run to the cases whose
`<phase>/<case>` path contains a given string, for example `IMP_CASE=scp/while_`.
The project's guard hook (`.claude/hooks/guard.sh`) refuses any command with the bare word
`scp` followed by whitespace, which looks like the file-transfer tool. Documented commands
therefore avoid it: the test is named `golden`, the filter is `scp/...`, and
`scripts/run.sh` is called with the uppercase `SCP`. `scripts/test.sh` picks this up without changes, since it runs
`cargo test -p imp_lang`. A failure prints the case path and a line diff between the
expected and the actual output (hand-written or a dev-dependency such as `similar`: refine).

**Updating.** There is no bless mode (Q12). Expected files are written by hand. To start
one, `scripts/run.sh <case>.imp <PHASE>` prints the `show` text. Keep only the lines that
show the rule, and replace conventions the case does not pin down with patterns.
Each of these is a failure: a missing expected file, the wrong kind (a `.out` case that now errors, or the reverse), both kinds present, or an orphaned
`.out`/`.err` without a `.imp`.

Example, `tests/scp/comparisons_do_not_chain.imp`:

```imp
//! Comparison operators are non-associative: `a < b < c` is an error, not `(a < b) < c`.
fn f(i32 a, i32 b, i32 c) -> bool {
    a < b < c
}
```

`tests/scp/comparisons_do_not_chain.err`:

```text
comparison operators do not chain; add parentheses
  at 3:11 `<`
```

Example, `tests/scp/minus.imp` with its `.out` (one fragment):

```imp
//! A `-` after an operand is subtraction; elsewhere it negates. A `-` directly before a
//! signed or float literal is part of the literal.
fn f(i32 x) -> i32 {
    let a = x - -1i32;
    let b = -x;
    let c = -2147483648i32;
    a
}
```

```text
let a = sub(x, -1i32);
let b = neg(x);
let c = -2147483648i32;
```

Example, two fragments of `tests/scp/fold_while_operator_arguments.out`. The fresh names
are captured rather than hard-coded:

```text
fold(0, |{{$A:__scp[0-9]+}}, {{$B:__scp[0-9]+}}| add({{$A}}, {{$B}}), a)

fold(false, |{{$C:__scp[0-9]+}}, {{$D:__scp[0-9]+}}| or({{$C}}, {{$D}}), a)
```

### What `tests/scp/` holds after migration (draft)

Successful (`.out`), one file per rule:
- `precedence`: the operator table, one line per level, including `-a[i] + !c` →
  `add(neg(sel(i, a)), not(c))`, `a[i][j]`, and `a == b + c` (Q9).
- `fold_while_operator_arguments`: `fold(0, +, a)`, `fold(false, ||, a)` (where `||` is the
  operator, not an empty closure), `fold(0i32, |a, b| a || b, x)`, `fold(0i32, @addSxS, a)`,
  `while(x, c, u)`. Operators and function names become closures with fresh `__scp` names.
- `index_vector_expands`: the three forms from `index_vector_expands`.
- `intrinsic_declarations_desugar`: the four declarations.
- `brackets_array_or_comprehension`: a statement after `[`, or a `:` after the first
  expression, makes a comprehension, and anything else makes an array.
- `minus`: subtraction, negation, and negative literals, including `i32::MIN`/`i64::MIN`
  and `x - 1u32`.
- `empty_brackets_are_a_scalar_type`: `i32[]` prints as `i32`, in a parameter and in a
  result (Q19).
- `tuple_pattern_with_types`: `let (i32 c, i32[_] d) = f(x);` and `let (_, e) = f(x);` keep
  their element types and wildcards (Q19).

Errors (`.err`), one file each (Q4, trimmed to one per distinct rule):

| File | Input (in a minimal fundef) |
|---|---|
| `rank_bound_is_written_gt` | `i32[d>=0:shp] a` |
| `comparisons_do_not_chain` | `a < b < c` |
| `unknown_primitive` | `@foo(a)` |
| `index_vector_holds_index_variables` | `[a : [i, j + 1] < n]` |
| `index_variable_appears_once` | `[a : [i, i] < n]` |
| `unexpected_end_of_input` | `fn f() -> i32 { a` |
| `tuple_type_has_two_elements` | `-> (i32)` |
| `tuple_index_is_an_integer` | `t.x` |
| `tuple_index_has_no_leading_zeros` | `t.01` |
| `axis_pattern_expected` | `let i32[>] a = x;` |
| `unknown_base_type` | `boolean b` |
| `tuple_pattern_needs_parentheses` | `let a, b = x;` |
| `type_comes_before_name` | `let a: i32 = x;` |
| `tuple_pattern_has_two_elements` | `let (a) = x;` |
| `keyword_is_not_a_name` | `fn f(i32 intrinsic)` |
| `assignment_starts_with_let` | `let a = x; b = a; b` |
| `tuple_result_needs_parentheses` | `a, b` |
| `comprehension_needs_colon` | `[let y = 1; y]` |
| `braces_are_not_expressions` | `{ 1 \| i < [3] }` |
| `closure_only_in_fold_or_while` | `let f = \|a, b\| a;` |
| `fold_closure_takes_two_parameters` | `fold(0, \|a\| a, a)` |
| `fold_closure_parameter_is_not_a_tuple` | `fold(0, \|(t, v)\| t, a)` |
| `while_takes_three_arguments` | `while(a, g)` |
| `while_closure_takes_one_parameter` | `while(a, \|s, t\| s, h)` |
| `while_function_is_closure_or_name` | `while(a, +, h)` |
| `hole_syntax_was_removed` | `fold(0, g(x, _, _), a)` |
| `integer_literal_overflows` | `99999999999i32` |
| `unsigned_literal_cannot_be_negated` | `-1u32` |
| `signed_literal_out_of_range` | `2147483648i32` |
| `intrinsic_takes_scalars` | `intrinsic fn f(f64[n]) -> f64 = "llvm.sqrt";` |
| `unknown_intrinsic` | `... = "load";` |
| `intrinsic_name_has_no_whitespace` | `... = "add nsw";` |
| `intrinsic_name_is_a_string` | `... = add;` |
| `intrinsic_parameters_are_unnamed` | `intrinsic fn f(i32 x) -> i32 = "add";` |

That makes 8 `.out` and 34 `.err` cases, against 36 tests holding more than 150 cases today.

Unit tests that stay in `src/`, after moving:
- `scp/parser.rs`: the span tests (`expression_spans_cover_the_source`,
  `grouped_spans_start_at_the_paren`, `tuple_span_covers_the_parentheses`,
  `ret_span_covers_the_return_type`, `tuple_pattern_spans`, `index_vector_spans`),
  `rank_bound_is_minimum_axis_count`, and `nested_parentheses_parse_in_one_pass`.
- `scp/lexer.rs`: `keywords_are_whole_words`.
- `scp.rs` keeps no tests.

Dropped: `round_trip`, `tuples_are_expressions`, `projections`,
`brackets_without_colon_are_arrays`, `empty_brackets_are_a_scalar_type`,
`one_element_parens_are_grouping`, `comprehension_with_several_partitions`,
`stencil_comprehension`, `let_with_several_names_is_a_tuple_pattern` (its typed form moves
to `tuple_pattern_with_types`), the
`syntax_errors` cases not in the table above, and `syntax_error_renders_with_span` (rendering is covered by
`diag.rs::render_shows_line_and_label`).

### Scope

Only `SCP`. Other phases' tests and the `basics`/`cells` smoke examples (TODO.md item 4)
stay as they are until the setup has proven itself. The runner is phase-generic in layout
(directory = phase), so a later phase adds a directory. Configuration flags are not
designed yet (Q10).

Also part of this feature:
- Remove `imp_lang/tests/cli.rs` (the only CLI test; `scripts/run.sh` exercises the CLI
  constantly) and `imp_lang/tests/snapshot/` (Q11). `scripts/snapshot.sh` and
  `scripts/README.md` scan the golden cases that have a `.out` (`imp_lang/tests/*/*.imp`)
  instead of `imp_lang/tests/snapshot/`. `.err` cases stop at their phase and would only add
  noise. `examples/` already reaches the last phase and uses `debug_print`.
- `doc/testing.md` describes the three test levels and the golden-file format, and no
  longer proposes cucumber. The "Tests" section of `doc/conventions.md` points to it, next to
  `test_util::run_to`, which stays for unit tests.
- TODO.md: mark item 1 as started for `SCP`, and resolve the "Use `cucumber`?" entry
  (rejected, see this doc).

### Alternatives considered

- **cucumber**: rejected (Q2). It adds an async runtime and `harness = false`, steps are a
  second layer to maintain, and IMP's `|` clashes with Gherkin tables.
- **`imp_lang/tests/golden/<phase>/`**: rejected (Q11). Removing `cli.rs` and `snapshot/`
  leaves `imp_lang/tests/` free for the phase directories.
- **Root `tests/` crate**: rejected (Q1). It needs an extra workspace member, for no gain
  while only `imp_lang` is tested.
- **`insta` snapshots inline in Rust**: keeps snippets inside Rust strings, which is the
  readability problem we are leaving.

## Plan

<!-- Stage: refine. Compiler-level: AST node and invariant changes, new or changed phases (position in
     the pipeline, input and output invariants), which visit_*/rebuild_* methods change, drafts of
     the `//!` headers, test plan, and implementation steps small enough to review one by one.
     Every step compiles and passes tests on its own. Format each step as "- " followed by:

### Steps

  [ ] S1: <title>. Files: <paths>. Done when: <observable result>.
-->

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-21

Verdict: revise
Findings (most important first):
1. [inconsistency] Summary: it still describes "Gherkin steps", a root `tests/` directory and "possibly with `cucumber`". Q1, Q2 and the Design contradict all three. Rewrite the Summary to say golden files in `imp_lang/tests/<phase>/`.
2. [risk] Layout: `imp_lang/tests/snapshot/` already exists. It holds the fixtures for `scripts/snapshot.sh`, and "snapshot" is not a phase. A runner that treats every directory as a phase would either fail on it or have to skip it silently. Say that the runner reads only directories whose names parse as a `Phase` (lowercase directory name to `Phase` through clap `ValueEnum`) and ignores the rest. Also state how `scp` maps to `SCP`.
3. [ambiguity] Errors list vs Q4: Q4 says "one per category", and "An `.err` case holds one error". But many categories list several sub-errors, for example `let` forms (6), intrinsic declarations (5) and `while` (3), and the total of "roughly 30 files" only works if some sub-errors get their own files. Two implementers will produce different sets. Give the exact list of `.err` file names.
4. [ambiguity] Running: the design does not say how cases become tests. With a single `#[test]` that loops over the files, you cannot filter by case name and must decide whether to stop at the first failure or report them all. Per-case tests need `harness = false` or generated code, and `harness = false` was a reason to reject cucumber. Decide now: one `#[test]` per phase directory that reports every failing case before it panics is the cheapest choice.
5. [gap] Updating/bless: not specified for (a) a case whose expected kind flips (`.out` exists but compilation now errors). Does bless delete the `.out` and write a `.err`? (b) Orphan `.out`/`.err` files without a `.imp`. (c) A case with both files present. State what happens in each.
6. [gap] Runner configuration: the design does not say which `Ctx` the runner uses. `test_util::run_to` sets `validate = true` and panics when the validator fails. The runner should do the same and report a failed validator as a case failure. Later phases' `show` text depends on `debug_print` and `checks`, so either fix both off for now or say how a directory or case would set them. "Phase-generic from the start" claims more than the design specifies.
7. [gap] `.err` format edge cases. "unexpected end of input" has an empty span at EOF: say it prints as `at L:C ``` and say what L:C is for a span past the last newline. Also say how a backtick or backslash inside `<text>` is escaped, since only `\n` is covered. Say whether line endings and the final newline are normalised when comparing.
8. [gap] `fold_while_operator_arguments`: the case `fold(false, ||, a)`, where `||` is the `or` operator and not an empty closure, is lexer/parser interplay that `operators_are_calls` covers today. The design does not list it, so it would be lost. Also keep `fold(0i32, |a, b| a || b, x)`.
9. [risk] Dropping plain precedence (`-a[i] + !c` → `add(neg(sel(i, a)), not(c))`, `a == b + c`): whether unary minus binds tighter than indexing is a parser rule, and `examples/` may never exercise it in a way that changes a result. Consider one `precedence.out` case that holds the whole operator table, instead of dropping it.
10. [nit] Running: "prints a diff" needs either a dev-dependency (for example `similar`) or a hand-written line diff. Name which one.
11. [nit] Scope: TODO.md item 1 and the "Use `cucumber`?" entry under "Use crates" should be updated or resolved as part of this feature, together with `doc/testing.md`, which still proposes cucumber.
Questions for the user:
- Should a later phase's directory be able to set `Ctx` flags (`checks`, `debug_print`), or will such cases always use the defaults?
- Should operator precedence keep one golden case, or is relying on `examples/` enough?

Resolution:
1. Summary rewritten.
2. Kept `imp_lang/tests/<phase>/`. `cli.rs` and `snapshot/` are removed instead (Q11), and a
   directory that is not a phase name is a runner error. The mapping is the lowercase
   `-b` name.
3. Exact list of 34 `.err` files added.
4. One `#[test]` per phase directory, reporting all failing cases, filterable by an environment variable.
5. Failure behaviour specified for missing, flipped, duplicate and orphaned expected files.
   Bless was later removed entirely (Q12).
6. Default `Ctx` with `validate` on; a failed validator is a case failure. Flags deferred (Q10).
7. Escaping, empty spans, end-of-input position and comparison specified. Comparison was
   later replaced by pattern matching (Q13–Q17).
8. `fold(false, ||, a)` and `fold(0i32, |a, b| a || b, x)` added to `fold_while_operator_arguments`.
9. Kept one `precedence` case (Q9).
10. Left to refine (hand-written diff or `similar`), noted in Running.
11. TODO.md and `doc/testing.md` updates added to Scope.

### Design review 2026-12-21 (second)

Verdict: revise
Findings (most important first):
1. [ambiguity] Matching, `.out`: the doc does not say whether a fragment line must match a whole output line (after trimming) or only a substring of one, as in FileCheck. The `minus` example reads like whole lines, but the `fold_while_operator_arguments` fragments only work as substrings unless every fold is the tail expression. Two implementers could build different matchers here. Suggested change: say which one applies (substring per line, as in FileCheck, seems to be what the examples assume), and say whether a fragment's first line may start partway into a line.
2. [ambiguity] Matching search order: with captures and in-order fragments, the doc must say whether the runner takes the earliest match and never backtracks (FileCheck does this), or tries other candidate matches. Also undefined: redefining `{{$A:..}}` when `A` is already bound, whether whitespace collapse applies inside `{{ }}` (so `\s{2}` could never match), and a regex that itself starts with `$`. Suggested change: one sentence for each.
3. [ambiguity] Running: "one `#[test]` per phase directory" does not fit with "a later phase adds a directory" and "a directory whose name is not a phase is a runner error". Either the `#[test]` functions are written by hand (then adding a directory also means adding a function), or one test walks every directory (then the `scp` name filter does not work). Suggested change: pick one. For example, a single walker test plus `IMP_CASE` matched against `<phase>/<case>`, or a macro listing the phases, with a test that fails on any directory it does not list.
4. [inconsistency] Classification table vs final lists: `syntax_error_renders_with_span` is "keep" in the table but appears under Dropped. `operators_are_calls` says "drop plain precedence", but Q9 and the `precedence` case keep it. Suggested change: update both table rows.
5. [risk] The list of dropped tests assumes the system tests already cover those constructs, but the doc does not check this. Several partitions in one comprehension, a stencil comprehension, `i32[]`, and `let (a, b)` appear rarely or not at all in examples/ and stdlib/ (a quick grep found 1 `let (`, 2 `[]`, and no clear multi-partition case). Suggested change: before deleting each dropped test, confirm its construct appears in examples/ or stdlib/. If it does not, keep it as a `.out` case or record it in TODO.md.
6. [nit] Configuration: "the default `Ctx`, with `validate` on" contradicts the code. `Ctx::new` sets `validate: false` (imp_lang/src/driver.rs:61-66). Suggested change: write "`Ctx::new(..)` with `validate = true`".
7. [risk] Tooling: .claude/hooks/guard.sh:45 blocks any command in which `scp` is a separate word followed by whitespace. So `cargo test ... scp 2>&1 | tail` and `scripts/run.sh case.imp scp | ...` are refused for implementer and checker agents (it blocked me in this review). Suggested change: name the test functions something like `golden_scp`, document an invocation that avoids the bare word, or narrow the hook.
8. [gap] Docs: doc/conventions.md "Tests" (lines ~74-80) describes `test_util::run_to` and says nothing about golden files. Add it to "Also part of this feature" next to doc/testing.md. The scripts/README.md row for `snapshot.sh` also mentions "fixtures in imp_lang/tests/snapshot/".
9. [nit] snapshot.sh scanning `imp_lang/tests/*/` will also run the `.err` cases through all 16 phases twice each (only noise, since they stop at SCP). Consider scanning only cases that have a `.out`. Removing snapshot/codegen.imp is fine: examples/basics and examples/cells use `debug_print`.
10. [nit] Scope says "TODO.md item 1.4". The basics/cells smoke-test item is item 4.
11. [nit] `.err` whole-file matching: say how trailing blank lines and a missing final newline are handled, and confirm that leading-whitespace trimming makes the two-space indentation of `at`/`label at` optional.
Questions for the user:
- Should a `.out` fragment line be allowed to match part of an output line (FileCheck), or must it match the whole trimmed line?
- After the migration, should constructs that examples/ does not exercise (several partitions in one comprehension, `i32[]`) get `.out` cases rather than be dropped?

Resolution:
1. Substring per line (Q18). No line anchors for now.
2. Earliest match without backtracking. Rebinding a capture or using an unbound one is an
   error in the case. Normalisation happens before regexes run. `{{$` always starts a capture.
3. A single `golden` test walks all phase directories. `IMP_CASE` matches `<phase>/<case>`.
4. Both table rows fixed.
5. Checked: `examples/` covers multi-partition comprehensions with lower bounds, `let (g, _)`,
   projections and tuple returns. `i32[]` and typed tuple-pattern elements were uncovered,
   so they get `.out` cases (Q19).
6. Wording fixed: `Ctx::new(..)` with `validate = true`.
7. Confirmed (it also blocked the design session). Documented commands avoid the bare
   word. Changing the hook is left to the user.
8. `doc/conventions.md` added to Scope. `scripts/README.md` was already listed.
9. `snapshot.sh` scans only cases with a `.out`.
10. Fixed to item 4.
11. Specified under Matching: blank lines, the final newline, and indentation.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->
