# tensor-brackets

**Stage:** done

> Note: the `let` syntax changed in the while feature (`doc/design/while.md`, Q13, Q14). A tuple
> pattern needs parentheses (`let (a, b) = e;`) and a type comes before the name (`let T y = e;`).
> `let` examples in this historical design may still use the old forms `let a, b = e;` and
> `let y: T = e;`.
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

A purely syntactic change to the tensor comprehension. It is written in square brackets
`[ ]` instead of braces `{ }`, and the range follows a `:` instead of a `|`:
`[a[iv] : iv < shp]`. A comprehension then looks like the array it builds, and `{` and `|`
are freed for closure bodies and parameters (closures Q6). Semantics, typing and the AST do not change.

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] Should the old syntax `{ e | ... }` get a targeted error message? (asked in:
  design) → No. "No specific error needed when the old syntax is used." It gets the generic
  parse error.
- Q2 [answered] `:` gets a third meaning, next to "has type" (`let x: i32`) and "segment"
  (`usize[d:shp]`). Acceptable? (asked in: design) → Yes. The contexts never overlap, so the
  parse is unambiguous. Raised as pushback; the user kept `:`.
- Q3 [answered] Spacing? (asked in: design) → "No space after the `[` and before the `]`",
  spaces around `:`: `[a[iv] : iv < shp]`.
- Q4 [answered] How do the printers lay out a comprehension with several partitions or with
  statements? (asked in: design) → Range on the same line as the result. One partition without
  statements is one line. Otherwise block layout: `[` and `]` on their own lines, each partition
  one level deeper, its statements at that same level.
- Q5 [answered] Rewrite finished design docs (tensor-partitions, fold-array, ...) to the new
  syntax? (asked in: design) → No, they record past decisions. Update the living docs
  (`doc/*.md`, the glossary, the open closures doc) and code comments only.
- Q6 [answered] Does the printer layout (Q4) also apply to migrated hand-written sources?
  (asked in: design review) → Printers only. Migration swaps the delimiters and keeps each
  source's own layout.
- Q7 [answered] How does the flat-form printer show the typed index, now that `:` separates
  the range? (asked in: design review) → Drop the type: `[x : iv < _1]`, as in the parse form.
  *Revised in refine (plan review finding 1):* the type would then be visible nowhere in `-b`/`-d`
  output. → Parenthesise it: `[x : (iv: usize[1]) < _1]`. Without a type (untyped flat form),
  `iv` prints bare.
- Q8 [answered] A blank line between partitions that have statements in the block layout?
  (asked in: design review) → No.
- Q9 [answered] Stage the switch with both syntaxes parsing for a while, or in one step?
  (asked in: refine) → One switch. Recommended was a transition; the user accepted one large
  step.
- Q10 [answered] Keep the `|` token (`Bar`) for closures, or remove it? (asked in: refine) →
  Remove it. Closures add it back.

## Design

### Syntax

```bnf
<tensor>    = "[" <partition> (";" <partition>)* "]"
<partition> = <body> ":" (<expr> "<=")? <index> "<" <expr>
<index>     = <id> | "[" (<id> ("," <id>)*)? "]"
```

Only the delimiters change. Everything else is as in tensor-partitions: `<body>` is zero or
more `let` statements followed by the result, `;` separates partitions with no trailing `;`,
and an index vector `[i, j]` is sugar.

```imp
[a[iv] : iv < shp]
[arr[i] * arr[j] : [i,j] < [n,n]]
[a[i]     : i < [n];
 b[i - n] : [n] <= i < [n + m]]

fn stencil(f64[2:shp] arr, f64[n,n] w) -> f64[2:shp] {
    let r = n / 2;
    [
        sum([w[ov] * arr[iv + ov - r] : ov < [n,n]])
            : [r,r] <= iv < shp-r;
        arr[iv]
            : iv < shp
    ]
}
```

### Array literal or comprehension

Both start with `[`. A reader and the parser tell them apart as follows:

- `[]` is the empty array literal.
- `[` followed by a statement (`let` or `debug_print`) is a comprehension, because an array
  element cannot start with a statement.
- Otherwise, after the first expression, `:` makes a comprehension and `,` or `]` an array
  literal. `[x]` is a one-element array, `[x : i < n]` a comprehension.

The choice is made once, after the first element. So `[a, b : i < n]` (a `:` after several
elements) and `[x :]` are errors, reported with the generic parse error like the old syntax.

This is unambiguous because no expression contains a bare `:`. Inside a body, `:` occurs only
after `let x` (an annotation), which the `let` already introduces. A selection `a[e]` stays a
selection, because there `[` follows an expression. This is a constraint on future syntax: an
expression form with a bare `:`, such as a type ascription `e : T`, would make it ambiguous.
Closure parameter annotations do not conflict, since they are written `|i32 a|` (closures Q3). Nesting works as expected:
`[[a[i, j] : j < [m]] : i < [n]]`.

