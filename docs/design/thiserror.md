# thiserror

**Stage:** done

> **Finished, historical.** This doc describes a change to the compiler as it was planned, with the
> names and paths of that time (see [_index.md](_index.md)). For the current state, see `PatternError` (`typepattern/validate.rs`), `LlvmOpParseError` and `InstrError`
> (`common/llvm_op.rs`), and `ResolveError` (`codegen/llvm_op.rs`).

## Summary

Compiler-internal feature (plus the host-facing runtime crate `imp`). Use the `thiserror`
crate where it makes error types shorter and their messages more consistent: derive
`Display` and `std::error::Error` from `#[error(...)]` attributes instead of writing them by
hand, and replace `Result<_, String>` errors with small typed enums whose variants carry the
message. From TODO.md: "`thiserror` for more convenient and consistent error messages." The
user-facing diagnostic machinery (`Diagnostic`, spans, labels, `codespan-reporting`) stays.

## Questions

- Q1 [answered] Should the runtime crate `imp` derive `ImpError`'s `Display`/`Error` with thiserror? (asked in: design) → No, keep `imp` dependency-free.
- Q2 [answered] How far should thiserror go for the ~50 `Diagnostic::error(span, "...")` sites? (asked in: design) → Only existing typed errors: places that already choose a message from a variant or return `Result<_, String>`. Inline string literals stay at their sites.
- Q3 [answered] What happens to `TypeError` and `DeriveError`, whose messages need context only the caller has? (asked in: design) → Leave them as they are.
- Q4 [answered] Should `main.rs`'s two IO errors become a thiserror enum? (asked in: design) → No, leave `main.rs`.
- Q5 [answered] What does `Instr::check` return? (asked in: design) → A thiserror enum, one variant per rule.
- Q6 [answered] Must messages stay byte-identical? (asked in: design) → No, rewording is allowed; golden files are updated and reviewed.
- Q7 [answered] Where do the new enums live? (asked in: design) → Next to the function that returns them.
- Q8 [answered] Full track or short track? (asked in: design) → Short track: finish this doc as the record, then `/quick` with it.
- Q9 [answered] Approve the reworded `VI` intrinsic messages (Design, "Message changes")? (asked in: design) → Approved: `invalid intrinsic `<op>` of type `<sig>`: <reason>`.
- Q10 [answered] `immarg` parameter number: count from 1 instead of 0? (asked in: design) → Count from 1.
- Q11 [answered] `tp/validate_tp.rs`: one `PatternError` enum for all five of its message kinds, or only `Misuse` and the clash? (asked in: design) → One `PatternError` enum for all seven sites; wording unchanged.

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

## Design

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

### Survey: how errors are made today (2026-12-23)

