# intrinsics

**Stage:** refine
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

An `intrinsic fn` declaration gives an ordinary IMP function signature to an LLVM operation
(an intrinsic such as `llvm.sqrt`, or an instruction), so that the standard library can offer
math functions (`sqrt`, `exp`, `log`, `sin`, ...) without the compiler implementing each
one as a prf. Intrinsics are scalar-only and pure. Applying one to an array is ordinary IMP
code: an overload with a tensor comprehension. The small set of prfs (arithmetic, comparison,
boolean, index and shape operations) stays built in, because the compiler must understand
those for shape knowledge and specialisation. The original motivation is in
[../intrinsic.md](../intrinsic.md). This doc replaces it as the source of truth.

## Questions

- Q1 [answered] Stdlib intrinsics "can be shadowed or replaced", but overloading is restricted to
  one module and a family lives in one file. What happens when a user module defines
  `fn sqrt(f64 x)` while the stdlib declares `intrinsic fn sqrt(f64)`? (asked in: design)
  → "That's a mistake in my note, this shadowing should not be allowed. When I eventually add
  modules, the user should just not import the functions that want to overwrite." Intrinsics
  have no special status.
- Q2 [answered] Does the string name the fully mangled intrinsic (`"llvm.sqrt.f64"`), or the
  unmangled one (`"llvm.sqrt"`) with the compiler adding the type suffix from the signature?
  (asked in: design) → Unmangled.
- Q3 [answered] Allowlist or open set: may an intrinsic name any LLVM intrinsic whose signature
  checks, or only entries in a compiler-maintained table of known pure, total operations?
  (asked in: design) → Any LLVM intrinsic that inkwell can find. Claude pushed back: the note's
  argument for implicit purity ("the compiler controls which operations are exposed") no
  longer holds. Resolved by Q5.
- Q4 [answered] Are LLVM instructions in scope for the first version, and do the type
  conversion prfs (`@tof64`, `@tousize`, `@tobool`) move to intrinsics now? (asked in:
  design) → "I don't care if the semantics of the type conversions change, the @tobool etc.
  functions were temporary anyway." Instructions: Q6.
- Q5 [answered] Should the compiler reject intrinsics that LLVM does not mark `memory(none)`?
  (asked in: design) → "Require memory(none), but only if this is easy with inkwell." It is:
  inkwell 0.11 exposes the declaration's `memory` enum attribute.
- Q6 [answered] May the string also name an LLVM instruction (int to float conversion has no
  intrinsic)? (asked in: design) → "intrinsics + instructions, if this is still possible with
  inkwell." It is: `build_binop`, `build_cast`, and the compare builders take an opcode or
  predicate. The conversion prfs are removed in this feature and the stdlib declares them.