Readability: the reader learns that `[` starts a comprehension only at the `:`, which can be
several lines on in a long body. Haskell's `[e | x <- xs]` has the same property. Putting
`: range` on its own line, as in the stencil above, helps.

### Old syntax

`{ e | iv < n }` is no longer an expression. It is reported with the parser's generic error at
the `{` (Q1). Closures may later use `{` for a block body (closures Q6).

### Printed form

The `-b`/`-d` printers of both AST forms follow the new syntax (Q3, Q4):

```imp
[a[iv] : iv < shp]

[
    1 : i < [2];
    2 : i < [4]
]

[
    0 : [1] <= i < [n];
    let x = add(i, 1);
    x : i < [n]
]
```

Hand-written sources are not bound by this layout (Q6). The flat form no longer prints the
type of `iv` in parentheses (Q7): `[x : (iv: usize[1]) < _1]`, not
`[x : iv: usize[1] < _1]`. Without a type, as before type inference, it is `[x : iv < _1]`. There is no blank line
between partitions (Q8).

### Semantics, typing, host language

Unchanged. See tensor-partitions.

### Interaction with existing features

- **Array literals**: unchanged. They share the opening `[`, see above.
- **closures** (in design): removes the clash behind its Q6. `{` after `|...|` is no longer a
  comprehension, so a block body becomes possible. Whether to allow it stays closures' decision.
  A `|` in a comprehension body is no longer next to a `|` separator.
- **Type patterns**: `:` in `usize[d:shp]` is in a type, never in an expression (Q2).
- **Step and width** (tensor-partitions Q4): still fit after the range,
  `[e : iv < ub step s]`.

### Migration

The old syntax stops parsing, so everything written in it moves to the new syntax, as part of
this feature:

- IMP sources: `stdlib/src/stdlib.imp`, every `examples/*/src/*.imp`, and
  `imp_lang/tests/snapshot/codegen.imp`. Only the delimiters change, the layout stays (Q6).
- IMP source embedded in Rust tests, and the expected printer output in Rust tests (among others
  in `parse.rs`, `lower.rs`, `ast/show.rs`).
- Code documentation that shows the syntax: the bnf doc comments in the parser, `//!` headers
  (e.g. `ast/show.rs`), and `///` docs on the tensor nodes.
- Living docs: `doc/tensor.md`, the glossary entries Tensor comprehension, Partition and Range,
  and the other `doc/*.md` notes that show a comprehension (fold, generics, intrinsic,
  module-boundaries). In the open `doc/design/closures.md`: a note at Q6 that the clash is gone,
  and the comprehension examples. Finished design docs stay unchanged (Q5).

### Alternatives considered

- *Keep `{ | }`*: blocks `{` for closure bodies and reads less like an array.
- *`[e | range]`* (Haskell): keeps `|`, which closures use for parameters.
- *A keyword* (`[e for iv < n]`): longer, and adds a keyword. Not proposed by the user.

## Plan

### Decisions

- **No AST, phase or traversal change.** Only `SCP` (parser) and the `show` methods of
  `ParseTensor`, `ParsePartition`, `Tensor` and `Partition` change. No runtime or host change.
