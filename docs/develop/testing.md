# Testing

There are three levels of tests. `scripts/test.sh` runs the unit tests and the golden cases.

1. **Unit tests** live next to the code in `#[cfg(test)] mod tests`. They test internal
   logic and state that the public API cannot show, such as the spans the parser builds. They
   do not parse and check whole code examples. Use `test_util::run_to` (see
   [Code conventions](conventions.md)) when a unit test needs a snippet.
2. **Golden cases** in `imp_lang/tests/<phase>/<pass>/` (below) test code snippets through the
   public API: the `show` text after a pass, or the diagnostics.
3. **System tests**: `examples/` and `stdlib/` are compiled by `build.rs` and run, with
   `scripts/test-stdlib.sh`. They hold only real examples. Behaviour such as number wrapping or
   selection is tested there.

## Golden cases

The runner is `imp_lang/tests/golden.rs`. Each **pass directory** is named after a pass, with
`::` as `/`: `imp_lang/tests/<phase>/<pass>/` (`typecheck/type_infer/`), or
`imp_lang/tests/<phase>/` for a phase with one pass (`parse/`). A case file directly in the
directory of a phase with several passes (`typecheck/<case>.imp`) stops after the last pass of
the phase, as `-b typecheck` does. A directory whose name is not a
phase, or a subdirectory of a phase directory that is not one of its passes, is a discovery
error. Plain files other than `golden.rs` are ignored by the walker, but Cargo builds
any `*.rs` among them as its own test target. A **golden case** is a file `<case>.imp` with
exactly one **expected file**:

- `<case>.out`: compilation stops after the pass without errors. The file holds fragments of
  the `show` text, then optional negative lines.
- `<case>.err`: compilation fails at or before the pass. The file holds the diagnostic
  summary.

One rule per case. Start the `.imp` file with a `//!` line that states the rule. Every case is
compiled with `validate` on and its directive flags (below). A bad directive, a validator
failure, a panic, a wrong expected-file kind or a mismatch fails that case only, and all
failures are reported together. A file with another extension, an orphan, a dotfile or a
subdirectory in a pass directory is an error.

Run with `cargo test -p imp_lang --test golden`. `IMP_CASE=<dir>/<substr>` keeps only the
cases whose `<pass directory>/<stem>` contains the text. A run with no cases fails, so a typo is not
a silent pass. Look at the actual text with `scripts/run.sh <case>.imp <pass>`.

### Directives

A **directive** is a line `//@ <key>: <value>` in the header block of the `.imp`: the run of
lines from line 1 that start with `//` in column 1. It may sit before or after the `//!`
line. The only key is `flags`, a comma-separated list of `checks`, `debug_print` and `stats`,
which set the compiler flags `--checks`, `--debug-print` and `--stats` for that case:

```
//! `debug_print` is kept with the flag.
//@ flags: debug_print
```

The runner rejects, as a case failure `directive: line N: ...`: a directive outside the
header block (including an indented one), one not written exactly as `//@ <key>: <value>`
with a key of `[a-z_]+`, an unknown or repeated key, an empty flag list or item, and an
unknown or repeated flag. `scripts/run.sh` reads the same line and passes the flags, so
it reproduces the case; it validates nothing else.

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

A line that starts with `{{!}}` is a **negative line**: the rest of the line is a pattern that
must match no line of the output (`{{!}} call void @imp_rt_debug_print(`). It is for absence.
Negative lines come after every positive line (a positive line after one is an error), may not be
empty, and may use captures that positive lines bind, but cannot define their own. They are only
allowed in `.out`. `{{!}}` anywhere else in a line is an error, so is `{{ ! }}`; a plain `!`
is literal.

Spaces just inside `{{ }}` are trimmed, but not between `$` and the name. A pattern ends at
the first `}}`. Errors in a pattern (unterminated `{{`, bad name, a name bound twice or used
before it is bound, a regex that does not compile) fail the case with the line number of the
expected file.

Two traps:

- `{{$A}}` does not check where a name ends: `A` bound to `_t1` also matches the start of
  `_t12`. Follow a use with a delimiter, or with `{{\b}}`.
- A `{{re}}` must not contain named groups, which can clash with the captures.

### Matching

- `.out`: fragments are maximal runs of non-blank positive lines, in order. The first negative
  line ends the last fragment. A line matches anywhere
  within one output line (a substring). The lines of a fragment match consecutive output
  lines. Each fragment starts at the earliest line after the previous ordered fragment;
  earlier fragments are never revisited. An **unordered fragment** (below) is the exception.
  Then each negative line is tried against every output line,
  with the final captures. If a fragment fails, only that is reported. Otherwise the report
  lists every negative line that matched (`negative line N `text` matches output line M
  `out``), then the numbered output. A file without positive or negative lines is an error;
  one with only negative lines is valid.
- **Unordered fragment**: a fragment whose first line starts with `{{*}}` matches at the
  earliest start from output line 1, wherever the other fragments matched (it may overlap
  them), and does not move the start of the next ordered fragment. Its lines are still
  consecutive. Captures still carry over in file order, so a capture an unordered fragment
  binds is usable by every later line. `{{*}}` on any other line, on a negative line,
  followed by nothing, or in an `.err` file is an error.
- `.err`: blank lines are dropped on both sides. The line counts must be equal and each
  pattern must match its summary line fully, so every diagnostic is listed, in order. A
  case lists every diagnostic, one rule per case, not one diagnostic.

### Writing an expected file

There is no bless mode. Run `scripts/run.sh <case>.imp <pass>`, keep only the lines that
show the rule the case is named for, and replace fresh names (`parse'3`, the form `parse`
produces) with captures. Check that the output really shows the rule. If it does not, the
compiler is wrong, so do not copy it. For `.err`, write the summary from the position and the
source text.

For IR (`codegen/llvm`) cases, capture the value names (`%{{$V:[0-9]+}}`, then `%{{$V}}`) and keep
only the instructions that show the rule. A negative line for a call must match the `call`,
not the name, because the runtime `declare` lines are always present.

Fragments match in order, so an IR case also pins the order in which LLVM emits the functions.
Make a fragment whose position is not part of the rule unordered: start its first line with
`{{*}}` (see `tests/codegen/llvm/bool_is_zeroext_in_the_thunk_only.out`).
