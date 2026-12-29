# integration-tests

**Stage:** done

> **Finished, historical.** This doc describes a change to the compiler as it was planned, with the
> names and paths of that time (see [_index.md](_index.md)). For the current state, see [Testing](../../README.md#testing) in the README and [Code conventions](../develop/conventions.md#tests).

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
- Q20 [answered] Does a negative line (or a positive one) ever see a capture that is unbound
  because its optional group took no part? (asked in: implement) → No. In `{{$A:x}}?` the `?`
  is a literal and `Seg::Re` is non-capturing, so a capture always takes part. The rule and
  its planned unit test are dropped.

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
  `{{$N:re}}` in a negative line is a case error.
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
     catches `//@flags:`, `//@  flags:`, `//@ Flags:` and a missing `:`. An indented `//@`
     ends the header block, so it is already reported as outside it (F1);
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
  by a positive line (pass and fail); every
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

- [x] S1: Directives. `mod runner`: `Flags`, `directives`, applied in `run_case`; S1 unit
  tests; `scripts/run.sh` per Decision 4; `golden.rs` `//!` header (directive parts);
  doc/testing.md: a "Directives" subsection under "Golden cases" and "compiled with
  `validate` on and its directive flags". Files: `imp_lang/tests/golden.rs`,
  `scripts/run.sh`, `doc/testing.md`. Done when: the S1 unit tests and the existing
  `parse/` cases pass, and `scripts/run.sh` on a file with `//@ flags: debug_print` prints
  the stderr line and keeps `debug_print` at `lower`.
- [x] F1: S1 check fixes. (1) Add one `lower/` golden case with `//@ flags: debug_print`
  whose output keeps the `debug_print` call, so the flags are tested end to end through
  `run_case`. (2) Correct Decision 1: the malformed check does not catch indentation; an
  indented `//@` ends the header block and is reported as `directive outside the header
  block`. (3) `scripts/run.sh`: reject an empty flag item (e.g. a trailing comma) like the
  runner does, and strip tabs as well as spaces from items. (4) Re-wrap the edited
  paragraph in doc/testing.md to about 100 columns. Files: `imp_lang/tests/lower/`,
  `doc/design/integration-tests.md`, `scripts/run.sh`, `doc/testing.md`. Done when: the
  new case and all existing golden cases pass, and `scripts/run.sh` on `//@ flags: checks,`
  exits 1.
- [x] S2: Negative lines. `mod pattern`: `Expected`, the static checks, `match_out`'s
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
- [x] F2: S2 check fixes. (1) Remove the unreachable "unbound optional capture" rule: delete
  the trap from doc/testing.md "Two traps" and the sentence "A name that is never bound
  because its optional group took no part fails the case at match time" from the Design's
  "Negative lines"; add an answered question recording why (in `{{$A:x}}?` the `?` is a
  literal and `Seg::Re` is non-capturing, so a capture always takes part; the planned test
  was dropped). (2) doc/testing.md example negative line becomes
  `{{!}} call void @imp_rt_debug_print(`. (3) Re-wrap `golden.rs` line 5 and the
  doc/testing.md IR paragraph to about 100 columns. (5) Reword S2 Implementation-log
  deviations (2) and (3): (3) is planned work, (2) is a reading of the test plan. Files:
  `imp_lang/tests/golden.rs`, `doc/testing.md`, `doc/design/integration-tests.md`. Done
  when: the golden runner passes and no edited line exceeds 100 columns.
- [x] S3: `ctp/` and `atp/` cases; remove the moved and dropped tests from `tp.rs` (its test
  module goes away if empty). Files: `imp_lang/tests/{ctp,atp}/*`, `imp_lang/src/tp.rs`.
  Done when: `IMP_CASE=ctp/` and `IMP_CASE=atp/` pass, and `scripts/test.sh` passes.
- [x] F4: S3 check fixes. (1) Add `fn f(i32[n, d:s, n:t] a)` and
  `fn h(usize[n] b, i32[d:s, n:t] a)` to `atp/extents_after_a_subtraction_read_from_the_back`,
  each with its own prelude fragment, so that segments after a subtraction are covered again.
  (2) Record in the S3 log that the `ctp/` "Dropped" covers in `ti/` (S5) and `cgl/` (S8) do
  not exist yet. Add to S5 and S8 a "verify these dropped `ctp/` rows are covered" item.
  `parse/empty_brackets_are_a_scalar_type` stops at PARSE, so add a small `ctp/` or `atp/`
  accept case for `i32[]`. (3) Wrap every `//!` line in `tests/{ctp,atp}/` that is over 100
  columns. (4) Rename `lower/debug_print_kept_with_flag` to `debug_print_kept_with_the_flag`,
  as in the S4 case list. Files: `imp_lang/tests/{ctp,atp,lower}/*`,
  `doc/design/integration-tests.md`. Done when: `scripts/test.sh` and the golden runner pass.
- [x] S4: `lower/` cases; remove the moved tests from `lower.rs` (keep the two in Decision
  7). `typed_wildcard_element_is_checked` and `wildcards_pass_type_inference` stay whole in
  S4 and are removed in S5, when their `ti/` cases exist (review F6). Files: `imp_lang/tests/lower/*`,
  `imp_lang/src/lower.rs`. Done when: `IMP_CASE=lower/` and `scripts/test.sh` pass.
- [x] F5: S4 check fixes. (1) `lower/blocks_and_comprehensions_are_scopes.out`: start the
  third fragment at the comprehension's line, `{{$C:_[0-9]+}} = [`, and end it with
  `}, {{$C}});`, so that "lowered before the fold" is checked. Likewise start fragment 2 at
  `w = [`. (2) `lower/partitions_are_separate_scopes.out`: add a fragment that matches the
  bound `Let`s in source order and binds `L`, `U` and `X` there, so "in source order" is
  checked (do not weaken the `//!` line). (3) Fix the S4 Implementation log count: 26
  `#[test]`s left `lower.rs` (25 moved or merged, plus the dropped
  `while_reaches_type_inference`), not 23. (4) Add to `TODO.md`: `scripts/run.sh` cannot
  open a relative file path when run from another directory. Files:
  `imp_lang/tests/lower/*`, `doc/design/integration-tests.md`, `TODO.md`. Done when:
  `IMP_CASE=lower/` and `scripts/test.sh` pass.
- [x] S5: `vi/`, `vo/`, `dr/` cases and `ti/` part 1; remove the moved tests from
  `validate_intrinsics.rs`, `validate_overloads.rs`, `resolve_dispatch.rs`, `type_infer.rs`
  and the two from `lower.rs`; `unproven_shared_variable_is_checked_by_the_wrapper` stays
  unchanged (review F5). Files: `imp_lang/tests/{vi,vo,dr,ti}/*`, those sources. Done when: those
  directories and `scripts/test.sh` pass. Also verify that the `ctp/` "Dropped" rows covered by a `ti/` case exist (S3 log, F4).
- [x] S6: `ti/` part 2; remove the moved tests and the `ADD`/`WHILE_PRELUDE` consts from
  `type_infer.rs`. Files: `imp_lang/tests/ti/*`, `imp_lang/src/tc/type_infer.rs`. Done
  when: `IMP_CASE=ti/` and `scripts/test.sh` pass.
- [x] F6: fix the S6 check findings. Delete `test_util::errors` (no callers left since S6) and
  any imports only it uses. Trim the `WHILE_PRELUDE` functions in the `ti/while_*` cases down
  to the ones each case calls, e.g. `while_update_must_refine_the_state_type` (none),
  `while_state_type_comes_from_init` and `while_bare_name_on_a_tuple_state` (`lt` only).
  Files: `imp_lang/src/test_util.rs`, `imp_lang/tests/ti/while_*.imp`. Done when:
  `cargo build --tests` has no new warnings, and `IMP_CASE=ti/` and `scripts/test.sh` pass.
- [x] S7: `cf/` and `dcr/` cases; remove the tests from `constant_fold.rs` and
  `dead_code_removal.rs`. Files: `imp_lang/tests/{cf,dcr}/*`, those sources. Done when: those
  directories and `scripts/test.sh` pass.
- [x] S8: `cgl/` cases; remove the 9 IR-text tests from `fundef.rs`, `lazy_allocation_only_when_not_closed`
  from `tensor.rs`, `wrapper_only_for_families_reached_through_it` from `dispatch.rs`, and the
  IR assertions of the split tests in `clone.rs`. Files:
  `imp_lang/tests/cgl/*`, `imp_lang/src/cg/llvm/{fundef,clone,tensor,dispatch}.rs`. Done
  when: `IMP_CASE=cgl/` and `scripts/test.sh` pass. Also verify that the `ctp/` "Dropped" rows covered by a `cgl/` case exist (S3 log, F4).
- [x] F7: fix the S8 check finding. Rewrite the `///` docs of the 3 split tests in
  `imp_lang/src/cg/llvm/clone.rs` (around line 289, `dry_run_through_a_wrapper`,
  `nested_dry_run_and_conditional`) so that they describe only what the run checks (the result
  shapes) and name the `cgl/` case that now holds the IR assertions (e.g. "IR:
  `cgl/shape_and_dry_clones_where_needed`"). Files: `imp_lang/src/cg/llvm/clone.rs`. Done when:
  no doc comment promises an IR property, and `scripts/test.sh` passes.
- [x] S9: `cgrs/` cases; remove the tests from `codegen_ffi.rs` (and `cg.rs::typed` if it
  becomes unused). TODO.md item 1 says which phases have golden cases. Files:
  `imp_lang/tests/cgrs/*`, `imp_lang/src/cg/codegen_ffi.rs`, `imp_lang/src/cg.rs`,
  `TODO.md`. Done when: `cargo test -p imp_lang --test golden` and `scripts/test.sh` pass,
  and every test that the case lists name is gone from `imp_lang/src`.
- [x] F8: fix the feature check findings. (1) `doc/testing.md` "Matching" (around line 106):
  fragments are maximal runs of non-blank *positive* lines, and the first negative line ends
  the last fragment. (2) Re-wrap lines over 100 columns: `doc/testing.md` (around lines 88 and
  123) and the `//!` lines of the new cases outside `ctp/` and `atp/` (e.g.
  `ti/while_has_the_state_type.imp`, the 4 long `cgrs/*.imp` line 1s); find them with
  `awk 'length > 100'`. (3) `scripts/run.sh` (around line 18): reject a `//@ flags:` line with
  an empty value, as the runner does (`empty flag list`); test whether the directive line is
  present, not whether `items` is non-empty. (4) Implementation log, S8: rephrase deviations (1)
  (`SEL` source) and (4) (anchoring on `rows`' body) as readings of the Plan's "(`cells()`)".
  (5) `doc/testing.md` "IR cases": note that fragments match in order, so an IR case pins the
  order in which LLVM emits functions; add a TODO.md item for an unordered-fragment form.
  (6) `scripts/README.md` `run.sh` entry: say it applies `//@ flags` directives. Files:
  `doc/testing.md`, `imp_lang/tests/*/*.imp`, `scripts/run.sh`, `scripts/README.md`,
  `TODO.md`, this doc. Done when: no line in the touched files is over 100 columns, `run.sh`
  exits non-zero on an empty `//@ flags:`, and `cargo test -p imp_lang --test golden` and
  `scripts/test.sh` pass.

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

### S1
Files: `imp_lang/tests/golden.rs`, `scripts/run.sh`, `doc/testing.md`. Tests: scripts/test.sh: 641 unit passed, basics ok, cells ok; golden runner tests pass.
Deviations: none. Note: an indented `//@` line is reported as `directive outside the header
block` (it cannot be in the column-1 header block), not as malformed.

### F1
Files: `imp_lang/tests/lower/debug_print_kept_with_flag.{imp,out}`, `scripts/run.sh`, `doc/testing.md`, this doc (Decision 1). Tests: scripts/test.sh: 641 unit passed, basics ok, cells ok; golden passes with the new case; `scripts/run.sh` on `//@ flags: checks,` exits 1.
Deviations: none.

### S2
Files: `imp_lang/tests/golden.rs`, `doc/testing.md`, `doc/glossary.md`. Tests: golden runner tests pass (56); scripts/test.sh: 651 unit passed, basics ok, cells ok.
Deviations: (1) no "unbound optional capture fails at match time" unit test: `{{$A:x}}?` makes the `?` literal, so no pattern leaves a capture unbound; `match_out` returns `build`'s error unchanged if it ever happens (see Q20). (2) Reading of the test plan: the "negative after a blank line / directly after a fragment both end it" test cannot ask for a following positive line (it is an error), so it checks both placements pass and that a later positive line errors. (3) Planned work, not a deviation: doc/testing.md fixes the stale "(`scp`)" example; the link to `design/scp-integration-tests.md` at the top is left.

### F2
Files: `imp_lang/tests/golden.rs`, `doc/testing.md`, `doc/design/integration-tests.md`. Tests: golden runner and scripts/test.sh pass.
Deviations: none. Removed the unbound-optional-capture trap and Design sentence (Q20), fixed the example negative line, re-wrapped golden.rs line 5 and the IR paragraph, reworded S2 deviations (2) and (3). Plan Decision 4 line 320 and the review text still mention the dropped rule as history; left.

### S3
Files: `imp_lang/tests/ctp/*` (13 `.err` cases), `imp_lang/tests/atp/*` (9 `.out` cases), `imp_lang/src/tp.rs` (test module removed). Tests: scripts/test.sh: 582 unit passed, basics ok, cells ok; golden (all, incl. ctp/ and atp/) passes. Sanity check: one broken line each in `ctp/` and `atp/` failed its case, then restored.
Deviations: none. Each case's `Was:` line names the old test; the unit test count dropped from 651 by the removed `tp.rs` tests.
Note (F4): the `ctp/` "Dropped" covers in `ti/` (S5) and `cgl/` (S8) do not exist yet; S5 and S8 verify them.

### F4
Files: `imp_lang/tests/atp/extents_after_a_subtraction_read_from_the_back.{imp,out}` (two functions added), `imp_lang/tests/atp/empty_brackets_are_a_scalar_parameter.{imp,out}` (new), `//!` lines wrapped in 8 `ctp/` and `atp/` cases (the six `ctp/` `.err` line numbers shifted by one), `imp_lang/tests/lower/debug_print_kept_with_the_flag.{imp,out}` (renamed, `Was:` line added), this doc. Tests: scripts/test.sh: 582 unit passed, basics ok, cells ok; golden passes.
Deviations: none.

### S4
Files: `imp_lang/tests/lower/*` (16 `.out`, 10 `.err` cases, plus the F4 debug_print case), `imp_lang/src/lower.rs` (26 tests and the `lowered_with_debug_print` helper removed; imports trimmed). Tests: scripts/test.sh: 556 unit passed, basics ok, cells ok; golden (56 tests) passes.
Deviations: none. Kept in `lower.rs` as planned: `unknown_rank_name_becomes_unnamed`, `families_group_by_name_and_base_types`, `typed_wildcard_element_is_checked`, `wildcards_pass_type_inference`. `while_reaches_type_inference` dropped. The `.imp` of `closure_parameter_annotation_names` and `duplicate_name_in_a_tuple_pattern` hold the accepted rows as extra fundefs (Q17).

### F5
Files: `imp_lang/tests/lower/{blocks_and_comprehensions_are_scopes,partitions_are_separate_scopes}.out`, this doc (S4 log count), `TODO.md`. Tests: `IMP_CASE=lower/` and scripts/test.sh pass; a mismatched `X` in the partitions case fails the runner.
Deviations: none. The comprehension and fold fragments were merged so the fold's operand is the comprehension's binding.

### S5
Files: `imp_lang/tests/vi/*` (8 `.err`), `vo/*` (3 `.err`), `dr/*` (1 `.out`), `ti/*` (22 `.err`, 8 `.out`), `imp_lang/src/cg/validate_intrinsics.rs`, `imp_lang/src/tc/validate_overloads.rs`, `imp_lang/src/tc/resolve_dispatch.rs` (test modules removed), `imp_lang/src/tc/type_infer.rs` (23 part-1 tests removed), `imp_lang/src/lower.rs` (the 2 wildcard tests and the `lowered` helper removed). Tests: scripts/test.sh: 523 unit passed, basics ok, cells ok; golden (56 tests) passes with all new cases.
Deviations: none. `ti/` holds 30 cases. `unproven_shared_variable_is_checked_by_the_wrapper`, `return_type_pattern_variables_are_not_compared` and all fold/while tests stay in `type_infer.rs` for S6. Verified the `ctp/` "Dropped" covers in `ti/` exist: `ti/value_occurrence_of_a_constant_resolves_statically` and `ti/return_type_parameter_takes_a_known_value`.

### S6
Files: `imp_lang/tests/ti/*` (26 new cases: 18 `.err`, 8 `.out`), `imp_lang/src/tc/type_infer.rs` (the 23 part-2 tests, `ADD`, `WHILE_PRELUDE` and `while_errors` removed; the three Decision 7 tests stay). Tests: scripts/test.sh: 500 unit passed, basics ok, cells ok; golden (56 tests) passes.
Deviations: none. `ti/` now holds 56 cases. `WHILE_PRELUDE` is copied only into the cases whose functions call `add`/`lt`/`ne`/`mod`. Fragments that cover one fundef each are separated by blank lines.

### F6
Files: `imp_lang/src/test_util.rs`, `imp_lang/tests/ti/while_{bare_name_on_a_tuple_state,state_type_comes_from_init,update_must_refine_the_state_type,has_the_state_type}.{imp,err}`. Tests: scripts/test.sh: 500 unit passed, basics ok, cells ok; `IMP_CASE=ti/` passes; `cargo build --tests` has no warnings.
Deviations: none. The `.err` line numbers shifted with the removed functions and were updated; `test_util::errors` had no imports of its own.

### S7
Files: `imp_lang/tests/cf/*` (6 `.out` cases), `imp_lang/tests/dcr/*` (9 `.out` cases), `imp_lang/src/opt/{constant_fold,dead_code_removal}.rs` (both `mod tests` removed; 8 + 7 tests moved). Tests: scripts/test.sh: 485 unit passed, basics ok, cells ok; golden (56 tests) passes.
Deviations: none. `cf/` cases show the `CF` text, in which the folded operands are still present, so they anchor on the folded constant and use negative lines for the primitive.

### S8
Files: `imp_lang/tests/cgl/*` (20 `.out` cases), `imp_lang/src/cg/llvm/{fundef,clone,tensor,dispatch}.rs`. Tests: scripts/test.sh: 474 unit passed, basics ok, cells ok; golden (56 tests, 20 `cgl/` cases) passes.
Deviations: (1) Reading of the Plan's "(`cells()`)": `no_dry_run_for_closed_cells` uses the `SEL` source of `tensor.rs` (`cat` and the two `sel`s), the source of `cells()`, in place of the Design's `sel`. (2) The unused `ir` helper in `clone.rs` is removed with its last callers (Decision 5); the doc comments of the three split tests in `clone.rs` still describe the IR part, now covered by `cgl/`. (3) The `ctp/` "Dropped" rows for `-> i32[_:_]` are covered by the `cgl/` clone cases (`shape_and_dry_clones_where_needed` and the others, all with `i32[_:_]` results). (4) Reading of the same "(`cells()`)": `no_dry_run_for_closed_cells` anchors on `rows`' body, the function `cells()` builds, not the whole module.

### F7
Files: `imp_lang/src/cg/llvm/clone.rs`. Tests: scripts/test.sh: 474 unit passed, basics ok, cells ok.
Deviations: none. The `///` docs of `clones_only_where_needed`, `dry_run_through_a_wrapper` and `nested_dry_run_and_conditional` now describe only the result shapes and name their `cgl/` case.

### S9
Files: `imp_lang/tests/cgrs/*` (13 `.out` cases), `imp_lang/src/cg/codegen_ffi.rs` (`mod tests` removed; 13 tests moved), `TODO.md`. Tests: scripts/test.sh: 461 unit passed, basics ok, cells ok; golden `cgrs/` 13 cases pass.
Deviations: none. `cg.rs::typed` stays (other `cg` tests use it). The `value_occurrences_read_data` case splits each source into three fragments, since `data0` is bound before `shp1`.

### F8
Files: `doc/testing.md`, `doc/design/integration-tests.md`, `scripts/run.sh`, `scripts/README.md`, `TODO.md`, `imp_lang/tests/cgrs/{aud_result_through_out,one_udf_family,scalar_and_array_positions,value_occurrences_read_data}.imp`, `imp_lang/tests/ti/{no_matching_instance_names_the_failing_test,tuple_pattern_arity}.{imp,err}`. Tests: scripts/test.sh: 461 unit passed, basics ok, cells ok; golden passes; `run.sh` exits 1 on an empty `//@ flags:`.
Deviations: none. The two `ti/` `.err` files had their line numbers shifted by one by the re-wrapped `//!` line. The IR-order note is added at the end of "Writing an expected file", since `doc/testing.md` has no "IR cases" heading. Long non-`//!` code lines in `ti/` cases are left as they are.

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

### S1 2026-12-21

Verdict: pass
Tests: scripts/test.sh: 641 unit tests passed, basics ok, cells ok. `cargo test -p imp_lang --test golden`: 46 passed. `cargo build --tests` gives no warnings. No pre-existing failures.

What I checked: `directives()` in /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs follows Decision 1. The header block is the run of `//` lines in column 1. It checks for a directive outside that block first, then a malformed one, then an unknown key, a repeated key, an empty list, an empty item, an unknown flag and a repeated flag. Line numbers are 1-based and `run_case` adds the `directive: ` prefix. `run_case` sets `ctx.checks` and `ctx.debug_print`. Every S1 unit test in the Test plan is there. The `//!` header and `## Implementation` text match the Plan.

"Done when" is met. I ran `scripts/run.sh` on a file with `//@ flags: debug_print` at `lower`: it prints `run.sh: directive flags: debug_print` to stderr and keeps `debug_print(y)`. Without the directive, the call is dropped.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs:679-681: no test checks that the parsed flags reach the compile. The unit tests cover only `directives()`, and no golden case has a directive yet. If someone deleted the `ctx.checks = ...` and `ctx.debug_print = ...` lines, every test would still pass. S4's `lower/` debug_print pair (with and without the flag) will cover it. Make sure that pair lands, or add one `parse/` or `lower/` case with a directive now.
2. [docs] doc/design/integration-tests.md, Plan Decision 1 and the S1 log: Decision 1 says the malformed check "catches indentation". With the order it prescribes (outside-the-block check first), an indented `//@` can never reach the malformed check. The code and the test report it as `directive outside the header block`, which agrees with the Design ("an indented line ... ends the block"). The log calls this a "Note" under "Deviations: none". It is really a correction to the Plan, and there is no answered question for it. Either fix the Plan sentence or record it as a deviation.
3. [nit] /home/jordy/Documents/imp-lang/scripts/run.sh:24-31:
   - `IFS=',' read -ra` drops a trailing empty field, so `//@ flags: checks,` is applied silently instead of giving `unknown flag`. That is acceptable, since the runner is the authority, but run.sh can then reproduce a case the runner rejects.
   - `${items// /}` strips spaces but not tabs, so `//@ flags:\t debug_print\t,checks` prints the tabs in the stderr line. This is cosmetic only.
4. [nit] /home/jordy/Documents/imp-lang/doc/testing.md:33: the edited line is about 140 characters long. The paragraph was not re-wrapped to the file's width of about 100.

### F1 2026-12-21

Verdict: pass
Tests: scripts/test.sh: 641 unit tests passed, basics ok, cells ok. `cargo test -p imp_lang --test golden`: 46 passed. `IMP_CASE=lower/` selects the new case and it passes. No failures, so nothing pre-existing to flag.

Everything in F1's "Done when" holds:
- (1) The new case /home/jordy/Documents/imp-lang/imp_lang/tests/lower/debug_print_kept_with_flag.{imp,out} goes through `run_case` end to end. I ran it without the directive and `debug_print(x);` is gone from the output, so the case would fail if the flags stopped reaching the compiler.
- (2) Decision 1 is corrected.
- (3) `scripts/run.sh` exits 1 on `//@ flags: checks,`. It handles tabs and spaces around items, and the stderr line strips all whitespace.
- (4) The doc/testing.md paragraph is re-wrapped to about 100 columns.

The implementation log lists no deviations, which matches the diff.

Findings (most severe first):
1. [nit] Case name and `Was:` line.
   - Where: /home/jordy/Documents/imp-lang/imp_lang/tests/lower/debug_print_kept_with_flag.imp
   - Problem: the Plan's `lower/` case list (S4) names this case `debug_print_kept_with_the_flag`, from `lower.rs::debug_print_kept_or_dropped_by_the_flag`. F1 created `debug_print_kept_with_flag` with no `//! Was:` line, which Decision 6 asks for.
   - Why it matters: S4 will either add a near-duplicate case or have to work out that this one already covers that row.
   - Fix: rename the case to `debug_print_kept_with_the_flag` and add `//! Was: lower.rs::debug_print_kept_or_dropped_by_the_flag`. Or note in the S4 case list that F1 already created it.
2. [nit] `run.sh` and the runner disagree on an empty flag list.
   - Where: /home/jordy/Documents/imp-lang/scripts/run.sh:18-20
   - Problem: `//@ flags:` with nothing after the colon gives an empty `$items`, so run.sh silently applies no flags and exits 0. The runner rejects the same line as `empty flag list`. With trailing spaces (`//@ flags:   `), run.sh does exit 1, but says "empty item in the flag list" where the runner says "empty flag list".
   - Why it matters: it is cosmetic, since the runner is the authority, but F1's goal was for run.sh to reject what the runner rejects.
   - Fix: have awk print a marker even when the value is empty, or test for "the directive line exists" rather than "`$items` is non-empty".

No other issues. The doc/testing.md Directives subsection matches the runner's rules, including "an indented one" for the outside-the-block case.

### S2 2026-12-21

Verdict: changes needed (small, docs only; the code and tests are sound)
Tests: `cargo test -p imp_lang --test golden`: 56 passed. scripts/test.sh: 651 unit passed, basics ok, cells ok. No failures, so nothing pre-existing to flag.

S2 does what the Design and Decisions 2 and 3 say. I checked these points in /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs:
- `{{!}}` is only recognised after normalisation. A bare `{{!}}` is an error.
- `{{!}}` mid-line and `{{ ! }}` anywhere are rejected by `parse_pattern`.
- A negative line that defines a capture is rejected. Negatives do not extend `defined`.
- In an `.err`, the "not allowed" message wins over "positive line after a negative line" (plan review F7), and a test covers it.
- Negatives run only after every fragment matched. Every failing negative is reported, each with its first matching output line, then the numbered output once.
- A file with only negative lines is valid. An empty file fails with "no patterns".

All the planned S2 unit tests exist, except the one in finding 1. Each would fail if its rule broke.

Findings (most severe first):
1. [design/docs] /home/jordy/Documents/imp-lang/doc/testing.md:116-117 and Design "Negative lines" (doc/design/integration-tests.md, "A name that is never bound because its optional group took no part fails the case at match time"). Implementation-log deviation (1) says no pattern can leave a capture unbound, and I agree. `{{$A:x}}?` makes the `?` a literal (`Lit("?")`, escaped to `\?`). A `Seg::Re` is wrapped in `(?:…)`, so it cannot open a group around a capture either. That means a capture always takes part when its line matches. But testing.md still documents this as one of "Two traps", and the Design still states it as a rule. No answered question records the deviation, although the role instructions require one for every logged deviation. Suggested fix: add a question (Design sentence wrong, test dropped), then delete the trap from testing.md and the sentence from the Design. Alternatively, keep the trap and say it is currently unreachable.
2. [docs] /home/jordy/Documents/imp-lang/doc/testing.md:88: the example negative line is `{{!}} @imp_rt_debug_print`. That is the pattern plan review F1 showed always fails, because of the runtime `declare` line. The IR paragraph at the end of the same file says to match the `call`. Use `{{!}} call void @imp_rt_debug_print(` so that copying the example works.
3. [docs] /home/jordy/Documents/imp-lang/imp_lang/tests/golden.rs:5 is 126 columns, and /home/jordy/Documents/imp-lang/doc/testing.md:125 is 123. These are the edited header line and paragraph, and neither was re-wrapped (rustfmt does not wrap comments). Re-wrap them to about 100 columns, as F1(4) required for testing.md.
4. [nit] golden.rs:300: a failing `build` for a negative line returns its error without the `line N:` prefix. This matches the positive path in `try_line`, so it is consistent, and it is unreachable anyway by finding 1. Leave it as is or prefix both.
5. [nit] Implementation-log deviation (3) is not a deviation: the plan's S2 text already includes fixing the stale `(scp)` example. Deviation (2) is a reasonable reading of the test plan. Neither has a question, and neither needs one beyond being reworded.

Unplanned changes: none in S2's files. The diff also contains S1/F1 (`scripts/run.sh`, `imp_lang/tests/lower/`), which were already reviewed.

### F2 2026-12-21

Verdict: changes needed (one small "Done when" miss; everything else in F2 is done)
Tests: `cargo test -p imp_lang --test golden` passes 56 of 56. `scripts/test.sh` passes 651 unit tests, and basics and cells are ok. No failures, so none are pre-existing either.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/testing.md:88 is 102 columns. This is the line where F2 item (2) put the new example `{{!}} call void @imp_rt_debug_print(`. F2's "Done when" says no edited line may exceed 100 columns, so the step does not meet it. Fix: re-wrap the negative-line paragraph (lines 87-92).
2. [docs] /home/jordy/Documents/imp-lang/doc/testing.md:123 is 123 columns ("produces) with captures. Check that the output really shows the rule. If it does not, the compiler is wrong, so do not copy"). S2 edited this line for the `__parse3`/`PARSE` fix and nobody re-wrapped it. F2 only asked for the IR paragraph to be re-wrapped, so this line may fall outside the letter of the step, but it is an edited line from this feature and the Done-when wording covers it. Fix: re-wrap the "Writing an expected file" paragraph.
3. [nit] /home/jordy/Documents/imp-lang/doc/design/integration-tests.md:805: the F2 log entry says "Plan Decision 4 line 320 ... still mention the dropped rule". Line 320 is in Decision 3 ("Matching negatives"), not Decision 4. Leaving the Plan's history text there is fine, but the label should say Decision 3. You could also add "(unreachable, see Q20)" to that sentence so it does not read as a live rule to someone working on a later step.

Verified as correct:
- Item (1): the unbound-optional-capture trap is gone from doc/testing.md ("Two traps" now lists two, and the Matching section no longer mentions it). The Design's "Negative lines" section no longer has the sentence. Q20 records the reason, and I agree with it: `?` after `{{$A:x}}` is a literal and `Seg::Re` does not capture, so a capture always takes part when its line matches.
- Item (2): the example now reads `{{!}} call void @imp_rt_debug_print(`.
- Item (3): golden.rs line 5 and the IR paragraph are now within 100 columns. No line in golden.rs is over 100.
- Item (5): S2 deviation (2) now reads as a reading of the test plan, and (3) as planned work.
- No unplanned changes for this step. F2's log lists no deviations, and none were needed.

### S3 2026-12-21

Verdict: pass (with small follow-ups)
Tests: scripts/test.sh: 582 unit passed, 0 failed; basics ok; cells ok. `cargo test --test golden` passes, both on its own and with IMP_CASE=ctp/ and IMP_CASE=atp/. `cargo build --tests` gives no warnings. No pre-existing failures.

I checked each case against the test named on its `Was:` line. Every `.err` span and message matches the old `error_at` assertion: the old code took the span from `find("i32[")..find(") ->")` or `find("->")+3..find(" {")`. The rows the plan calls duplicates are the ones left out. 651 - 582 = 69, which is exactly the number of removed `tp.rs` tests once each rstest row is counted. The test module in `tp.rs` is gone completely, with no leftover imports. Nothing outside the plan was changed. The ATP fragments match whole blocks: fragment lines match consecutive output lines, so `// prelude ... // body` still asserts the exact prelude, as the old `contains` did. In `no_pattern_variables_no_prelude`, the anchor plus the negative line `{{!}} // prelude` is sound, because the case has one fundef.

Findings (most severe first):
1. [test] imp_lang/tests/atp/extents_after_a_subtraction_read_from_the_back.imp: its `Was:` line says it covers `ctp_accepts_items_placed_from_the_back`, but it only shows extents after the subtraction (`[n:shp, n]`, `[d:shp, n]`). The rule that a *segment* after a subtraction is read from the back is no longer covered anywhere. That is dropped rows 2 to 4: `i32[n, d:s, n:t]`, `i32[d:s, 2:t, _]`, `usize[n] b, i32[d:s, n:t] a`. Today they print e.g. `let t = @takeSxV(n, @dropSxV(@subSxS(@dimA(a), n), @shapeA(a)));`. If that derivation broke, no test would fail. Fix: add `fn f(i32[n, d:s, n:t] a)` and `fn h(usize[n] b, i32[d:s, n:t] a)` to this case, each with its own prelude fragment (I checked the output with run.sh at ATP).
2. [test] Plan Case lists, "Dropped" for `ctp/`: two of the named covers do not hold yet, or do not count.
   - `ti/value_occurrence_of_a_constant_resolves_statically` (for `usize n, i32[n] a`) and the `cgl/` clone cases (for `-> i32[_:_]`) do not exist until S5 and S8. Until then those accept rows have no coverage.
   - `parse/empty_brackets_are_a_scalar_type` only runs to PARSE. Policy rule 4 only counts cases at a *later* phase, so it is not CTP coverage for `i32[]`.
   This is low risk, but the plan's claim is wrong. Either record it in the S3 log, or check at S5 and S8 that those cases really cover the rows.
3. [nit] Eight case files have a `//!` line over 100 columns (up to 140). The ones from S3: ctp/each_underived_parameter_is_reported, misused_parameter_in_a_parameter_pattern, misused_parameter_in_the_return_type, number_shape_clash_at_the_second_use, parameter_clash_not_reported_again_at_the_return_type, position_counts_from_the_front_until_a_subtraction, atp/parameter_in_a_pattern_defines_nothing, atp/value_occurrence_derives_the_split. Every existing `parse/` case stays within 100. Fix: wrap onto a second `//!` line.
4. [nit] From F1, not S3: imp_lang/tests/lower/debug_print_kept_with_flag is named differently from the S4 case list's `debug_print_kept_with_the_flag`. S4 should pick one name, so it does not end up with two cases for the same rule.

Implementation log: S3 lists no deviations, and I found none that would need an answered question.

Process note: I ran `touch imp_lang/src/tp.rs` to force the warning check. It changed only the file's modification time, not its contents, and git does not see it.

### S4 2026-12-21

Verdict: pass

Tests: scripts/test.sh: 556 unit tests passed, basics ok, cells ok. `IMP_CASE=lower/` golden: 56 passed. `cargo build --tests`: 0 warnings. I found no pre-existing failures.

What I checked:
- All 27 cases in the S4 case list are in imp_lang/tests/lower/, with the planned names, kinds and `Was:` lines.
- The accepted rows sit as extra fundefs (Q17): `g3` in closure_parameter_annotation_names, `f` in duplicate_name_in_a_tuple_pattern.
- The span assertions of the old duplicate-parameter tests survive as `at 3:13 \`i32 x\`` and `at 3:40 \`x\``.
- The four planned tests stay in lower.rs (Decision 7 plus the two deferred to S5). `lowered_with_debug_print` and the unused `compile` and `Stop` imports are gone.
- `while_reaches_type_inference` was dropped. Its cover, `while(` in examples/mandelbrot and examples/voronoi, exists.
- No unplanned files were changed for S4.
- The Implementation log lists no deviations, which matches the diff.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/lower/blocks_and_comprehensions_are_scopes.out:10-15: the `//!` line says the fold's comprehension "is lowered like any operand, before the fold". But the third fragment starts at `{{$I}} = sel?(iv#2, w);`, not at the comprehension's `_22 = [` line. So `{{$C}}` in `}, {{$C:_[0-9]+}});` is a fresh capture, not tied to the comprehension, and the "before the fold" part goes unchecked. The original exact-text test did pin `_22`. Fix: add `{{$C:_[0-9]+}} = [` as the fragment's first line and write `}, {{$C}});`. Fragment 2 has the same issue: `w = [` could lead it.
2. [test] /home/jordy/Documents/imp-lang/imp_lang/tests/lower/partitions_are_separate_scopes.out: the `//!` line says the bounds are lowered into the enclosing block "in source order". The case drops the `_1 = 1; _2 = [_1]; _3 = [n]; _6 = [n];` lines and captures `L`, `U` and `X` without tying them to those lines. Matching consecutive lines still rules out bounds inside the comprehension, but nothing checks the order. Fix: add a fragment for the bound `Let`s and bind `L`, `U` and `X` there. Or drop "in source order" from the `//!` line.
3. [nit] /home/jordy/Documents/imp-lang/doc/design/integration-tests.md, S4 log: it says "23 tests ... removed". By my count 26 `#[test]`s left lower.rs: 25 moved or merged into cases, plus the dropped `while_reaches_type_inference`.
4. [nit] /home/jordy/Documents/imp-lang/scripts/run.sh (S1 code, not this step): given a relative path from another directory, `awk` cannot open the file (`scripts/run.sh foo.imp LOWER` run inside imp_lang/tests/lower). The script seems to resolve paths against a different directory than the caller's. This is outside S4; consider adding it to TODO.md.

Smaller losses that are acceptable:
- closure_tuple_pattern_expands_to_projections and wildcards_bind_nothing no longer check the exact counts of `.0;`, `.1;` and `tuple of 2`. The fragments plus `{{!}} .1;` still cover the rule.
- signature_types_name_only_pattern_variables no longer checks the body's tuple line.

### S5 2026-12-21

Verdict: pass
Tests: `scripts/test.sh` passes: 523 unit tests, basics ok, cells ok. `cargo test -p imp_lang --test golden` passes: 56 tests, which includes every new `vi/`, `vo/`, `dr/` and `ti/` case. No failures, so none are pre-existing either. The test build gives no unused-import warnings.

The step does what the plan asks:
- **Case counts match the case lists.** `vi/` has 8 `.err` cases, `vo/` has 3, `dr/` has 1 `.out`, and `ti/` part 1 has 30 cases (22 `.err`, 8 `.out`).
- **The right tests were removed.** 23 part-1 tests left `type_infer.rs`. The two wildcard tests and the `lowered` helper left `lower.rs`. The test modules of `validate_intrinsics.rs`, `validate_overloads.rs` and `resolve_dispatch.rs` are gone.
- **`unproven_shared_variable_is_checked_by_the_wrapper` is unchanged**, as review F5 required.
- **Each case keeps what its old test asserted, or asserts more.** I compared every case with the test named on its `Was:` line. Spans that the old tests checked (`four + five`, `(a, b, c)`, the declaration span in `vi/`) are now in the `.err` "at" lines. Accepted variants sit as extra fundefs in the `.err` cases, which Q17 allows. Old checks that only asserted a count, or only that a program gets through, now also pin the message or the typed text.
- **Coverage that waits for S6 still exists.** `tuple_misuse_is_reported` row 6 ("the folded value is a tuple") goes to S6's `fold_error_before_the_loop_walks_the_body`. Until then the unit test `a_fold_error_before_the_loop_walks_the_body` (`type_infer.rs:707`) still covers it, so nothing is lost in between.
- **The `ctp/` "Dropped" rows that point at `ti/` are covered.** `ti/value_occurrence_of_a_constant_resolves_statically` covers the `r` and `t` rows of `ctp_accepts_value_occurrences`. `ti/return_type_parameter_takes_a_known_value` covers the extent and segment-shape uses of `ctp_accepts_param_value_in_return_type`. The Implementation log records this check.
- **The log matches.** The S5 log lists "Deviations: none", and I found no unplanned change.

Findings:
1. [nit] `/home/jordy/Documents/imp-lang/imp_lang/tests/ti/no_matching_instance_names_the_failing_test.imp:2` (102 columns) and `/home/jordy/Documents/imp-lang/imp_lang/tests/ti/tuple_pattern_arity.imp:3` (103 columns): these `Was:` lines are over the 100-column limit that F4(3) applied to the `ctp/` and `atp/` cases. Wrap each onto a second `//!` line.
2. [test, accepted loss] `/home/jordy/Documents/imp-lang/imp_lang/tests/dr/annotations_are_dropped_and_callees_kept.out`: the old test also asserted that the `TI` text minus the annotation lines equals the `DR` text. The plan already accepts losing this. I note it only because nothing now detects `DR` changing other lines.

### S6 2026-12-21

Verdict: changes needed (one small fix; the cases themselves are good)
Tests: scripts/test.sh: 500 unit tests passed, basics ok, cells ok. `IMP_CASE=ti/ cargo test --test golden`: 56 passed. No failures, so none to mark as pre-existing.

All 26 part-2 cases from the Case lists table are there. All 23 part-2 tests are gone from imp_lang/src/tc/type_infer.rs, along with `ADD`, `WHILE_PRELUDE` and `while_errors`. The three tests Decision 7 keeps are still there: the JIT test `unproven_shared_variable...` and the two Q18 known-gap tests. I compared each case with the assertion it replaces: every message matches, and so does every `fold(...)` closure line. Fresh names (`_N`) became captures. Shown names stayed literal (`add@1`, `foo@wrapper`, `__parseN`). The accepted fundefs from the old tests are extra fundefs in the `.err` cases (`closure_parameter_annotation_not_proven`, `while_update_must_refine_the_state_type`), as Q17 allows. The `stacked` link (`_18: i32[3,2,2]` … `}, _18)`) is kept with capture `$D`. The log lists no deviations, and I found no unrecorded ones.

Findings (most severe first):
1. [bug] imp_lang/src/test_util.rs:34: S6 removed the last user of `test_util::errors`, so `cargo build --tests` now warns "function `errors` is never used". Decision 5 says to remove helpers that become unused and to add no new warnings. Later steps (cf/, dcr/, cgl/, cgrs/) only move tests out of src/, so nothing will use it again. Fix: delete `errors` and any imports only it needs. test_util.rs is not in S6's file list, but Decision 5 covers this.
2. [nit] imp_lang/tests/ti/while_update_must_refine_the_state_type.imp:3-6: the log says the `WHILE_PRELUDE` functions were "copied only into the cases whose functions call `add`/`lt`/`ne`/`mod`". This case calls none of them but has all four. `while_state_type_comes_from_init` and `while_bare_name_on_a_tuple_state` call only `lt` but also have all four. It does no harm, but either trim the cases to the functions they use or fix the log line.
3. [nit] imp_lang/tests/ti/while_tuple_patterns_with_wildcards_and_annotations.out: it has one fragment `(usize, usize) = while(`, which `gcd` and `count_up` both produce, so it doesn't tie the check to either fundef. Compiling the case as a `.out` already proves both are accepted. If the fragment is meant to show both, repeat it, as `while_state_of_a_computed_init_is_all_wildcard.out` does.
4. [nit] imp_lang/tests/ti/fold_base_types_differ.imp: the old test put the scalar and the vector `add` in front of every row. This case keeps only the scalar `add`. The diagnostic is the same, so the trim is fine. I mention it only because it is the one case that differs from its source program.

No design-level problems for this step. Like the old test, `while_state_type_comes_from_init` cannot show that "the `while` still has its state type", which its `//!` line claims. An `.err` case cannot assert typed text, so this is not a loss from the migration.

### S7 2026-12-21

Verdict: pass
Tests: `scripts/test.sh` reports 485 unit tests passed, basics ok, cells ok. The golden test passes with `IMP_CASE=cf/` and with `IMP_CASE=dcr/` (56 tests each run). `cargo build -p imp_lang --tests` gives no warnings. There are no pre-existing failures.

I checked every case against the test it replaces (the `Was:` lines). All 8 `constant_fold.rs` and 7 `dead_code_removal.rs` tests are covered by 6 `cf/` and 9 `dcr/` cases, following the plan's case list. Every absence assertion became a negative line, and most cases gained a positive anchor. The two `//@ flags: debug_print` cases use the directive correctly: it is in the header block, after the `//!` lines. I ran `scripts/run.sh` on the flag cases and the projection cases, and the fragments match real consecutive lines of output. No unplanned files were touched by this step. The implementation log lists no deviations, so no question needs to back one.

Findings (most severe first):
1. [severity: test] `imp_lang/tests/cf/projections_are_substituted.out`: one check from the old test is lost. `projection_of_a_tuple_is_substituted` asserted `= (x, y);` on `g`'s output, meaning the tuple survives `CF` in `g`. The merged case's second fragment (`t: (i32, i32) = (x, y);` then `x`) only matches in `h`, so nothing checks `g`'s tuple any more. Suggested fix: make the first fragment two lines, `t: (i32, i32) = (x, y);` followed by `r: i32 = f@0(y);`. This matches the real `CF` output.
2. [severity: nit] `imp_lang/tests/cf/no_fold_by_zero.out`: the captures `{{$A:..}}` and `{{$B:..}}` are bound but never used. Plain `{{_[0-9]+}}` would say the same thing more clearly.
3. [severity: nit] `imp_lang/tests/dcr/tuple_is_live_if_one_projection_is.out`: `{{!}} .1` is broader than the old `!contains(".1;")`. It passes today, but a later output line holding `.1` anywhere (for example a float literal) would make it fail for an unrelated reason. `{{!}} .1;` would keep the old meaning.

### S8 2026-12-21

Verdict: pass

Tests: `scripts/test.sh` gave 474 unit tests passed, basics ok, cells ok. `IMP_CASE=cgl/ cargo test -p imp_lang --test golden` passed (56 tests, 20 `cgl/` cases). `cargo build --tests -p imp_lang` gave no warnings. There are no pre-existing failures.

What I checked:
- **Removed tests:** all 9 IR-text tests are gone from `fundef.rs`, plus `lazy_allocation_only_when_not_closed` (`tensor.rs`), `wrapper_only_for_families_reached_through_it` (`dispatch.rs`) and the IR halves of the 3 split tests in `clone.rs`. Their JIT halves and the Q19 premise guards (`has_dry_run`, the `dispatch.rs` wrapper check) are still there. The `*_panics` tests stay.
- **Plan coverage:** each of the 20 planned `cgl/` cases exists, with a `Was:` line and the planned flags.
- **Faithfulness:** every case matches the assertions of the test it replaces.
  - The fail-kind numbers are written as literals. I checked them against `imp_core/src/rt.rs`: 6 is ShapeOverflow, 7 is OutOfBounds, 8 is CellShape.
  - `literal_length_overflow_checked_without_a_loop` keeps the old "inside the body" scope by putting the multiply and the fail call between the `.body` define and the thunk define. Its negative `{{^loop[0-9]*:}}` is checked over the whole module. That is stricter than the old test, and still holds because `imp.alloc` has no loop labels. I also confirmed in other IR that loop labels look like `loop:` and `loop3:`, so the pattern does not pass trivially.
  - `{{^dry:}}` matches the old `"\ndry"` test, because output lines are trimmed and LLVM keeps the first `dry:` label in each function un-numbered.
  - Every negative case has a matching positive case (the same pattern with the flag on, or another source) showing that its pattern can match. None of the negative patterns can match the runtime `declare` lines.
- **Dropped `ctp/` rows:** the rows for `-> i32[_:_]` are covered by the `cgl/` clone cases, as the S3 log said they would be.
- **Log deviations:** none needs a question. (1) is the correct `cells()` source. (2) is Decision 5. (3) is the verification the Plan asked for. (4) concerns only which positive anchor is used.

Findings:
1. [severity: docs] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/clone.rs:289` (and the doc comments of `dry_run_through_a_wrapper` and `nested_dry_run_and_conditional`): the `///` docs still describe what the IR assertions used to check. They promise things the tests no longer check, such as "a function with no dry run ... requests no clones" and "calls the wrapper's clone". The log notes this, but it was left in place. Since `cgl/` now owns that rule, a reader can wrongly believe the unit test guards it. Fix: say what the run checks (the result shapes), and point to the `cgl/` case for the IR, e.g. "IR: `cgl/shape_and_dry_clones_where_needed`".

### S9 2026-12-21

Verdict: pass
Tests: `scripts/test.sh` gives 461 unit tests passed, basics ok, cells ok. `cargo test -p imp_lang --test golden` gives 56 passed, which includes the `golden` test running all case directories with the 13 `cgrs/` cases. `cargo build -p imp_lang --tests` prints no warnings. No pre-existing failures.

I checked each case against the test it replaces, using its `Was:` line and the old `mod tests` in `git diff HEAD -- imp_lang/src/cg/codegen_ffi.rs`:
- All 13 tests from `codegen_ffi.rs` (8 run with `rs` plus 5 `llvm_*` ones) map one-to-one to the 13 cases in the Plan's table. `mod tests` is removed entirely, and no `codegen_ffi` test name is left anywhere in `imp_lang/src`.
- Every positive assertion is still a fragment, and every `!contains` (`shp` twice, `>= 0`) is now a negative line. The fragments run in order, so the plan order in `multi_udf_family_tests_in_plan_order` and the per-wrapper binding of `data0` in `value_occurrences_read_data` are checked more strictly than the old `find`/`contains` assertions did. In a few places a fragment adds a neighbouring line that the old test did not assert (for example `if shp1.len() == shp0.len() && ...`), which narrows the check without changing its rule.
- The runner fails on a directory that is not a phase name, so `cgrs/` really runs and cannot be skipped silently.
- `cg.rs::test_util::typed` stays, correctly: `dispatch_plan.rs`, `names.rs`, `llvm.rs` and `object.rs` still use it. This matches Decision 5 and the log.
- TODO.md item 1 now says golden cases cover every phase from `PARSE` to `CGRS`. The other TODO.md hunk (relative paths in `run.sh`) comes from the S4 check, not from S9.
- The implementation log says "Deviations: none", and I found none that would need a question.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/cgrs/{aud_result_through_out,one_udf_family,scalar_and_array_positions,value_occurrences_read_data}.imp line 1: the `//!` line is 103 to 109 columns, while the other docs keep to about 100. Several `ti/` cases from earlier steps do the same. Wrap these into two `//!` lines if you want them consistent.

### Feature 2026-12-21

Verdict: changes needed (docs only; the code and the cases are sound)
Tests: scripts/test.sh: 461 unit tests passed, 0 failed; basics ok, cells ok. `cargo test -p imp_lang --test golden`: ok (56 runner tests plus every case). `cargo build --tests`: 0 warnings. No failures, so nothing pre-existing to report.

The checks I ran turned up nothing wrong in these areas:
- **Case counts match the Plan:** ctp 13, atp 10 (9 planned plus the F4 `i32[]` case), lower 27, vi 8, vo 3, dr 1, ti 56, cf 6, dcr 9, cgl 20, cgrs 13.
- **Moved tests are gone:** I grepped `imp_lang/src` for every test named on a `Was:` line. Only the planned survivors are left: the 3 split JIT tests in `clone.rs` and `unproven_shared_variable_is_checked_by_the_wrapper` (kept under Q19 / review F5).
- **Tags:** every new case has a `//!` rule line and a `Was:` line. The one exception is `atp/empty_brackets_are_a_scalar_parameter`, which is a new case added in F4, so it has nothing to trace.
- **Negative lines are not vacuous:** I checked a sample against real output. For example, `{{^dry:}}` does match two lines in the open-cell case.
- **Runner:** directive and negative-line handling in `imp_lang/tests/golden.rs` match the Design and Plan Decisions 1–3, and both have the planned unit tests.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/testing.md:106: "Matching" still says "fragments are maximal runs of non-blank lines". Plan S2 and the Design both ask for "runs of non-blank *positive* lines", and the first negative line ends the last fragment. The glossary (doc/glossary.md:21) already says "positive". As written, a reader could think a `{{!}}` line belongs to the fragment above it. Fix: add "positive", and say that the first negative line ends the last fragment.
2. [docs] /home/jordy/Documents/imp-lang/doc/testing.md:123: this line is 123 columns. It is in the `__parse3`/`PARSE` sentence that S2 edited and was not re-wrapped (line 88 is 102 columns). Several new `//!` lines are also over 100 columns, for example `ti/while_has_the_state_type.imp:7` (125) and 4 `cgrs/*.imp` line 1s (103–109). F4 wrapped only `ctp/` and `atp/`. Fix: re-wrap them.
3. [nit] /home/jordy/Documents/imp-lang/scripts/run.sh:18: for `//@ flags:` with an empty value, `items` is empty, so run.sh compiles silently with no flags (I checked: exit 0). The runner rejects that file with `empty flag list`. F1 made run.sh reject an empty item, and this is the same kind of input. Fix: check whether the directive line is present, not whether `items` is non-empty.
4. [docs] Implementation log, S8: deviations (1) (the `SEL` source in place of `sel`) and (4) (anchoring on `rows`' body) have no matching answered question. Both are small and consistent with the case table's "(`cells()`)". Either record them as a question or rephrase them as readings of the Plan.
5. [design] Some old tests used unordered `contains` checks. They became one fragment per line, and fragments must match in order, for example `cgl/dry_run_through_a_wrapper_calls_its_clones.out` and `cgl/wrapper_only_for_families_reached_through_it.out`. These cases now also pin LLVM's function emission order, which the original tests did not do. That is acceptable, but it should be written down. Either note in doc/testing.md "IR cases" that fragment order follows emission order, or add an unordered-fragment form later and log it in TODO.md.
6. [nit] /home/jordy/Documents/imp-lang/scripts/README.md:31: the `run.sh` entry does not say that it applies `//@ flags` directives.

### F8 2026-12-21

Verdict: pass
Tests: scripts/test.sh: 461 unit tests passed, basics ok, cells ok. `cargo test -p imp_lang --test golden`: ok, nothing failing, pre-existing or otherwise.

All six F8 items are done. Checks:
- (1) The "Matching" section of /home/jordy/Documents/imp-lang/doc/testing.md now says fragments are maximal runs of non-blank positive lines, and that the first negative line ends the last fragment.
- (2) No line in doc/testing.md is over 100 columns. The 4 `cgrs/` line 1s and the two `ti/` `//!` lines are re-wrapped. The `.err` line numbers were shifted by one to match, and the golden tests pass.
- (3) I ran run.sh on test files in the scratchpad:
  - `//@ flags:` exits 1 ("empty item in the flag list").
  - `//@ flags:` followed only by spaces exits 1.
  - `//@ flags: checks,` exits 1.
  - `//@ flags: debug_print ,checks` exits 0 and prints `run.sh: directive flags: debug_print,checks` to stderr.
  The `x` prefix tests whether the directive line is present, as the plan asks.
- (4) Deviations (1) and (4) in the S8 log are rephrased as readings of "(`cells()`)".
- (5) The IR-order note and the matching TODO.md item are added.
- (6) The run.sh entry in scripts/README.md mentions directives.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/tests/ti/while_has_the_state_type.imp:7 is 125 columns. Also over 100: known_shapes_that_differ_match_no_instance.imp:5 (109) and widening_leaves_one_set_of_diagnostics.imp:5 (102), both in the same directory.
   - The plan names while_has_the_state_type.imp as an example, and its long line is this code line, since its `//!` line is already short. "Done when" requires no line over 100 columns.
   - The F8 log leaves these lines on purpose ("Long non-`//!` code lines ... are left as they are"), but there is no answered question for that reading.
   - Fix: wrap the fundef bodies over several lines, or record the reading as a question.
2. [nit] /home/jordy/Documents/imp-lang/scripts/README.md:30, the run.sh row F8 edited, is now 117 columns. It is a Markdown table row, so it cannot be wrapped without changing the table. Several other rows were already over 100. This breaks "no line in the touched files over 100 columns", and the log does not mention it. Fix: say in the log that table rows are exempt, or move the directive note under the table.
3. [nit] /home/jordy/Documents/imp-lang/doc/testing.md, "Matching", first bullet: the reflow left a short line ("The first negative line ends the last fragment. A line matches anywhere") followed by "within one output line". Fix: re-fill the paragraph.
4. [nit] The new run.sh message "empty item in the flag list" is worded differently from the runner's "empty flag list" error, which the plan cites. The behaviour is correct.

### Feature 2026-12-21 (2)

Verdict: pass

Tests: `scripts/test.sh` passes: 461 unit tests, basics ok, cells ok. `cargo test -p imp_lang --test golden` passes all 56 runner tests, which cover the cases in every phase directory. `cargo build --tests -p imp_lang` gives 0 warnings. Nothing failed, so there are no pre-existing failures to mark.

What I checked:
- **Directives** (`directives`, `run_case`) and **negative lines** (`parse_expected`, `match_out`, `match_err`) in `imp_lang/tests/golden.rs` follow every rule in the Design. That includes the `.err` rejection, which wins over the other negative-line checks, and the report that lists every failing negative line.
- **Unit tests:** there is one per rule, and each asserts the exact message.
- **Case counts** match the Plan's case lists: ctp 13, atp 10 (the 9 planned plus the F4 `i32[]` case), lower 27, vi 8, vo 3, dr 1, ti 56, cf 6, dcr 9, cgl 20, cgrs 13.
- **Removed tests:** every test removed from `imp_lang/src` is either named in a `Was:` line or is a planned drop. No helpers are left unused.
- **Negative lines can fail:** I ran each case's source one phase earlier (cf cases at TI, dcr cases at CF, dr at TI). Every negative pattern matched there. I also re-ran each "without the flag" case with the flag added (lower, dcr, cgl debug_print; cgl checks kinds 7 and 8), and each negative pattern then matched. None of them can pass vacuously. The one exception is intended: `cgl/no_cell_check_between_aks_elements` shows no kind 8 call even with `--checks`.
- **`scripts/run.sh`:** an empty `//@ flags:` exits 1. Tab-separated items work. A file without a directive prints nothing extra to stderr. The stderr line is printed as the Design says.
- **Implementation log:** none of the steps lists a deviation that needs approval. Q20 covers the rule that was dropped in S2. The S8 readings were reworded in F8 as asked.

Findings (most severe first):
1. [severity: test] `imp_lang/tests/atp/extents_after_a_subtraction_read_from_the_back.imp`: row 3 of the old `tp.rs::ctp_accepts_items_placed_from_the_back`, `fn f(i32[d:s, 2:t, _] a)`, has no case anywhere. That is a fixed-count segment followed by `_` after a subtracted segment. The `Was:` line names the whole test, so the case looks like full coverage. Suggested fix: add it as a fifth fundef with its own prelude fragment.
2. [severity: test] Plan, `ctp/` "Dropped": the claimed cover for `ctp_accepts_bound_ranks` is the stdlib `add(f64[d>0:shp] a, f64[d>0:shp] b)`. That cover misses two parts of the old source: the fixed-rank parameter `i32[5:u] c`, and the bound wildcard return `i32[d>0:_]` inside a tuple return type. Neither appears in `stdlib/`, in `examples/` (not counting basics and cells), or in any golden case. Rule 4 asks for a named cover. Suggested fix: add one `atp/` or `ti/` accept fundef with that signature.
3. [severity: nit] `scripts/run.sh`: awk stops at the first `//@ flags:` line, so a second one is silently ignored, while the runner rejects it (`directive `flags` given twice`). This is allowed by Decision 4 ("validates nothing else"). It is only worth noting because F1 and F8 already made run.sh mirror two other runner errors.