- **One switch (user's choice).** The parser stops accepting `{ | }` in the same step that adds
  `[ : ]`, migrates every source and test, and changes the printers (S2). There is no temporary
  dual grammar. S2 is large (roughly 300+ lines, mostly mechanical), accepted by the user. A pure
  refactor of the parser goes before it (S1), and comments and living docs after it (S3), to
  keep S2 as small as possible.
- **`parse_bracket` replaces `parse_array`.** `parse_expr` sends `[` to `parse_bracket`:
  1. `[` then `]`: the empty array literal.
  2. Parse zero or more statements (`parse_stmts`, see below), then one expression `e`.
  3. If there were statements, or the next token is `:`: a comprehension. The first body is
     `{stmts; e}`, then `:` and the range (`parse_range`), then `;`-separated partitions, then
     `]`.
  4. Otherwise an array literal: `e`, then `,`-separated expressions, then `]`. This is the
     same result as `parse_array` today, for every array literal: same elements, same span
     (`[` to `]`), and the same handling of `,`. A trailing `,` is an error, as today
     (`parse_items_enclosed`).

  The choice is made once (Design). `[a, b : i < n]` fails at `:` with the generic error for an
  unexpected token, and `[x :]` fails in the range.
- **Splitting `parse_body` and `parse_partition`.**
  - `parse_stmts`: the statement loop of `parse_body`, extracted. `parse_body` = `parse_stmts`
    + result + its `=`/`,`/`:` diagnostic, unchanged for fundef and cond bodies.
  - A comprehension body is `parse_stmts` + `parse_expr`, **without** that diagnostic, since `:`
    legitimately ends it. A misplaced `=` or `,` in a comprehension body gets the generic error.
  - `parse_range(body)`: everything after the separator, from today's `parse_partition`
    (bounds, `<`/`<=`, index-vector sugar).
  - `parse_partition`: a comprehension body, then `:`, then `parse_range`. Used for the second
    and later partitions. `parse_tensor` (the `{` entry point) is removed.
- **Token `Bar` is removed (user's choice).** The lexer drops `'|' => Bar` and the variant. A
  lone `|` then gets the lexer's error for an unknown character, and `||` stays `Or`. Closures
  will add a token back.
- **Printers (Q3, Q4, Q7, Q8).** Both forms get the same layout:
  - One partition without statements: `[` result ` : ` range `]`.
  - Otherwise: `[`, newline. Then, one level deeper, each partition's statements (each prints
    its own indent and newline, as in a block), then indent, result, ` : `, range, `;` except
    after the last partition, newline. Then the outer indent and `]`.
  - `ParseTensor::show` / `Tensor::show` choose the layout and write `[`, `]`, the newlines, the
    `;` and the level (`p.nested` around all partitions in the block layout). In the one-line
    layout they write `[`, the partition, `]`.
  - `ParsePartition::show` / `Partition::show` print only: each statement (which writes its own
    indent and newline), then `p.indent()`, the result, ` : `, the range. In the one-line
    layout the partition has no statements, and `p.indent()` is skipped. A flag or a separate
    helper decides this; the implementer may choose. In the block layout a partition without
    statements gets its indent from that same `p.indent()`.
  - They no longer call `Block::show` (which writes a leading space or newline). `Block::show`
    is unchanged for fundefs and conds.
  - The flat form prints `iv` as `(name: T)` when the invariant gives it a type, else as the
    bare name (Q7). That is `p.typed_var`, wrapped in parentheses when it differs from
    `p.var`.
- **Spans move.** Diagnostics that point into a comprehension shift columns when a source
  migrates. This is expected in snapshot diffs and in tests that check spans.

### Phase headers

`SCP` (`imp_lang/src/parse.rs`), the Examples line becomes:

```text
[e : [i, j] < ub]            // [let i = @selVxA([0], __parse1); let j = @selVxA([1], __parse1); e : __parse1 < ub]
```

and the Edge cases get one bullet:

```text
- `[` starts an array literal or a comprehension. After `[`, a statement, or a `:` after the
  first expression, makes a comprehension; `[]`, `,` or `]` an array literal. The choice is made
  once, so `[a, b : i < n]` is an error.
```

`ast/show.rs` `//!` header: replace the sentence on blocks with: "A block without statements
stays on one line. Otherwise the statements are indented and the closing `}` gets its own line.
A comprehension prints as `[e : iv < n]` when it has one partition without statements, and
otherwise with `[` and `]` on their own lines and one partition (statements, then
`result : range`) per level-deeper line."

### Test plan

- S1: none new. It is a refactor, and the existing parser tests pass unchanged.
- S2, parser unit tests in `parse.rs` (parse, then `show_parse` or the parse-form structure):
  `[]`, `[x]`, `[x, y]`, `[x : i < n]`, `[let y = i; y : i < n]`, `[debug_print(x); x : i < n]`,
  a later partition with statements, `[[a : j < m] : i < n]`, `[x : [r, r] <= iv < shp - r]`,
  `[x : [i, j] < [n, m]]` (index-vector sugar), `[x : [] < []]` (rank 0 through the sugar),
  `[[1, 2] : i < [3]]` (an array literal as the first body), the Design's stencil, and the
  errors `[a, b : i < n]`, `[x :]`, `[x : i < n;]` (trailing `;`), `[let y = 1; y]` and
  `[let y = 1; y, 2]` (statements without `:`), `{ 1 | i < [3] }` (Q1), and a lone `|`.
- S2, printer tests: the three Printed form examples of the Design in the parse form, and a
  typed flat-form comprehension, showing `(iv: T)`. All other existing tests are migrated and
  pass. `tc/type_infer.rs` `comprehension_with_several_partitions` keeps checking each `iv`'s
  type, now as `(i: usize[1]) < _2;` and `(j: usize[_]) < t`. The expected typed output in
  `ast/show.rs` changes the same way.
- `scripts/snapshot.sh`: take a baseline before S1. After S1, `diff -r` against it is empty.
  After S2 a full diff touches almost every file, so check this instead: the `--- exit N`
  line of every file, and every `.cgl` and `.cgrs` file (LLVM IR and Rust wrapper, with and without `.dp`), are
  identical to the baseline. Read the diff of the other phases for one or two programs only.

### Steps

- [x] S1: Refactor the parser, with no change in behaviour. Take the snapshot baseline first.
  Extract `parse_stmts` from `parse_body`, and `parse_range` from `parse_partition`. Files:
  `imp_lang/src/parse/parser.rs`. Done when: `scripts/test.sh` passes and the snapshot diff
  against the baseline is empty.
- [x] S2: Switch to the new syntax. In order of review:
  1. Lexer: remove `Bar`.
  2. Parser: `parse_bracket` replacing `parse_array`, drop the `LBrace` branch and
     `parse_tensor`, `parse_partition` with `:`, and update the bnf doc comments.
  3. Printers: both forms' `show` and their `///` docs, `iv` without its type in the flat form.
  4. `//!` headers of `SCP` and `ast/show.rs` (see Phase headers).
  5. New parser and printer tests (Test plan).
  6. Migration, delimiters only, keeping each source's layout (Q6): `stdlib/src/stdlib.imp`,
     `examples/*/src/*.imp`, `imp_lang/tests/snapshot/codegen.imp`, the IMP source and the
     expected printer output in Rust tests (`parse.rs`, `lower.rs`, `ast/clone.rs`,
     `ast/show.rs`, `tc/type_infer.rs`, `opt/dead_code_removal.rs`, `cg/llvm/tensor.rs`,
     `cg/llvm/clone.rs`, `cg/llvm/fold.rs`, `cg/llvm/dispatch.rs`, and any others
     `scripts/test.sh` turns up).

  Files: `imp_lang/src/parse/lexer.rs`, `imp_lang/src/parse/parser.rs`, `imp_lang/src/parse.rs`,
  `imp_lang/src/ast/node/tensor.rs`, `imp_lang/src/ast/show.rs`, and the migrated files above.
  Done when: `scripts/test.sh` passes, the snapshot check of the Test plan holds, and
  `grep -rnE '\{ [^}|]* \| [^|]*<' --include=*.imp --include=*.rs stdlib examples imp_lang`
  finds no comprehension (it may match Rust closures such as `|a, b| a < b` in `driver.rs` and
  `cg/llvm/fundef.rs`, which stay).
- [x] F1: Fixes from the S2 check report. Docs only, no code changes:
  1. S2 log: correct the line saying mandelbrot's `cat` "keeps `[ `". It is in block layout,
     from the user's own concurrent edits to `examples/mandelbrot/src/mandelbrot.imp`.
  2. `TODO.md`: add that `parse_expr` returns right after `parse_bracket` without continuing
     into binary or postfix operators, so `[a : i < n][k]` and `[n] + 1` do not parse
     (`shp - [1, 1]` does). Already true before this feature.
  3. S3 below: name `imp_lang/src/ast/node/tensor.rs` (the `//!` header and struct `///`
     docs, lines 1, 15, 30) and `ast/clone.rs` in its list of comments to update.

  Files: `doc/design/tensor-brackets.md`, `TODO.md`.
  Done when: the three edits are made. No build needed.
- [x] S3: Comments and living docs. The `//` and `///` comments that still show the old syntax
  (e.g. `ast/node/block.rs`, `tc/rules.rs`, `cg/llvm/tensor.rs`, `ast/clone.rs`, and
  `ast/node/tensor.rs`: its `//!` header and struct `///` docs, lines 1, 15, 21, 30, 36). `doc/tensor.md`,
  `doc/glossary.md` (Tensor comprehension, Partition, Range), `doc/fold.md`,
  `doc/generics.md`, `doc/intrinsic.md`, `doc/module-boundaries.md`, `doc/architecture.md` if it
  shows the syntax, `TODO.md`, and `doc/design/closures.md` (a note at Q6 that the `{` clash is
  gone, and that `|` needs a token again; plus its comprehension examples). Not the finished
  design docs (Q5). Files: those listed. Done when: `grep` finds the old syntax only in finished
  design docs.
- [x] F2: Fix from the S3 check report. Docs only, no code changes. In `doc/tensor.md`, add a
  short paragraph, taken from the Design's "Array literal or comprehension" section, saying
  that `[x]` is a one-element array, `[x : i < n]` is a comprehension, and `[a, b : i < n]` is
  an error. Files: `doc/tensor.md`. Done when: the paragraph is there and matches the Design.
  No build needed.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-17

Verdict: revise (small; the language change itself is sound)

Findings (most important first):

1. [gap] Q5 and "Old syntax": the doc says which docs get rewritten, but not that every IMP source has to move to the new syntax. That covers the 12 `.imp` files in stdlib/ and examples/ (basics, cells, conway, mandelbrot, matmul, nbody, stencil, ...) and the IMP strings embedded in Rust tests (imp_lang/src/parse.rs:117-144 and :293, imp_lang/src/lower.rs:477/501/525, the expected printer output in imp_lang/src/ast/show.rs:506/523/794/883). Once the old syntax stops parsing, all of these break. Suggested change: add a "Migration" subsection that lists these, plus the `//!` header in ast/show.rs:29-30 and the bnf docs in scp/parser.rs, as part of the feature.
2. [ambiguity] Q4 vs the stencil example and the "Readability" paragraph: Q4 says "range on the same line as the result", but the design's stencil example puts `: range` on its own line and recommends doing that. One implementer could take the Q4 rule to cover hand-written sources being migrated; another could keep the stencil as shown. Suggested change: say explicitly whether Q4 governs only the printers or also the house style for stdlib/examples. If it covers both, reformat the stencil example to match.
3. [usability] Printed form, flat form: with the typed index the printer gives `[x : iv: usize[1] < _1]`, and with a lower bound `[x : _1 <= i: usize[1] < _1]`. Two colons with different meanings sit next to each other, which reads badly in `-b`/`-d` output. Suggested change: decide the flat-form rendering now. Options are to drop the type or move it elsewhere, e.g. `[x : iv < _1]` with the type shown on a `let`-like line, or `(iv: usize[1])`.
4. [risk] "no expression contains a bare `:`": this holds today, since `:` is only parsed in parse_lhs and in axis patterns. Closures Q4 (parameter annotations, `|a: f64| ...`) is still open, though. Suggested change: note that a closure parameter annotation stays unambiguous only because it sits inside `| |`, and add that as a constraint in closures.md so a later unbracketed annotation or ascription form does not break this rule.
5. [gap] Array literal vs comprehension: the doc does not cover misuse such as `[a, b : i < n]` (a comprehension after several elements) or `[x :]`. Q1 settles the old syntax, but say that these also get the generic parse error. Then the implementer does not need to decide whether the `,`/`:` decision happens only after the first element.
6. [nit] Printed form block layout: in the multi-partition example, a partition's `let` statements come right after the previous partition's `;`, at the same indentation as that partition's result. It is legal, but a reader may attach `let x` to the partition above. Consider a blank line between partitions that have statements, or accept this as is.
7. [nit] Glossary entries for Tensor comprehension and Partition (doc/glossary.md:181,187) and doc/tensor.md are listed under Q5 only in general terms. Name them explicitly in the Interaction or Migration section.

Questions for the user:

- Does "range on the same line" (Q4) also apply to the migrated stdlib/examples sources, or only to the printers?
- How should the flat-form printer show the typed index now that `:` also separates the range?

Resolution:

1. Accepted: new Migration subsection.
2. Printers only (Q6). The stencil example stays as written.
3. The flat form drops the type of `iv` (Q7).
4. Partly wrong: closures Q3 already settled annotations as `|i32 a|`, with no `:`. The general
   constraint (no bare `:` in expressions) is now stated under "Array literal or comprehension".
5. Accepted: the choice is made after the first element, and misuse gets the generic error.
6. No blank line (Q8).
7. Accepted: named in Migration.

### Plan review 2026-12-17

Verdict: revise

Findings (most important first):

1. [gap] Plan, Printers / Test plan (Q7): `imp_lang/src/tc/type_infer.rs:877-878` asserts that the printed text contains `| i: usize[1] < _2;` and `| j: usize[_] < t }`. This test checks which type TI infers for `iv`. If the flat printer drops `iv`'s type, the test can no longer check that, and nothing else in `-b` output shows it. The plan says only "migrated and pass", so the implementer will either delete the check or weaken it. Suggested change: S2 rewrites this test to read `iv`'s type from the typed AST or its type table directly, and the plan names that test explicitly. Also note that `ast/show.rs:794` and `:883-886` hold typed-`iv` expected output that changes.
2. [ambiguity] Plan, parse_bracket step 4: "If `parse_array` accepts a trailing `,`, `parse_bracket` does too." This is already decided by the code. `parse_array` uses `parse_items_enclosed`, which does not accept a trailing `,`. Say so and drop the conditional.
3. [gap] Plan, Test plan: some error cases are missing. Add `[let y = 1; y]` (statements but no `:`, which errors at `]`) and `[let y = 1; y, 2]`. Add the positive case `[[1, 2] : i < [3]]`, where the first element is an array literal and is then followed by `:`. Add rank 0 through the sugar, `[x : [] < []]`, which now goes through the `[]` branch of `parse_bracket`.
4. [ambiguity] Plan, Printers: the plan says partitions print their own statements and result, but not which node decides between the one-line and block layout or writes the `[` / `]` lines and the per-partition indent. Today `ParseTensor::show` writes a later partition's indent and the partition writes its own. State that `Tensor::show` / `ParseTensor::show` choose the layout and the indent level (via `p.nested`), and that the partition prints only `stmts; indent result : range`. Say how a partition in the block layout with no statements gets its indent.
5. [risk] Plan, S2 "Done when", snapshot diff: once every source has been migrated, the diff covers nearly every file, so "shows only the expected changes" cannot be checked by hand. Suggest regenerating the S1 baseline from sources that were migrated mechanically, or giving a concrete filter, e.g. ignore lines that differ only in comprehension delimiters or span columns.
6. [nit] Plan, S2 migration list: `driver.rs` and `cg/llvm/fundef.rs` match an old-syntax grep, but only on closure-like `|a, b| a < b` Rust code. No change is needed there, so the "grep finds no `{ .. | .. }`" criterion should give a pattern that skips Rust closures.
7. [nit] Plan, S3: TODO.md lines 121-141 contain old-syntax examples. The plan lists TODO.md, which is good. There is no `tutorial/` directory despite CLAUDE.md naming one, so nothing to migrate there.

Questions for the user:

- With `iv`'s type gone from the flat printer (Q7), is there still a way, such as `-d tc`, to see the inferred type of an index vector when debugging? If not, is losing that acceptable?

Resolution:

1. Accepted, and Q7 revised: the type stays, in parentheses, `(iv: T)`. The test keeps its
   text check in the new form. Design and Plan updated.
2. Accepted: a trailing `,` stays an error, as stated.
3. Accepted: the cases are added to the Test plan.
4. Accepted: Printers now say which node does what.
5. Accepted: S2 checks exit codes and the LLVM IR against the baseline instead of reading the
   full diff.
6. Accepted: S2 names a grep pattern and the expected Rust closure matches.
7. No change needed: TODO.md is already in S3.

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: `imp_lang/src/parse/parser.rs`. Tests: 598 unit tests passed, basics ok, cells ok;
`scripts/snapshot.sh` diff against the pre-S1 baseline is empty.
Deviations: none. `parse_partition` keeps its `|` for now and calls `parse_range`; S2 swaps
the separator.

### S2
Files: `imp_lang/src/parse/lexer.rs`, `imp_lang/src/parse/parser.rs`, `imp_lang/src/parse.rs`,
`imp_lang/src/ast/node/tensor.rs`, `imp_lang/src/ast/show.rs`; migrated: `stdlib/src/stdlib.imp`,
`examples/{basics,cells,conway,mandelbrot,matmul,nbody,stencil}/src/*.imp`,
`imp_lang/tests/snapshot/codegen.imp`, and the tests in `lower.rs`, `ast/show.rs`,
`tc/type_infer.rs`, `opt/dead_code_removal.rs`, `cg/llvm/{tensor,clone,fold,dispatch}.rs`.
Tests: 619 unit tests passed, basics ok, cells ok. Snapshot against a baseline taken before S2
(HEAD, S1 committed): every `--- exit N` line is identical; every `.cgl`/`.cgrs` file is
identical except mandelbrot's, whose (unchanged) error moves from line 85 to 87 because of
edits to `mandelbrot.imp` made outside this step while it ran.
Deviations:
- `ast/show.rs` header: the typed-`iv` example in the first paragraph also became
  `(iv: usize[1]) < _5` (Q7), next to the planned sentence on blocks.
- Migration of the multi-line two-partition `cat`s: no space after `[` (Q3), and the second
  line moved one column left to keep the alignment. Commented-out comprehensions in
  `stdlib.imp` are migrated too, so the "Done when" grep finds none. The `cat` and
  `gen_complex_array` in `mandelbrot.imp` are in block layout (`[` and `]` on their own
  lines). That comes from the user's own concurrent edits to that file, not from this step.
- rustfmt reformatted a few test asserts in `cg/llvm/clone.rs` and `cg/llvm/tensor.rs`, now
  that the shorter source strings fit (what the format hook does).

### F1
Files: `doc/design/tensor-brackets.md`, `TODO.md`. Tests: none (docs only, no build needed).
Deviations: `TODO.md` already had the item "Nothing can follow an array literal, conditional
or comprehension" (F10 check). I extended that item with the binary-operator case instead of
adding a near-duplicate.

### S3
Files: `imp_lang/src/ast/node/tensor.rs`, `imp_lang/src/ast/node/block.rs`,
`imp_lang/src/ast/clone.rs`, `imp_lang/src/cg/llvm/tensor.rs`, `imp_lang/src/tc/rules.rs`,
`doc/tensor.md`, `doc/glossary.md`, `doc/fold.md`, `doc/generics.md`, `doc/intrinsic.md`,
`doc/module-boundaries.md`, `TODO.md`, `doc/design/closures.md`. Tests: 619 unit tests passed,
basics ok, cells ok. The old syntax is left only in finished design docs, in closures Q6's
own question text (kept as asked, with an appended update), and in the `parse.rs` test of the Q1 error.
Deviations:
- `ast/node/block.rs`: `Block::show`'s doc no longer names `Tensor` as a caller (it stopped
  calling it in S2). It now says only that the parent prints the closing brace (`close_block`).
- `doc/tensor.md`: the multi-line examples use the printer's block layout (`[` and `]` on their
  own lines) instead of the old hanging alignment. `doc/fold.md`: the `|` pointer comments
  under `sumlast` moved to match the shorter neutral. `doc/architecture.md` shows no
  comprehension syntax, so it is unchanged.