- Q7 [answered] How are `immarg` parameters (`llvm.ctlz`'s `is_zero_poison`) provided?
  (asked in: design) → Rejected in v1.
- Q8 [answered] Parameter names in an intrinsic declaration? (asked in: design) → Unnamed
  only, as in the note.
- Q9 [answered] Which instructions are supported? (asked in: design) → "Can we not generically
  allow any instruction? ... any instruction could be possible, provided that they use types
  that are actually representable in imp." Inkwell and the LLVM C API cannot look up an opcode
  by name, so the rule "every instruction whose operands and result are all IMP scalars" is
  implemented as a name table. It covers the whole set, listed in Design.
- Q10 [answered] How does the stdlib provide conversions? (asked in: design) → `tof64(x)`
  etc. without `@`, for every pair of base types, from a Jinja table. Float to int uses
  `llvm.fpto{s,u}i.sat`. To-bool and identity conversions are ordinary IMP. Examples change
  `@tof64` to `tof64`.
- Q11 [answered] Without imports, how do examples get conversions? (asked in: design review)
  → Examples declare their own intrinsics, as they already copy `sel` and `cat`. The prfs are
  removed now.
- Q12 [answered] Are target-specific intrinsics (`llvm.x86.*`, ...) allowed? (asked in:
  design review) → Allowed. A target mismatch aborts compilation, and that is accepted.
- Q13 [answered] Review findings 6 to 8: real function with host parameters `arg0`, ...;
  also require `willreturn` and `nounwind`; exact string grammar. (asked in: design review)
  → Agreed as proposed.

## Design

### Syntax

```imp
intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";
intrinsic fn pow(f64, f64) -> f64 = "llvm.pow";
intrinsic fn tof64(i32) -> f64 = "sitofp";
```

A top-level declaration: the keyword `intrinsic`, a function name, a list of base types
without names (Q8), one return base type, and a string that names an **LLVM operation**
*(proposed term)*: either an unmangled LLVM intrinsic name (`"llvm.sqrt"`, Q2) or an LLVM
instruction (`"sitofp"`, Q6). There is no body. A declaration may appear in any IMP source.
`intrinsic` becomes a reserved keyword.

The string is exactly one of (Q13):

- an LLVM intrinsic name without type suffix, `llvm.` followed by the rest of the name;
- an instruction opcode from the supported set below (`"sitofp"`, `"select"`);
- `icmp <pred>` or `fcmp <pred>`, with exactly one space, where `<pred>` is an LLVM predicate
  name (`eq`, `ne`, `ult`, `slt`, ..., `oeq`, `olt`, `une`, `true`, `false`, ...).

No leading or trailing spaces, no flags, no other text.

The compiler derives the intrinsic's type suffix from the signature: `sqrt(f64) -> f64`
names `llvm.sqrt.f64`, and `tou32(f64) -> u32 = "llvm.fptoui.sat"` names
`llvm.fptoui.sat.i32.f64`. IMP base types map to LLVM types as in codegen: `usize`, `u64`,
`i64` to `i64`; `u32`, `i32` to `i32`; `f32` to `float`; `f64` to `double`; `bool` to `i1`.

### Semantics

An intrinsic declaration means the same as a UDF with scalar arguments whose body applies the
LLVM operation to them. Everything else follows from that:

- It belongs to the family of its name and base signature, like any UDF. It can be the only
  member, or sit next to array overloads:

  ```imp
  intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";

  fn sqrt(f64[d>0:shp] arr) -> f64[d>0:shp] {
      [sqrt(arr[iv]) : iv < shp]
  }
  ```

  Here the intrinsic is the rank-0 instance. A call on an AKS/AKD argument dispatches
  statically. A call on an AUD argument goes through the dispatch wrapper, which selects the
  intrinsic instance when the rank is 0.
- Overload rules, precision, and ambiguity apply unchanged. An intrinsic's signature is rank
  0 on every argument, so it is more precise than any pattern that admits rank 0.
- No special status (Q1): a family that contains an intrinsic is complete in its file like any
  other, and nothing can replace the intrinsic from elsewhere.
- It is a real function, like a UDF: dispatch wrappers and the host interface call it, and
  ordinary calls may be inlined. Its host interface parameters are named `arg0`, `arg1`, ...
  (parameters are unnamed, Q8).
- It is pure: the compiler may remove, duplicate, or merge calls.

### Restrictions and validation

All of these are compile errors at the declaration, even when nothing calls it:

- An argument or result that is not a scalar of a base type: no type patterns, arrays,
  tuples, or several results.
- A string that is neither an LLVM intrinsic that inkwell finds, nor a supported instruction.
- A signature that does not agree with the operation, for example `"llvm.sqrt"` with
  `(i32) -> i32`, `"sitofp"` with `(f64) -> f64`, or `"trunc"` from `i32` to `i64`.
- An intrinsic that LLVM does not mark `memory(none)`, `willreturn`, and `nounwind` (Q5,
  Q13), such as `llvm.readcyclecounter`. Together these make removing, duplicating, and
  merging calls sound.
- An intrinsic with an `immarg` parameter (Q7), such as `llvm.ctlz` or `llvm.is.fpclass`.

Each declaration is validated on its own, and an error points at that declaration, even when
the check needs LLVM's verifier (for example `"llvm.sqrt"` on `i32`, where the declaration
LLVM builds always matches the types it was given).

Target-specific intrinsics (`llvm.x86.*`, `llvm.aarch64.*`, ...) are allowed (Q12). Using one
on a target or CPU without it aborts compilation inside LLVM. This is accepted.

**Supported instructions** (Q9): every LLVM instruction whose operands and result are all IMP
scalars and that has no other operands. That rule gives this fixed set:

- binary operators: `add`, `sub`, `mul`, `udiv`, `sdiv`, `urem`, `srem`, `fadd`, `fsub`,
  `fmul`, `fdiv`, `frem`, `shl`, `lshr`, `ashr`, `and`, `or`, `xor`;
