# integration-tests

**Stage:** implement
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

**Compiler-internal / tooling feature.** The "language" being designed is the test format
and the policy for which test goes where, not IMP.

The pilot (doc/design/scp-integration-tests.md) set up golden cases in
`imp_lang/tests/<phase>/` and migrated `PARSE` as the pilot. This feature plans the same for
the remaining phases: classify every snippet-driven test in `imp_lang/src`, move the ones that
check a phase's observable contract or its diagnostics into golden cases, keep internal-logic
tests as unit tests, and drop the ones the system tests already cover. It also settles what
the pilot deferred: per-case configuration flags (pilot Q10) and how run-time behaviour (the
JIT tests of `CGL`) is tested.

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] How are the ~110 JIT tests in `cg/llvm/*.rs` (run the generated code, check
  results or aborts) handled? (asked in: design) → Keep them as unit tests. Claude had
  recommended a golden run kind (zero-argument `main`, `.run`/`.abort` expected files). Only
  the IR-text tests among them move to `cgl/` `.out` cases.
- Q2 [answered] How does a case set non-default flags (`checks`, `debug_print`; pilot Q10)?
  (asked in: design) → A directive comment in the `.imp` file.
- Q3 [answered] Scope? (asked in: design) → All phases in this one doc, with a shared policy
  and a section per phase. Refine splits it into steps per phase.
- Q4 [answered] Does TODO item 4 (`basics`/`cells` smoke examples) belong here? (asked in:
  design) → No, separately.
- Q5 [answered] Directive syntax? (asked in: design) → Keyed: `//@ flags: checks, debug_print`,
  which leaves room for other directives later.
- Q6 [answered] Per-test classification in design or refine? (asked in: design) → Refine,
  per phase step. Design holds the policy and the per-phase table.
- Q7 [answered] Trim as in the pilot? (asked in: design) → Yes: policy rules 3–4 and one
  case per rule.
- Q8 [answered] JIT tests that also assert on IR text (e.g. `clones_only_where_needed`)?
  (asked in: design) → Split them: the IR assertion becomes a `cgl` `.out` case, the run part
  stays a unit test.
- Q9 [answered] Is a flag that cannot affect the case's phase (`checks` in `ti/`) allowed?
  (asked in: design review F5) → Allowed. The runner stays phase-generic.
- Q10 [answered] Do `basics`/`cells` count as coverage under rule 4? (asked in: design
  review F6) → No, since TODO item 4 removes them. Refine names the covering file for each
  dropped test.
- Q11 [answered] Directive parsing and placement? (asked in: design review F3, F4) → Strict
  header block: see Directives.
- Q12 [answered] What if the `llvm_*` tests' text is not reachable at `cgrs`? (asked in:
  design review F7) → They stay unit tests (rule 1). Refine found the text is reachable:
  `-b cgrs` prints the same Rust as `codegen_ffi(&typed(src), ..)`, so they move to `cgrs/`.
- Q13 [answered] `.out` can only assert presence, but ~100 assertions in the tests to migrate
  assert absence (`!out.contains(..)`: DCR 21, CF 17, TI 19, CGL ~20, CGRS 9, LOWER 8, DR 5,
  TP 4), e.g. "no `@imp_rt_debug_print` call without the flag". How are they expressed?
  (asked in: refine) → Golden files with negative lines. cucumber was reconsidered and kept
  rejected: absence is one more assertion form either way. Claude proposed: a `.out` line
  starting `{{!}}` matches no output line anywhere; it may use captures bound by positive
  lines and binds none; it is checked after all positive fragments (FileCheck's `CHECK-NOT`
  without position, since an IR case holds one UDF).
- Q14 [answered] Exact syntax and semantics of negative lines: the `{{!}}` marker, whether a
  negative line may sit inside a fragment or must stand alone, whether a `.out` with only
  negative lines is valid, and how a failure is reported. (asked in: refine) → `{{!}}` only at
  the start of a line; negative lines only in one final block after every positive fragment;
  a `.out` with only negative lines is valid (Claude recommended requiring one positive
  fragment as an anchor against vacuous passes; the user chose to allow it). Failure report
  as in Negative lines.
- Q15 [answered] The `should_panic` tests in `cg/llvm/fundef.rs` (`*_panics`, internal
  invariant checks) stay unit tests under rule 1, as the runner treats a panic as a case
  failure. Confirm in the Policy. (asked in: refine) → Yes, as policy rule 5.
- Q16 [answered] `SO`'s `show` text does not print the family order (checked with `run.sh`), so
  `sort_overloads.rs::families_are_sorted_most_precise_first` inspects internal state. Keep
  it as a unit test (rule 1, no `so/` directory), or extend the flat-form printer with a
  family line? (asked in: refine) Claude recommends keeping it: a printer change is out of
  scope, and `cgrs/multi_udf_family` already shows the plan order. → Stays a unit test.
- Q17 [answered] Rule 4 names only `examples/` and `stdlib/` as coverage. May a golden `.out` case
  at a later phase count too (it compiles the construct through every earlier phase), and may
  an accepted variant sit as an extra fundef in an `.err` case of the same rule (the `.err`
  lists every diagnostic, so the extra fundef provably passes)? (asked in: refine) Claude
  recommends yes to both. Without them, about 20 accept-only rows need their own `.out` with
  a fragment that has nothing to show. → Yes to both (policy rule 4).
- Q18 [answered] Two TI tests pin known gaps (Q92, TODO.md): `return_type_pattern_variables_are_not_compared`
  and `return_type_check_drops_its_minimum_rank`. Move them to `ti/` as `.out` cases whose
  `//!` line names the gap, or keep them as unit tests? (asked in: refine) Claude recommends
  moving them: they check that a program passes `TI`, which is a golden case's job, and the
  `//!` line keeps the gap visible. → They stay unit tests.
- Q19 [answered] Two JIT helpers check IR only to guard the premise of the run: `has_dry_run`
  (tensor.rs, in 3 JIT tests) and `assert_g_calls_the_wrapper_of_f` (dispatch.rs, in 2). Are
  these IR halves to split (Q8), or do they stay in their JIT test? (asked in: refine) Claude
  recommends that they stay: without them a JIT test can pass without exercising the path it
  is named for. Only `lazy_allocation_only_when_not_closed` (pure IR) and the `ivs` check of
  `empty_iv_returned_from_a_function` move. → They stay.

## Design

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

### Inventory (2026-12-21)

477 `#[test]`s in `imp_lang/src` (rstest cases counted once). Grouped by what they need:

| Group | Files | Tests | Draft proposal |
|---|---|---|---|
| Internal logic, no source text | `ast/*`, `common/*`, `tc/rules.rs`, `cg/names.rs`, `cg/llvm_op.rs`, `driver.rs`, `diag.rs`, `phase.rs` | ~200 | stay unit tests |
| Source in, internal state out | `cg/dispatch_plan.rs` (plan structure), `lower.rs::families_group_by_name_and_base_types`, `parse/parser.rs` spans | ~20 | stay unit tests (pilot Q3) |
| Source in, `show` text or diagnostics out | `tp.rs` (CTP, ATP), `lower.rs`, `tc/type_infer.rs`, `tc/validate_overloads.rs`, `tc/sort_overloads.rs`, `tc/resolve_dispatch.rs`, `tp/analyse_tp.rs`, `opt/constant_fold.rs`, `opt/dead_code_removal.rs`, `cg/validate_intrinsics.rs`, `cg/codegen_ffi.rs`, the IR-text tests in `cg/llvm/*.rs` | ~140 | golden `.out` / `.err`, trimmed |
| Source in, run-time behaviour out (JIT) | `cg/llvm/{fundef,tensor,dispatch,fold,clone,while_}.rs` | ~110 | stay unit tests (Q1) |
| Crate / CLI level | `lib.rs`, `main.rs`, `build.rs` | 5 | stay |