- `doc/design/closures.md`: besides Q6 and the example, the Design's note "until that change
  lands" and the bullet on `|` inside a comprehension body now say that a comprehension no
  longer uses `|`.

### F2
Files: `doc/tensor.md`. Tests: none (docs only, no build needed).
Deviations: the paragraph (after the intro, before "Tensor body") also gives the Design's
`[]` and leading-statement rules, so the `[x]`/`[x : i < n]` distinction reads complete.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-17

Verdict: pass
Tests: scripts/test.sh gives 598 unit tests passed, 0 failed, and basics and cells both ok. There were no pre-existing failures.
Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:265: the bnf of `parse_body` still says `<body> = <stmt>* <result>`, though the new `<stmts>` rule sits right next to it. Writing `<body> = <stmts> <result>` would tie the two docs together, but it is optional.
2. [note] /home/jordy/Documents/imp-lang/doc/glossary.md: the working tree adds a "Closure (proposed)" glossary entry. S1 did not plan this change, but it belongs to the closures design work and not to this step, so I did not count it against S1.

What I checked:
- The diff is limited to `imp_lang/src/parse/parser.rs`, as planned.
- `parse_stmts` is the statement loop moved out of `parse_body` unchanged. Its doc says it stops without consuming the next token. That holds, because `parse_stmt` only consumes through `matches`.
- `parse_body` behaves the same, including its `=`/`,`/`:` diagnostic.
- `parse_partition` still runs body, then `|`, then the range. `parse_range` holds the old code word for word. The index-vector sugar doc moved with it, and the bnf now splits `<partition>` and `<range>`.
- Spans, error paths and the fresh-name order are unchanged, so a snapshot diff should come out empty.
- I did not rerun the snapshot diff myself. Rebuilding the HEAD baseline would need a second checkout, and I am not allowed to make one. I relied on reading the code and on the implementer's statement that the diff against the pre-S1 baseline is empty.
- The Implementation log lists no deviations, and I found none.