- `fneg`;
- casts: `trunc`, `zext`, `sext`, `fptrunc`, `fpext`, `fptoui`, `fptosi`, `uitofp`, `sitofp`,
  `bitcast` (the target type is the declared result);
- comparisons, with LLVM's predicate in the string: `"icmp ult"`, `"fcmp olt"`, ... (result
  `bool`);
- `select` (`(bool, T, T) -> T`) and `freeze` (`(T) -> T`).

`bool` is LLVM `i1`, so it is accepted wherever LLVM accepts `i1` (`and`, `xor`, `zext`
from `bool`, ...).

The rest of LLVM's instructions involve memory, control flow, pointers, vectors, or
aggregates, none of which an IMP scalar signature can express. Instruction flags (`nsw`,
`nuw`, `exact`, `disjoint`, `nneg`, fast-math) are not supported: they add poison.

### Poison is the author's responsibility

`memory(none)` gives purity, but not totality. Some operations produce poison, and so UB, on
some inputs: `fptosi` out of range, `sdiv` by zero or `INT_MIN / -1`, `shl` by the bit width
or more. The compiler does not check this. An intrinsic declaration is a promise, by its
author, that the program never reaches such an input, or a bug of that author. The stdlib
should prefer total operations, such as `llvm.fptosi.sat` over `fptosi`.

### Type conversions (Q4, Q6)

The prfs `@tof64`, `@tousize`, `@tobool`, ... are removed. The stdlib defines `tof64`,
`tousize`, `tobool`, ... (no `@`) for every pair of base types, generated from a Jinja table
(Q10). The user accepted that their semantics may change (Q4). The plan:

| From → to | Definition |
|---|---|
| same type | ordinary IMP: `x` |
| int → wider int | `"zext"` (unsigned source) or `"sext"` (signed source) |
| int → narrower int | `"trunc"` |
| int → int, same width (`i32`→`u32`, `usize`→`i64`, ...) | `"bitcast"` (LLVM allows a same-type cast; ordinary IMP cannot change the base type) |
| int → float | `"uitofp"` or `"sitofp"` |
| float → int | `"llvm.fptoui.sat"` or `"llvm.fptosi.sat"`: total, NaN gives 0 |
| float → float | `"fpext"` or `"fptrunc"` |
| `bool` → int or float | `"zext"` or `"uitofp"` |
| int or float → `bool` | ordinary IMP: `x != 0` (or `x != 0.0`); the literal takes the argument's type |

`bool` → `bool` is the same-type row. All examples that use a conversion prf change from
`@tof64(x)` to `tof64(x)`. Until imports exist, each example declares the conversions it uses
itself, as examples already copy `sel` and `cat` (Q11).

### Floating point

IEEE semantics without fast-math flags, as in [llvm-codegen.md](llvm-codegen.md). LLVM
math intrinsics do not set `errno`. They may lower to libm calls. Relaxed floating point is a
separate future decision.

### Host language

The host sees nothing new: an intrinsic is called through the host interface like any
function. LLVM may lower math intrinsics (`llvm.sin`, `llvm.pow`, ...) to calls to libm
symbols. The Rust host links libm through `std` on the supported platforms, so `imp_core`
needs no new runtime support.

### Typing

The declared signature is the type. Type inference never looks at the string. LLVM integer
types are signless: `i32` and `u32` both become LLVM `i32`, so choosing `llvm.smax` or
`llvm.umax`, `sitofp` or `uitofp`, is the author's responsibility. The compiler cannot detect
`uitofp` declared on `i32`.

### Performance model

- An intrinsic call is a single LLVM call or instruction, which LLVM can fold, CSE, and
  vectorise.
- IMP's own optimisations and shape inference treat it as opaque: the value of
  `sqrt(16.0)` is not known before codegen. So intrinsics must not compute extents that the
  compiler should know statically. That is what prfs are for.

### Edge cases

- Rank 0 only. The array overload is ordinary code, so empty arrays and unknown rank behave as
  for any comprehension.

### Examples

Accepted, with expected results:

```imp
intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";
fn sqrt(f64[d>0:shp] a) -> f64[d>0:shp] { [sqrt(a[iv]) : iv < shp] }

intrinsic fn pow(f64, f64) -> f64 = "llvm.pow";
intrinsic fn max(u32, u32) -> u32 = "llvm.umax";
intrinsic fn choose(bool, f64, f64) -> f64 = "select";
intrinsic fn lt(i32, i32) -> bool = "icmp slt";
```