### Policy

The pilot's three levels (doc/testing.md) apply unchanged. For each test that takes IMP
source:

1. It inspects internal state the `show` text does not print (a `DispatchPlan`, a family
   table, a hand-built type): **stays** a unit test.
2. It runs the generated code (JIT): **stays** a unit test (Q1).
3. It checks `show` text or diagnostics at a phase: **becomes a golden case** in
   `imp_lang/tests/<phase>/`, where `<phase>` is the phase whose contract it checks, unless
   rule 4 applies.
4. It only shows that a valid program gets through, and `examples/` or `stdlib/` already
   contains that construct: **dropped**. `examples/basics` and `examples/cells` do not
   count (Q10), and refine names the covering file for each dropped test. A golden `.out`
   case at a later phase also counts, as it compiles the construct through every earlier
   phase. An accepted variant of a rejection rule may instead be an extra fundef in that
   rule's `.err` case: the `.err` lists every diagnostic, so the extra fundef provably
   passes (Q17).
5. It expects a panic (`#[should_panic]`, such as the internal invariant checks in
   `cg/llvm/fundef.rs`): **stays** a unit test, as the runner counts a panic as a case
   failure (Q15).

A test that does both (runs the code *and* asserts on IR text) is split: the IR assertion
becomes a `cgl` case, the run stays a unit test (Q8). The exact case list per phase, with
names and what is dropped, is written in refine, in each phase's step (Q6).

Diagnostic tests are trimmed to one case per rule, as in the pilot. Several near-identical
inputs of an rstest become one case unless they show different rules.

### Changes to the golden format

**Directives** (Q2, Q5). A line `//@ <key>: <value>` configures the case. The only key for
now is `flags`, a comma-separated list of `checks` and `debug_print`; both are off unless
listed, and `validate` stays always on (Q11):

- Directives sit in the **header block**: the run of lines from line 1 that start with `//`
  at column 1, in any order with the `//!` lines. A leading blank line, an indented line, or
  any other line ends the block (or leaves it empty).
- Any line whose text, after leading whitespace, starts with `//@` is a directive candidate,
  never a plain comment. A directive starts exactly `//@ <key>:` at column 1 (lowercase key,
  one space after `//@`). Spaces around the commas and the items are allowed.
- Each of these is a case error: a malformed candidate (`//@flags:`, indented, no `:`), an
  unknown key, an unknown flag, a key given twice, an empty list, a flag listed twice, and a
  candidate outside the header block.
- A flag that has no effect at the case's phase (`checks` in `ti/`) is allowed (Q9).

Example:

```imp
//! A `debug_print` is a root: DCR keeps it and the `Let`s it uses.
//@ flags: debug_print
fn f(i32 x) -> i32 {
    let y = x + 1;
    debug_print(y);
    x
}
```

`scripts/run.sh` reads the `flags` directive of the file it compiles and passes
`--checks`/`--debug-print`, so the text it prints is the text the runner matches. When it
applies any, it prints one line to stderr, e.g. `run.sh: directive flags: debug_print`, so a
hand run shows that it differs from a plain compiler run; stdout stays the text the runner
matches.
`scripts/snapshot.sh` ignores directives: it already runs every program with and without
`--debug-print`, and a snapshot compares two compiler versions, not a case's expectation.

**Several diagnostics per `.err`.** `PARSE` stops at the first error, so its cases hold one.
Later phases report several (one per underived parameter, one per failing call), and some
rules are about the *count* ("reported once, not again at the return type"). An `.err` lists
every diagnostic, as the pilot already specifies; the rule is "one rule per case", not "one
diagnostic per case".

**Negative lines** (Q13, Q14). About 100 assertions in the tests to migrate check that text
is *absent* (no `@imp_rt_debug_print` call without the flag, no folded `Let` left behind).
An `.out` file expresses them with negative lines:

- A line that starts with the exact text `{{!}}` (after whitespace normalisation) is a
  **negative line**. The rest of the line, trimmed like any other line, is an ordinary
  pattern; an empty rest (a bare `{{!}}`) is a case error. `{{!}}` anywhere else in a line,
  and `{{ ! }}` (or any other spacing) anywhere, is a pattern error. (Today `{{!}}` is a
  regex for a literal `!`; a plain `!` still matches that.)
- A negative line passes when its pattern matches no output line anywhere (substring, as for
  positive lines). It has no position: it is FileCheck's `CHECK-NOT` over the whole output.
- Negative lines form one final block: every line after the first negative line, other than
  blank lines, must be negative. A positive line after a negative line is a case error.
  Blank lines between negative lines are allowed and carry no meaning. The first negative
  line ends the last fragment, so no blank line is needed before it. Fragments are thus
  maximal runs of non-blank *positive* lines.
- A negative line may use captures (`{{$N}}`) bound by positive lines, and binds none:
  `{{$N:re}}` in a negative line is a case error. A name that is never bound because its
  optional group took no part fails the case at match time, as on a positive line.
- Negatives are checked after all positive fragments have matched. If a positive fragment
  fails, only that failure is reported.
- A `.out` with only negative lines is valid (Q14). A file with no patterns at all is still
  an error. Such a case can pass vacuously if the code it is about disappears, so its `//!`
  line should say what must be absent *from what*, and a positive anchor is good practice.
- `.err` files have no negative lines: they already list every diagnostic. A `{{!}}` line in
  an `.err` is a case error.
- Failure report: the expected-file line number (1-based) and the negative line, the first output line
  number and text that it matched, then the full output as for other mismatches. Every
  failing negative line of a case is reported, not only the first.

Example (`cgl`, without the flag):

```
define {{.*}}@f(
  ret i32
{{!}} call void @imp_rt_debug_print(
```

**New phase directories.** One per phase that gets cases: `ctp`, `atp`, `lower`, `vi`, `vo`,
`ti`, `dr`, `cf`, `dcr`, `cgl`, `cgrs`. A phase without cases has no directory.

### Per phase (draft)

| Directory | Source tests | Proposal |
|---|---|---|
| `ctp` | `tp.rs` `ctp_*` | `.err` per rejection rule; the `accepts` rstests dropped where `stdlib/` shows the pattern, else one `.out` |
| `atp` | `tp.rs` `atp_*` | `.out` on the `// prelude` block that `ATP` adds to the start of each body in the `show` text; `analyse_tp.rs::minus_reads_measures_as_numbers` stays (no source reaches it) |
| `lower` | `lower.rs` | scoping, closures, wildcards, annotations, tuples: `.out`; duplicates, unbound names, `_` misuse: `.err`; `debug_print_kept_or_dropped_by_the_flag` becomes two cases (with and without `//@ flags: debug_print`). Stay: `unknown_rank_name_becomes_unnamed`, `families_group_by_name_and_base_types` |
| `vi` | `cg/validate_intrinsics.rs` | `.err` (good declarations dropped: `stdlib/` uses them) |
| `vo` | `tc/validate_overloads.rs` | two `.err`; `different_shapes_are_accepted` dropped |
| `so` | `tc/sort_overloads.rs` | none: the `show` text does not print the family order, so both tests stay unit tests (Q16) |
| `ti` | `tc/type_infer.rs` | mostly `.err`; typing results (`while_has_the_state_type`, fold placeholders, joins) as `.out` |
| `dr` | `tc/resolve_dispatch.rs` | one `.out` |
| `cf` | `opt/constant_fold.rs` | `.out` each: folding, wrapping, no fold by zero, projections |
| `dcr` | `opt/dead_code_removal.rs` | `.out` each |
| `cgl` | the 9 IR-text tests in `cg/llvm/fundef.rs` (its other 8 IR tests are `*_panics`, rule 5), plus the IR halves of split JIT tests in `cg/llvm/*.rs` (Q8) | `.out` with patterns on the IR |
| `cgrs` | `cg/codegen_ffi.rs` tests using `run_to(.., CGRS)` | `.out`, including the `llvm_*` tests, which call `codegen_ffi` on `typed(src)` (source run to `TI`), and refine found the same text is reachable at `cgrs` (`-b cgrs`), so they move (Q12). `cgrs` cases take directives like any other |