### S2 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 619 unit tests passed, basics ok, cells ok. No failures, so nothing pre-existing to set aside.

What I checked:
- **Snapshot check (re-run independently):** I built HEAD from `git archive` into the scratchpad and ran `scripts/snapshot.sh` on both HEAD and the working tree, 360 files each. Every `--- exit N` line matches. Every `.cgl`/`.cgrs` file matches except mandelbrot's four. In those, the same error only moves from line 85 to line 87.
- **Parser:** `parse_bracket` follows the Plan. `[]` and literal arrays keep their span and trailing-`,` behaviour. A statement or a `:` makes it a comprehension. The decision is made once, `Bar` is gone, and the `parse_body` diagnostic is not applied to comprehension bodies. The test plan is fully covered, including rank 0 through `[] < []`, the stencil, the old `{ | }` syntax and a lone `|`.
- **Printers:** I tried deeply nested block layouts (a comprehension inside a `let` inside a block comprehension, plus a nested multi-partition one) in SCP and TI. Indentation is correct. The flat form shows `(iv: usize[1])` once typed and the bare name before. Rank 0 typed prints `(__parse1: usize[0]) < _1`. CGRS for rank 0, nested and multi-partition comprehensions builds.
- **Old syntax left over:** the grep from "Done when" now finds only comments, which are S3 scope, plus the intended error test at `/home/jordy/Documents/imp-lang/imp_lang/src/parse.rs:549`.

