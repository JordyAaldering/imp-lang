# Testing

There are three levels of tests. Run all of them with `scripts/test.sh`.

1. **Unit tests** live next to the code in `#[cfg(test)] mod tests`. They test internal
   logic and state that the public API cannot show, such as the spans the parser builds. They
   do not parse and check whole code examples. Use `test_util::run_to` (see
   [conventions.md](conventions.md)) when a unit test needs a snippet.
2. **Golden cases** in `imp_lang/tests/<phase>/` (below) test code snippets through the public
   API: the `show` text at a phase, or the diagnostics.
3. **System tests**: `examples/` and `stdlib/` are compiled by `build.rs` and run. They hold
   only real examples. Behaviour such as number wrapping or selection is tested there.

`cucumber` (Gherkin) was considered for the snippets and rejected: almost every test is
"source to printed output or diagnostic", which golden files express directly, without an
async runtime, `harness = false`, or Gherkin's `|` clashing with IMP closures. See
[design/scp-integration-tests.md](design/scp-integration-tests.md).

## Golden cases

The runner is `imp_lang/tests/golden.rs`. Each directory `imp_lang/tests/<phase>/` is named
after a phase's lowercase `-b` name (`scp`). A directory there whose name is not a phase is a
discovery error. Plain files other than `golden.rs` are ignored by the walker, but Cargo builds
any `*.rs` among them as its own test target. A **golden case** is a file `<case>.imp` with
exactly one **expected file**:

- `<case>.out`: compilation stops at `<phase>` without errors. The file holds fragments of
  the `show` text.
- `<case>.err`: compilation fails at or before `<phase>`. The file holds the diagnostic
  summary.

One rule per case. Start the `.imp` file with a `//!` line that states the rule. Every case is
compiled with `validate` on. A validator failure, a panic, a wrong expected-file kind or a
mismatch fails that case only, and all failures are reported together. A file with another
extension, an orphan, a dotfile or a subdirectory in a phase directory is an error.

Run with `cargo test -p imp_lang --test golden`. `IMP_CASE=<phase>/<substr>` keeps only the
cases whose `<phase>/<stem>` contains the text. A run with no cases fails, so a typo is not a
silent pass. Look at the actual text with `scripts/run.sh <case>.imp <PHASE>`.

### The diagnostic summary

An `.err` file is matched against this text, per diagnostic, with a blank line between
diagnostics:

```
message
  at L:C `span text`
  label at L:C `span text`: label message
```

`L` and `C` are 1-based; `C` counts characters. In the span text `\`, `` ` `` and tab are
escaped, and a newline is written `\n`. An empty span prints as ` `` ` at its position. A span at
the end of input sits just past the last character, so after a final newline it is at `L+1:1`
(see `tests/parse/unexpected_end_of_input.err`).

### Pattern syntax

Every non-blank line is a pattern. Whitespace is normalised on both sides: runs collapse to
one space, and leading and trailing whitespace is dropped (write `\x20` in a regex to match
a space at an end). Text is literal, so `[[` and `(` need no escaping. Regexes
(`fancy-regex`) go in `{{ }}`:

- `{{re}}` matches the regex `re`;
- `{{$N:re}}` matches `re` and captures it as `N` (`[A-Za-z_][A-Za-z0-9_]*`), once per file;
- `{{$N}}` matches the text that `N` captured, on the same line or an earlier one.

Spaces just inside `{{ }}` are trimmed, but not between `$` and the name. A pattern ends at
the first `}}`. Errors in a pattern (unterminated `{{`, bad name, a name bound twice or used
before it is bound, a regex that does not compile) fail the case with the line number of the
expected file.

Two traps:

- `{{$A}}` does not check where a name ends: `A` bound to `_t1` also matches the start of
  `_t12`. Follow a use with a delimiter, or with `{{\b}}`.
- A `{{re}}` must not contain named groups, which can clash with the captures.

### Matching

- `.out`: fragments are maximal runs of non-blank lines, in order. A line matches anywhere
  within one output line (a substring). The lines of a fragment match consecutive output
  lines. Each fragment starts at the earliest line after the previous fragment; earlier
  fragments are never revisited. A file without fragments is an error.
  A capture inside an optional group (`{{$A:x}}?`) that does not take part is never bound,
  so a later `{{$A}}` fails at match time, not as a static case error.
- `.err`: blank lines are dropped on both sides. The line counts must be equal and each
  pattern must match its summary line fully, so every diagnostic is listed, in order.

### Writing an expected file

There is no bless mode. Run `scripts/run.sh <case>.imp <PHASE>`, keep only the lines that
show the rule the case is named for, and replace fresh names (`__parse3`, the form `SCP` produces) with captures. Check
that the output really shows the rule. If it does not, the compiler is wrong, so do not copy
it. For `.err`, write the summary from the position and the source text.