| Call | Result |
|---|---|
| `sqrt(16f64)` | `4.0` |
| `sqrt([1f64, 4f64, 9f64])` | `[1.0, 2.0, 3.0]` |
| `sqrt(-1f64)` | NaN |
| host calls `sqrt` with a rank-0 array `4.0`, then with `[4.0, 9.0]` | `2.0`, then `[2.0, 3.0]` (dispatch at the host interface) |
| `pow(2f64, 10f64)` | `1024.0` |
| `max(3u32, 7u32)` | `7` |
| `choose(true, 1f64, 2f64)` | `1.0` |
| `lt(-1i32, 0i32)` | `true` |
| `tof64(-3i32)` | `-3.0` (`sitofp`) |
| `tof64(4000000000u32)` | `4000000000.0` (`uitofp`) |
| `tou32(-1.5f64)` | `0` (saturating) |
| host calls `tou32` with rank-0 arrays `1e20`, then NaN (IMP has no such literals) | `4294967295`, then `0` |
| `tobool(0i32)`, `tobool(5i32)` | `false`, `true` |

Rejected at compile time, each with an error at the declaration:

```imp
intrinsic fn a(f64) -> f64 = "llvm.nonexistent";     // unknown intrinsic
intrinsic fn b(i32) -> i32 = "llvm.sqrt";            // signature does not agree
intrinsic fn c(i32, i32) -> i32 = "icmp ult";        // comparison returns bool
intrinsic fn d(i64) -> i32 = "zext";                 // zext cannot narrow
intrinsic fn e(u32) -> u32 = "llvm.ctlz";            // immarg parameter (Q7)
intrinsic fn f(f64[n]) -> f64 = "llvm.sqrt";          // not a scalar
intrinsic fn g(i32, i32) -> i32 = "load";            // not a supported instruction
intrinsic fn h(i32, i32) -> i32 = "add nsw";         // flags are not supported
```

An intrinsic that is not `memory(none)`, `willreturn`, and `nounwind` is rejected too. Refine picks a concrete one that
has a scalar signature.

### Notes for refine

- Unmangled names: `Intrinsic::get_declaration` needs the list of overloaded types, which
  differs per intrinsic (`llvm.sqrt`: `[f64]`; `llvm.fptosi.sat`: `[i32, f64]`; `llvm.powi`:
  `[f64, i32]`), and inkwell does not expose LLVM's signature matcher. A candidate: the distinct
  types in return-then-argument order, then compare the declaration's type with the
  signature. That rule fails where overload slots share a type (`llvm.scmp`: `i32(i32, i32)`
  needs `[i32, i32]`), and a too-short list makes `get_declaration` read out of bounds. Hard
  requirement: a wrong type list never reaches LLVM. Find a mechanism that guarantees it.
- `memory(none)` is read from the `memory` enum attribute of the declaration.
- [examples/mandelbrot](../../examples/mandelbrot/src/mandelbrot.imp) already uses intrinsic
  syntax with mangled names, and declares `sqrt` where it means `log2` (`"llvm.log2.f64"`).
  Fix both when migrating it.

### Alternatives considered

- **Compiler prfs for every math function**: each needs typing, codegen, and tests. Rejected
  as the motivation of this feature.
- **Allowlist of known pure, total operations**: safer, but every new operation needs a
  compiler change. Rejected by the user (Q3) in favour of any intrinsic plus a `memory(none)`
  check.
- **Mangled names** (`"llvm.sqrt.f64"`): repeat the signature and can disagree with it.
  Rejected (Q2).
- **Scalar and array intrinsics**: would need the array representation in the intrinsic
  interface and would bypass the compiler's loop control. Rejected.
- **Arbitrary external functions** (FFI to C): out of scope. A separate feature.
- **Embedded LLVM IR strings**: unvalidated and tied to the IR text format. Rejected.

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

### Design review 2026-12-17