Findings (most severe first):
1. [docs] `/home/jordy/Documents/imp-lang/doc/design/tensor-brackets.md`, S2 log: the three listed deviations have no matching answered question in Questions. They are the extra `(iv: ..)` edit in the `ast/show.rs` header, re-aligning the second line of `cat`, and rustfmt reflowing asserts in `cg/llvm/{clone,tensor}.rs`. The log itself says the user must approve them. All three look harmless. Fix: record them as questions and get the user's answers before the whole-feature check.
2. [docs] `/home/jordy/Documents/imp-lang/examples/mandelbrot/src/mandelbrot.imp`: the working-tree diff goes beyond swapping delimiters. A blank line is removed, two fundef signatures are split over several lines, and `cat` and `gen_complex_array` are moved to block layout, against Q6. The log says these edits were made outside the step, which explains the 85 to 87 line shift. But the log also says the mandelbrot `cat` "keeps `[ `", and it doesn't: it is in block layout `[\n ... \n]`. Fix: correct the log line, and have the user confirm the extra mandelbrot edits are theirs.
3. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/ast/node/tensor.rs:1,15,30`: the `//!` header and the struct `///` docs still show `{ body | lb <= iv < ub; ... }`. S2 had to update the printer docs, and it did. These lines fall under S3's "e.g." list but are not named there. Fix: make sure S3 updates them, together with `ast/clone.rs:186`, `tc/rules.rs:57` and `cg/llvm/tensor.rs:1002`.
4. [design] Already true before this step, but now more visible: `parse_expr` returns from `parse_bracket` without continuing into binary or postfix operators. So `[a : i < n][k]` and a bound like `[n] + 1` do not parse when the comprehension or array is the left operand; `shp - [1, 1]` does work. Fix: add it to TODO.md if it isn't there yet.