| Where | What | Fit for `thiserror` |
|---|---|---|
| `imp/src/error.rs` `ImpError` | Host-facing error of generated wrappers; hand-written `Display` + `impl Error`. One variant `NoMatchingUdf { function }`. | Direct fit: `#[derive(Error)]` + `#[error("...")]`. Adds a (proc-macro, compile-time only) dependency to the runtime crate every host links; `imp` has no dependencies today. |
| `imp_lang/src/diag.rs` `Diagnostic` | `{ span, message: String, labels }`, rendered by `codespan-reporting`. ~50 `Diagnostic::error(span, "...")` sites: parser 27, `tp/validate_tp` 7, `lower` 7, `tc` 6, `cg` 1. | Not a fit by itself: spans and labels are not part of `Display`. Could be fed by typed per-phase error enums whose `Display` is the message. |
| `tp/validate_tp.rs` `Misuse::message(var)`, `clash_message(name)` | Small enums/helpers that already format a message from a variant plus a name. | Good fit: a variant carrying the name, message in `#[error]`. |
| `common/llvm_op.rs` `LlvmOp::parse`, `LlvmOp::check`; `cg/llvm_op.rs` `resolve`, `check_pure` | `Result<_, String>`. | Good fit: a typed `LlvmOpError` enum. |
| `tc/rules.rs` `TypeError` | Typed; three variants are formatted only by `TI` (they need pattern-variable names from `TI`'s context), `TypeError::at` panics on them. | Poor fit: `#[error]` cannot reach `TI`'s context. |
| `common/derivation.rs` `DeriveError<N>` | Typed, generic over the name type; formatted by callers. | Poor fit, same reason. |
| `main.rs` | Two `eprintln!("error: cannot read/write ...")`. | Marginal. |

### Scope

`thiserror` (version 2) becomes a dependency of `imp_lang` only. The runtime crate `imp`
stays dependency-free and keeps its hand-written `ImpError` (Q1). Converted:

| Function | Today | Becomes |
|---|---|---|
| `common/llvm_op.rs` `LlvmOp::parse` | `Result<LlvmOp, String>`, 8 messages | `Result<LlvmOp, LlvmOpParseError>` |
| `common/llvm_op.rs` `Instr::check` | `Result<(), String>`, ~20 fixed reasons | `Result<(), InstrError>` |
| `cg/llvm_op.rs` `resolve`, `check_pure` | `Result<_, String>`, 5 messages | `Result<_, ResolveError>` |
| `tp/validate_tp.rs` all seven `Diagnostic` sites (own pattern, misuse, ambiguous split, clash, misfit), `Misuse::message`, `clash_message` | inline `format!` and message helpers | one `PatternError` enum (Q11); `Misuse` stays as the data of the misuse variant |

Not converted: inline `Diagnostic::error(span, "...")` literals in the parser, `lower`, `tc`
(Q2); `TypeError`, `DeriveError` (Q3); `main.rs` (Q4); `ImpError` (Q1). `Diagnostic`,
spans, labels and `codespan-reporting` are unchanged.

### Rules for the converted types

- The message text lives only in the `#[error("...")]` attribute: no hand-written `Display`,
  no `message()` helper, no pre-formatted `String` inside a variant.
- Variants carry the data the message needs (a name, a character, a predicate, a list of
  missing attributes), so tests can match the variant instead of the text.
- Each enum lives next to the function that returns it (Q7) and derives `Debug`, `Error`,
  `PartialEq`, `Eq`.
- A caller that builds a `Diagnostic` uses the error's `Display`; the `Diagnostic` API itself
  does not change.
- `InstrError`'s messages stay free of type names, as the existing test
  `reasons are distinct and name no types` checks; the caller adds the declared signature.

### Message changes (Q6, Q9, Q10)

Approved. Parse errors (`LlvmOp::parse`) and `validate_tp` messages keep their wording. The `VI` messages today repeat the operation and read awkwardly, because a reason like "takes two operands" has no subject:

```
invalid intrinsic: `zext` must widen an integer (declared `(i64) -> i32` for `zext`)
invalid intrinsic: a comparison returns `bool` (declared `(i32, i32) -> i32` for `icmp ult`)
```

One form for every `VI` error, naming the operation and the declared type once,
then the reason as a full clause:

```
invalid intrinsic `<op>` of type `<sig>`: <reason>
```

| Case | Today | Proposed |
|---|---|---|
| arity | `takes two operands (declared ... for `add`)` | `invalid intrinsic `add` of type `(i32) -> i32`: it takes two operands` |
| zext | `` `zext` must widen an integer (declared ... for `zext`) `` | `` invalid intrinsic `zext` of type `(i64) -> i32`: it must widen an integer `` |
| comparison | `a comparison returns `bool` (...)` | `` invalid intrinsic `icmp ult` of type `(i32, i32) -> i32`: a comparison returns `bool` `` |
| unknown | `unknown LLVM intrinsic `llvm.nonexistent` (declared ...)` | `` invalid intrinsic `llvm.nonexistent` of type `(f64) -> f64`: LLVM has no such intrinsic `` |
| disagrees | `the signature does not agree with `llvm.sqrt` (...)` | `` invalid intrinsic `llvm.sqrt` of type `(i32) -> i32`: LLVM has no overload of this type `` |
| mangled | `` `llvm.sqrt.f64` is mangled: write `llvm.sqrt`; ... `` | `` invalid intrinsic `llvm.sqrt.f64` of type `(f64) -> f64`: the name is mangled; write `llvm.sqrt`, the compiler adds the type suffix `` |
| immarg | `parameter 1 of `llvm.ctlz` is `immarg`, ...` | `` invalid intrinsic `llvm.ctlz` of type `(u32, bool) -> u32`: parameter 2 is `immarg`, which is not supported `` (counted from 1, Q10) |
| impure | `` `llvm.readcyclecounter` is not pure: it lacks `memory(none)` `` | `` invalid intrinsic `llvm.readcyclecounter` of type `() -> u64`: it is not pure, it lacks `memory(none)` `` |

The `InstrError` reasons are reworded to read after this prefix: subject "it" (the
operation) where they had none ("it takes two operands", "it must widen an integer",
"its operands and result must have the same type"); reasons that already have a subject
("a comparison returns `bool`") stay. The exact list of the ~20 reasons is settled in
`/quick` and reviewed in the golden diff.

### Expected results

- `scripts/test.sh` passes. The only changed golden files are `imp_lang/tests/vi/*.err`
  (the messages above). `imp_lang/tests/ctp/*.err` is unchanged.
- `imp_lang/tests/parse/unknown_intrinsic.err` is unchanged.
- No `Result<_, String>` remains in `common/llvm_op.rs` or `cg/llvm_op.rs`.

### Alternatives considered

- **Per-phase or global error enums for every `Diagnostic` site** (Q2): rejected for now.
  About 50 sites would move their message away from the code that decides it, labels stay
  outside the enum anyway, and most sites are one-off literals.
- **`thiserror` for `ImpError`** (Q1): rejected to keep the runtime crate dependency-free.
- **`miette`** in place of `codespan-reporting`: it pairs with `thiserror` and carries spans
  and labels in the error type, which would make typed errors for every site natural. Out of
  scope: it replaces the diagnostic renderer and every golden `.err` format.
- **`&'static str` from `Instr::check`** (Q5): simpler, but not uniform with `ResolveError`,
  which fills the same reason slot in `VI`.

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