Not in scope: the JIT tests (Q1), the internal-logic unit tests, and `basics`/`cells` (Q4).

Also part of this feature: doc/testing.md documents directives, negative lines and the
multi-diagnostic `.err`, changes "Matching" so fragments are runs of positive lines, fixes the
stale "`__parse3`, the form `SCP` produces" (now `PARSE`), and adds a note on IR cases: LLVM IR text changes with LLVM versions and the module
name, so `cgl` fragments capture value names with `{{$N:..}}` and keep only the instructions
that show the rule; TODO.md item 1 is updated to say which phases have golden cases.

### Alternatives considered

- **Golden run kind** (a zero-argument `main` per case, `.run` for the printed result, `.abort`
  for the abort message, run in a child process): rejected (Q1). The JIT tests stay unit
  tests. Claude's concern for the record: constant inputs in a `main` could be folded by `CF`
  before codegen, so such cases would have needed to hide values behind calls.
- **Flags by directory suffix** (`tests/cgl+checks/`): rejected (Q2). It multiplies
  directories and moves the flag away from the rule it belongs to.
- **Bare-flag directive** (`//@ checks`): rejected for the keyed form (Q5), which can grow.
- **cucumber for absence assertions**: reconsidered at Q13 and kept rejected; absence is one
  more assertion form in either format.