### F1 2026-12-17

Verdict: pass
Tests: scripts/test.sh reported 619 unit tests passed, basics ok, cells ok. F1 only changes docs, so I ran it to confirm nothing else had moved.

All three F1 edits are made, and only the two planned files changed (/home/jordy/Documents/imp-lang/doc/design/tensor-brackets.md and /home/jordy/Documents/imp-lang/TODO.md).
- Edit 1: the S2 log now says mandelbrot's `cat` and `gen_complex_array` are in block layout. This matches /home/jordy/Documents/imp-lang/examples/mandelbrot/src/mandelbrot.imp lines 60-63 and 133-136.
- Edit 2: the TODO.md claim is correct. I checked it with SCP: `[n[0]] + n` fails at the `+`, and `n - [1]` parses. The log records extending the existing F10 item instead of adding a new one. That is reasonable because it avoids a duplicate entry.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/doc/design/tensor-brackets.md, S3 step text: it lists tensor.rs "lines 1, 15, 30" but leaves out lines 21 and 36. Those are the `///` docs on `ParsePartition` and `Partition`, and they still read `body | lb <= iv < ub`. S3's "Done when" check is a loose grep, and the S2 grep pattern needs a `{`, so it would not match these two lines. They could survive S3. Fix: name lines 1, 15, 21, 30, 36, or say "every doc comment in tensor.rs".
2. [docs] Same file, S2 log: the three S2 deviations still have no matching answered question. These are the `(iv: ..)` edit in the show.rs header, the re-aligned `cat` line, and the rustfmt reflow. The S2 check (finding 1) asked for them to be recorded as questions and answered by the user. F1's plan did not cover this, so F1 is not at fault, but it is still open before the whole-feature check. Fix: add them as Q11–Q13 and get the user's answers.
3. [nit] Same file: the user should still confirm that the extra mandelbrot edits are theirs. The S2 check asked for this, and the log only states it.