Verdict: revise
Findings (most important first):
1. [gap] Type conversions / Examples: there are no imports. Each example builds its own module (for example examples/conway/build.rs compiles only src/conway.imp), and stdlib/ is a separate crate. A stdlib `tof64` therefore cannot be called from mandelbrot, matmul or conway, so "examples change `@tof64(x)` to `tof64(x)`" cannot work as written. Removing the prfs leaves user code with no conversions at all. Say where the declarations live until modules exist: either each example declares its own, or the prfs stay until imports land.
2. [risk] Notes for refine, deriving the type list: the "distinct types, return first then arguments" rule breaks on intrinsics whose overload slots share a type. `llvm.scmp`/`llvm.ucmp` are `[anyint],[anyint, Match<1>]`, so `i32(i32,i32)` yields `[i32]` where two slots are needed. Passing too few types to `get_declaration` (LLVMGetIntrinsicDeclaration) reads out of bounds, so the compiler crashes rather than rejecting. Make the design say that a wrong type list may never reach LLVM.
3. [gap] Restrictions, "signature does not agree": comparing the declaration's type with the signature cannot catch rejected example `b` (`"llvm.sqrt"` on `i32`). The declaration is built from the types you pass, so `llvm.sqrt.i32 : i32(i32)` always matches. Only LLVM's verifier rejects it, it checks a whole module, and it gives no declaration span. State the mechanism, for example verifying a scratch module per declaration, so errors stay per declaration.
4. [risk] Restrictions, open set: target-specific scalar intrinsics are `memory(none)` and pass every listed check, for example `llvm.x86.sse42.crc32.32.32`. On another target, or without the CPU feature, LLVM's instruction selection hits a fatal error that aborts the whole compiler process. Restrict to target-independent `llvm.*` names, or state the accepted behaviour.
5. [gap] Examples table: `1e20` and `NaN` are not IMP literals (the lexer has no exponent and no NaN), and `tou32(1e20)` also lacks the `f64` suffix. Mark these as host-supplied inputs or rewrite them, for example as `tou32(1e20)` called from the host with `1e20` and NaN as rank-0 arrays.
6. [ambiguity] Semantics / Host language: the doc says an intrinsic is called "like any function" from the host and from dispatch wrappers, but not whether codegen emits a real function (UDF wrapper) wrapping the op, or only inlines it at call sites. It also does not name the host wrapper's parameters, since parameters are unnamed (Q8). Two implementers could do this differently. State it.
7. [ambiguity] Purity: "may remove, duplicate, or merge calls" needs `willreturn`/`nounwind` as well as `memory(none)`. Say whether those are checked too, or assumed.
8. [ambiguity] Supported instructions: the doc does not say whether integer ops (`add`, `and`, `xor`, ...) accept `bool` (`i1`), or how the comparison string is matched (one space exactly? `fcmp true`/`false` allowed?). Give the exact grammar of the string.
9. [nit] Type conversions table: `x != 0` relies on literal `0` taking the argument's type, and on a `!=` instance existing for every base type, `bool` included. `tobool(bool)` should fall under "same type" (`x`). Say so in one line.
10. [nit] Syntax: `intrinsic` becomes a reserved keyword. Mention it.
Questions for the user:
- Until modules exist, how does a user module get `tof64`, `sqrt`, ...: declare its own intrinsics, or keep the conversion prfs until imports land?
- Should target-specific intrinsics (`llvm.x86.*`, `llvm.aarch64.*`, ...) be allowed?
Glossary: the new entries in doc/glossary.md (Intrinsic, LLVM operation) agree with the design.
Files: /home/jordy/Documents/imp-lang/doc/design/intrinsics.md, /home/jordy/Documents/imp-lang/doc/glossary.md, /home/jordy/Documents/imp-lang/examples/conway/build.rs, /home/jordy/Documents/imp-lang/imp_lang/src/scp/lexer.rs

Resolution:
1. Accepted. Examples declare their own conversions; prfs removed now (Q11).
2. Accepted as a hard requirement in Notes for refine; the mechanism is a refine question.
3. Accepted. Per-declaration validation with errors at the declaration (Restrictions).
4. User chose to allow target-specific intrinsics and accept the abort (Q12).
5. Accepted. Out-of-literal inputs are supplied by the host.
6. Accepted. Real function; host parameters `arg0`, ... (Q13).
7. Accepted. `willreturn` and `nounwind` are required too (Q13).
8. Accepted. Exact string grammar in Syntax; `bool` wherever LLVM accepts `i1` (Q13).
9. Accepted. 10. Accepted.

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
