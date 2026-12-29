# scp-integration-tests

**Stage:** done

> **Finished, historical.** This doc describes a change to the compiler as it was planned, with the
> names and paths of that time (see [_index.md](_index.md)). For the current state, see [Testing](../../README.md#testing) in the README and [Code conventions](../develop/conventions.md#tests).

## Summary

**Compiler-internal / tooling feature.** The "language" being designed is the test format,
not IMP.

Most tests in `imp_lang/src/parse.rs` are integration tests: they run a snippet through the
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
- Q20 [answered] The `regex` crate has no backreferences, but a capture is used on its own line
  (`|{{$A:..}}, ..| add({{$A}}, ..)`). How should such a use be matched? (asked in: refine) →
  `fancy-regex` as a dev-dependency, giving exact backreference semantics. The first build
  downloads it, because it is not in the local cargo cache.
- Q21 [answered] Where do the runner and the matcher live? (asked in: refine) → In one file,
  `imp_lang/tests/golden.rs`, so that every directory in `imp_lang/tests/` is a phase, with no
  exception.
- Q22 [answered] The design asked for a line diff on failure, which says little when the
  expected file holds fragment patterns. What does a failure print? (asked in: refine) → A
  report: the case path, the failing fragment or line, how far it matched, and the
  normalised actual output. No `similar`.
- Q23 [answered] Should each case run inside `catch_unwind`, so that a panicking phase fails
  only its own case? (asked in: refine) → Yes.
- Q24 [answered] `%` has its own precedence level, looser than `*` and `/`, so `a % b * c`
  parses as `mod(a, mul(b, c))`. Is that intended? (asked in: implement, S5 check) → No.
  Make `%` bind like C: the same level as `*` and `/`, left-associative, so `a % b * c`
  parses as `mul(mod(a, b), c)`. No IMP source in `examples/` or `stdlib/` depends on the
  old level (the one line that mixes them, `stencil.imp:120`, is parenthesised).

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

### Classification of the current `parse.rs` tests (draft)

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

**Layout.** `imp_lang/tests/<phase>/<case>.imp`, starting with `tests/parse/`. The directory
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
`cargo test -p imp_lang`. A failure prints the case path, the fragment or line that did not
match, how far it matched, and the normalised actual output (Q22; no diff).

**Updating.** There is no bless mode (Q12). Expected files are written by hand. To start
one, `scripts/run.sh <case>.imp <PHASE>` prints the `show` text. Keep only the lines that
show the rule, and replace conventions the case does not pin down with patterns.
Each of these is a failure: a missing expected file, the wrong kind (a `.out` case that now errors, or the reverse), both kinds present, or an orphaned
`.out`/`.err` without a `.imp`.

Example, `tests/parse/comparisons_do_not_chain.imp`:

```imp
//! Comparison operators are non-associative: `a < b < c` is an error, not `(a < b) < c`.
fn f(i32 a, i32 b, i32 c) -> bool {
    a < b < c
}
```

`tests/parse/comparisons_do_not_chain.err`:

```text
comparison operators do not chain; add parentheses
  at 3:11 `<`
```

Example, `tests/parse/minus.imp` with its `.out` (one fragment):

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

Example, two fragments of `tests/parse/fold_while_operator_arguments.out`. The fresh names
are captured rather than hard-coded:

```text
fold(0, |{{$A:__parse[0-9]+}}, {{$B:__parse[0-9]+}}| add({{$A}}, {{$B}}), a)

fold(false, |{{$C:__parse[0-9]+}}, {{$D:__parse[0-9]+}}| or({{$C}}, {{$D}}), a)
```

### What `tests/parse/` holds after migration (draft)

Successful (`.out`), one file per rule:
- `precedence`: the operator table, one line per level, including `-a[i] + !c` →
  `add(neg(sel(i, a)), not(c))`, `a[i][j]`, and `a == b + c` (Q9). It also covers `%` (same level as
  `*`, Q24) and projection (`-t.0`, `a[i].0`, `(x, y)[0]`).
- `fold_while_operator_arguments`: `fold(0, +, a)`, `fold(false, ||, a)` (where `||` is the
  operator, not an empty closure), `fold(0i32, |a, b| a || b, x)`, `fold(0i32, @addSxS, a)`,
  `while(x, c, u)`. Operators and function names become closures with fresh `__parse` names.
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
| `fold_closure_parameter_is_not_a_tuple` | `fold(0, \|(t, v)\| t, a)` *(removed: tuple patterns are allowed in fold closures now)* |
| `while_takes_three_arguments` | `while(a, g)` |
| `while_closure_takes_one_parameter` | `while(a, \|s, t\| s, h)` |
| `while_function_binary_operator` | `while(a, +, h)` |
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
- `parse.rs` keeps no tests.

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

No AST, invariant, phase, traversal, `imp_core` or FFI changes. No phase's `//!` header
changes: `SCP` behaves exactly as before, and only its tests move.

### Decisions

1. **One file, `imp_lang/tests/golden.rs`** (Q21). Cargo builds it as the test target
   `golden`. It holds `mod pattern` (the matcher) and the runner. Every directory in
   `imp_lang/tests/` is a phase. Plain files there other than `golden.rs` are ignored by the
   walker (Cargo would build any `*.rs` among them as a separate test target).
2. **`fancy-regex` as a dev-dependency** (Q20). S3 adds it with `cargo add --dev -p imp_lang
   fancy-regex`, and the implementation log records the version it resolves to. From then on
   `Cargo.lock` pins it. No other new crate.
3. **Pattern compilation.** Every non-blank expected line is normalised first:
   `split_whitespace().collect::<Vec<_>>().join(" ")`, and the regexes inside `{{ }}` are
   normalised too. The line is then split into segments:
   - text outside `{{ }}` is a literal, compiled with `fancy_regex::escape`;
   - `{{re}}` becomes `(?:re)`;
   - `{{$N:re}}` becomes `(?P<N>re)`;
   - `{{$N}}` becomes `\k<N>` when `N` is bound earlier on the same line, and the escaped
     captured text when it was bound on an earlier line.

   The text inside `{{ }}` is trimmed, so `{{ re }}` is `{{re}}` and `{{ $N : re }}` is
   `{{$N:re}}`. A regex that must match a leading or trailing space writes `\x20`.

   A pattern runs from `{{` to the first `}}` after it, so a regex cannot contain `}}`. A
   capture name matches `[A-Za-z_][A-Za-z0-9_]*`. `.out` lines are unanchored (substring,
   Q18). `.err` lines are wrapped in `^(?:..)$`. Because `\k<N>` and literal captures depend
   on bindings, each line's regex is built when it is tried, not ahead of time.
4. **Case errors are found statically, before any matching.** An unterminated `{{`, a bad
   capture name, a second `{{$N:..}}` for the same `N` anywhere in the file, a `{{$N}}`
   whose name is not defined earlier in reading order, or a regex that does not compile is
   reported as a case failure with the line number in the expected file. For the static
   compile, a `{{$N}}` bound on an earlier line stands for an empty literal (the real text
   is escaped, so it cannot make the regex invalid), and a same-line use is `\k<N>` as
   usual. So an invalid regex is always reported before matching starts.
5. **`.out` matching.** Fragments are maximal runs of non-blank lines. The cursor starts at
   output line 0. For each fragment of `k` lines, try each start `s` from the cursor. The
   fragment matches at `s` if each line `i` matches somewhere in output line `s + i`, taking
   the leftmost match. Each attempt works on a copy of the bindings. The first `s` that
   matches wins: its captures are kept, and the cursor moves to `s + k`. Earlier fragments
   are never revisited. An expected file with no fragments is a case error, since it would
   check nothing.
6. **`.err` matching.** Drop the blank lines on both sides. The line counts must be equal,
   and line `i` must fully match summary line `i`. Captures carry over between lines.
7. **The diagnostic summary** (the actual text that a `.err` is matched against), per
   diagnostic: the message, then `at L:C `text``, then `label at L:C `text`: msg` per
   label, with a blank line between diagnostics. `L` is 1 plus the number of `\n` before
   `span.lo`. `C` is 1 plus the number of `char`s between the start of that line and
   `span.lo`. Escaping and the end-of-input position follow the Design. The formatter takes
   `(Range<usize>, &str)` values built from `d.span.range()`, because `Span` lives in a
   private module and an integration test cannot name it. That also makes it unit-testable.
8. **Running a case.** Cases are read from `Path::new(env!("CARGO_MANIFEST_DIR"))
   .join("tests")`, and every report names a case by its path relative to that directory
   (`scp/minus.imp`). Each case is compiled with `Ctx::new("IMPtest")`, `validate = true`
   and `file` set to that path, and with `Driver::new(ctx, Some(phase))`. Call `compile`
   inside `panic::catch_unwind(AssertUnwindSafe(..))` (Q23). Keep the default panic hook. It
   prints a caught panic to stderr, which the test harness captures. A silent global hook
   would also hide the messages of the matcher's unit tests, which run in parallel in the
   same binary. The outcomes are:
   - `Breakpoint { validator_failed: None }`: the `show` text;
   - `Breakpoint { validator_failed: Some(m) }`: a case failure with `m`;
   - `Errors(d)`: the summary;
   - `Ok(_)`: a case failure ("the pipeline did not stop at <phase>", for example a `show`
     directory);
   - a panic: a case failure with the panic message.

   A `.out` case that produced errors, or an `.err` case that did not, fails as "wrong
   kind" and prints the actual text.
9. **Phase from directory name.** `Phase::value_variants()` (clap `ValueEnum`, already a
   dependency of `imp_lang` and so usable from the test) searched by `Phase::name()`. A
   directory without a matching phase is a failure.
10. **Discovery.** For each phase directory, group the files by stem. Each of these is a
    failure: a stem with no `.imp`, an `.imp` with neither or both of `.out`/`.err`, any
    other extension, a file whose name starts with `.` (such as `.gitkeep`), and a
    subdirectory. Discovery is a pure function from a list of file names to cases and
    errors, so it can be unit-tested without temporary directories.
11. **Filter.** `IMP_CASE`, if set, keeps the cases whose `<phase>/<stem>` contains it.
    Discovery errors are always reported, whatever the filter. When no case runs (filter or
    not), the test fails, so a typo in the filter is not a silent pass.
12. **Reporting** (Q22). Collect every failure as `<phase>/<stem>: <reason>`, followed by
    details:
    - for `.out`: the failing fragment's index and text, the start with the most lines
      matched together with that count and the first line that did not match, then the
      normalised actual output with line numbers;
    - for `.err`: the first line that does not match, or the two line counts, then the
      actual summary.

    The whole report goes into the panic message,
    `panic!("{n} of {m} golden cases failed\n\n{report}")`, so it appears in the test's
    `---- golden stdout ----` block.
    `scripts/test.sh` shows that block (S4). Without the change, its grep keeps only the
    `thread .. panicked` line.
13. **Ordering.** Directories and cases are sorted by name, so the output is deterministic.
14. **Writing expected files.** For each case, run `scripts/run.sh <case>.imp SCP`. Keep
    only the lines that show the rule the file name states. Replace fresh names with
    captures. For `.err`, write the summary from the rendered position and the source text.
    Check that the output really shows the rule rather than copying it blindly. If it does
    not (a wrong desugaring, a misleading message), stop and report it: that is a compiler
    bug, out of scope.

### Draft `//!` header of `imp_lang/tests/golden.rs`

```rust
//! # Golden-file tests
//!
//! Every directory `tests/<phase>/` (the lowercase `-b` name) holds cases: `<case>.imp` with
//! exactly one of `<case>.out` (compilation stops at `<phase>` without errors; the file holds
//! fragments of the `show` text) or `<case>.err` (compilation fails at or before `<phase>`; the
//! file holds the diagnostic summary). See `doc/testing.md` for the format.
//!
//! **Runs:** `cargo test -p imp_lang --test golden`; `IMP_CASE=<phase>/<substr>` limits the run.
//! **Establishes:** every case is compiled with `validate` on; a validator failure, a panic,
//! a wrong expected-file kind, or a mismatch fails that case only; all failures are reported
//! before the test fails.
//!
//! ## Implementation
//!
//! `mod pattern` compiles each expected line into a `fancy_regex` (literals escaped, `{{re}}`,
//! `{{$N:re}}` as a named group, `{{$N}}` as `\k<N>` or the captured text) and matches `.out`
//! fragments in order without revisiting, and `.err` line by line.
```

### Test plan

- `pattern` unit tests (S3), each a small `#[test]` in `golden.rs`:
  - a literal substring matches, and a mismatch is reported;
  - whitespace normalisation on both sides;
  - `[[` is literal;
  - `{{re}}`;
  - a capture used on the same line (`\k`) and on a later line;
  - a reused capture with different text fails;
  - rebinding and use-before-bind are case errors;
  - an unterminated `{{`, a bad capture name (`{{$1x:..}}`) and a regex that does not
    compile (`{{(}}`) are case errors;
  - spaces inside `{{ }}` are trimmed;
  - fragments in order (a fragment that occurs only before the previous one fails);
  - fragment lines must be consecutive;
  - an empty `.out` is a case error;
  - `.err` with an extra or a missing line fails;
  - `.err` lines are anchored (a substring is not enough);
  - leading, trailing and in-between blank lines do not matter.
- Runner unit tests (S4):
  - summary formatting: a one-character span, a multi-line span (`\n`), escaping of `\`,
    `` ` `` and tab, an empty span in the middle of a line (` `` ` at its position), an
    empty span at end of input after a final newline (`L+1:1`), a column after a
    multi-byte character, and a label line;
  - discovery: orphan, both kinds, neither kind, unknown extension, a dotfile, a
    subdirectory, a valid pair.
- The golden cases themselves (S4–S7): 8 `.out` and 34 `.err`, as listed in the Design.
- Manual check by the checker in S4: corrupt one expected file temporarily, confirm that the
  report is readable under both `cargo test -p imp_lang --test golden` and
  `scripts/test.sh`, and that the other cases still run, then restore the file.
- After every step: `scripts/test.sh`.

### Steps

- [x] S1: Move the parser and lexer unit tests out of `parse.rs`. Move
  `expression_spans_cover_the_source`, `grouped_spans_start_at_the_paren`,
  `tuple_span_covers_the_parentheses`, `ret_span_covers_the_return_type`,
  `tuple_pattern_spans`, `index_vector_spans`, `rank_bound_is_minimum_axis_count` and
  `nested_parentheses_parse_in_one_pass` into a new `#[cfg(test)] mod tests` in
  `scp/parser.rs`, together with the helpers they need (`parse`, `parse_body`,
  `call_args`). Move `keywords_are_whole_words` into `scp/lexer.rs`'s tests. The test
  bodies stay unchanged. `parse` keeps calling `crate::scp::scanparse(src,
  &Ctx::new("IMPtest")).unwrap()`, so the moved tests stay byte-identical. Files:
  `imp_lang/src/parse.rs`, `imp_lang/src/parse/parser.rs`, `imp_lang/src/parse/lexer.rs`. Done
  when: `scripts/test.sh` passes, and the moved tests run under `scp::parser::tests` and
  `scp::lexer::tests` with no change in the total test count.
- [x] S2: Remove `cli.rs` and `snapshot/`, and point `snapshot.sh` at the golden cases.
  Delete `imp_lang/tests/cli.rs` and `imp_lang/tests/snapshot/`. In `scripts/snapshot.sh`,
  the program list becomes `stdlib`, `examples`, and every `imp_lang/tests/*/*.imp` that has
  a sibling `.out` (none yet). It must not fail when there are none. Update the header
  comment and the `scripts/README.md` row. Files: `imp_lang/tests/cli.rs`,
  `imp_lang/tests/snapshot/codegen.imp`, `scripts/snapshot.sh`, `scripts/README.md`. Done
  when: `scripts/snapshot.sh <empty dir>` runs over stdlib and examples, and
  `scripts/test.sh` passes.
- [x] S3: Pattern matcher. Add `fancy-regex` to `[dev-dependencies]` (Decision 2). Create
  `imp_lang/tests/golden.rs` with the `//!` header and `mod pattern`, which provides:
  - `pub fn match_out(expected: &str, actual: &str) -> Result<(), String>`;
  - `pub fn match_err(expected: &str, actual: &str) -> Result<(), String>`;
  - the normalisation and segment parsing behind them (Decisions 3–6, 12);
  - the `pattern` unit tests from the Test plan.

  There is no `golden` walker yet. Files: `imp_lang/Cargo.toml`, `imp_lang/tests/golden.rs`.
  Done when: `cargo test -p imp_lang --test golden` runs and passes the matcher tests.
- [x] F1: Fixes from the S3 check. In `mod pattern` of `imp_lang/tests/golden.rs`:
  - reject whitespace between `$` and the capture name (`{{$ A}}`, `{{$ A:x}}`) as a static
    error with the expected-file line number, like other bad names; whitespace around the
    whole text inside `{{ }}` and around the regex after `:` stays allowed;
  - add a unit test for that error;
  - add a `match_out` test showing that leading and trailing blank lines in the expected
    file do not matter (e.g. `match_out("\n\na\n\n", "a")` is `Ok`).

  Files: `imp_lang/tests/golden.rs`. Done when: `cargo test -p imp_lang --test golden`
  passes, including the new tests.
- [x] S4: Runner and the first two cases. In `golden.rs`, add:
  - phase lookup (Decision 9);
  - discovery (10);
  - the filter (11);
  - running a case (8);
  - the diagnostic summary (7);
  - reporting (12, 13);
  - `#[test] fn golden`;
  - the runner unit tests.

  In `scripts/test.sh`, when the unit tests fail, also print the lines from
  `---- golden stdout ----` up to `failures:`, capped at 80 lines. Add
  `tests/parse/minus.imp`/`.out` and `tests/parse/comparisons_do_not_chain.imp`/`.err` from the
  Design examples. Files: `imp_lang/tests/golden.rs`, `imp_lang/tests/parse/*`,
  `scripts/test.sh`. Done when: `cargo test -p imp_lang --test golden` passes,
  `IMP_CASE=scp/minus` runs one case, `IMP_CASE=nomatch` fails, and a temporarily corrupted
  expected file gives a readable report under both `cargo test` and `scripts/test.sh`.
- [x] F2: Fixes from the S4 check (findings 1–3).
  - Extend `tests/parse/minus.imp`/`.out` to the coverage the Design names, so that S5 can
    drop `negative_literals_are_constants` and `binary_minus_unsigned_is_subtraction`
    without loss: `-9223372036854775808i64` (i64::MIN), unsigned subtraction
    `x - 1u32` → `sub(x, 1u32)`, the negative float literal named in the case's `//!`
    line, and `-(1i32)` → `neg`. Check each `.out` line against
    `scripts/run.sh tests/parse/minus.imp SCP`.
  - In the `golden.rs` runner, count discovery errors (not a phase name, missing or
    orphaned expected file, both kinds) separately from failed cases, e.g.
    "2 of 2 cases failed, 2 discovery errors", so the count of failed cases never
    exceeds the number of cases run.
  - Run the diagnostic summary inside the same `catch_unwind` as `compile` (or slice the
    source with `src.get(range)` and report a bad span as a case failure), so that a bad
    diagnostic span fails that case only. Add a runner unit test for a bad span.

  Files: `imp_lang/tests/golden.rs`, `imp_lang/tests/parse/minus.*`. Done when:
  `cargo test -p imp_lang --test golden` passes, including the new test, and
  `scripts/test.sh` passes.
- [x] S5: The remaining `.out` cases, and drop the tests they replace. Add
  `precedence`, `fold_while_operator_arguments`, `index_vector_expands`,
  `intrinsic_declarations_desugar`, `brackets_array_or_comprehension`,
  `empty_brackets_are_a_scalar_type` and `tuple_pattern_with_types`, each with a `//!` line
  and the snippets from the Design and the old tests. In `parse.rs`, delete:
  - `round_trip`, `operators_are_calls`, `one_element_parens_are_grouping`,
    `tuples_are_expressions`, `projections`, `let_with_several_names_is_a_tuple_pattern`;
  - `comprehension_with_several_partitions`, `brackets_without_colon_are_arrays`,
    `brackets_with_colon_are_comprehensions`, `stencil_comprehension`,
    `index_vector_expands`;
  - `negative_literals_are_constants`, `binary_minus_is_subtraction`,
    `other_prefix_minus_is_negation`, `binary_minus_unsigned_is_subtraction`;
  - `intrinsic_declarations_desugar`, `empty_brackets_are_a_scalar_type`;
  - helpers and imports left unused.

  Files: `imp_lang/tests/parse/*`, `imp_lang/src/parse.rs`. Done when: `scripts/test.sh`
  passes, with 8 `.out` cases.
- [x] F3: Fixes from the S5 check (findings 1–5), and the `%` precedence (Q24).
  - In `imp_lang/src/parse/operator.rs`, give `Mod` the same precedence as `Mul | Div` and
    renumber the levels so that they stay dense. Update any doc comment or `parse.rs` header
    text that describes the levels.
  - In `tests/parse/precedence.imp`/`.out`, add `a % b * c` → `mul(mod(a, b), c)` and
    `a * b % c` → `mod(mul(a, b), c)`, and `a + b % c` → `add(a, mod(b, c))`. Make the
    `//!` line state that `%` binds like `*` and `/`.
  - Restore the coverage of the dropped `projections` test in `precedence`: `-t.0` →
    `neg(t.0)`, `a[i].0` → `sel(i, a).0`, `(x, y)[0]` → `sel(0, (x, y))`. Add a one-line
    note to the Design's entry for `precedence` saying that it also covers projection.
  - In `fold_while_operator_arguments`, add a `while` whose closures use typed binders:
    a typed binder in a tuple pattern (`|(usize t, _)| ...`) and a typed single parameter
    (`|i32[2] s| ...`). Remove the unused `bool u` parameter.
  - In the Implementation log, under S5, replace "Deviations: none" with the actual
    deviations: `fold_while_operator_arguments` adds `s5` and uses `g`/`h` for the
    Design's `c`/`u`. `minus` lacks `-5i32`, the unsuffixed `-2.5` and `x - 1` (usize).
    Say whether each was covered elsewhere or dropped on purpose.
  - Check every new `.out` line against `scripts/run.sh <case>.imp SCP`.

  Files: `imp_lang/src/parse/operator.rs`, `imp_lang/tests/parse/precedence.*`,
  `imp_lang/tests/parse/fold_while_operator_arguments.*`, `doc/design/scp-integration-tests.md`.
  Done when: `cargo test -p imp_lang --test golden` and `scripts/test.sh` pass.
- [x] S6: `.err` cases 1–17 of the Design's table, from `rank_bound_is_written_gt` to
  `tuple_result_needs_parentheses`, minus `comparisons_do_not_chain`, which exists already.
  Each is a minimal fundef with a `//!` line. Nothing is deleted yet. Files:
  `imp_lang/tests/parse/*`. Done when: `cargo test -p imp_lang --test golden` passes.
- [x] S7: `.err` cases 18–34, from `comprehension_needs_colon` to
  `intrinsic_parameters_are_unnamed`, then delete the remaining tests module of `parse.rs`:
  - `syntax_errors`, `integer_overflow_is_a_diagnostic`,
    `negated_unsigned_literal_is_a_diagnostic`,
    `signed_literal_out_of_range_is_a_diagnostic`, `missing_let_is_a_diagnostic`,
    `result_before_comma_hints_at_tuple`, `tuple_index_with_leading_zero_is_a_diagnostic`;
  - `bad_intrinsic_declarations`, `intrinsic_is_not_an_identifier`,
    `syntax_error_renders_with_span`.

  `test_util::errors` stays, since `tp.rs` and `tc/validate_overloads.rs` use it. Files:
  `imp_lang/tests/parse/*`, `imp_lang/src/parse.rs`. Done when: `scripts/test.sh` passes,
  `parse.rs` has no tests, and there are 8 `.out` and 34 `.err` cases.
- [x] F4: Fixes from the S7 check (findings 1, 2 and 4; finding 3 went to TODO.md).
  - Add a case for a signed literal that overflows on the negative side, `-2147483649i32`, so
    that the `negative` branch of `signed_const` is exercised on overflow. Use a separate
    `.err` file, e.g. `negative_signed_literal_out_of_range.imp`/`.err`, with a `//!` line.
  - In `unsigned_literal_cannot_be_negated.imp`, use an unsuffixed `-1` (a `usize` literal)
    instead of `-1u32`, and regenerate its `.err`.
  - Trim the S7 cases to minimal fundefs: drop parameters a case does not use. Put `while`
    in backticks in the `//!` line of `while_takes_three_arguments.imp`.

  Files: `imp_lang/tests/parse/*`. Done when: `scripts/test.sh` and the golden test pass, and
  there are 8 `.out` and 35 `.err` cases.
- [x] F5: Fixes from the F4 check (findings 1 and 2).
  - `braces_are_not_expressions.imp`: change `fn f(i32 a, i32 b) -> i32` to `fn f() -> i32`
    (neither parameter is used). The diagnostic position stays 3:5, so the `.err` should not
    change; check this with `scripts/run.sh`.
  - `unsigned_literal_cannot_be_negated.imp`: reword the `//!` line to say that an
    unsuffixed integer is a `usize`, e.g. "An unsigned literal cannot be negated; an
    unsuffixed integer is a `usize`, so `-1` is an error." Regenerate the `.err` only if
    positions change.

  Files: those two `.imp` files (and their `.err` if needed). Done when: `scripts/test.sh`
  and the golden test pass, and there are 8 `.out` and 35 `.err` cases.
- [x] S8: Documentation.
  - `doc/testing.md`: rewrite it with the three test levels, the golden-file layout and
    format, the pattern syntax, the matching rules, the `IMP_CASE` filter, and how to write
    an expected file. Avoid the bare word `scp` before whitespace in commands. Warn that a
    capture use does not check where a name ends (`{{$A}}` bound to `_t1` also matches the
    start of `_t12`; follow a use with a delimiter or `{{\b}}`), and that a `{{re}}` must not
    contain named groups (they can clash with captures). See the S3 check report.
  - `doc/conventions.md` "Tests": point to `doc/testing.md`, and keep `test_util::run_to`
    for unit tests.
  - `doc/glossary.md`: add **Golden case**, **Expected file** and **Fragment** as
    *(proposed)*.
  - `TODO.md`: mark item 1 as started for `SCP`, and resolve "Use `cucumber`?" (rejected,
    see this doc).

  Files: those four. Done when: the docs match the code, and `doc/testing.md` no longer
  mentions cucumber except as rejected.
- [x] F6: Fixes from the S8 check (findings 1 to 4).
  - `doc/testing.md`, diagnostic summary: state that an empty span prints as ` `` ` at its
    position, and that a span at end of input sits just past the last character (`L+1:1`
    after a final newline), e.g. `tests/parse/unexpected_end_of_input.err`.
  - `doc/testing.md`, layout: state that a directory in `imp_lang/tests/` whose name is not
    a phase is a discovery error, and that plain files there other than `golden.rs` are
    ignored by the walker, but Cargo builds any `*.rs` among them as its own test target.
  - `doc/glossary.md`, **Expected file**: replace "It holds patterns, not the full output"
    with "It holds patterns: fragments of the `show` text (`.out`) or the whole diagnostic
    summary (`.err`)."
  - `doc/testing.md`, fresh-name example: cite `__parse3` (the form `SCP` produces) instead
    of, or alongside, `_t12`.

  Files: `doc/testing.md`, `doc/glossary.md`. Done when: each statement matches
  `imp_lang/tests/golden.rs` and the current `SCP` output.
- [x] F7: Fixes from the feature check (findings 1 to 6).
  - `scripts/test.sh` (finding 1): run `cargo test` with `--no-fail-fast`, so a failing lib
    unit test does not hide the golden report. Stop printing `---- golden stdout ----`
    twice: drop it from the `grep` filter, or skip the golden block there.
  - `imp_lang/tests/golden.rs:816-828` (finding 3): build the joined report once, before
    both `panic!`s, and make the file `rustfmt --check` clean. In
    `imp_lang/src/parse/lexer.rs:335`, add the missing blank line before `#[parameterized]`.
  - `imp_lang/tests/parse/fold_while_operator_arguments.{imp,out}` (finding 5): add a fold
    nested in a fold closure (`fold(0i32, |x, y| fold(x, |u, v| u + v, y), z)`) and an
    operator argument followed by a comprehension (`fold(0, +, [a : iv < n])`), with
    patterns for their `show` output.
  - `doc/testing.md` (finding 6): one sentence saying that a capture inside an optional
    group (`{{$A:x}}?`) that does not take part is never bound, so a later `{{$A}}` fails
    at match time, not as a static case error.
  - `TODO.md`:
    - (finding 2) add the language gap: a tuple parameter type does not parse
      (`fn f((i32, i32) t)` errors at 1:6); the `SCP` cases use `let t = (a, b)` instead.
    - (finding 4) in the item on parse errors printing a token's `Debug` name (around line
      221), note that about 8 `imp_lang/tests/parse/*.err` files pin those names and must be
      updated when it is fixed.

  Not in this step: the 7 files reformatted in S1 are the user's to revert, and the S5 and
  F3/S6 deviations wait for the user's approval.

  Files: `scripts/test.sh`, `imp_lang/tests/golden.rs`, `imp_lang/src/parse/lexer.rs`,
  `imp_lang/tests/parse/fold_while_operator_arguments.{imp,out}`, `doc/testing.md`, `TODO.md`.
  Done when: `scripts/test.sh` passes and shows the golden report once, also when a lib unit
  test fails; `rustfmt --check` is clean on the two Rust files; the new fold lines pass.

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