### S3 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 619 unit tests passed, 0 failed; basics ok; cells ok. No failures.

S3's "Done when" holds. Searches across all .rs, .imp and .md files, excluding target/ and doc/design/, find the old `{ e | iv < n }` syntax in only one place: the deliberate Q1 error test at /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs:549. In the design docs it appears only in finished docs, in closures Q6's own question text (which must be kept and now has an appended update), and in tensor-brackets.md itself. Every file the step lists was updated, including tensor.rs lines 1, 15, 21, 30 and 36, clone.rs:186, rules.rs:57 and cg/llvm/tensor.rs:1002. No unplanned files were touched. The new `Block::show` doc in block.rs:88-90 is accurate: only `cond.rs` calls `close_block`, and `Tensor` no longer calls `Block::show`. The `|` pointer comments in fold.md still line up with the shorter neutral (columns 9 and 27). The closures.md Q6 update and the Design note correctly say that the `|` token has to be added back.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/doc/tensor.md: this is the living language doc, but it never says how `[x]` (a one-element array) differs from `[x : i < n]` (a comprehension), and never says that `[a, b : i < n]` is an error. Today that rule is only in the design doc and the SCP `//!` header. Suggested fix: add a short paragraph taken from the Design's "Array literal or comprehension" section.
2. [nit] Implementation log, S3 deviations: two of them have no matching question. doc/tensor.md switches its examples to the printer's block layout, and the closures.md Design text is edited beyond Q6. Q6 ("keep each source's layout") covers sources only, not docs, so neither change is in conflict with it. Both are harmless, but the template says the user must approve deviations. Have the user confirm them, or record a one-line question.

### F2 2026-12-17

Verdict: pass
Tests: I did not run scripts/test.sh because F2 changes docs only and the Plan says no build is needed. I spot-checked the paragraph's claims with scripts/run.sh at SCP, using scratch files under /tmp/claude-1000/s/585434361934/scratchpad/:
- `[debug_print(n); n : i < [n]]` parses as a comprehension.
- `[n]` stays a one-element array literal.
- `[n, n : i < [n]]` is rejected at the `:` with the generic parse error.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/doc/tensor.md:16-20: the new paragraph sits in the intro, before the "Tensor body" section that first explains that a partition may start with `let` statements. So "a statement (`let` or `debug_print`) starts a comprehension" refers ahead to something not yet introduced. It reads fine as it is; moving the paragraph after "Tensor body", or adding "(see Tensor body)", would make it read more smoothly. This is optional.

Otherwise the step meets its plan:
- **Done when:** the paragraph is there and matches the Design's "Array literal or comprehension" section, covering `[x]`, `[x : i < n]` and `[a, b : i < n]`.
- **Extra content:** it also gives the Design's rules for `[]` and a leading statement. The F2 log lists this as a deviation. It only repeats the Design and needs no user decision, so no answered question is required.
- **Scope:** the diff of doc/tensor.md adds only these 6 lines, and no other file was changed for F2. The other modified files (doc/design/closures.md, examples/mandelbrot/src/mandelbrot.imp) belong to S3 or to the user's own concurrent edits.