- **Positional negatives** (FileCheck's `CHECK-NOT` between two fragments): rejected (Q14).
  An IR case holds one UDF, so "absent anywhere" is what the tests assert, and position
  would make negatives look tied to the fragment next to them.
- **One feature per phase**: rejected (Q3). The policy is shared; refine still steps per
  phase.

## Plan

<!-- Stage: refine. Compiler-level: AST node and invariant changes, new or changed phases (position in
     the pipeline, input and output invariants), which visit_*/rebuild_* methods change, drafts of
     the `//!` headers, test plan, and implementation steps small enough to review one by one.
     Every step compiles and passes tests on its own. Format each step as "- " followed by:

### Steps

  [ ] S1: <title>. Files: <paths>. Done when: <observable result>.
-->

No AST, invariant, traversal or phase changes. The work is in the golden runner
(`imp_lang/tests/golden.rs`), `scripts/run.sh`, the docs, and moving tests out of `src/`.
No `imp_core`, LLVM or FFI change.

### Decisions

1. **Directives live in `mod runner`** as `fn directives(src: &str) -> Result<Flags, String>`
   with `struct Flags { checks: bool, debug_print: bool }`. `run_case` calls it before
   compiling and sets `ctx.checks` and `ctx.debug_print`. An error is a case failure, prefixed
   `directive: line N: `. Reason: directives configure the compile, not the matcher.
   Parsing, in this order for each line `i` (1-based) of the `.imp`:
   - the header block is the run of lines from line 1 that start with `//` (column 1);
   - a line whose `trim_start()` starts with `//@` is a candidate. Outside the header block:
     `directive outside the header block`. Then it must start with `//@ ` followed by a key of
     `[a-z_]+` and `:`, else `malformed directive (expected `//@ <key>: <value>`)`. This
     catches indentation, `//@flags:`, `//@  flags:`, `//@ Flags:` and a missing `:`;
   - key other than `flags`: `unknown directive key `k``; a key given twice: `directive `k`
     given twice`;
   - the value is split on `,`, each item trimmed. All items empty (`//@ flags:`):
     `empty flag list`. One empty item (`checks,`): `empty item in the flag list`. An item
     other than `checks`/`debug_print`: `unknown flag `x``. An item twice: `flag `x` listed
     twice`.
2. **Negative lines live in `mod pattern`.** `parse_expected` returns
   `struct Expected { frags: Vec<Vec<Line>>, negs: Vec<Line> }`. After normalisation, a line
   whose text starts with `{{!}}` is negative: the rest is trimmed, and an empty rest is
   `empty negative line`. A positive line after the first negative is `positive line after a
   negative line`. A negative line holding a `Seg::Cap` is `a negative line binds no name`;
   its uses are checked against the names the positive lines define, as now. Negative lines
   do not extend `defined`. In `parse_pattern`, an inner text `!` (after the existing trim)
   is `` `{{!}}` is only allowed at the start of a line``. That covers `{{!}}` mid-line and
   `{{ ! }}` anywhere. Reason: one parser, so `.out` and `.err` share every static check.
3. **Matching negatives.** `match_out` matches the fragments as now, then, with the final
   bindings, builds each negative line's regex (unanchored) and scans every output line. It
   collects every failing negative line as `negative line N `text` matches output line M
   `out``, then appends `actual output:` and the numbered output once. If `build` fails (a
   name never bound because its optional group did not take part), that is the case failure,
   with the same message as on a positive line. `frags` and `negs` both empty is `no
   patterns, so it checks nothing`. Only `negs` is valid. `match_err` rejects any negative
   line: `line N: negative lines are not allowed in an .err file`. `parse_expected` takes
   the kind, and on an `.err` reports this at the first `{{!}}` line, before any other
   negative-line check (review F7).
4. **`scripts/run.sh`** reads the header block with `awk` (lines from line 1 while `^//`),
   takes the value of a line matching `^//@ flags:`, splits it on `,`, trims each item, and
   maps `checks` → `--checks` and `debug_print` → `--debug-print`. An unknown item exits 1
   with `run.sh: unknown flag `x``. When it adds a flag it prints
   `run.sh: directive flags: <items>` to stderr. It does no other validation: the runner is
   the authority. Reason: run.sh only needs to reproduce the text.
5. **Removing a unit test** also removes the helpers, imports and `const`s that become unused
   (for example `cg.rs::typed`, if `llvm_rs` was its last user). `cargo build --tests` must
   stay free of new warnings.
6. **Case-writing conventions** (from the Design, applied to every phase step):
   - each `.imp` starts with a `//!` line stating the rule, and names its source test in a
     second `//!` line (`//! Was: lower.rs::a_closure_is_a_scope`) so the checker can trace it;
   - fragments keep only the lines that show the rule. Fresh names (`_3`, `__parse1`, LLVM
     `%5`) become captures. Shown names that the rule is about (`x#2`, `foo@wrapper`,
     `@IMP_id__i32_d0_s.shape`) stay literal;
   - rows of an rstest or loop with the same rule become extra fundefs in one case. An
     `.err` then lists one diagnostic per row;
   - an exact-text `assert_eq!` becomes fragments, not a whole-output copy;
   - an absence assertion becomes a negative line. A negative pattern must not be able to
     match lines that are always present, such as the runtime `declare` lines of a `cgl`
     module: match the `call` instead. If a negative pattern would match an
     unrelated part of the output and cannot be narrowed, that assertion stays in a unit test,
     and the step's log entry says so;
   - the expected text comes from `scripts/run.sh <case>.imp <phase>`, checked against the
     old assertion. A difference is a compiler change to report, not to copy.
7. **Not moving:** `cg/llvm.rs` tests (they set `ctx.target`, which no directive sets: rule 1),
   `tp/analyse_tp.rs::minus_reads_measures_as_numbers`, `lower.rs::unknown_rank_name_becomes_unnamed`,
   `lower.rs::families_group_by_name_and_base_types`, `sort_overloads.rs` (both, Q16), the
   known-gap tests `type_infer.rs::return_type_pattern_variables_are_not_compared` and
   `return_type_check_drops_its_minimum_rank` (Q18), all JIT tests, all `*_panics` tests,
   and the premise guards (Q19).

### Header changes

`imp_lang/tests/golden.rs` `//!` header, replacing the first paragraph and **Establishes**:

```rust
//! Every directory `tests/<phase>/` (the lowercase `-b` name) holds cases: `<case>.imp` with
//! exactly one of `<case>.out` (compilation stops at `<phase>` without errors; the file holds
//! fragments of the `show` text, then optional negative lines) or `<case>.err` (compilation
//! fails at or before `<phase>`; the file holds the diagnostic summary). Directives in the
//! `.imp` header block (`//@ flags: checks, debug_print`) set compile flags. See
//! `doc/testing.md` for the format.
//!
//! **Runs:** `cargo test -p imp_lang --test golden`; `IMP_CASE=<phase>/<substr>` limits the run.
//! **Establishes:** every case is compiled with `validate` on and its directive flags; a bad
//! directive, a validator failure, a panic, a wrong expected-file kind, or a mismatch fails
//! that case only; all failures are reported before the test fails.
```

and in `## Implementation`: "`mod runner` reads the directives; `mod pattern` ... matches
`.out` fragments in order without revisiting, then every negative line against the whole
output, and `.err` line by line."

No compiler phase header changes: no phase behaviour changes.

### Test plan

Runner unit tests (in `golden.rs`, next to the existing ones):

- S1 (`mod runner::tests`, on `directives(src)`): no header → all off; `//! x\n//@ flags:
  checks` → checks only; `//@ flags: debug_print , checks` (spaces) → both; directive before
  the `//!` line → accepted; one error test per rule in Decision 1 (outside the block after a
  code line, after a leading blank line, indented, `//@flags:`, `//@ Flags:`, no `:`,
  unknown key, key twice, `//@ flags:`, `checks,`, unknown flag, flag twice), each asserting
  the line number and message.
- S2 (`mod pattern::tests`): negative passes when absent, fails when present (substring);
  only-negatives `.out` is valid; empty `.out` still fails (`no patterns`); a negative after a
  blank line and directly after a fragment both end it; positive after negative is an error;
  bare `{{!}}` is an error; `{{!}}` mid-line, `{{ ! }}` at the start, `{{ ! }}` mid-line are
  pattern errors; capture definition in a negative line is an error; use of a capture bound
  by a positive line (pass and fail); an unbound optional capture fails at match time; every
  failing negative is reported (two failing → both line numbers in the report); a positive
  failure suppresses negative reports; `{{!}}` in `.err` is an error, also when a positive line follows it (the `.err` message
  wins); a literal `!` still
  matches (`a!b`).
- Each phase step: the migrated golden cases pass (`IMP_CASE=<phase>/`), and
  `scripts/test.sh` passes. As a sanity check, the implementer breaks one expected line per
  new directory by hand and sees that case fail, then restores it. This is not committed.

### Case lists

Names are the case stems. `+` joins rows that go into one case as extra fundefs. "drop
(X)" names the coverage (Q10, Q17).

**`ctp/`** (from `tp.rs`):

| Case | Kind | From |
|---|---|---|
| `each_underived_parameter_is_reported` | err | `ctp_reports_each_underived_param` (covers rstest rows 1, 6 of `ctp_rejects_ambiguous_split_at_param`) |
| `repeated_rank_variable_does_not_derive` | err | `..._ambiguous_split_at_param` rows 2 + 3 |
| `position_counts_from_the_front_until_a_subtraction` | err | `..._ambiguous_split_at_param` rows 4 + 5 (Q31) |
| `number_shape_clash_at_the_second_use` | err | `ctp_rejects_number_shape_clash` rows 1 + 2 + 3 |
| `number_shape_clash_completed_by_the_return_type` | err | `..._number_shape_clash_in_return_type` rows 1 + 2 + 3 |
| `parameter_clash_not_reported_again_at_the_return_type` | err | `ctp_param_clash_not_reported_again_at_return_type` |
| `parameter_in_its_own_pattern` | err | `ctp_rejects_parameter_in_its_own_pattern` rows 1 + 2 + 3 (row 4 is a duplicate) |
| `misused_parameter_in_a_parameter_pattern` | err | `ctp_rejects_misused_param_in_param_pattern` rows 1 + 3 + 4 + 5 (row 2 is a duplicate) |
| `misuse_hides_the_clash` | err | `ctp_misused_param_has_no_clash_error` |
| `parameter_as_return_rank_must_be_usize` | err | `ctp_param_as_return_rank_must_be_usize` |
| `misused_parameter_in_the_return_type` | err | `ctp_rejects_misused_param_in_return_type` rows 1 + 2 + 5 + 7 + 8 |
| `return_type_misuse_reported_once_per_name` | err | same, row 3 |
| `wrong_rank_wins_over_wrong_base_type` | err | same, row 9 (rows 4, 6 are duplicates) |

Dropped: `ctp_accepts_value_occurrences` (row 1 → `atp/value_occurrence_derives_the_split`;
others: `atp/parameter_in_a_pattern_defines_nothing`, `ti/value_occurrence_of_a_constant_resolves_statically`),
`ctp_accepts_derivable_signatures` (row 1 → `atp/rank_derived_from_another_parameter`;
return-only variables: `stdlib.imp` `cat`, `transpose`; `-> i32[_:_]`: the `cgl/` clone
cases; `i32[]`: `parse/empty_brackets_are_a_scalar_type`), `ctp_accepts_param_value_in_return_type`
(`stdlib.imp` `iota`, `genarray`; `ti/return_type_parameter_takes_a_known_value`),
`ctp_accepts_shared_pattern_variables` and `ctp_accepts_bound_ranks` (`stdlib.imp`
`add(f64[d>0:shp] a, f64[d>0:shp] b)`), `ctp_accepts_items_placed_from_the_back`
(`atp/extents_after_a_subtraction_read_from_the_back`).

**`atp/`** (all `.out`, fragments of the `// prelude` ... `// body` block):

| Case | From |
|---|---|
| `extent_variable_is_read_from_the_shape` | `atp_defines_extent_variable` |
| `each_variable_defined_once_in_derivation_order` | `atp_defines_each_variable_once_in_derivation_order` |
| `segment_is_a_slice_of_the_shape` | `atp_prelude_from_derivation` row 1 |
| `count_equal_to_an_earlier_variable_reads_it` | same, row 2 |
| `extents_after_a_subtraction_read_from_the_back` | same, rows 3 + 4 |
| `parameter_in_a_pattern_defines_nothing` | `atp_parameter_defines_nothing` rows 1 + 2 + 3 |
| `value_occurrence_derives_the_split` | new from `ctp_accepts_value_occurrences` row 1: `d` is the parameter, `s` and `e`/`t` are read with it |
| `rank_derived_from_another_parameter` | new from `ctp_accepts_derivable_signatures` row 1 |
| `no_pattern_variables_no_prelude` | `atp_without_pattern_variables_has_no_prelude`: anchor `fn f(` + `{{!}} // prelude` |

**`lower/`** (from `lower.rs`):

| Case | Kind | From |
|---|---|---|
| `intrinsic_lowers_to_a_single_let` | out | `intrinsics_lower_to_a_single_let` |
| `nested_expressions_are_flattened` | out | `flattens_and_names_nested_expressions` |
| `copies_bind_without_a_statement` | out | `copies_bind_without_a_statement` (one fragment: header, `a`, `}`) |
| `blocks_and_comprehensions_are_scopes` | out | `nested_blocks_and_comprehensions_are_scopes` |
| `closure_is_a_scope` | out | `a_closure_is_a_scope` |
| `closure_uses_outer_variables` | out | `a_closure_uses_outer_variables` |
| `closure_parameter_shadows_a_pattern_variable` | out | `a_closure_parameter_shadows_a_pattern_variable` |
| `partitions_are_separate_scopes` | out | `partitions_are_separate_scopes` |
| `signature_types_name_only_pattern_variables` | out | `signature_types_name_only_pattern_variables` |
| `parameter_in_the_return_type_is_a_pattern_variable` | out | `parameter_in_return_type_is_a_pattern_variable` |
| `wildcards_bind_nothing` | out | `wildcards_bind_nothing` (`{{!}} .1;` for the count) |
| `closure_tuple_pattern_expands_to_projections` | out | `closure_tuple_pattern_expands_to_projections` |
| `typed_wildcard_element_keeps_its_projection` | out | `typed_wildcard_element_is_checked`, `LOWER` half |
| `tuples_and_projections_lower_one_to_one` | out | `tuples_and_projections_lower_one_to_one` |
| `wildcard_annotations_are_recorded` | out | `wildcard_annotations_are_recorded` |
| `debug_print_kept_with_the_flag` | out | `debug_print_kept_or_dropped_by_the_flag`, `//@ flags: debug_print` |
| `debug_print_dropped_without_the_flag` | out | same, anchor + `{{!}} debug_print` |
| `duplicate_parameter` | err | `duplicate_parameters_are_reported` |
| `duplicate_closure_parameter` | err | `duplicate_closure_parameters_are_reported` |
| `closure_parameter_annotation_names` | err | `closure_parameter_annotations`: both error rows + the accepted row as a third fundef (Q17) |
| `earlier_index_variable_is_not_in_a_later_bound` | err | same name |
| `duplicate_name_in_a_tuple_pattern` | err | `wildcard_may_repeat_but_names_may_not` + the `(_, _)` row as an accepted fundef |
| `wildcard_parameter` | err | `wildcard_fundef_parameter_is_an_error` |
| `wildcard_as_a_value` | err | `wildcard_as_a_value_is_an_error` (both bodies) |
| `named_annotations` | err | `named_annotations_are_reported` |
| `copy_of_a_pattern_variable_is_a_local_in_annotations` | err | same name |
| `unbound_names` | err | `unbound_names_are_reported` |

Moved to `ti/`: `typed_wildcard_element_is_checked` (`TI` half), `wildcards_pass_type_inference`.
Dropped: `while_reaches_type_inference` (`mandelbrot.imp`, `voronoi.imp`).

**`vi/`**, **`vo/`**, **`dr/`**:

| Case | Kind | From |
|---|---|---|
| `vi/unknown_llvm_intrinsic` | err | `bad_declarations_are_reported_at_the_declaration` row 1 |
| `vi/signature_disagrees_with_llvm` | err | row 2 |
| `vi/immarg_parameter` | err | row 3 |
| `vi/impure_intrinsic` | err | row 4 |
| `vi/mangled_intrinsic_name` | err | row 5 |
| `vi/comparison_returns_bool` | err | row 6 |
| `vi/zext_must_widen` | err | row 7 |
| `vi/bad_declaration_among_good_ones` | err | `an_uncalled_bad_declaration_is_reported_among_good_ones` + the `icmp ult` and `select` declarations of `good_declarations_pass` (the rest are in `stdlib.imp`: `llvm.sqrt`, `llvm.fptoui.sat`, `zext`) |
| `vo/different_result_base_types` | err | `different_result_base_types_are_reported` |
| `vo/different_result_arities` | err | `different_result_arities_are_reported` |
| `vo/mixed_intrinsic_and_udf_family` | err | `validate_intrinsics.rs::a_mixed_family_gives_the_vo_error` |
| `dr/annotations_are_dropped_and_callees_kept` | out | `resolve_dispatch.rs::annotations_are_dropped_and_callees_kept`: the callees + `{{!}} annotation` |

Dropped: `different_shapes_are_accepted` (`stdlib.imp` `add(usize a, usize b) -> usize`
with `add(usize[d>0:shp] ...)`). The `TI` half of the `DR` test (`// annotation: y` before
`DR`) is `lower/wildcard_annotations_are_recorded`. Its "the rest of the text is unchanged"
assertion is lost: golden fragments cannot compare two phases. Accepted as a small loss.

**`ti/`, part 1** (calls, tuples, annotations, return types, comprehensions, value
occurrences):

| Case | Kind | From |
|---|---|---|
| `annotation_not_proven` | err | `annotations_are_proven` (2 error rows + the accepted fundef) |
| `wrapper_call_typed_as_the_join` | out | `wrapper_call_is_typed_as_the_join_of_the_selectable_udfs` |
| `no_matching_instance_names_the_failing_test` | err | `rank_mismatch_is_no_matching_instance` + `proven_non_match_names_the_failing_test` |
| `known_shapes_that_differ_match_no_instance` | err | `known_shape_mismatch_is_no_matching_instance` (Q53) |
| `bound_applies_to_every_occurrence` | err | `bound_rejects_scalars` |
| `unproven_shared_variable_goes_through_the_wrapper` | out | `unproven_shared_variable_is_checked_by_the_wrapper`, text half. The test keeps its `same@wrapper` assertion as the guard of its run (Q19, review F5) |
| `missing_family` | err | `missing_family_is_reported` |
| `error_propagates_without_more_diagnostics` | err | `an_error_propagates_without_more_diagnostics` |
| `tuple_conditional_is_one_tuple` | out | `tuple_conditional_is_typed_as_one_tuple` |
| `tuple_pattern_arity` | err | `tuple_pattern_arity_is_proven` (4 rows + accepted) + `wrong_name_count_is_reported_once_at_the_pattern` |
| `tuple_is_not_an_operand` | err | `tuple_misuse_is_reported` rows 1 + 2 + 3 + 7 |
| `only_a_tuple_can_be_projected` | err | same, row 4 |
| `tuple_comprehension_body_is_unsupported` | err | same, row 5 |
| `debug_print_of_a_tuple` | out | `debug_print_of_a_tuple_is_accepted`, `//@ flags: debug_print` |
| `annotation_on_a_tuple` | err | `annotation_on_a_tuple_or_a_failed_variable` row 1 |
| `annotation_on_a_failed_variable` | err | same, row 2 |
| `return_type_not_proven` | err | `body_is_checked_against_the_return_type` rows 1 + 2 + 3 + accepted fundef; `return_type_mismatch_is_reported_at_the_return_type` |
| `array_body_with_a_tuple_return_type` | err | `body_is_checked_against_the_return_type` row 4 |
| `bounds_of_different_lengths` | err | `bounds_of_provably_different_lengths_are_an_error` (2 rows + accepted) |
| `bound_rank_is_not_1` | err | `bounds_of_a_rank_other_than_1_are_an_error` (3 rows + accepted) |
| `partition_index_typed_from_its_own_bound` | out | `comprehension_with_several_partitions`, text part + the stencil fundef |
| `partition_bounds_differ_in_length` | err | same test, error 1 |
| `partition_bodies_differ` | err | same test, error 2 |
| `array_literal_elements_differ` | err | `array_literal_elements_that_differ` |
| `return_type_parameter_takes_a_known_value` | out | same name (both sources as fundefs) |
| `value_occurrence_of_a_constant_resolves_statically` | out | same name, text parts |
| `value_occurrence_constant_differs` | err | same test, both error rows |
| `value_sum_overflows` | err | `value_sum_that_overflows_does_not_match` |
| `typed_wildcard_element_is_checked` | err | from `lower.rs` |
| `wildcards_are_typed` | out | `lower.rs::wildcards_pass_type_inference` |

**`ti/`, part 2** (fold, while):

| Case | Kind | From |
|---|---|---|
| `fold_fills_the_placeholders` | out | same name |
| `fold_function_must_keep_the_accumulator_type` | err | same name |
| `closure_that_changes_the_accumulator_type` | err | `a_closure_that_changes_the_accumulator_type` |
| `less_precise_fold_result_widens_the_accumulator` | out | `a_less_precise_fold_result_widens_the_accumulator` |
| `closure_parameter_annotation_not_proven` | err | `closure_parameter_annotations_are_proven` (+ accepted fundef) |
| `bare_local_is_a_call` | err | `a_bare_local_is_a_call` |
| `fold_error_before_the_loop_walks_the_body` | err | `a_fold_error_before_the_loop_walks_the_body` (covers `tuple_misuse_is_reported` row 6) |
| `widening_leaves_one_set_of_diagnostics` | err | same name |
| `fold_splits_by_the_neutral_rank` | out | `fold_splits_its_array_by_the_neutral_rank` |
| `neutral_rank_exceeds_the_array` | err | `fold_split_errors` row 1 |
| `fold_base_types_differ` | err | row 2 |
| `fold_cells_differ_from_the_neutral` | err | row 3 |
| `less_precise_cell_does_not_widen` | out | `fold_split_errors`, text part (Q15, Q94) |
| `cell_keeps_the_neutral_names_on_a_tie` | out | `cell_parameter_keeps_the_neutral_names_on_a_tie` |
| `while_has_the_state_type` | out | same name |
| `while_state_of_a_computed_init_is_all_wildcard` | out | same name (both fundefs, fragment `i32[_] = while(`) |
| `while_scalar_update_does_not_refine` | err | `while_scalar_update_does_not_refine_a_nonscalar_state` |
| `while_tuple_patterns_with_wildcards_and_annotations` | out | `while_gcd_and_annotated_pattern_are_accepted` |
| `while_update_must_refine_the_state_type` | err | same name (2 rows + the accepted fundef) |
| `while_condition_must_be_a_bool_scalar` | err | same name (2 rows) |
| `while_tuple_against_an_array_state` | err | `while_tuple_against_array_state` |
| `while_pattern_arity_mismatch` | err | `while_pattern_arity_mismatch_gives_one_diagnostic` (2 rows) |
| `while_bare_name_on_a_tuple_state` | err | same name |
| `while_state_type_comes_from_init` | err | same name |
| `while_unknown_function_in_update_reported_once` | err | `while_unknown_function_in_update_is_reported_once` |
| `while_failed_init_reports_once` | err | `while_with_a_failed_init_reports_once` |

The `WHILE_PRELUDE` and `ADD` helpers are copied into each case that needs them: a case is
self-contained.

**`cf/`**, **`dcr/`** (all `.out`):

| Case | From |
|---|---|
| `cf/nested_constants_fold` | `shouldbefolded_folds_to_nine` (+ `{{!}} @addSxS`) |
| `cf/no_fold_by_zero` | `division_by_zero_is_not_folded` + the by-zero half of `modulo_folds_unless_by_zero` |
| `cf/modulo_folds` | `modulo_folds_unless_by_zero`, folding half |
| `cf/unsigned_arithmetic_wraps` | `subtraction_wraps` + `multiplication_wraps` |
| `cf/other_base_types_are_not_folded` | same name |
| `cf/projections_are_substituted` | `projection_of_a_tuple_is_substituted` + `projection_as_block_result_is_substituted` |
| `dcr/dead_lets_are_removed` | same name (anchor + negatives) |
| `dcr/folded_operands_are_removed` | same name |
| `dcr/outer_use_in_a_comprehension_is_kept` | `outer_use_in_comprehension_is_kept` |
| `dcr/closure_body_keeps_its_debug_print` | `closure_bodies_are_nested_blocks`, with the flag |
| `dcr/closure_body_without_debug_print` | same, without |
| `dcr/debug_print_is_a_root` | `debug_print_is_a_root`, with the flag |
| `dcr/dropped_debug_print_frees_its_operands` | same, without |
| `dcr/tuple_is_live_if_one_projection_is` | same name |
| `dcr/pattern_variable_definitions_survive` | same name |

**`cgl/`** (all `.out`; IR of one source per case):

| Case | From |
|---|---|
| `thunk_and_body_of_a_scalar_udf` | `fundef.rs`, same name |
| `thunk_and_body_of_an_array_udf` | `fundef.rs`, same name |
| `bool_is_zeroext_in_the_thunk_only` | `fundef.rs`, same name |
| `bool_parameter_after_the_out_pointer` | `fundef.rs`, same name |
| `intrinsic_body_calls_the_mangled_intrinsic` | `fundef.rs::intrinsic_ir_calls_the_mangled_intrinsic` |
| `debug_print_call_with_the_flag` | `fundef.rs::debug_print_only_with_the_flag`, `//@ flags: debug_print` |
| `no_debug_print_call_without_the_flag` | same, the Design's example: `{{!}} call void @imp_rt_debug_print(` |
| `literal_cell_check_with_checks` | `fundef.rs::literal_cell_check_only_where_needed`, `//@ flags: checks` |
| `no_literal_cell_check_without_checks` | same test |
| `no_cell_check_between_aks_elements` | same test, the `aks` source, `//@ flags: checks` |
| `literal_length_overflow_checked_without_a_loop` | `fundef.rs::literal_length_overflow_checked_without_loop` |
| `selection_is_unchecked_without_checks` | `fundef.rs`, same name |
| `selection_is_checked_with_checks` | same test, `//@ flags: checks` |
| `shape_and_dry_clones_where_needed` | `clone.rs::clones_only_where_needed`, IR half, source 1 |
| `no_clones_without_a_dry_run` | same, source 2 |
| `dry_run_through_a_wrapper_calls_its_clones` | `clone.rs::dry_run_through_a_wrapper`, IR half |
| `nested_dry_run_and_conditional_use_shape_clones` | `clone.rs::nested_dry_run_and_conditional`, IR half |
| `dry_run_for_an_open_cell` | `tensor.rs::lazy_allocation_only_when_not_closed` (`LAZY`): positive `{{^dry:}}` |
| `no_dry_run_for_closed_cells` | same (`cells()`): `{{!}} {{^dry:}}` (the block label, not the `.dry` clone names) |
| `wrapper_only_for_families_reached_through_it` | `dispatch.rs`, same name (`FOO`) |

The JIT halves stay, so `clone.rs`'s `ir` helper and `tensor.rs`'s `has_dry_run` stay if
still used (Q19). `tensor.rs::empty_iv_returned_from_a_function` stays whole: its IR check
counts the `ivs` functions and looks inside each, which a golden case cannot express
(review F3).

**`cgrs/`** (all `.out`, from `codegen_ffi.rs`):

| Case | From |
|---|---|
| `one_udf_family` | same name |
| `multi_udf_family_tests_in_plan_order` | `multi_udf_family` (the `i5 < n` order as two fragments, `{{!}} >= 0`) |
| `rust_keyword_gets_a_suffix` | same name |
| `scalar_and_array_positions` | same name |
| `value_occurrences_read_data` | same name (both sources as fundefs) |
| `value_sum_is_checked` | same name |
| `any_rank_binds_no_shape` | same name (`{{!}} shp`) |
| `zero_parameters` | same name (`{{!}} shp`) |
| `runtime_stays_in_the_link` | `llvm_keeps_the_runtime_in_the_link` |
| `scalar_result_by_value` | `llvm_scalar_result` |
| `array_result_through_out` | `llvm_array_result` |
| `aud_result_through_out` | `llvm_aud_result` |
| `tuple_result_through_a_struct` | `llvm_tuple_result` |

### Steps

- [ ] S1: Directives. `mod runner`: `Flags`, `directives`, applied in `run_case`; S1 unit
  tests; `scripts/run.sh` per Decision 4; `golden.rs` `//!` header (directive parts);
  doc/testing.md: a "Directives" subsection under "Golden cases" and "compiled with
  `validate` on and its directive flags". Files: `imp_lang/tests/golden.rs`,
  `scripts/run.sh`, `doc/testing.md`. Done when: the S1 unit tests and the existing
  `parse/` cases pass, and `scripts/run.sh` on a file with `//@ flags: debug_print` prints
  the stderr line and keeps `debug_print` at `lower`.
- [ ] S2: Negative lines. `mod pattern`: `Expected`, the static checks, `match_out`'s
  negative pass and report, `match_err`'s rejection; S2 unit tests; update
  `empty_out_is_a_case_error` to the new message; `golden.rs` `//!` header (negative lines,
  `## Implementation`). doc/testing.md: "Pattern syntax" gains negative lines, "Matching"
  says fragments are runs of non-blank positive lines and describes the negative pass and
  its report, "The diagnostic summary" says an `.err` lists every diagnostic (one rule, not
  one diagnostic, per case), "Writing an expected file" fixes `__parse3` / `SCP` (now
  `PARSE`) and the stale `(scp)` directory example, and a new paragraph on IR cases (Review
  F8: capture value names, keep only the instructions that show the rule). The glossary
  entries Negative line and Directive link to doc/testing.md (plan review F8). Files:
  `imp_lang/tests/golden.rs`, `doc/testing.md`, `doc/glossary.md`. Done when: the S2 unit tests and the
  `parse/` cases pass.
- [ ] S3: `ctp/` and `atp/` cases; remove the moved and dropped tests from `tp.rs` (its test
  module goes away if empty). Files: `imp_lang/tests/{ctp,atp}/*`, `imp_lang/src/tp.rs`.
  Done when: `IMP_CASE=ctp/` and `IMP_CASE=atp/` pass, and `scripts/test.sh` passes.
- [ ] S4: `lower/` cases; remove the moved tests from `lower.rs` (keep the two in Decision
  7). `typed_wildcard_element_is_checked` and `wildcards_pass_type_inference` stay whole in
  S4 and are removed in S5, when their `ti/` cases exist (review F6). Files: `imp_lang/tests/lower/*`,
  `imp_lang/src/lower.rs`. Done when: `IMP_CASE=lower/` and `scripts/test.sh` pass.
- [ ] S5: `vi/`, `vo/`, `dr/` cases and `ti/` part 1; remove the moved tests from
  `validate_intrinsics.rs`, `validate_overloads.rs`, `resolve_dispatch.rs`, `type_infer.rs`
  and the two from `lower.rs`; `unproven_shared_variable_is_checked_by_the_wrapper` stays
  unchanged (review F5). Files: `imp_lang/tests/{vi,vo,dr,ti}/*`, those sources. Done when: those
  directories and `scripts/test.sh` pass.
- [ ] S6: `ti/` part 2; remove the moved tests and the `ADD`/`WHILE_PRELUDE` consts from
  `type_infer.rs`. Files: `imp_lang/tests/ti/*`, `imp_lang/src/tc/type_infer.rs`. Done
  when: `IMP_CASE=ti/` and `scripts/test.sh` pass.
- [ ] S7: `cf/` and `dcr/` cases; remove the tests from `constant_fold.rs` and
  `dead_code_removal.rs`. Files: `imp_lang/tests/{cf,dcr}/*`, those sources. Done when: those
  directories and `scripts/test.sh` pass.
- [ ] S8: `cgl/` cases; remove the 9 IR-text tests from `fundef.rs`, `lazy_allocation_only_when_not_closed`
  from `tensor.rs`, `wrapper_only_for_families_reached_through_it` from `dispatch.rs`, and the
  IR assertions of the split tests in `clone.rs`. Files:
  `imp_lang/tests/cgl/*`, `imp_lang/src/cg/llvm/{fundef,clone,tensor,dispatch}.rs`. Done
  when: `IMP_CASE=cgl/` and `scripts/test.sh` pass.
- [ ] S9: `cgrs/` cases; remove the tests from `codegen_ffi.rs` (and `cg.rs::typed` if it
  becomes unused). TODO.md item 1 says which phases have golden cases. Files:
  `imp_lang/tests/cgrs/*`, `imp_lang/src/cg/codegen_ffi.rs`, `imp_lang/src/cg.rs`,
  `TODO.md`. Done when: `cargo test -p imp_lang --test golden` and `scripts/test.sh` pass,
  and every test that the case lists name is gone from `imp_lang/src`.

Steps S3 to S9 are large in file count but small per file. Their diffs are mostly deletions.
The checker reviews a step by comparing each case with the test it replaces (the `Was:` line).

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-21

Verdict: revise (small fixes only; the policy and format are sound)
Findings (most important first):
1. [inconsistency] Per phase table, `lower` row: it says "with and without `//@ debug_print`", which is the bare-flag form that Alternatives rejects (Q5). Change it to `//@ flags: debug_print`.
2. [inconsistency] Per phase table, `cgl` row: it lists only "the 17 IR-text tests in `cg/llvm/fundef.rs`". The Policy and Q8 also send the IR assertions split out of mixed JIT tests (e.g. `clones_only_where_needed` in clone.rs) to `cgl`. Add "plus the IR halves of split JIT tests in `cg/llvm/*.rs`" to that row.
3. [ambiguity] Directives, value syntax: the doc doesn't say how these parse: whitespace around commas, an empty list (`//@ flags:`), a flag listed twice (`checks, checks`), or case and spacing of the key (`//@flags:`). State which of these are case errors. I suggest: an empty list or a repeated flag is an error, and spaces around items are allowed.
4. [ambiguity] Directives, placement: "next to the `//!` header" and "before the first line that is not a comment" leave several things open. May `//@` come before `//!`? May plain `//` lines or blank lines sit between them? Does a blank line count as "source"? Say "after the `//!` header lines, before any other line", or whatever you intend.
5. [gap] Directives, a flag with no effect at the case's phase: `checks` only changes `CGL` output, and `debug_print` acts from `LOWER` on. Say whether e.g. `//@ flags: checks` in `parse/` or `ti/` is allowed or a case error. Allowing it is simpler. Making it an error catches dead directives.
6. [risk] Policy rule 4 and Q4: a test dropped because `examples/` covers its construct may rely only on `basics`/`cells`, which TODO item 4 will remove. Say that `basics`/`cells` don't count as coverage for rule 4, or have refine record which example covers each dropped test.
7. [gap] `cgrs` row: a case stopped at `cgrs` also runs `OBJ`, which is LLVM's O2 pipeline, in memory. That cost is fine. But say whether `cgrs` cases get `checks`/`debug_print` directives too, and whether the `llvm_*` tests stay unit tests if refine finds their text unreachable at `cgrs`. "refine confirms" has no fallback.
8. [risk] `cgl` `.out` cases match LLVM IR text, which is fragile across LLVM versions and changes to the module name (the runner uses `IMPtest`). Add a line to doc/testing.md (part of this feature): capture value names with `{{$N:...}}`, and keep fragments to the instructions that show the rule.
9. [nit] Per phase table, `atp` row: "`.out` on the prelude" means the `// prelude` block in the `show` text, but a reader without tp.rs can't tell. Say so.
10. [nit] Inventory: the JIT row still says "open (Q1)", but Q1 is answered. Change it to "stay unit tests (Q1)".
The glossary entry for **Directive** matches the design.
Questions for the user:
- Is a flag that cannot affect the case's phase (e.g. `checks` in `ti/`) allowed or an error?
- Do `basics`/`cells` count as coverage when trimming under rule 4, given TODO item 4?

Resolution: F1, F2, F8, F9, F10 fixed as suggested. F3, F4 → Q11 (strict header block, with
the reviewer's error rules). F5 → Q9 (allowed). F6 → Q10 (they do not count; refine names
the covering file). F7 → Q12 (fallback: stay unit tests; `cgrs` takes directives).

### Plan review 2026-12-21

Verdict: revise (one real defect in an example the plan reuses; the rest is small)
Findings (most important first):
1. [risk] Design "Negative lines" example and `cgl/no_debug_print_call_without_the_flag` ("the Design's example"): `{{!}} @imp_rt_debug_print` will always fail. The CGL module always contains `declare void @imp_rt_debug_print(ptr, i64, i1 zeroext, i64, ptr)`, even without the flag. I checked this with `scripts/run.sh` on a `debug_print` UDF at `cgl`. The old test matched `call void @imp_rt_debug_print(`. Change both the example and the case to `{{!}} call void @imp_rt_debug_print(`. Also add a line to Decision 6: a negative pattern must not be able to match runtime `declare` lines.
2. [ambiguity] `cgl/no_dry_run_for_closed_cells` and `dry_run_for_an_open_cell`: `has_dry_run` tests for `"\ndry"`, which is a block label at the start of a line. A plain `{{!}} dry` would also match `.dry` clone names. Spell out the pattern in the case list, e.g. `{{!}} {{^dry:}}` (each output line is matched on its own, so `^` works).
3. [gap] `cgl/empty_iv_lives_on_the_heap`: the old assertion checks exactly 2 `@IMP_ivs__void.` functions, and it checks `%iv_shp` and `[1 x i64]` only inside those functions. Negatives cover the whole output, and there is no count. Say what happens to the count: two positive fragments (`.body`, `.shape`) and the exact-count check accepted as lost, as the `DR` loss is recorded. Also say that the case source holds only `ivs`, so the whole-output negatives are equivalent.
4. [inconsistency] Design "Per phase" `cgl` row says "the 17 IR-text tests in `cg/llvm/fundef.rs`". The case list and S8 move 9. The other 8 are probably the `*_panics` tests, which also call `ir()` (rule 5). Correct the row, or add one line explaining the difference.
5. [inconsistency] Q19 versus `ti/unproven_shared_variable_goes_through_the_wrapper`. `type_infer.rs:699` asserts `same@wrapper(x, y)` only to guard the premise of the abort that follows: the same role as `has_dry_run`, which Q19 keeps. Splitting it removes the guard from the JIT test. Either keep the assertion in the test as well, or state why this case differs from Q19.
6. [ambiguity] S4/S5 and `typed_wildcard_element_is_checked`: its `LOWER` half becomes a case in S4, but the test is only removed in S5. Say that S4 leaves the whole test in place.
7. [nit] Decision 2 vs 3: a `.err` with a `{{!}}` line followed by a positive line hits `positive line after a negative line` in `parse_expected` before `match_err` can report `not allowed in an .err file`. Choose which message wins and add a test for it in S2.
8. [nit] The glossary entries Negative line and Directive point at `design/integration-tests.md`. Once S1/S2 document both in doc/testing.md, the links should point there. Add this to S2's file list.

Everything else I checked holds:
- Every test in `tp.rs`, `lower.rs`, `type_infer.rs`, `constant_fold.rs`, `dead_code_removal.rs`, `codegen_ffi.rs`, `validate_*`, `resolve_dispatch.rs` and `sort_overloads.rs` either appears in the case lists or is named in Decision 7.
- `ADD` and `WHILE_PRELUDE` are used only by the tests that move in S6, so removing them there is correct.
- The CLI has `--checks` and `--debug-print`.
- `parse_pattern`'s trim makes the `{{ ! }}` rule implementable as Decision 2 describes.

Questions for the user:
- Is losing the exact-count check of `empty_iv_returned_from_a_function` (2 `ivs` functions) acceptable, or does that assertion stay in the unit test?

Files: /home/jordy/Documents/imp-lang/doc/design/integration-tests.md, /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs, /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/tensor.rs (lines 962-1025), /home/jordy/Documents/imp-lang/imp_lang/src/tc/type_infer.rs (line 699)

Resolution: F1, F2, F4, F6, F7, F8 fixed as suggested (F7: the `.err` message wins). F3:
the suggested fix does not work, as `ivs` gets a `.shape` clone only when `none` calls it, so
the whole-output negatives would also see `none`. The user chose to keep
`empty_iv_returned_from_a_function` whole as a unit test, and the `cgl/` case is dropped.
F5: both, as the user chose: the `ti/` case checks TI's rule, and the JIT test keeps the
assertion as its guard. The reviewer's question is answered by F3.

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

### Design review 2026-12-21 (2)

Verdict: ready (only small ambiguities, which can be fixed in place)
Findings (most important first):
1. [ambiguity] Negative lines, "starts with `{{!}}`": the runner trims the text inside braces (golden.rs `parse_pattern(after[..j].trim())`, and the test `spaces_inside_braces_are_trimmed`). So `{{ ! }}` normalises to the same regex `!`. Say whether `{{ ! }}` is also the marker, or is a pattern error like `{{!}}` in mid-line. Suggestion: only the exact text `{{!}}` is the marker, and `{{ ! }}` anywhere is a pattern error.
2. [ambiguity] Negative lines, "The rest of the line is an ordinary pattern": say whether the whitespace after `{{!}}` is dropped. In the example, `{{!}} @imp_rt_debug_print` could mean the pattern `@imp_rt…` or ` @imp_rt…`. With a leading space, `{{!}} ret` would not match `ret` at the start of a line. Suggestion: trim the rest, as for any other line. An empty rest (a bare `{{!}}`) should be a case error.
3. [gap] Negative lines and captures: a capture inside an optional group that took no part is never bound. For positive lines, using it "fails at match time" (doc/testing.md). Say what a negative line does with such a name: fail the case (suggested) or skip the line.
4. [gap] Fragment boundary: the Design says negatives "form one final block", but not that the first negative line ends the last fragment without a blank line, as the `cgl` example needs (`ret i32` is directly followed by `{{!}}`). The glossary diff says "non-blank positive lines", but the Design and doc/testing.md "Matching" still say "maximal runs of non-blank lines". Add one sentence, and list the doc/testing.md update among the deliverables.
5. [ambiguity] Directives, "a `//@` line outside the header block": say whether a line counts as one when it has leading whitespace (`    //@ flags: x`), and whether `//@flags:` (no space) is an unknown directive or a plain comment. Suggestion: any line whose trimmed text starts with `//@` is a directive candidate. A malformed one is a case error, not a silent comment.
6. [ambiguity] Header block, "the leading run of lines that start with `//`": say whether leading blank lines or indented comments belong to it. Suggestion: the block starts at line 1, and lines must start at column 1.
7. [inconsistency] Per-phase table, `cgrs` row: it still reads "should be reachable … if refine finds it is not, they stay unit tests". Q12 records that refine found the text is reachable. Update the row so it does not look open.
8. [nit] Q14's answer says "Failure report as in Negative lines". That subsection defines the report well. Also say whether the expected-file line number is 1-based, as the `.err` positions are.
9. [nit] doc/testing.md "Writing an expected file" still says "`__parse3`, the form `SCP` produces", which is stale after the `scp`→`parse` rename. Fix it while updating testing.md, or add it to TODO.md.
Questions for the user:
- Should `scripts/run.sh` print a line saying which directive flags it applied? Otherwise a user running a case by hand cannot tell from the output that `--debug-print` was added.

Files: /home/jordy/Documents/imp-lang/doc/design/integration-tests.md, /home/jordy/Documents/imp-lang/doc/testing.md, /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs

Resolution: all nine fixed as suggested. F1, F2, F3, F4, F8 in Negative lines; F5, F6 in
Directives (a `//@` candidate is never a plain comment); F7 in the `cgrs` row; F4, F9 in the
doc/testing.md deliverables. The user's question: yes, `scripts/run.sh` prints the applied
directive flags as one line on stderr.