### Plan review 2026-12-21

Verdict: revise (small fixes; the structure and steps are sound)

Findings (most important first):
1. [usability] Decision 12 and `scripts/test.sh`: the golden report goes to the test's captured stdout. `test.sh` keeps only lines matching `^(error|---- |thread .* panicked|  left|  right|test .* FAILED)`, capped at 40 lines, so `<phase>/<stem>: <reason>` lines and their details are dropped. Only the `n of m golden cases failed` line survives. Suggested change: either put the whole report in the panic message and widen test.sh's grep, or add a step that updates `test.sh` (for example, print the `---- golden stdout ----` block). Without this, the S4 "readable report" check passes under `cargo test --test golden` but not under `scripts/test.sh`, which is the workflow's command.
2. [inconsistency] Design, "Running" (lines 209-210) still asks for "a line diff ... (hand-written or ... `similar`: refine)". Q22 replaced that with a report. Suggested change: amend the Design sentence so the checker does not flag the plan against it.
3. [gap] Decision 8/10: the plan never says where the case files are read from. Suggested change: walk `Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")`, and report case paths relative to it.
4. [ambiguity] Decision 3: the plan normalises whitespace before it splits `{{ }}`. It does not say whether spaces right inside the braces (`{{ re }}`) belong to the regex. Suggested change: say so explicitly, either "trimmed" or "kept, so `{{ x}}` needs a space".
5. [gap] Decision 4: statically compiling a regex that contains `{{$N}}` needs a placeholder, because the bound text is only known while matching. Name it (for example, `{{$N}}` → `(?:.*)` for the static check). Otherwise implementers will differ on when a regex error is reported.
6. [gap] Decision 10: the plan does not say what happens to a subdirectory inside a phase directory, or to dotfiles such as `.gitkeep`. Suggested change: make both a failure, the same as an unknown extension.
7. [risk] Decision 8: `catch_unwind` needs `AssertUnwindSafe` around the driver. The default panic hook still prints every caught panic to stderr. Do not install a silent global hook: the matcher unit tests run in parallel in the same binary and would lose their messages. One sentence in the plan settles this.
8. [gap] Test plan: there is no matcher test for a bad capture name or a regex that does not compile. There is no summary test for an empty span in the middle of a line (`` ` `` at its position), only at end of input. Suggested change: add these three.
9. [nit] S1 changes the `parse` helper from `scanparse(src, &Ctx::new(..))` to `Parser::new(src).parse_program()` without a reason. Either keep `crate::scp::scanparse` (tests stay byte-identical) or justify the change.
10. [nit] Decision 2: "0.14 (or the current release)" leaves the version to the implementer. Pin one.
11. [nit] Decision 8: "for example a `show` directory" is the only example of the `Ok(_)` outcome. Check that `-b show` really returns `Ok`, or drop the example.

Checked and fine:
- `Ctx::new`, `Driver::new`, `Stop::{Breakpoint{text, validator_failed}, Errors}` and `Diagnostic{span, message, labels}` are all reachable from an integration test.
- `Phase` is re-exported, derives `clap::ValueEnum` and has `name()`.
- `d.span.range()` is callable even though `Span`'s module is private.
- Every one of the 36 `parse.rs` tests is placed in exactly one of S1, S5 or S7.

Questions for the user:
- Should the full golden report show in `scripts/test.sh`'s summary, or only under `cargo test --test golden`?

Resolution:
1. The whole report goes into the panic message. S4 also changes `scripts/test.sh` to print
   the `---- golden stdout ----` block, capped at 80 lines (the user chose to show the
   report in `test.sh`).
2. The Design's "Running" now describes the report (Q22) instead of a diff.
3. Decision 8: cases are read from `CARGO_MANIFEST_DIR/tests`, and paths are reported
   relative to it.
4. Decision 3: the text inside `{{ }}` is trimmed. A regex that needs a space at either end
   uses `\x20`.
5. Decision 4: in the static compile, a use bound on an earlier line is an empty literal and
   a same-line use is `\k<N>`.
6. Decision 10: dotfiles and subdirectories are discovery failures.
7. Decision 8: `AssertUnwindSafe`, and the default panic hook is kept.
8. Test plan: added a bad capture name, a regex that does not compile, an empty span in the
   middle of a line, the trimming inside `{{ }}`, a dotfile and a subdirectory.
9. S1 keeps `crate::scp::scanparse`. Claude had no reason for the change.
10. Partly accepted. Claude does not know the current release for certain, so S3 runs
    `cargo add --dev` and records the resolved version. `Cargo.lock` pins it from then on.
11. Checked: `SHOW` is not used outside `phase.rs`, so `-b show` never stops and `compile`
    returns `Ok`. The example stays.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: `imp_lang/src/parse.rs`, `imp_lang/src/parse/parser.rs`, `imp_lang/src/parse/lexer.rs`.
Tests: `scripts/test.sh` passes (unit tests 758, basics ok, cells ok); `imp_lang` lib tests
728 before and after.
Deviations: the helpers `parse`, `parse_body` and `call_args` are copied into the parser tests,
not moved, because the `parse.rs` tests that S5 deletes still use them; S5 removes the originals.
`parse` calls `crate::scp::scanparse`, since `super::*` no longer provides it. Unused imports
in `parse.rs` tests were trimmed. An editor `cargo fmt -p imp_lang` run reformatted seven
unrelated files (see report); they were left as is.

### S2
Files: `imp_lang/tests/cli.rs` and `imp_lang/tests/snapshot/` (deleted), `scripts/snapshot.sh`,
`scripts/README.md`. Tests: `scripts/test.sh` passes (unit tests 758, basics ok, cells ok);
`scripts/snapshot.sh <empty dir>` writes 352 files.
Deviations: none.

### S3
Files: `imp_lang/Cargo.toml` (`fancy-regex = "0.22.0"`, resolves to 0.22.0), `Cargo.lock`, `imp_lang/tests/golden.rs`.
Tests: `scripts/test.sh` passes (unit tests 779, basics ok, cells ok); `cargo test -p imp_lang --test golden` runs 21 matcher tests.
Deviations: none. `match_out` and `match_err` put the actual output (numbered) in their `Err` text, so the runner only has to prefix the case path.

### F1
Files: `imp_lang/tests/golden.rs`. Tests: `scripts/test.sh` passes; `cargo test -p imp_lang --test golden` runs 22 tests (one new unit test for `{{$ A}}`, one for blank lines around `.out`; the `$ A` error is asserted inside `malformed_patterns_are_case_errors`).
Deviations: none.

### S4
Files: `imp_lang/tests/golden.rs` (`mod runner`, `#[test] golden`), `imp_lang/tests/parse/minus.{imp,out}`, `imp_lang/tests/parse/comparisons_do_not_chain.{imp,err}`, `scripts/test.sh`.
Tests: `scripts/test.sh` passes (unit tests 794, basics ok, cells ok); `IMP_CASE=scp/minus` runs 1 case, `IMP_CASE=nomatch` fails; a corrupted `minus.out` gives a readable report under `cargo test` and `scripts/test.sh`.
Deviations: none. `summary` takes `(Range<usize>, String, Vec<(Range, String)>)` tuples (Decision 7); the `.err` lines are indented two spaces by convention.

### F2
Files: `imp_lang/tests/golden.rs`, `imp_lang/tests/parse/minus.imp`, `imp_lang/tests/parse/minus.out`.
Tests: `scripts/test.sh` passes (unit tests 795, basics ok, cells ok). New runner test `bad_span_is_a_case_failure`.
Deviations: none. `run_all` now returns discovery errors apart from failed cases; the panic message reads "N of M golden cases failed, K discovery errors".

### S5
Files: `imp_lang/tests/parse/{precedence,fold_while_operator_arguments,index_vector_expands,intrinsic_declarations_desugar,brackets_array_or_comprehension,empty_brackets_are_a_scalar_type,tuple_pattern_with_types}.{imp,out}`, `imp_lang/src/parse.rs`.
Tests: `scripts/test.sh` passes (unit tests 709, basics ok, cells ok); `cargo test -p imp_lang --test golden` passes 37 tests, with 8 `.out` cases. Each `.out` was written from `scripts/run.sh <case>.imp SCP`.
Deviations: `fold_while_operator_arguments` adds `s5` (an explicit `while` closure) and uses `g`/`h` for the Design's `c`/`u`. `minus` lacks `-5i32`, the unsuffixed `-2.5` and `x - 1` (usize): dropped on purpose, since `-2147483648i32`, `-1i32`, `x - 1u32` and the float literal cover the same rules, and no separate rule depends on those spellings. The copied helpers `parse`, `parse_body` and `call_args` are deleted from `parse.rs` with the tests that used them.

### F3
Files: `imp_lang/src/parse/operator.rs`, `imp_lang/tests/parse/precedence.{imp,out}`, `imp_lang/tests/parse/fold_while_operator_arguments.{imp,out}`, this doc.
Tests: `scripts/test.sh` passes (unit tests 709, basics ok, cells ok); golden passes. New `.out` lines checked against `scripts/run.sh`.
Deviations: `precedence.imp` binds `t` with `let t = (a, b);` since a tuple parameter type does not parse; `a[i].0` is written `arr[i].0`. The `while` typed-binder cases are `s7` and `s8`.

### S6
Files: 16 `.imp`/`.err` pairs in `imp_lang/tests/parse/` (cases 1-17 of the Design table except `comparisons_do_not_chain`).
Tests: `scripts/test.sh` passes (709 unit tests, basics ok, cells ok); golden: 37 passed.
Deviations: `tuple_index_is_an_integer` and `tuple_index_has_no_leading_zeros` bind `t` with `let t = (a, b);`, because a tuple parameter type does not parse. Messages that print token names (`found Gt`, `found Intrinsic`, `found Identifier("boolean")`) are matched literally, since the parser prints them that way.

### S7
Files: 17 `.imp`/`.err` pairs in `imp_lang/tests/parse/` (cases 18-34 of the Design table), `imp_lang/src/parse.rs` (the `tests` module and its imports deleted; the file has no tests now).
Tests: `scripts/test.sh` passes (632 unit tests, basics ok, cells ok); golden: 8 `.out` and 34 `.err` cases pass. `test_util::errors` is untouched.
Deviations: the `.err` files were generated from the actual summaries, then each was checked against the case's rule. Messages print token names (`found Colon`, `found RSquare`, `found LBrace`) and are matched literally. `braces_are_not_expressions` shows the generic `expected an expression, found LBrace`, as the old test did.

### F4
Files: `imp_lang/tests/parse/negative_signed_literal_out_of_range.{imp,err}` (new); `unsigned_literal_cannot_be_negated.{imp,err}` (unsuffixed `-1`, regenerated); trimmed fundef parameters in 10 other `.imp` files, and backticks around `while` in `while_takes_three_arguments.imp`.
Tests: `scripts/test.sh` passes (632 unit tests, basics ok, cells ok); golden: 8 `.out` and 35 `.err` cases pass.
Deviations: none. Cases that use `a` keep `fn f(i32 a)`, and the tuple-index cases keep both parameters, since their bodies use them.

### F5
Files: `imp_lang/tests/parse/braces_are_not_expressions.imp` (now `fn f() -> i32`); `unsigned_literal_cannot_be_negated.imp` (`//!` line says an unsuffixed integer is a `usize`). Both `.err` files are unchanged, since the positions did not move (checked with `scripts/run.sh`).
Tests: `scripts/test.sh` passes (632 unit tests, basics ok, cells ok); 8 `.out` and 35 `.err` cases.
Deviations: none.

### S8
Files: `doc/testing.md` (rewritten), `doc/conventions.md`, `doc/glossary.md`, `TODO.md`.
Tests: `scripts/test.sh` passes (632 unit tests, basics ok, cells ok). Docs only.
Deviations: none.

### F6
Files: `doc/testing.md`, `doc/glossary.md`. Docs only: empty and end-of-input spans, non-phase
directories and stray `*.rs` files, Expected file definition, `__parse3` example.
Tests: `scripts/test.sh` passes.
Deviations: none.

### F7
Files: `scripts/test.sh` (`--no-fail-fast`, golden header printed once), `imp_lang/tests/golden.rs`
(report built once, rustfmt), `imp_lang/src/parse/lexer.rs` (blank line),
`imp_lang/tests/parse/fold_while_operator_arguments.{imp,out}` (nested fold, operator argument
before a comprehension), `doc/testing.md`, `TODO.md`.
Tests: `scripts/test.sh` passes (632 unit tests, basics ok, cells ok). `rustfmt --check` clean on
`golden.rs` and `lexer.rs`.
Deviations: none.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-21

Verdict: pass (nits only)
Tests: scripts/test.sh: 758 unit tests passed, 0 failed; basics ok; cells ok. No pre-existing failures. All 8 moved parser tests run under `scp::parser::tests` and `keywords_are_whole_words` (11 cases) runs under `scp::lexer::tests`. The test build has no warnings.

The S1 "Done when" criteria are met. The moved test bodies are byte-identical to the HEAD versions. `parse` calls `crate::scp::scanparse(src, &Ctx::new("IMPtest")).unwrap()` as the Plan says. The trimmed imports in `parse.rs` are correct. I could not check the total test count against HEAD without a checkout. The move itself drops no case: the 8 parser tests plus 11 lexer cases are all present.

Findings (most severe first):
1. [nit] Seven files outside the plan are changed: imp_lang/src/ast/clone.rs, ast/node/closure.rs, ast/node/pattern.rs, ast/node/tensor.rs, ast/show.rs, ast/vars.rs and common/ty.rs. These edits are rustfmt-only: import indentation, brace removal and line joins. They come from a `cargo fmt -p imp_lang` run and are not in S1's file list. They are harmless, and HEAD was mis-formatted there. But they blur the step's diff, and the user reviews by hand. Suggested fix: the user either accepts them as a separate formatting change or drops them from this step. The implementation log does mention them.
2. [nit] The deviations in the Implementation log have no matching answered question in Questions. These are the helpers `parse`/`parse_body`/`call_args` being copied instead of moved, and the fmt run. The copy is the right call, since the S5-bound tests in `parse.rs` still use `parse_body`/`call_args`/`parse`. Per the log template, the user still has to approve the deviation before check. Suggested fix: add a short answered Q24, or get the user's approval. Then S5 must delete the originals in `/home/jordy/Documents/imp-lang/imp_lang/src/parse.rs` (`parse` near line 119, `parse_body` near 349, `call_args` near 372).
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/lexer.rs:335: there is no blank line between the closing `}` of `spans_are_byte_offsets` and the `#[parameterized]` of `keywords_are_whole_words`. rustfmt does not add one. Suggested fix: insert a blank line.

### S2 2026-12-21

Verdict: pass
Tests: scripts/test.sh: 758 unit tests passed, 0 failed; basics ok; cells ok. No failures, so none are pre-existing.

S2 meets the Plan. `imp_lang/tests/cli.rs` and `imp_lang/tests/snapshot/codegen.imp` are deleted. `/home/jordy/Documents/imp-lang/scripts/snapshot.sh` now lists stdlib, examples, and every `imp_lang/tests/*/*.imp` that has a sibling `.out`. Its header comment and the row in `/home/jordy/Documents/imp-lang/scripts/README.md` are updated. No other files were changed in this step. I ran `scripts/snapshot.sh` into an empty directory: it wrote 352 files, covering stdlib plus the 10 examples. I also ran the filter on a mock layout in the scratchpad. It keeps `tests/parse/x.imp` (has a `.out`) and drops `y.imp` (has a `.err`) and a top-level `tests/top.imp`, so mindepth 2 works. No live code, script or doc still refers to the deleted files; only old design docs mention them as history. The S2 log says "Deviations: none", which matches the diff.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/scripts/snapshot.sh:42: Git does not track empty directories, so `imp_lang/tests/` will not exist in a fresh checkout until S4 adds `tests/parse/`. In that case `find imp_lang/tests` prints "No such file or directory" to stderr. The script still works: it is inside a process substitution, so the stdlib and examples lines are already written and the exit status is ignored. It only matters between S2 and S4. Possible fix: `[[ -d imp_lang/tests ]] &&` before the find, or `2>/dev/null`. Leaving it is also fine.
2. [nit] The working tree also has formatting-only changes in seven unrelated files: ast/clone.rs, ast/node/closure.rs, pattern.rs, tensor.rs, ast/show.rs, ast/vars.rs and common/ty.rs. They are not part of S2. The S1 log already records them as coming from an editor `cargo fmt` run. I mention them only so the user does not mistake them for S2 changes.

### S3 2026-12-21

Verdict: pass

S3 does what Decisions 2–6 and 12 ask. I found no bugs, only the small items below.

Tests: `scripts/test.sh` passes (779 unit tests, basics ok, cells ok). `cargo test -p imp_lang --test golden` passes all 21 matcher tests and the build has no warnings. There are no pre-existing failures.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/scp-integration-tests.md:788: the S3 log entry was written under `## Check report`, between the S2 entry and the S1 check report. It belongs under `## Implementation log`. Because it is in the wrong section, `scripts/section.sh <f> "Implementation log"` does not show it. Move it after the `### S2` log entry. Its content is correct: version 0.22.0 is recorded and matches Cargo.lock, and it states no deviations. The one change it mentions, that the matcher's `Err` text already contains the numbered actual output, fits Decision 12.
2. [design] golden.rs:113 (`Seg::Use` → escaped literal) combined with unanchored `.out` lines: a capture use does not check where a name ends. I confirmed that `x = {{$A:_t[0-9]+}};\nuse {{$A}}` matches `x = _t1;\nuse _t12`. FileCheck behaves the same way, and the Design's fragments always put `,` or `)` after a use, so this is not a bug. Still, `doc/testing.md` (S8) should warn about it, or recommend `{{$A}}\b`-style delimiting.
3. [nit] golden.rs:107: the text of `{{re}}` is pasted in raw. That lets a user regex inject structure and still compile: `{{a)(b}}` and `{{(?P<A>x)}} {{$A:y}}` both compile and match. In the second case the user's group name collides with a capture, and fancy-regex accepts the duplicate. This is harmless for hand-written cases. A one-line note in S8's docs ("no named groups inside `{{re}}`") is enough.
4. [nit] golden.rs:87-89: the name and the regex are trimmed separately, so `{{$ A : x}}` is accepted as capture `A`. The plan only promises trimming of the whole text inside `{{ }}`. This is more lenient than specified, but harmless. Either document it or reject a space after `$`.
5. [test] The test plan lists "leading, trailing and in-between blank lines do not matter". Only `.err` tests this (`err_blank_lines_do_not_matter`). `.out` has the in-between case through the fragment tests, but nothing tests leading or trailing blank lines. Add one `match_out("\n\na\n\n", "a")` assertion.
6. [nit] golden.rs:168: each line's regex is rebuilt for every candidate start, so a fragment costs O(output lines × fragment lines) regex compiles. That is fine at SCP output sizes. If later-phase outputs grow, build the regex once for lines that have no earlier-line `{{$N}}`.
7. [nit] golden.rs:1-11: the `//!` header is the plan's draft word for word. It already promises the runner (validator failure, panics, `IMP_CASE`) and points to `doc/testing.md`, none of which exists until S4 and S8. This is expected with the step order. The S4 and S8 checks should confirm the header becomes true then.

Checked and fine: the static check covers unterminated `{{`, bad names, rebinding on the same line and across lines, use before bind, and regexes that do not compile, all with the expected-file line number. A same-line use becomes `\k<N>`. Each candidate start gets its own copy of the bindings. Fragments are never revisited. An empty `.out` is a case error. `.err` lines are anchored with `^(?:..)$` and blank lines are dropped on both sides. Only `Cargo.toml`, `Cargo.lock` and `golden.rs` belong to S3. The rustfmt-only edits under `imp_lang/src/ast` and `common` come from S1, which logged them.

### F1 2026-12-21

Verdict: pass
Tests: `scripts/test.sh` passes: 780 unit tests, basics ok, cells ok. `cargo test -p imp_lang --test golden` passes 22 of 22. No failures, so none are pre-existing.

F1 does what the plan asks. In `/home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs`:
- `parse_pattern` (lines 82-100) rejects whitespace right after `$` as a static error, reported as "whitespace after `$`". The expected-file line number is added by `parse_expected`.
- Whitespace around the whole `{{ }}` text, around the name before `:`, and around the regex after `:` is still allowed. `spaces_inside_braces_are_trimmed` still passes.
- `{{$ A}}` on line 3 and `{{$ A:x}}` on line 1 are both checked for the right message and line number. If the check were removed, `{{$ A}}` would fall through to "used before it is defined" and the assertion would fail, so the test does catch a regression.
- The new test `out_blank_lines_around_the_expected_file_do_not_matter` holds `match_out("\n\na\n\n", "a")`, exactly as the plan asks.
- No file outside the plan was changed for F1.

Findings:
1. [nit] Implementation log, entry F1: it says there is "one new unit test for `{{$ A}}`, one for blank lines", but the `$ A` checks were added to the existing `malformed_patterns_are_case_errors`. Only the blank-lines test is new (21 to 22 tests). The plan asked to "add a unit test", so asserting inside the existing test is fine, but the log should say it plainly. Suggested fix: reword the log line.
2. [test, minor] golden.rs:441: the blank-lines test cannot really fail at the moment. `parse_expected` skips blank lines before it opens a fragment, so leading blank lines never create an empty fragment. If a later change did create one, `match_out` would hit `frag[k - 1]` and index out of bounds. That would panic rather than fail cleanly, but the test would still go red, so this is acceptable. No change needed.

### S4 2026-12-21

Verdict: pass. Two small changes are suggested, and one gap must be closed before S5.

Tests: `scripts/test.sh` reports 794 unit tests passed, 0 failed; basics ok; cells ok. `cargo test -p imp_lang --test golden` passes 36 tests: 35 unit tests plus `golden`. With `IMP_CASE=scp/minus` the `golden` test passes. With `IMP_CASE=nomatch` it fails with "no golden case ran". No failures, so none are pre-existing.

Manual check (Done-when): I could not change the repo, so I made a copy under the scratchpad (/tmp/claude-1000/s/253118964732/scratchpad/repo) and broke cases there:
- a corrupted `minus.out` and `.err`
- a stray `.imp`
- a non-phase directory
- swapped `.out`/`.err` kinds

Every failure was reported in one run, the other cases still ran, and the report was readable under both `cargo test` and `scripts/test.sh` (it stays within the 80-line cap). Decisions 7–13 are implemented as planned. `//!` headers and `///` docs match the code. The implementation log lists no deviations, which is consistent with what I found.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/parse/minus.out: the Design says `minus` covers "`i32::MIN`/`i64::MIN` and `x - 1u32`". The file only has the Design's short example (`x - -1i32`, `-x`, `-2147483648i32`). S5 then deletes `negative_literals_are_constants` and `binary_minus_unsigned_is_subtraction`, and no step extends `minus`. Coverage will be lost for:
   - `-9223372036854775808i64`
   - unsigned subtraction (`x - 1u32` → `sub(x, 1u32)`)
   - the float literal case named in the case's own `//!` line
   - `-(1i32)` → `neg`

   Fix: add these lines to `minus.imp`/`.out` in S5, and list it in S5's plan.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs:802: `failures` mixes discovery errors ("bogus: not a phase name", "scp/stray: no .out or .err file") with case failures. That produces "4 of 2 golden cases failed". Fix: count the two separately, e.g. "2 of 2 cases failed, 2 discovery errors".
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs:622: `summarise` runs outside `catch_unwind`. If a diagnostic span is out of range or not on a char boundary (a compiler bug), slicing `&src[..]` panics and kills the whole `golden` run. That breaks the header's promise that "a panic ... fails that case only". It cannot happen at `SCP` today, but later phase directories could hit it. Fix: run the summary inside the same `catch_unwind`, or use `src.get(range)` and report a bad span as a case failure.
4. [nit] /home/jordy/Documents/imp-lang/scripts/test.sh:16: the new `sed` block repeats the `---- golden stdout ----` and `thread 'golden' panicked` lines that the earlier `grep` already prints. This is harmless. Optionally, exclude `golden` from the first grep.
5. [nit] Outside S4: the working tree still has the rustfmt-only edits to seven `ast/`/`common/` files, which the S1 log already notes. The user should decide whether to keep them separately from this feature.

### S5 2026-12-21

Verdict: changes needed
Tests: scripts/test.sh passes: 709 unit tests, basics ok, cells ok. `cargo test -p imp_lang --test golden` passes 37 tests, with 8 `.out` cases. No pre-existing failures.

Findings (most severe first):

1. [test] imp_lang/tests/parse/precedence.imp:1-10: the case leaves out the `%` level, which is the one unusual level.
   - The Design asks for "the operator table, one line per level". In imp_lang/src/parse/operator.rs:141-150 `Mod` has its own level (5), between `+`/`-` (4) and `*`/`/` (6).
   - Checked with run.sh: `a % b * c` gives `mod(a, mul(b, c))`, where C and Rust give `mul(mod(a, b), c)`.
   - That makes the case's `//!` line ("Operators bind by the usual precedence levels") wrong on exactly the point nobody would expect, and nothing pins the level down. If `%` were moved to share the `*` level, every test would still pass.
   - Fix: add `let e7 = a % b * c;` → `mod(a, mul(b, c))` and `let e8 = a * b % c;` → `mod(mul(a, b), c)`. Change the `//!` line so it says `%` binds looser than `*` and `/`.

2. [design] imp_lang/src/parse.rs: S5 dropped `projections` with no replacement. That loses a rule from the `parse.rs` "Edge cases" header: "`t.N` ... binding as tightly as selection".
   - The lost cases are `-t.0` → `neg(t.0)`, `a[i].0` → `sel(i, a).0` and `(x, y)[0]` → `sel(0, (x, y))`.
   - `examples/` only use `f(..).0` and `).1`, so no system test checks projection against negation or selection.
   - The Design classed `projections` as basic parsing. It is a precedence rule.
   - Fix: add those lines to `precedence`. This needs a short note in the design doc, since it extends the Design's list for that case.

3. [design] The cases from `operators_are_calls` dropped in S5 include syntax that appears nowhere in `examples/` or `stdlib/`. This is the same gap as Q19.
   - The syntax: typed binders inside a closure's tuple pattern (`|(usize t, _)|`) and a typed single `while` parameter (`|i32[2] s|`).
   - The `parse.rs` header documents both ("a tuple pattern `(a, usize b, _)`").
   - Fix: add a `while((0, v), |(t, v)| t < n, |(usize t, _)| (t + 1, v))` line to `fold_while_operator_arguments`, or record this in the Questions as an accepted loss.

4. [docs] Implementation log, S5: it says "Deviations: none", but the cases differ slightly from the Design's lists.
   - `fold_while_operator_arguments` adds `s5` (an explicit `while` closure) and uses `g`/`h` where the Design has `c`/`u`.
   - `minus` already lacks `-5i32`, the unsuffixed `-2.5` (f32) and `x - 1` (usize).
   - None of this is harmful. Recording it would let a reader see that the dropped tests were compared case by case.

5. [nit] imp_lang/tests/parse/fold_while_operator_arguments.imp:3: parameter `bool u` is unused, which is left over from the Design's `while(x, c, u)`. Remove it.

Everything else matches the step:
- All 17 listed tests and the now-unused helpers and imports are deleted from imp_lang/src/parse.rs. Nothing unplanned was removed.
- Each new `.imp` has a `//!` line.
- Fresh names are captured, never hard-coded.
- The single-line `let c = [x : {{__parse[0-9]+}} < []];` in `index_vector_expands` still shows that `[]` adds no `let`s.
- The rustfmt-only changes under imp_lang/src/ast/ and imp_lang/src/common/ty.rs date from S1 and are logged there.

### F3 2026-12-21

Verdict: pass
Tests: scripts/test.sh: 709 unit tests passed, 0 failed; basics ok; cells ok. `cargo test -p imp_lang --test golden`: 37 passed. No failures, pre-existing or new.

Findings: none blocking. Two nits:
1. [nit] /home/jordy/Documents/imp-lang/doc/design/scp-integration-tests.md (Implementation log, F3): the log lists two small deviations that have no Questions entry. First, `t` is bound by a `let` because a tuple parameter type does not parse. Second, the case writes `arr[i].0` where the Design has `a[i].0`. Neither changes semantics, so no question is needed. But if a tuple-typed parameter really does not parse, that is a parser gap and could go in TODO.md.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/parse/precedence.imp:1: the `//!` line says "the usual precedence levels". Naming the order (`||` < `&&` < comparisons < `+ -` < `* / %` < unary/selection/projection) would make the case a better executable spec.

Checked:
- /home/jordy/Documents/imp-lang/imp_lang/src/parse/operator.rs:148 now reads `Mul | Div | Mod => 5`, and the levels 1–5 are dense. Nothing else in src/ or doc/ describes the levels by number. The `parse.rs` header only points to `operator.rs`, so no header update was needed.
- No `.imp` in stdlib/ or examples/ mixes `%` with other operators without parentheses, so Q24's claim holds.
- precedence.out covers `a % b * c`, `a * b % c`, `a + b % c` and the three projection cases (`-t.0`, `arr[i].0`, `(a, b)[0]`). These lines would fail if `%` went back to its own level or if projection's binding changed.
- fold_while_operator_arguments covers a typed binder in a tuple pattern (`s7`) and a typed single parameter (`s8`). The unused `bool u` parameter is gone. The fresh names are captures, and each capture use is followed by a delimiter.
- I re-ran fold_while_operator_arguments.imp with `scripts/run.sh … SCP`, and its output matches the expected file.
- The Design's `precedence` entry now mentions `%` and projection. The S5 log entry now lists its actual deviations (`s5`, `g`/`h`, and the `minus` items dropped, with reasons).
- No files outside the step's list were changed.

### S6 2026-12-21

Verdict: changes needed (one small docs fix)
Tests: `cargo test -p imp_lang --test golden`: 37 passed, including `golden`. `scripts/test.sh`: 709 unit tests passed, basics ok, cells ok. No failures, so none are pre-existing.

S6 adds all 16 planned `.imp`/`.err` pairs. Each input matches its row in the Design table, sits in a minimal fundef, and has a `//!` line. Nothing in `parse.rs` was deleted, as the step requires. Each `.err` holds one diagnostic and is matched line by line against the whole summary, so the cases would fail if a message or span changed. The positions match the Design's rules: for example, `unexpected_end_of_input` is at `3:1 ``` after the final newline, and `tuple_result_needs_parentheses` is at `a`. Messages and span texts match the assertions in the old `syntax_errors`, `missing_let_*`, `result_before_comma_*`, `tuple_index_with_leading_zero_*` and `intrinsic_is_not_an_identifier` tests. Both deviations in the log are justified. I confirmed that `fn f((i32, i32) t)` fails at SCP, so `let t = (a, b);` is needed. Neither deviation needs a question.

Findings:
1. [docs] /home/jordy/Documents/imp-lang/imp_lang/tests/parse/rank_bound_is_written_gt.imp:1: the `//!` line says "A rank bound is written `d>=0`, not as a comparison in the axis pattern." That is the opposite of the rule this case pins down: the parser rejects `>=` and requires `d>k`. These lines are meant to be the executable spec, so a reader would learn the wrong syntax. Suggested fix: "//! A rank bound is written `d>k` (at least k+1 axes); `d>=0` is an error."
2. [nit] tuple_index_is_an_integer.err, axis_pattern_expected.err, unknown_base_type.err and keyword_is_not_a_name.err contain Rust `Debug` token names in the messages (`Identifier("x")`, `Gt`, `Identifier("boolean")`, `Intrinsic`). The log records this as matching what the parser prints, which is correct. But Plan Decision 14 says a misleading message should be reported instead of copied, and these golden files now make the Debug spelling part of the contract. Suggest a TODO.md entry ("SCP diagnostics print token Debug names"), or matching the token with `found {{.+}}` until the messages are improved.

Files reviewed: /home/jordy/Documents/imp-lang/imp_lang/tests/parse/{rank_bound_is_written_gt, unknown_primitive, index_vector_holds_index_variables, index_variable_appears_once, unexpected_end_of_input, tuple_type_has_two_elements, tuple_index_is_an_integer, tuple_index_has_no_leading_zeros, axis_pattern_expected, unknown_base_type, tuple_pattern_needs_parentheses, type_comes_before_name, tuple_pattern_has_two_elements, keyword_is_not_a_name, assignment_starts_with_let, tuple_result_needs_parentheses}.{imp,err}

### S7 2026-12-21

Verdict: pass
Tests: `scripts/test.sh` reports 632 unit tests passed, 0 failed, and basics and cells ok. `cargo test -p imp_lang --test golden` passes all 37 tests, including `golden`. There are no warnings. Nothing failed, so there are no pre-existing failures to note.

S7 meets its "Done when" criteria. The Design's table rows 18–34 each have an `.imp`/`.err` pair under /home/jordy/Documents/imp-lang/imp_lang/tests/parse/, and the directory now holds 8 `.out` and 34 `.err` cases. Every input matches its table entry and starts with a `//!` line. The whole `mod tests` is gone from /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs, which has no test code left. `test_util::errors` is still used by lower.rs, validate_overloads.rs and validate_intrinsics.rs. Each spot-checked expected file agrees with the parser code: `IntegerOverflow` comes from the lexer and `signed_const` from the parser, so `integer_literal_overflows` and `signed_literal_out_of_range` cover different code paths, which justifies keeping both cases. The implementation log has no deviations that would need an answered question.

Findings (most severe first):
1. [test] imp_lang/tests/parse/signed_literal_out_of_range.err: the deleted `signed_literal_out_of_range_is_a_diagnostic` also covered `-2147483649i32` and `9223372036854775808i64`. Now nothing exercises the `negative` branch of `signed_const` (parser.rs ~760) on overflow. The `parse.rs` header promises "does not fit its type, after its sign", and minus.out pins only the side that fits (`-2147483648i32`). Off-by-one bugs in sign handling would go unnoticed. Suggested fix: add `-2147483649i32` as the rule's second case, either as a separate `.err` file or by switching `signed_literal_out_of_range` to the negative form, since the positive form is the less surprising one. The Design trimmed this deliberately, so this is a judgement call for the user.
2. [test] imp_lang/tests/parse/unsigned_literal_cannot_be_negated.imp: the old test also showed that an unsuffixed `-1` is an error, because the literal is `usize`. That is the most surprising instance of the rule for users, and it is now untested. Consider using `-1` instead of `-1u32`, or adding it as a second case.
3. [nit] imp_lang/tests/parse/hole_syntax_was_removed.err and closure_only_in_fold_or_while.err: the diagnostics point at `(` and at the first `|` only, not at the whole `g(x, _, _)` or `|a, b| a`. That is existing compiler behaviour, and these cases now pin it in place. It is not misleading enough to stop the step under Decision 14, but it may be worth a TODO.md entry about diagnostic spans.
4. [nit] The S7 cases all use `fn f(i32 a, i32 b) -> i32` even when they never use `b` (or `a`). The Design asks for "a minimal fundef". The extra parameters are harmless but add noise. Also, the `//!` line of while_takes_three_arguments.imp writes `while` without backticks, unlike its siblings.
5. [nit, not S7] The working tree also contains rustfmt-only changes to ast/clone.rs, closure.rs, pattern.rs, tensor.rs, show.rs, vars.rs and common/ty.rs. No step lists these files. They look like the format hook's output, but the user should know they are in the diff.

### F4 2026-12-21

Verdict: changes needed (one small fix)
Tests: scripts/test.sh passes (632 unit tests, basics ok, cells ok). `cargo test -p imp_lang --test golden` passes 37 tests. There are 8 `.out` and 35 `.err` cases, and every stem has exactly one `.imp` and one expected file. No pre-existing failures.

Findings (most severe first):
1. [test] imp_lang/tests/parse/braces_are_not_expressions.imp:2: still `fn f(i32 a, i32 b) -> i32`, but the body `{ 1 | i < [3] }` uses neither parameter. This is an S7 case (row 19 of the table), so F4's "drop parameters a case does not use" applies to it, and the log's claim that every S7 case was trimmed is wrong here. Fix: change it to `fn f() -> i32 {`. I checked that version with `scripts/run.sh` and it gives the same diagnostic at 2:5 `{`, so the `.err` only needs its position changed if the line numbers shift (they don't: the fn line stays line 2).
2. [nit] imp_lang/tests/parse/unsigned_literal_cannot_be_negated.imp:1: the case now uses unsuffixed `-1`, but the `//!` line still reads only "An unsigned literal cannot be negated." It does not say that an unsuffixed literal is a `usize`, and that is the point of the F4 change. The case could be misread as being about suffixed literals. Suggested wording: "An unsigned literal cannot be negated; an unsuffixed integer is a `usize`, so `-1` is an error."

Everything else in F4 is met:
- `negative_signed_literal_out_of_range` uses `-2147483649i32` and goes through the `negative` branch of `signed_const` (parser.rs:773). Its span and message cover the `-`.
- `while` is in backticks in `while_takes_three_arguments.imp`.
- The other S7 cases keep only the parameters they use.
- No files outside `imp_lang/tests/parse/` were touched for this step.
- The "Deviations: none" entry in the log is consistent with the plan, apart from finding 1.

### F5 2026-12-21

Verdict: pass
Tests: scripts/test.sh: 632 unit tests passed, basics ok, cells ok. `cargo test -p imp_lang --test golden`: 37 passed, golden ok. No failures, pre-existing or new.
Findings (most severe first):
1. [nit] doc/design/scp-integration-tests.md (Plan, F5): the plan says the diagnostic position "stays 2:5", but it is 3:5 because the `//!` line is line 1. The `.err` file already says 3:5 and matches `scripts/run.sh ... SCP`, so only the plan text is wrong. No code change is needed. Fix the wording only if the plan is meant to stay accurate.

What I checked:
- Only the two planned files changed in F5 (by mtime): imp_lang/tests/parse/braces_are_not_expressions.imp and imp_lang/tests/parse/unsigned_literal_cannot_be_negated.imp.
- braces_are_not_expressions.imp is now `fn f() -> i32`. Its `.err` (`expected an expression, found LBrace` / `at 3:5 `{``) matches the rendered diagnostic.
- The `//!` line of unsigned_literal_cannot_be_negated.imp now says that an unsuffixed integer is a `usize`. Its `.err` (`at 3:5 `-1``) matches the rendered diagnostic.
- There are 8 `.out` and 35 `.err` cases, as the Done-when requires.
- The Implementation log entry for F5 records no deviations, which is consistent with the diff.

### S8 2026-12-21

Verdict: pass
Tests: scripts/test.sh: 632 unit tests passed, 0 failed; basics ok, cells ok. No failures, pre-existing or new.

S8 changes only the four planned files. I checked doc/testing.md against imp_lang/tests/golden.rs and it matches the code on these points:
- the pattern syntax, including trimming inside `{{ }}` and rejecting whitespace after `$`;
- the static case errors;
- `.out` fragment and substring matching, and `.err` anchored matching with the line counts;
- what discovery treats as an error, the `IMP_CASE` filter, and the rule that a run with no cases fails.

Both traps from the S3 check are documented (capture-use word boundary, named groups in `{{re}}`). cucumber appears only as rejected, and no doc puts the bare word `scp` before whitespace. In conventions.md, the Tests section points to testing.md and keeps `test_util::run_to` for unit tests. The glossary adds the three terms, marked *(proposed)*. TODO.md item 1 is marked started for `SCP`, and the cucumber entry is resolved. The implementation log says "Deviations: none", which is consistent with what I found.

Findings (all minor):
1. [docs] /home/jordy/Documents/imp-lang/doc/testing.md:46-50 (diagnostic summary): two rules from the Design that the code implements are missing. An empty span prints as ` `` ` at its position. A span at end of input sits just past the last character, which is `L+1:1` after a final newline. Someone writing an `.err` by hand for an "unexpected end of input" case needs both (e.g. tests/parse/unexpected_end_of_input.err). Fix: add one sentence for each.
2. [docs] /home/jordy/Documents/imp-lang/doc/testing.md:21-23: it says each directory is named after a phase, but not that a directory in `imp_lang/tests/` whose name is not a phase is a discovery error. That rule is how the Design guarantees "a typo is never silently skipped". It also doesn't say that plain files there other than `golden.rs` are ignored by the walker, while Cargo builds any `*.rs` among them as its own test target. Fix: one sentence on each.
3. [nit] /home/jordy/Documents/imp-lang/doc/glossary.md: the definition of **Expected file** says "It holds patterns, not the full output." For `.err` that is misleading, because the patterns must cover the whole diagnostic summary line for line. Suggest: "It holds patterns: fragments of the `show` text (`.out`) or the whole diagnostic summary (`.err`)."
4. [nit] /home/jordy/Documents/imp-lang/doc/testing.md:88: the example fresh name `_t12` never occurs in the only phase that exists so far, where fresh names look like `__parse3`. Suggest citing `__parse3`, or both.

### F6 2026-12-21

Verdict: pass
Tests: scripts/test.sh: 632 unit tests passed, 0 failed; basics ok, cells ok. No failures, pre-existing or new.

F6 touches only the two planned files. I checked all four S8 findings against the code and found each one fixed.
- Empty span and end-of-input position: they match `summary` and its unit tests in /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs:720,725. They also match /home/jordy/Documents/imp-lang/imp_lang/tests/parse/unexpected_end_of_input.err (`at 3:1 ```).
- Non-phase directory and stray `*.rs` files: they match the walker in golden.rs:650-664. The walker keeps only directories, reports a name that is not a phase as "not a phase name", and ignores plain files.
- The glossary entry for **Expected file** now uses the wording the S8 check suggested.
- `__parse3` is cited in "Writing an expected file".
The implementation log says "Deviations: none", which is consistent with the diff.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/doc/testing.md:75-76: the capture trap still uses `_t1`/`_t12`, and `SCP` never produces names of that form. `__parse1`/`__parse12` would fit better beside the `__parse3` that F6 added. This is optional, since the plan allowed citing `__parse3` "instead of, or alongside".
2. [nit] /home/jordy/Documents/imp-lang/doc/testing.md:91: this line was edited without re-wrapping and is now 117 characters long, while the rest of the file wraps at about 95. Re-wrap the paragraph.

### Feature 2026-12-21

Verdict: pass. A few small follow-ups are listed below; none needs a design change.

Tests: `scripts/test.sh` gives 632 unit tests passed, 0 failed, and basics and cells ok. `cargo test -p imp_lang --test golden` passes 37 of 37 (the `golden` test plus the matcher and runner unit tests). `IMP_CASE=scp/minus` runs only the `golden` test and passes. `IMP_CASE=nomatch` fails with "no golden case ran". The cases are 8 `.out` and 35 `.err`. There were no pre-existing failures.

Overall, the steps add up to the Design:
- The matcher follows Decisions 3–6: `{{re}}`, `{{$N:re}}` and `{{$N}}`, static case errors, fragments matched in order without revisiting, and anchored `.err` lines.
- The runner follows Decisions 7–13: `catch_unwind` around both compile and summary, discovery errors counted apart from failed cases, and the filter.
- The `%` precedence change (Q24) is right and is pinned in `precedence.out`.
- `parse.rs` has no tests left, and the moved unit tests are in `scp/parser.rs` and `scp/lexer.rs`.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/scripts/test.sh:8: `cargo test -q -p imp_lang -p imp_core` runs without `--no-fail-fast`, so a failing lib unit test stops cargo before the `golden` binary runs. The golden report then never appears, which is likely to happen in this deliberately unstable project. The `sed` block added in S4 also prints `---- golden stdout ----` a second time, since the `grep` above it already prints it. Fix: add `--no-fail-fast` and drop `---- ` from the grep, or skip the golden block in it.
2. [docs] /home/jordy/Documents/imp-lang/doc/design/scp-integration-tests.md (Implementation log): the log template says deviations "must be approved before check", and several deviations have no answered question:
   - S1: an editor `cargo fmt` reformatted 7 unrelated files, which were left in place. These are whitespace or import-order edits only, in `ast/clone.rs`, `ast/node/closure.rs`, `ast/node/pattern.rs`, `ast/node/tensor.rs`, `ast/show.rs`, `ast/vars.rs` and `common/ty.rs`.
   - S5: three `minus` spellings were dropped.
   - F3/S6: tuple-typed parameters do not parse, so the cases use `let t = (a, b)` instead.

   Fix: record a Q (or a user approval) for these, or have the user revert the 7 unrelated formatting diffs. That "a tuple parameter type does not parse" is a language gap is also not in TODO.md. I confirmed it with `fn f((i32, i32) t)`, which errors at 1:6.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs:816-828: the file is not rustfmt-clean (`rustfmt --check` wants the `all.iter()...join` chain split across lines), and that join expression is written twice. Fix: build the joined report once, before both `panic!`s. Also, /home/jordy/Documents/imp-lang/imp_lang/src/parse/lexer.rs:335 has no blank line before `#[parameterized]`.
4. [design] The `.err` files pin token `Debug` names, for example `found Gt`, `expected Colon, found RSquare`, `found Identifier("boolean")` and `found LBrace`. This is already in TODO.md (around line 221). When that item is fixed, about 8 `.err` files will churn. Suggest adding a note to that TODO entry pointing at `imp_lang/tests/parse/*.err`, so the fixer knows to update them.
5. [test] A few rules the old `operators_are_calls` test covered are no longer covered anywhere:
   - a nested fold inside a fold closure (`fold(0i32, |x, y| fold(x, |u, v| u + v, y), z)`), which checks that fresh-name scoping and closure parsing nest;
   - `fold(0, +, [a : iv < n])`, an operator argument followed by a comprehension.

   Fix: add both lines to `fold_while_operator_arguments` if nesting is considered part of the `SCP` contract.
6. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs:178-183: a capture inside an optional group (`{{$A:x}}?`) that does not participate is never bound. A later `{{$A}}` then fails at match time as "used before it is defined", not with the static error the docs promise. This is rare; one sentence in `doc/testing.md` would be enough.

Docs (`doc/testing.md`, `doc/glossary.md`, `doc/conventions.md`, `TODO.md`) and the `//!` header of `golden.rs` match the code. `scripts/snapshot.sh` and `scripts/README.md` were updated as planned.

### Feature 2026-12-21 (second check)

Verdict: pass. No bugs, but some docs need fixing and a few deviations still need your approval.

Tests: `scripts/test.sh` passes: 632 unit tests, basics ok, cells ok. `cargo test -p imp_lang --test golden` passes 37 of 37. `IMP_CASE=scp/minus` runs one case. `IMP_CASE=nomatch` fails with "no golden case ran". There are 8 `.out` and 35 `.err` cases. No failures, so none are pre-existing.

The steps match the Design and the Plan's Decisions 3–13:
- The matcher handles `{{re}}`, `{{$N:re}}` and `{{$N}}`, catches errors in an expected file before matching, matches fragments in order without going back, and anchors each `.err` line.
- The runner wraps both the compile and the summary in `catch_unwind`, counts discovery errors apart from failed cases, and applies the filter.
- Q24 (`%` binds like `*` and `/`) is implemented at `operator.rs:148` and pinned in `precedence.out`.
- `parse.rs` has no tests left.
- The F7 fixes are in: `--no-fail-fast`, the report is built once, the nested-fold and comprehension lines are added, and the two TODO entries exist.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/testing.md, Matching section: the F7 sentence about "a capture inside an optional group (`{{$A:x}}?`)" describes something that cannot happen. Everything outside `{{ }}` is literal, so that `?` compiles to `\?` and is not a quantifier. A `{{$N:re}}` group sits at the top level of the line, so it always takes part when the line matches. Only a named group written inside `{{re}}` could fail to take part, and the "Two traps" list already forbids that. Readers will take `?` for regex syntax. Fix: delete the sentence, or reword it to say that `?` after `}}` is literal. (This came from my own previous feature check, finding 6, which was wrong.)
2. [nit] /home/jordy/Documents/imp-lang/scripts/test.sh:15: the filter `^(...|thread 'golden' panicked)` never matches. Current Rust prints `thread 'golden' (329887) panicked at ...`, so the panic line still appears twice. I reproduced this with `IMP_CASE=nomatch` and the script's own pipeline. It is harmless: the `error:` lines from cargo always survive the filter, so `pipefail` does not trip. Fix: `thread 'golden' .*panicked`.
3. [docs] /home/jordy/Documents/imp-lang/doc/design/scp-integration-tests.md, Plan preamble: it still says "No phase's `//!` header changes: `SCP` behaves exactly as before". Q24/F3 changed how `SCP` parses `%`. That is a user-visible language change, so the Plan should say so in one line.
4. [docs] Same doc, Implementation log: three deviations still have no answered Q and no recorded user approval. The F7 plan says they wait for it.
   - S1: rustfmt-only edits in 7 unrelated files: `imp_lang/src/ast/clone.rs`, `ast/node/closure.rs`, `ast/node/pattern.rs`, `ast/node/tensor.rs`, `ast/show.rs`, `ast/vars.rs` and `common/ty.rs`.
   - S5: three `minus` spellings dropped.
   - F3/S6: `let t = (a, b)` used in place of a tuple parameter.

   You need to approve or revert these before the feature is closed.
5. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/parse/fold_while_operator_arguments.out: `{{$A:__parse[0-9]+}}, {{$B:__parse[0-9]+}}` would also accept two equal fresh names (`|__parse1, __parse1|`), which would be a fresh-name bug. Patterns cannot express "different from", so this is acceptable. Mention it in testing.md only if you think it matters.

Everything else matches its doc: the `//!` header of `golden.rs`, the snapshot script and README row, the glossary entries and the conventions pointer.
