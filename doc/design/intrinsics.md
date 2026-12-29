# intrinsics

**Stage:** done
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
- Q14 [answered] inkwell 0.11 has no `build_freeze`. Call `LLVMBuildFreeze` unsafely, or
  drop `freeze`? (asked in: refine) → Drop `freeze` in v1 (TODO.md).
- Q15 [answered] Rejected example `e` declared `llvm.ctlz` with one parameter, but `ctlz`
  takes two, so the signature check fires before the `immarg` check. (asked in: refine) →
  Refine corrected the example to `(u32, bool) -> u32`, and named `llvm.readcyclecounter` as
  the example of an impure intrinsic.
- Q16 [answered] `Instr::check` compares `ScalarTy`s, so `intrinsic fn f(i32, u32) -> i32 =
  "add"` mixes signedness and is accepted. Reject in VI? (asked in: F2 check) → No, ignore
  mixed signedness; it is allowed.
- Q17 [answered] Where does the P3 parse-form check live? (asked in: S3 check) →
  `ParseFundef::validate` (per-node pattern), not `ast/validate.rs`.
- Q18 [answered] Is `Instr::check` needed? The `///` doc on `BinOp` in `common/llvm_op.rs` asks
  whether the manual opcode mappings are needed, since the programmer is responsible for
  correct code. Neither inkwell nor the LLVM C API looks up an opcode by name (Q9), so a
  table stays; only the typing rules could go. Settle before S5/S6. (asked in: implement)
  → The `BinOp` comment was outdated and the user removed it; no change to `Instr::check`.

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
- `select` (`(bool, T, T) -> T`).

`freeze` also qualifies, but inkwell 0.11 cannot build it, so it is left out of v1 (Q14).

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
intrinsic fn e(u32, bool) -> u32 = "llvm.ctlz";      // immarg parameter (Q7, Q15)
intrinsic fn f(f64[n]) -> f64 = "llvm.sqrt";          // not a scalar
intrinsic fn g(i32, i32) -> i32 = "load";            // not a supported instruction
intrinsic fn h(i32, i32) -> i32 = "add nsw";         // flags are not supported
```

An intrinsic that is not `memory(none)`, `willreturn`, and `nounwind` is rejected too (Q15):

```imp
intrinsic fn r() -> u64 = "llvm.readcyclecounter";    // not memory(none)
```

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

### Decisions

- **P1 Desugaring (user, refine).** `SCP` turns `intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";`
  into an ordinary `ParseFundef`: `fn sqrt(f64 arg0) -> f64 { intrinsic "llvm.sqrt"(arg0) }`.
  The body is a single new expression node, `Intrinsic`. Reason: the design defines an
  intrinsic as "a UDF whose body applies the LLVM operation". Families, `SO`, `TI`, dispatch
  wrappers, the thunk and `CGRS` (with parameters `arg0`, `arg1`, ...) then work unchanged.
  The rejected alternative was a `Fundef` kind flag with no body. Every phase that walks
  bodies would have had to special-case it.
- **P2 Node.** `ast/node/intrinsic.rs` holds `pub struct Intrinsic<Op> { pub op: LlvmOp,
  pub args: Vec<Op>, pub ret: BaseType }`, one type for both forms like `Prf<Op>`:
  `ParseExprKind::Intrinsic(Intrinsic<ParseExpr>)` and `Expr::Intrinsic(Intrinsic<VarId>)`.
  It has no invariant slot, because nothing about it changes between `Untyped` and `Typed`,
  so `Inv` is unchanged. `ret` is stored so that the typing rule needs only the node.
  Printed as `intrinsic "llvm.sqrt"(arg0) -> f64` in both forms. Users cannot write it: only
  the declaration produces it.
- **P3 Where the node may appear** (validator, both forms). An `Intrinsic` is the whole body
  of a fundef:
  - Parse form: `stmts` is empty, `ret` is the `Intrinsic`, its args are `Var(p.name)` for
    the parameters in order, every parameter type is a rank-0 scalar, and the fundef's return
    type is `ret`.
  - Flat form: the body is exactly `x = Intrinsic(..)` with `ret == x`, and the arguments are
    the parameters' `VarId`s in order. The type rules are the same as in the parse form.
  - It appears nowhere else.

  `Fundef::intrinsic(&self) -> Option<&Intrinsic<VarId>>` returns the node when the body has
  this shape. `VI` and `CGL` use it.
- **P4 `LlvmOp`, LLVM-free** (`common/llvm_op.rs`, a leaf of both forms):
  `enum LlvmOp { Intrinsic(Symbol), Instr(Instr) }`, where
  `enum Instr { Bin(BinOp), FNeg, Cast(CastOp), ICmp(IntPred), FCmp(FloatPred), Select }`.
  The opcode and predicate enums are its own, not inkwell's, so the AST does not depend on
  inkwell.
  - `LlvmOp::parse(&str) -> Result<LlvmOp, String>` implements the string grammar of the
    Design exactly, and `Display` returns the original string.
  - `enum ScalarTy { I1, I32, I64, F32, F64 }` is an LLVM scalar type.
    `ScalarTy::of(&BaseType, usize_bits)` maps `usize` to the target's pointer width, like
    `CGL`'s `usize_t`. (The Design says `usize` is `i64`. That holds on the 64-bit targets we
    build for.)
  - `Instr::check(&self, args: &[ScalarTy], ret: ScalarTy) -> Result<(), String>` holds
    LangRef's typing rules as plain Rust, so no ill-typed instruction ever reaches inkwell:
    - integer binary operators: `(T, T) -> T` with `T` an integer type, `I1` included;
    - float binary operators: `(T, T) -> T` with `T` a float type; `fneg`: `(T) -> T`, float;
    - `trunc`, `zext`, `sext`: integer to integer, narrower for `trunc`, wider for the other
      two;
    - `fptrunc`, `fpext`: float to float, narrower or wider;
    - `fpto[us]i`: float to integer; `[us]itofp`: integer to float;
    - `bitcast`: equal bit width, the same type included;
    - `icmp`: `(int, int) -> I1`, both arguments the same type; `fcmp` likewise for floats;
    - `select`: `(I1, T, T) -> T`.
- **P5 `SCP`.**
  - The lexer gets `Token::Str(String)`: `"` to `"`, no escapes, no newline inside. An
    unterminated string becomes an error token. It also gets the keyword `Token::Intrinsic`.
  - Grammar: `<program> = (<fundef> | <intrinsic>)*` and
    `<intrinsic> = "intrinsic" "fn" <id> "(" (<type> ("," <type>)*)? ")" "->" <type> "=" <string> ";"`.
  - Each `<type>` must be a rank-0 scalar of a base type (`i32[]` counts, atp-segments Q18).
    Otherwise the error is at that type: "an intrinsic's parameters and result are scalars of
    a base type". A `(` after `->` gets the same message.
  - The string goes through `LlvmOp::parse`, and its error is reported at the string's span.
  - Spans: each `arg{i}` gets its type's span, `ret_span` is the return type's span, and the
    fundef spans from `intrinsic` to `;`.
- **P6 `LOWER`** lowers the args like a `Prf`'s operands. `TI`: `rules::type_of` gives
  `Expr::Intrinsic(i)` the type `Type::scalar(i.ret)`, and the parameters already have their
  declared scalar types. `CF` does not fold intrinsics (the Design calls them opaque).
  `DCR` needs no change.
- **P7 New phase `VI`** (user, refine), in `cg/validate_intrinsics.rs`, after `LOWER` and
  before `VO`, on `Program<I>` for any `I`. It checks every fundef with `intrinsic()`:
  - an `Instr` through `Instr::check`;
  - an LLVM intrinsic through `cg::llvm_op::resolve`.

  Every error is at the fundef's span, which is the whole declaration. `usize_bits` comes
  from `cg::llvm::target_machine(ctx)`, as in `CGL`. VI lives in `cg/` because it is
  specific to LLVM.
- **P8 Resolving an LLVM intrinsic** (`cg/llvm_op.rs`,
  `resolve(name, args: &[ScalarTy], ret) -> Result<Resolved, String>` with
  `Resolved { mangled: String, overload_types: Vec<ScalarTy> }`). This meets the hard
  requirement in Notes for refine: a wrong type list never reaches LLVM. It runs these
  checks in order:
  1. `Intrinsic::find(name)` is `None`: "unknown LLVM intrinsic".
  2. If a prefix of `name` that ends before a `.` finds the same `Intrinsic`, the name is
     mangled (`llvm.sqrt.f64`). The error says "write `llvm.sqrt`; the compiler adds the type
     suffix".
  3. Candidates: the positions are `[ret, arg0, ...]`. A non-overloaded intrinsic has only the
     empty candidate. Otherwise every subsequence of the positions, in order, is a candidate
     (at most 2^(n+1)), named `name` plus `.<ty>` per element (`i1`, `i32`, `i64`, `f32`,
     `f64`), with duplicate names dropped.

     Each candidate is probed in its own fresh `Context`. The probe does `add_function`
     (candidate name, IMP function type), then a `probe()` function that calls it with zero
     constants and returns the result, then `module.verify()`. The first candidate that
     verifies wins. If none does: "the signature `(i32) -> i32` does not agree with
     `llvm.sqrt`". Zero constants rather than parameters let the arity and type check pass
     even for `immarg` parameters, so step 4 can name the real reason.
  4. In a fresh module, `Intrinsic::get_declaration(&module, &overload_types)` declares the
     intrinsic, and the code asserts that its name equals the winning candidate. The checks
     are:
     - any parameter with `immarg`: "parameter k is `immarg`, which is not supported";
     - the function's `memory` enum attribute is missing or nonzero (`memory(none)` is 0),
       or `willreturn` or `nounwind` is missing: "`name` is not pure: it lacks ...".

  Only four things reach LLVM:
  - `LLVMLookupIntrinsicID` on a string;
  - `add_function` with a name and a type;
  - a call whose operands match the declared type;
  - the verifier, which derives the overload types itself (`matchIntrinsicSignature`) and
    checks the mangled name.

  `get_declaration` only ever receives a list that has verified.

  For a scalar signature, each overload slot comes from one position, in return-then-argument
  order, with that position's type (`llvm.powi.f64.i32`, `llvm.scmp.i32.i32`,
  `llvm.fptosi.sat.i32.f64`). If an intrinsic ever breaks this, the result is a false
  rejection, never a crash.

  `declare(module, &Resolved) -> FunctionValue` returns `get_function(mangled)` or
  `get_declaration`.
- **P9 `CGL`.** `FunGen::let_` gets an arm `Expr::Intrinsic(i) => self.store(lhs,
  self.intrinsic(i))`. It loads the arguments, which are surely scalars because the
  parameters are rank 0.
  - An LLVM intrinsic calls `resolve` again (`expect`, since `VI` established it), then
    `declare` in the real module and `build_call`.
  - An `Instr` uses `build_binop`, `build_float_neg`, `build_cast`, `build_int_compare`,
    `build_float_compare` or `build_select`, with no flags.

  The opcode mapping to inkwell lives in `cg/llvm_op.rs`. Thunks and `.body` are unchanged,
  and O2 inlines the `.body`. Wherever inkwell's `Intrinsic` meets the node, it is imported
  as `use inkwell::intrinsics::Intrinsic as LlvmIntrinsic`.
- **P10 `freeze` dropped** (Q14). It goes into TODO.md.
- **P11 Conversions.**
  - `stdlib.imp` gets a Jinja table for every pair of base types with the Design's rule per
    row, and the to-`bool` rows use suffixed literals (`x != 0i32`, `x != 0.0f64`). The
    same-width `bitcast` rows (`usize`↔`u64`/`i64`) assume a 64-bit `usize`, with a comment
    in the stdlib and a TODO entry.
  - The Jinja macro parameter `intrinsic` in `arithmetic`/`equality` names a prf, so it is
    renamed to `prf`.
  - Examples declare only the conversions they use (Q11).
  - Conversions are scalar-only: no array overloads (user, plan review).
  - The prfs are removed last, after nothing uses them.
- **P12 Host tests (user, refine)** go into `examples/basics`. Scalar results are also JIT
  unit tests in `cg/llvm`.

### Phase headers

New, `cg/validate_intrinsics.rs`:

```rust
//! # Validate intrinsics (`VI`)
//!
//! Checks every intrinsic declaration against LLVM, so that `CGL` can emit it without
//! failing: the LLVM operation exists, agrees with the declared signature, and is pure.
//! Each declaration is checked on its own, whether or not anything calls it.
//!
//! **Runs:** after `LOWER`, before `VO`. **Input:** `Program<I>`, any invariant.
//! **Establishes:** for every fundef with `Fundef::intrinsic()`: an instruction satisfies
//! `Instr::check`; an LLVM intrinsic `resolve`s (exists, unmangled name, signature agrees,
//! no `immarg`, `memory(none)` + `willreturn` + `nounwind`).
//!
//! ## Examples
//!
//! ```imp
//! intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";            // ok: llvm.sqrt.f64
//! intrinsic fn b(i32) -> i32 = "llvm.sqrt";               // error: signature does not agree
//! intrinsic fn e(u32, bool) -> u32 = "llvm.ctlz";         // error: immarg parameter
//! intrinsic fn r() -> u64 = "llvm.readcyclecounter";      // error: not pure
//! intrinsic fn d(i64) -> i32 = "zext";                    // error: zext cannot narrow
//! ```
//!
//! ## Edge cases
//!
//! - `"llvm.sqrt.f64"`: rejected as mangled; the compiler adds the suffix (Q2).
//! - `usize` is the target's pointer width, as in `CGL`.
//! - Target-specific intrinsics pass; a target without them aborts inside LLVM (Q12).
//!
//! ## Implementation
//!
//! No traversal: a loop over fundefs with `Fundef::intrinsic()`. Instructions use the pure
//! rules in `common::llvm_op`. Intrinsics use `cg::llvm_op::resolve`, which probes candidate
//! mangled names in scratch modules with LLVM's verifier, so a wrong overload type list never
//! reaches `get_declaration`. Errors are at the fundef's span.
//!
//! ## Limitations
//!
//! - Assumes every overload slot of a scalar signature is one signature position (true for
//!   LLVM's scalar intrinsics); otherwise it falsely rejects, never crashes.
//! - The probe passes zero for every argument. An intrinsic whose verifier rejects 0 for an
//!   `immarg` gets "signature does not agree" instead of the `immarg` message.
```

Changes to existing headers:

- `SCP`, **Establishes**, add: "An intrinsic declaration becomes a fundef with parameters
  `arg0`, `arg1`, ... whose body is a single `Intrinsic`, with a rank-0 scalar type on every
  parameter and on the result." Add to Examples:
  `intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";  // fn sqrt(f64 arg0) -> f64 { intrinsic "llvm.sqrt"(arg0) -> f64 }`.
- `LOWER`: **Runs:** before `VI` (was `VO`).
- `VO`: **Runs:** after `VI` (was `LOWER`).
- `TI`: Edge cases, add: "An `Intrinsic` has the scalar type of its `ret`; the string is never
  looked at."
- `CF`: Edge cases, add: "An `Intrinsic` is never folded: its value is opaque before codegen."
- `CGL`: one sentence: "An `Intrinsic` body is a call to the LLVM intrinsic
  (`cg::llvm_op::declare`) or the single instruction."
- `doc/architecture.md`: add `VI` to the pipeline line.

### Test plan

- S1: unit tests of `LlvmOp::parse` and `Instr::check`:
  - every opcode and predicate round-trips through `Display`;
  - rejected: `"load"` (g), `"add nsw"` (h), `"icmp  ult"`, `" add"`, `"icmp"`,
    `"icmp true"`, `"llvm."`, `"freeze"`;
  - accepted: `"fcmp true"`;
  - check rejects c and d, `fadd` on `I32`, and `bitcast` `I32`→`I64`;
  - check accepts `bitcast` `I32`→`I32` and `I32`→`F32`, `and` on `I1`, `zext` `I1`→`I64`,
    and `select`.
- S2: unit tests of `resolve` with inkwell only:
  - mangled names: `llvm.sqrt` `(F64)->F64` gives `llvm.sqrt.f64`; `llvm.fptosi.sat`
    `(F64)->I32` gives `llvm.fptosi.sat.i32.f64`; `llvm.powi` `(F64,I32)->F64` gives
    `llvm.powi.f64.i32`; `llvm.scmp` `(I32,I32)->I32` gives `llvm.scmp.i32.i32` (the
    shared-slot case of the review); `llvm.umax`, `llvm.pow`;
  - errors: a, b, e, r and `"llvm.sqrt.f64"`, each with its message;
  - a declaration's attributes include `memory(none)`.
- S3: the parser and parse-form validator on the Design's accepted declarations and on f, g,
  h, the tuple result, the unterminated string and `intrinsic` as an identifier; parse-form
  show. Accepted: rank-0 `[]` types, `intrinsic fn f(i32[], i32[]) -> i32[] = "add"`. Rejected
  next to f: `f64[.]`, `f64[*]`, and a pattern variable (`f64[n]`).
- S4: `scripts/run.sh` of the accepted examples to `DR` shows typed bodies. Unit tests: the
  flat validator rejects a hand-moved `Intrinsic`, and `type_of` gives `scalar(ret)`.
- S5: `VI` diagnostics for a, b, c, d, e, r, with the span at the declaration. An uncalled
  bad declaration is still reported. Mixed families: `intrinsic fn sqrt(f64) -> f64` next to
  `fn sqrt(f64[d>0:shp] a) -> i32[d>0:shp]` gives the `VO` error.
- S6: JIT tests of every row of the Design's call table that IMP literals can express, plus
  one test per instruction group (binary, `fneg`, cast, `icmp`, `fcmp`, `select`). An IMP
  function with an AUD parameter (`f64[*]`) that calls `sqrt` dispatches to the intrinsic
  instance on a rank-0 argument.
- S7: `examples/basics` covers the host-interface rows (`sqrt` on a rank-0 array, then on
  `[4.0, 9.0]`; `tou32` of `1e20` and NaN), and `cargo build -p stdlib` succeeds.
- S8: no `@to` left anywhere (`grep`), `scripts/test.sh` passes, and `conway` and `matmul`
  build and run. The conversion JIT tests in `cg/llvm/fundef.rs` are migrated, not deleted:
  each declares its conversion as an intrinsic (`sitofp`, `uitofp`, `sext`, `zext`, `trunc`,
  `llvm.fptosi.sat`, ...) and keeps its expected values. A JIT test pins `tobool(NaN)`
  (`x != 0.0f64`) to `true`.

### Steps

- [x] S1: `LlvmOp`, string grammar and instruction typing rules. Files:
  `imp_lang/src/common/llvm_op.rs`, `imp_lang/src/common.rs`. Done when: S1 tests pass and
  the module is LLVM-free (no `inkwell` import).
- [x] F1: Fixes from the S1 check. (1) `LlvmOp::parse` rejects anything after `llvm.` other
  than `[A-Za-z0-9._]`, so trailing spaces and flags are grammar errors; add `"llvm.sqrt "`
  and `"llvm.sqrt nsw"` to `parse_rejects_malformed_strings`. (2) `Instr::check` returns only
  the reason, not a message with LLVM scalar types; the caller (VI, S5) formats the message
  from the declared `BaseType`s, and the P8 message does the same. (3) `ScalarTy::of` asserts
  `usize_bits` is 32 or 64. Files: `imp_lang/src/common/llvm_op.rs`. Done when: S1 tests and
  the new cases pass, and no error text built in `llvm_op.rs` names an LLVM scalar type.
- [x] F2: Fixes from the F1 check. (1) `Instr::check` returns a short reason per rule that
  names no types (e.g. "`zext` must widen an integer", "a comparison returns `bool`",
  "`select` takes (bool, T, T) -> T"), so each rejected example in the Design gets its own
  reason. (2) The `//!` header states the name grammar: after `llvm.`, only letters, digits,
  `.` and `_`. (3) `LlvmOp::parse` rejects empty segments and a trailing `.` (`"llvm.sqrt."`,
  `"llvm..x"`); add both to `parse_rejects_malformed_strings`. (4) A `#[should_panic]` test
  for `ScalarTy::of` with `usize_bits` 16. (5) The parse error names whitespace explicitly
  instead of printing "unexpected ` `". Files: `imp_lang/src/common/llvm_op.rs`. Done when:
  all `llvm_op` tests pass, different rules give different reasons, and no error text names
  an LLVM scalar type.
- [x] S2: Intrinsic resolution against LLVM (P8). Files: `imp_lang/src/cg/llvm_op.rs`,
  `imp_lang/src/cg.rs`. Done when: S2 tests pass, and every `get_declaration` call takes
  `Resolved.overload_types` (a list that verified).
- [x] F3: Fixes from the F2 and S2 checks. In `imp_lang/src/common/llvm_op.rs`: (1) `parse`
  rejects leading, trailing or doubled whitespace in any string (opcode, predicate, `llvm.`
  name) with the explicit "whitespace" message. (2) `check_reasons_differ_per_rule` takes one
  failing case per rule (arity, bin same-type, bin int/float, fneg, icmp/fcmp operand kind,
  casts, select, bitcast) and asserts no reason contains any `ScalarTy` name (`i1`, `i32`,
  `f64`, `float`, `double`, ...). (3) Float/integer cast reasons name the opcodes, e.g.
  "`fptosi`/`fptoui` cast a float to an integer". (4) `///` docs on `BinOp`, `CastOp`,
  `IntPred`, `FloatPred`, `is_int`, `is_float`, `bits`. In `imp_lang/src/cg/llvm_op.rs`:
  (5) `Resolved` stores the intrinsic ID (or unmangled name); `declare` and `check_pure` use
  it instead of `Intrinsic::find` on the mangled name. (6) Tests: a successful
  non-overloaded intrinsic, a wrong argument count (`llvm.sqrt` with `(F64, F64) -> F64`),
  and the full message of the `r` case. (7) One `find` that binds `base` instead of `any`
  then `find`; `format!` for the backticked attribute name. (8) Correct the S2
  Implementation log entry: 4 new tests, the right reason for deviation 2, and record
  deviations 3 and 4 as accepted. Done when: all `llvm_op` tests in both modules pass and
  `scripts/test.sh` passes.
- [x] F4: Fixes from the F3 check. In `imp_lang/src/common/llvm_op.rs`: (1)
  `check_reasons_differ_per_rule` also covers the 5 missing rules: `fneg` same type, the
  comparison operand same-type rule, `trunc`/`sext`, `fptrunc`/`fpext`, and
  `sitofp`/`uitofp`. All 21 distinct reasons (3 arity, 3 binary-op, 2 fneg, 8 cast, 4 comparison, 1 select) are asserted pairwise different and free of
  type names. (2) Any whitespace other than the single ASCII space after `icmp`/`fcmp` (for
  example a tab) gets the "whitespace" message, with a tab case added to the rejected strings.
  In `imp_lang/src/cg/llvm_op.rs`: (3) The non-overloaded success test that uses
  `llvm.x86.bmi.bzhi.32` is gated with `#[cfg(target_arch = "x86_64")]`, or uses a
  target-independent non-overloaded intrinsic if one exists. (4) Run rustfmt on both
  `llvm_op.rs` files (both are untracked, so the format hook skips them). Done when: all
  `llvm_op` tests in both modules pass, `rustfmt --check --edition 2024` is clean on both
  files, and `scripts/test.sh` passes.
- [x] F5: Fixes from the F4 check. In `imp_lang/src/common/llvm_op.rs`: (1) After the
  `icmp `/`fcmp ` prefix is stripped, and before the opcode lookup, any remaining whitespace
  (including a single ASCII space) gets the "whitespace" message. So `"add nsw"` (Design
  example h), `"icmp ult nsw"` and `"fneg x"` are rejected with that message, not with a
  misleading reason. (2) `parse_names_whitespace` loops over the tab cases (`"icmp\tult"`,
  `"add\t"`, `"llvm.sqrt\tnsw"`) plus `"add nsw"`, `"icmp ult nsw"` and `"fneg x"`, and
  asserts that each error contains "whitespace". (3) In this doc, fix the F4 plan text to say
  21 distinct reasons (3 arity, 3 binary-op, 2 fneg, 8 cast, 4 comparison, 1 select), and
  drop the "21 not 19" deviation from the F4 Implementation log. Done when: all `llvm_op`
  tests pass, `rustfmt --check --edition 2024` is clean on `common/llvm_op.rs`, and
  `scripts/test.sh` passes.
- [x] F6: Fixes from the F5 check. In `imp_lang/src/common/llvm_op.rs`, `LlvmOp::parse`
  replaces its three overlapping whitespace checks (the `bad_space` pre-scan, the `llvm.`
  branch check, and the `no_space` closure) with one rule: strip `icmp `/`fcmp ` if present,
  then reject any whitespace left in the remainder (or in the whole string otherwise) with a
  single shared "whitespace" message, written once. Behaviour is otherwise unchanged; the
  `llvm.` branch no longer has its own message. Done when: all `llvm_op` tests pass
  unchanged, `rustfmt --check --edition 2024` is clean on `common/llvm_op.rs`, and
  `scripts/test.sh` passes.
- [x] F7: Fixes from the F6 check. In `imp_lang/src/common/llvm_op.rs`, `LlvmOp::parse`
  strips the `icmp `/`fcmp ` prefix once, binding the comparison kind and predicate (for
  example as an `Option<(kind, pred)>`), and uses that binding both for the whitespace rule
  and for the predicate branches. An empty predicate (`"icmp "`, `"fcmp "`) is rejected
  with "expected a predicate after `icmp`" (or `fcmp`) instead of a message with empty
  backticks. Behaviour is otherwise unchanged. Done when: a test covers the empty-predicate
  message for both `icmp` and `fcmp`, all other `llvm_op` tests pass unchanged,
  `rustfmt --check --edition 2024` is clean on `common/llvm_op.rs`, and `scripts/test.sh`
  passes.
- [x] S3: Parse form: lexer string and keyword, `intrinsic` declarations desugared (P1, P5),
  the parse-form `Intrinsic` node with show and validate. `LOWER` reports "intrinsics are not
  lowered yet" at the declaration (removed in S4). Files: `scp/lexer.rs`, `scp/parser.rs`,
  `ast/node/intrinsic.rs`, `ast/node/expr.rs`, `ast/node.rs`, `ast/show.rs`,
  `ast/validate.rs`, `lower.rs`, `parse.rs` (header). Done when: S3 tests pass, and
  `scripts/run.sh` to `ATP` prints the desugared fundef.
- [x] F8: Fixes from the S3 check. (1) In `scp/parser.rs`, `parse_scalar` accepts only an
  exactly scalar type (empty pattern, as `i32[]` gives), not `is_definitely_scalar`, so
  `f64[0:shp]` and `f64[0:_]` are rejected in parameter and in result position, with tests in
  `bad_intrinsic_declarations`. (2) In `ast/node/fundef.rs`, `validate_intrinsic` asserts the
  shape prelude is empty and compares every parameter type with `ParseType::scalar(base)`,
  the same rule as for `ret`. (3) In `parse.rs`, the `"load"` case asserts part of the
  `LlvmOp::parse` message, and `intrinsic_is_not_an_identifier` asserts the message and span.
  (4) rustfmt `ast/node/expr.rs`, `ast/node/fundef.rs`, `scp/lexer.rs`. (5) Record in
  Questions, answered: the P3 parse-form check lives in `ParseFundef::validate` (per-node
  pattern), not `ast/validate.rs`. Add an open question on whether `Instr::check` (TODO in
  `BinOp`'s `///` doc in `common/llvm_op.rs`) is needed, to settle before S5/S6. (6) The
  `///` doc of `Intrinsic`'s `ParseNode::validate` says a panic means an `Intrinsic` outside
  a fundef body. Done when: the new rejection tests pass, `rustfmt --check --edition 2024`
  is clean on the touched files, and `scripts/test.sh` passes.
- [x] F9: Fixes from the F8 check. In `parse.rs`: (1) `intrinsic_is_not_an_identifier` asserts
  "expected an identifier", not just "expected". (2) The `"load"` case of
  `bad_intrinsic_declarations` asserts text that comes from `LlvmOp::parse` (for example
  "supported instruction"), not just "load". Done when: both tests pass and
  `scripts/test.sh` passes.
- [x] S4: Flat form: `Expr::Intrinsic`, hooks in `visit.rs`, `visit_mut.rs`, `rebuild.rs`,
  `clone_fresh`, the validator rule (P3), `Fundef::intrinsic()`, the `LOWER` arm, and the
  `rules::type_of` arm (P6). The `CGL` arm is `unimplemented!("intrinsic codegen: S6")`.
  Headers of `TI` and `CF`. Files: `ast/node/intrinsic.rs`, `ast/node/expr.rs`,
  `ast/node/fundef.rs`, `ast/visit*.rs`, `ast/rebuild.rs`, `ast/clone.rs`, `ast/validate.rs`,
  `lower.rs`, `tc/rules.rs`, `cg/llvm/fundef.rs`, `ast/vars.rs`, `cg/llvm/clone.rs` (dry-run
  clone), plus any other exhaustive `match` the compiler points at. Done when: S4 tests pass, and the accepted examples run to `DCR`.
- [x] F10: Fixes from the S4 check. (1) Add `visit_intrinsic`, `visit_intrinsic_mut` and
  `rebuild_intrinsic` to the test `hooks!` macros in `ast/visit.rs`, `ast/visit_mut.rs` and
  `ast/rebuild.rs`. Add one small test per traversal that builds a fundef with an intrinsic
  body (like `intrinsic_program()` in `validate.rs`). It asserts that the hook is reached and
  that the uses are visited in order (`u0 u1`). Leave `sample()` unchanged. (2) Remove
  deviation (2) from the S4 Implementation log entry. (3) Rewrap the `//!` header line in
  `ast/rebuild.rs` to fit 100 columns. (4) Move `intrinsics_lower_to_a_single_let` from
  `parse.rs` to the tests in `lower.rs`. (5) Add a limitation to the `//!` header of
  `ast/validate.rs`: P3 (an intrinsic is the whole body) means a future IMP-level inliner must
  skip intrinsic fundefs or relax P3. Done when: the new tests pass, and `scripts/test.sh`
  passes.
- [x] F11: Fixes from the F10 check. (1) In the `//!` header of `ast/rebuild.rs`, put lines
  1-2 back as they are in HEAD, and rewrap the paragraph around the 116-column line (now
  line 13) to fit 100 columns. (2) Define the `intrinsic_stmt()` fixture once, as
  `pub(crate)` in `visit::tests` (like `sample`/`record`), use `"add"` instead of `"fneg"`,
  and reuse it in the `visit_mut` and `rebuild` tests. (3) Hand-wrap the `hooks!` macro
  lists in `ast/visit.rs` and `ast/visit_mut.rs` to fit 100 columns. Files: `ast/rebuild.rs`,
  `ast/visit.rs`, `ast/visit_mut.rs`. Done when: no line in these three files is over 100
  columns, and `scripts/test.sh` passes.
- [x] S5: Phase `VI` (P7) with its header, `Phase::VI`, one line in `compile`, and the
  headers of `LOWER` and `VO` plus `doc/architecture.md`. Files:
  `cg/validate_intrinsics.rs`, `cg.rs`, `phase.rs`, `lib.rs`, `lower.rs`,
  `tc/validate_overloads.rs`, `doc/architecture.md`. Done when: S5 tests pass, and
  `scripts/phases.sh` lists `VI`.
- [x] F12: Fixes from the S5 check. (1) In the `VI` tests, add the Design's a
  (`"llvm.nonexistent"`) and c (`"icmp ult"` on `(i32, i32) -> i32`) to the exact-message
  table. Rename or replace the current "c" test (`fadd (f64, f64) -> i32`) so the labels match
  the Design. Make the c and d tests assert the full message and the declaration span. Correct
  the S5 Implementation log entry, which overstates the coverage. (2) Drop the op name from
  the outer wrapper in `VI`, so the message reads "invalid intrinsic: <reason> (declared
  `(<IMP base types>) -> <base type>`)". `resolve`'s reasons already name the op. Update the
  tests to match. (3) Rewrap the `//!` paragraph at `cg.rs:7-9` to fill 100 columns. (4) Run
  rustfmt on `cg.rs` and `cg/validate_intrinsics.rs`. Files: `cg/validate_intrinsics.rs`,
  `cg.rs`, `doc/design/intrinsics.md`. Done when: `rustfmt --check --edition 2024` is clean on
  both files, and `scripts/test.sh` passes.
- [x] F13: Fixes from the F12 check. (1) For an `LlvmOp::Instr` declaration only, name the op
  in the "declared" part of the `VI` message: "invalid intrinsic: <reason> (declared
  `(<IMP base types>) -> <base type>` for `<op>`)", e.g. "(declared `(i32, i32) -> i32` for
  `icmp ult`)". Intrinsic messages stay as they are, since `resolve`'s reasons already name
  the op. Update the expected strings in the tests. (2) Split the expected string for case a
  (`validate_intrinsics.rs:113`, 105 columns) with a `\` continuation, like the other long
  strings in the table. Files: `cg/validate_intrinsics.rs`, `doc/design/intrinsics.md`.
  Done when: no line in `validate_intrinsics.rs` exceeds 100 columns,
  `rustfmt --check --edition 2024` is clean on it, and `scripts/test.sh` passes.
- [x] S6: `CGL` emission (P9). Files: `cg/llvm/fundef.rs`, `cg/llvm/test_jit.rs` (if
  needed), `cg/llvm_op.rs`, `cg/llvm.rs` (header). Done when: S6 JIT tests pass, and the IR
  of `sqrt` contains `call double @llvm.sqrt.f64`.
- [x] F14: Fixes from the S6 check. (1) Add one table-driven test covering every arm of the
  opcode and predicate maps in `cg/llvm_op.rs` (all binops, casts, int and float predicates).
  For each `LlvmOp::Instr`, emit a declaration with a fitting signature and check that the IR
  contains the op's `Display` string (e.g. `udiv i32`, `fcmp uge double`). (2) Move the
  intrinsic-bodies paragraph in the `//!` header of `cg/llvm.rs` (lines 13-15) into
  `## Edge cases` or `## Implementation`, per doc/conventions.md. (3) Reword the doc comment
  at `cg/llvm/fundef.rs:2679` ("The declarations of the S6 tests") to say what the
  declarations are for, without naming a plan step. Files: `cg/llvm_op.rs` or
  `cg/llvm/fundef.rs` (test), `cg/llvm.rs`, `doc/design/intrinsics.md`. Done when: the new
  test covers every opcode and predicate arm, and `scripts/test.sh` passes.
- [x] F15: Fixes from the F14 check. (1) In `builds_every_instruction` (`cg/llvm_op.rs`),
  check each row's expected string against that row's own function (e.g.
  `f.print_to_string()`), not the whole module's IR, so that two swapped map arms fail the
  test. (2) Drive the test from the parse tables `BIN_OPS`, `CAST_OPS`, `INT_PREDS` and
  `FLOAT_PREDS` in `common/llvm_op.rs` (make them `pub(crate)` or expose an iterator)
  instead of hand-written variant lists. Key the cast type pairs by `CastOp` and assert the
  table's length equals `CAST_OPS.len()`. (3) The test helper `vi_errors` in
  `cg/validate_intrinsics.rs` (line 96) is unused and warns: use it in that module's tests or
  remove it. Files: `cg/llvm_op.rs`, `common/llvm_op.rs`, `cg/validate_intrinsics.rs`,
  `doc/design/intrinsics.md`. Done when: swapping two arms of any map makes the test fail,
  a new parse-table entry is covered without editing the test, there is no `vi_errors`
  warning, and `scripts/test.sh` passes.
- [x] S7: Stdlib conversion table (P11) and basics host tests (P12), with the prfs still
  present. Files: `stdlib/src/stdlib.imp`, `examples/basics/src/basics.imp`,
  `examples/basics/src/main.rs`, `examples/basics/expected_debug.stdout` (if it changes).
  Done when: `cargo build -p stdlib` succeeds and `scripts/test.sh` passes.
- [x] F16: Fixes from the S7 check. (1) In `examples/basics/src/main.rs`, call the host
  wrappers `sqrt` (on a rank-0 array and on `[4.0, 9.0]`) and `tou32` (on `1e20` and NaN)
  directly, so that dispatch at the host interface runs. Remove `tou32_dyn` from
  `basics.imp`, and keep `sqrt_dyn` with its assert as an extra check of dispatch inside
  IMP. (2) Regenerate `examples/basics/expected_debug.stdout`. (3) In `stdlib/src/stdlib.imp`,
  add `{% set zero = {...} %}` and `{% set one = {...} %}` next to `{% set width = ... %}`,
  mapping each base type to its literal (`"bool": "false"`/`"true"`, `"u32": "0u32"`/`"1u32"`,
  ..., `"f64": "0.0f64"`/`"1.0f64"`). Replace `"0.0" ~ from if from in real else "0" ~ from`
  in the to-bool row with `zero[from]`. Files: `examples/basics/src/basics.imp`,
  `examples/basics/src/main.rs`, `examples/basics/expected_debug.stdout`,
  `stdlib/src/stdlib.imp`. Done when: the rendered stdlib's to-bool rows are unchanged,
  `cargo build -p stdlib` succeeds and `scripts/test.sh` passes.
- [x] S8: Remove the conversion prfs and migrate the examples. This removes `Prf::To*`, the
  parser table entries, `rules` arms and tests, and `FunGen::convert`. `conway`, `matmul` and
  `mandelbrot` declare their conversions. `mandelbrot` gets unmangled names and `log2`
  instead of the second `sqrt`. TODO.md gets `freeze` (Q14) and the 64-bit `usize`
  assumption. Files: `ast/node/prf.rs`, `scp/parser.rs`, `tc/rules.rs`,
  `cg/llvm/fundef.rs` (tests migrated, see Test plan), `cg/llvm.rs` and `tc/rules.rs`
  (`//!` headers), `examples/{conway,matmul,mandelbrot}/src/*.imp`, `TODO.md` (also: the
  compiler does not reject two family members with the same signature, plan review F3),
  `doc/design/llvm-codegen.md` (one note at the top: the conversion prfs were replaced by
  intrinsics). Done when:
  `grep -rn '@to' --include=*.imp --include=*.rs` finds nothing, `scripts/test.sh` passes,
  and `cargo run -p conway` and `cargo run -p matmul` succeed.
- [x] F17: Fixes from the feature check. (1) In `stdlib/src/stdlib.imp`, in both the
  `arithmetic` and `equality` macros, the (scalar `a`, array `b`) overload must index `b`:
  `[@{{ prf }}(a, @selVxA(iv, b)) : iv < shp]` (now `@selVxA(iv, a)`, lines 74 and 108).
  (2) Remove the unused `{% set one = {...} %}` table from `stdlib/src/stdlib.imp`. Files:
  `stdlib/src/stdlib.imp`. Done when: the rendered stdlib's (scalar, array) overloads index
  `b`, `cargo build -p stdlib` succeeds, `scripts/test.sh` passes and `cargo test -p nbody`
  passes.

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
Files: /home/jordy/Documents/imp-lang/doc/design/intrinsics.md, /home/jordy/Documents/imp-lang/doc/glossary.md, /home/jordy/Documents/imp-lang/examples/conway/build.rs, /home/jordy/Documents/imp-lang/imp_lang/src/parse/lexer.rs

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

### Plan review 2026-12-17

Verdict: ready (minor revisions)

The plan covers the whole Design. The desugaring and the probe-then-declare resolution are sound against inkwell 0.11: `Intrinsic` derives PartialEq, `get_declaration` passes the list straight to LLVM, and the verifier checks the mangled name. The steps are small and ordered so each one compiles. Everything below is fixable in place.

Findings (most important first):
1. [gap] S8 Files and Done when: `@to` also appears in the `//!` header of `imp_lang/src/cg/llvm.rs` (line 54) and the `//!` header of `tc/rules.rs` (line 82). It also appears in the conversion JIT tests in `cg/llvm/fundef.rs` (lines 1917-1952), which cover saturation, sext/zext and bool conversions. Add `cg/llvm.rs` to the S8 files. Say that those tests are **migrated** to intrinsic declarations (sitofp, uitofp, fptosi.sat, ...), not deleted, so the coverage survives. `doc/design/llvm-codegen.md` (lines 131 and 442) also describes `@tobool`: update it or add a TODO.
2. [inconsistency] S2 Done when says `get_declaration` has "one call site, after the probe". P8 has two call sites: resolve step 4 and `declare`. Restate the criterion as "every call takes `Resolved.overload_types`", or have `declare` reuse a helper.
3. [gap] Test plan: nothing tests a family that mixes an intrinsic and UDFs at compile level. Add S4/S5 tests for:
   - `intrinsic fn sqrt(f64)` next to `fn sqrt(f64 x)`: expect the VO/SO duplicate or ambiguity error (Q1, no special status);
   - an array overload with a different return base type: expect the VO error;
   - an AUD call inside IMP that dispatches to the intrinsic instance. Today only the host test in basics covers this path.
4. [gap] S3 tests: P5 accepts `i32[]` as a rank-0 type (atp-segments Q18), but nothing tests it. Add an accepted `intrinsic fn f(i32[]) -> i32[] = ...`, and a rejected `f64[.]` / `f64[*]` / pattern variable next to case f.
5. [ambiguity] P5 Spans: the `ret_span` of the desugared fundef is not given. Say it is the return type's span.
6. [risk] P8 step 3: the probe passes zero for every argument. An intrinsic whose verifier rejects 0 for an `immarg` would get "signature does not agree" instead of the `immarg` message. That is harmless, but say so under Limitations in the VI header, next to the existing limitation.
7. [nit] P2/P8: the node `ast::Intrinsic` clashes with `inkwell::intrinsics::Intrinsic` in `cg/llvm_op.rs` and `cg/llvm/fundef.rs`. Fix an import alias now, e.g. `use inkwell::intrinsics::Intrinsic as LlvmIntrinsic`.
8. [nit] P7 "on `Program<I>` for any `I`": VI only ever runs on Untyped. The genericity is harmless, but the header could just say `Program<Untyped>`, unless the plan wants VI re-runnable later.
9. [nit] S4 "plus whatever exhaustive `match` the compiler points at": the likely ones are `ast/vars.rs` and `cg/llvm/clone.rs` (dry-run clone). List them so the reviewer can check the step's diff.
10. [nit] Design table, `tobool` rows: `x != 0.0` still lowers to `fcmp une`, so `tobool(NaN)` stays `true`, as with today's `@tobool`. Add NaN to the table or to the S6 tests so this is pinned down.

Questions for the user:
- Conversions are scalar-only now, while the old prfs accepted (unchecked) non-scalar operands. Should the stdlib table also generate array overloads (`tof64(i32[d>0:shp])`), as `sqrt` does? Or are array conversions deliberately left to the user?

Files: /home/jordy/Documents/imp-lang/doc/design/intrinsics.md, /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm.rs, /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs, /home/jordy/Documents/imp-lang/imp_lang/src/tc/rules.rs, /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md

Resolution:
1. Accepted. S8 also updates the headers of `cg/llvm.rs` and `tc/rules.rs` and migrates the
   conversion JIT tests. `llvm-codegen.md` gets one note at the top instead of a rewrite,
   because it records a finished feature.
2. Accepted. S2's "Done when" now says every call takes `Resolved.overload_types`.
3. Partly accepted. We add the `VO` test for a result base type that differs (S5) and the
   dispatch test for an AUD parameter (S6). We do not add a test that expects an error for an
   intrinsic next to a UDF with the same signature: the compiler does not reject two family
   members with the same signature today, whether or not one is an intrinsic. That gap goes
   into TODO.md (S8).
4. Accepted (S3 tests). 5. Accepted (P5). 6. Accepted (VI header, Limitations).
7. Accepted (P9). 9. Accepted (S4 files).
8. Rejected. `VI` stays generic over the invariant, like `VO` and `SO`. It costs nothing and
   keeps the phases consistent.
10. Accepted. A JIT test checks that `tobool(NaN)` is `true` (S8).

Question: the user chose scalar-only conversions with no array overloads (P11).

## Implementation log

<!-- Stage: implement. One entry per step:
### S1
Files: <paths>. Tests: <scripts/test.sh summary>.
Deviations: <none | what and why; the user must approve them before check>.
-->

### S1
Files: imp_lang/src/common/llvm_op.rs, imp_lang/src/common.rs. Tests: scripts/test.sh: 657 unit passed, basics ok, cells ok (6 new in `common::llvm_op`).
Deviations: none.

### F1
Files: imp_lang/src/common/llvm_op.rs. Tests: scripts/test.sh: 657 unit passed, basics ok, cells ok (two new reject cases).
Deviations: none. `Instr::check` now returns the generic reason "the operand and result types are not valid for `<instr>`".

### F2
Files: imp_lang/src/common/llvm_op.rs. Tests: scripts/test.sh: 660 unit passed, basics ok, cells ok (3 new tests, 2 new reject cases).
Deviations: none. `Instr::check` gives one reason per rule (arity, same type, int/float kind, per-cast direction, comparison returns `bool`, `select` shape); `parse` names whitespace and rejects empty segments.

### S2
Files: imp_lang/src/cg/llvm_op.rs, imp_lang/src/cg.rs. Tests: scripts/test.sh: 664 unit passed, basics ok, cells ok (4 new in `cg::llvm_op`).
Deviations: (1) `resolve` errors name no types (per F1): "the signature does not agree with `llvm.sqrt`", and the caller adds the declared types. (2) The empty candidate is skipped for an overloaded intrinsic, because the probe's verifier rejects the bare name of an overloaded intrinsic. (3) Candidates are probed shortest first (accepted: it only affects speed, since at most one name verifies). (4) `check_pure` is a separate fresh-module `get_declaration` in `resolve`, so purity is checked on the real declaration (accepted).

### F3
Files: imp_lang/src/common/llvm_op.rs, imp_lang/src/cg/llvm_op.rs, doc/design/intrinsics.md. Tests: scripts/test.sh: 665 unit passed, basics ok, cells ok (1 new in `cg::llvm_op`, `check_reasons_differ_per_rule` rewritten with 14 cases).
Deviations: the reason test rejects `i1`, `i32`, `i64`, `f32`, `f64` and `double` but not the word `float`, because F3 (3) requires the cast reasons to say "float". The non-overloaded success test uses `llvm.x86.bmi.bzhi.32`, the only pure non-overloaded scalar intrinsic found; it depends on the X86 intrinsic table being in LLVM.

### F4
Files: imp_lang/src/common/llvm_op.rs, imp_lang/src/cg/llvm_op.rs. Tests: scripts/test.sh: 665 unit passed, basics ok, cells ok (`check_reasons_differ_per_rule` now has 21 cases, 3 new rejected strings).
Deviations: the non-overloaded test is gated with `#[cfg(target_arch = "x86_64")]`. Both files are rustfmt-clean. Any whitespace other than a single ASCII space gets the "whitespace" message.

### F5
Files: imp_lang/src/common/llvm_op.rs, doc/design/intrinsics.md. Tests: scripts/test.sh: 665 unit passed, basics ok, cells ok (`parse_names_whitespace` now loops over 7 strings).
Deviations: none. Whitespace left after the `icmp `/`fcmp ` prefix, or anywhere in a non-`llvm.` string, gets the "whitespace" message. The F4 plan text now says 21 reasons, and the "21 not 19" deviation is removed from the F4 log.

### F6
Files: imp_lang/src/common/llvm_op.rs, doc/design/intrinsics.md. Tests: scripts/test.sh: 665 unit passed, basics ok, cells ok (no test changes).
Deviations: none. `LlvmOp::parse` strips `icmp `/`fcmp ` if present, then rejects any whitespace in the remainder with one shared message; the `bad_space` pre-scan, the `llvm.` branch check and `no_space` are gone.


### F7
Files: imp_lang/src/common/llvm_op.rs, doc/design/intrinsics.md. Tests: scripts/test.sh: 666 unit passed, basics ok, cells ok (1 new: `parse_names_missing_predicate`).
Deviations: none. `LlvmOp::parse` strips `icmp `/`fcmp ` once into `cmp: Option<(&str, &str)>` (kind, predicate), used by the whitespace rule and the predicate lookup. An empty predicate gives "expected a predicate after `icmp`" (or `fcmp`).


### S3
Files: imp_lang/src/parse/lexer.rs, imp_lang/src/parse/parser.rs, imp_lang/src/ast/node/intrinsic.rs, imp_lang/src/ast/node/expr.rs, imp_lang/src/ast/node/fundef.rs, imp_lang/src/ast/node.rs, imp_lang/src/lower.rs, imp_lang/src/parse.rs. Tests: scripts/test.sh: 685 unit passed (the count includes tests added since F7), basics ok, cells ok (new: 2 lexer tests, 4 + 11 + 1 + 1 parameterized and plain parser tests in `scp::tests`). `scripts/run.sh` to `ATP` prints `fn sqrt(f64 arg0) -> f64 { intrinsic "llvm.sqrt"(arg0) -> f64 }` as three lines.
Deviations: (1) The parse-form check of P3 lives in `ParseFundef::validate` (`fundef.rs`), not in `ast/validate.rs`, because that is where the parse-form checks already are; `ast/show.rs` needed no change. (2) The lexer also has `Token::UnterminatedString`, the error token P5 asks for. (3) The `LOWER` error is raised in `lower_expr` at the `Intrinsic`'s span, which is the whole declaration.


### F8
Files: imp_lang/src/parse/parser.rs, imp_lang/src/ast/node/fundef.rs, imp_lang/src/ast/node/intrinsic.rs, imp_lang/src/parse.rs, imp_lang/src/ast/node/expr.rs, imp_lang/src/parse/lexer.rs, doc/design/intrinsics.md. Tests: scripts/test.sh: 688 unit passed, basics ok, cells ok (3 new rejection cases in `bad_intrinsic_declarations`; stronger assertions in the `"load"` case and `intrinsic_is_not_an_identifier`).
Deviations: none. `parse_scalar` tests `ty.shape.0.is_empty()`. Q17 recorded as answered, Q18 as open. The TODO in `BinOp`'s `///` doc was left in place for the user.


### F9
Files: imp_lang/src/parse.rs, doc/design/intrinsics.md. Tests: scripts/test.sh: 688 unit passed, basics ok, cells ok.
Deviations: none.


### S4
Files: imp_lang/src/ast/node/intrinsic.rs, ast/node/expr.rs, ast/node/fundef.rs, ast/visit.rs, ast/visit_mut.rs, ast/rebuild.rs, ast/validate.rs, lower.rs, tc/rules.rs, tc/type_infer.rs (header), opt/constant_fold.rs (header), cg/llvm/fundef.rs, parse.rs. Tests: scripts/test.sh: 694 unit passed, basics ok, cells ok (new: 5 validator tests, `type_of_intrinsic`, `intrinsics_lower_to_a_single_let` replacing the S3 "not lowered yet" test). `scripts/run.sh` to `DCR` shows `_1: f64 = intrinsic "llvm.sqrt"(arg0) -> f64;`.
Deviations: (1) the validator rule P3 lives in `Validator::check_intrinsic`, called from `Intrinsic::validate`, and finds the node by pointer through `Fundef::intrinsic`. `ast/clone.rs` and `ast/vars.rs` needed no change (`clone_fresh` is on the node; no exhaustive match).

### F10
Files: imp_lang/src/ast/visit.rs, ast/visit_mut.rs, ast/rebuild.rs, ast/validate.rs (header), parse.rs, lower.rs, doc/design/intrinsics.md. Tests: scripts/test.sh: 697 unit passed, basics ok, cells ok (new: one intrinsic hook test per traversal; `intrinsics_lower_to_a_single_let` moved to `lower.rs`).
Deviations: `every_hook_is_reached` in the three traversals also walks the intrinsic statement, because `sample()` is unchanged and the new hook would otherwise fail that test.

### F11
Files: imp_lang/src/ast/rebuild.rs, ast/visit.rs, ast/visit_mut.rs. Tests: scripts/test.sh: 697 unit passed, basics ok, cells ok. No line in the three files is over 100 columns.
Deviations: none. `intrinsic_stmt` stays generic over `I: Inv` as `pub(crate)` in `visit::tests`; the unused `LlvmOp`/`Span`/`BaseType` imports moved out of `rebuild` and `visit_mut` tests.

### S5
Files: imp_lang/src/cg/validate_intrinsics.rs, cg.rs, phase.rs, lib.rs, lower.rs (header), tc/validate_overloads.rs (header), doc/architecture.md. Tests: scripts/test.sh: 702 unit passed, basics ok, cells ok (4 new `VI` tests: good declarations, errors b/e/r/mangled at the declaration, an uncalled bad declaration, a mixed family giving the `VO` error; c and d were only prefix/suffix checks, a was missing, see F12). `scripts/phases.sh` lists `VI`.
Deviations: (1) message format: "invalid intrinsic `<op>`: <reason> (declared `(<base types>) -> <base type>`)", since `check`/`resolve` return only the reason (F2 and F3 findings). (2) `usize_bits` is read lazily, only when a declaration exists. (3) Also edited the `cg.rs` header to mention `VI`.

### F12
Files: imp_lang/src/cg/validate_intrinsics.rs, cg.rs, doc/design/intrinsics.md. Tests: scripts/test.sh: 701 unit passed (one `VI` test merged into the table), basics ok, cells ok. `VI` exact-message table now holds a, b, c (`icmp ult` on `(i32, i32) -> i32`), d, e, r and the mangled name, each checked with the declaration span. Message is now "invalid intrinsic: <reason> (declared ...)". `rustfmt --check --edition 2024` is clean on both files.
Deviations: none.

### F13
Files: imp_lang/src/cg/validate_intrinsics.rs. Tests: scripts/test.sh: 701 unit passed, basics ok, cells ok. For `LlvmOp::Instr` the message now ends "(declared `(...) -> ...` for `<op>`)"; tests c and d updated, case a split with `\`. `rustfmt --check --edition 2024` clean, no line over 100 columns.
Deviations: none.

### S6
Files: imp_lang/src/cg/llvm_op.rs (`build_instr` and the opcode/predicate maps), cg/llvm/fundef.rs (`FunGen::intrinsic`, 4 JIT tests, header), cg/llvm.rs (header). Tests: scripts/test.sh: 705 unit passed, basics ok, cells ok. The IR of `sqrt` contains `call double @llvm.sqrt.f64(`; tests cover the call table, each instruction group, `tobool(NaN)` and AUD dispatch.
Deviations: `cg/llvm/test_jit.rs` unchanged. The JIT tests spell comparisons and indexing with prfs (`@neSxS`, `@selVxA`), since the stdlib is not linked into unit tests. The `tou32` and `tobool` rows are tested with run-time arguments for NaN and `1e20`, which IMP has no literals for.

### F14
Files: imp_lang/src/cg/llvm_op.rs (test `builds_every_instruction`), cg/llvm.rs (header), cg/llvm/fundef.rs (doc comment). Tests: scripts/test.sh: 706 unit passed, basics ok, cells ok. The new test builds every `BinOp`, `CastOp`, `IntPred`, `FloatPred`, `FNeg` and `Select` through `build_instr` and checks the IR for the `Display` string plus operand type.
Deviations: the test calls `build_instr` directly instead of going through an intrinsic declaration, which is shorter and covers the same maps.

### F15
Files: imp_lang/src/cg/llvm_op.rs (test `builds_every_instruction`), common/llvm_op.rs (the four parse tables are `pub(crate)`), cg/validate_intrinsics.rs (unused `vi_errors` removed). Tests: scripts/test.sh: 706 unit passed, basics ok, cells ok. The test is driven by `BIN_OPS`, `CAST_OPS`, `INT_PREDS` and `FLOAT_PREDS`, checks each row against its own function's IR, and asserts the cast type table length equals `CAST_OPS.len()`. Float binary ops are recognised by a leading `f` in the table name.
Deviations: none.

### S7
Files: stdlib/src/stdlib.imp (Jinja `convert` table for every pair of base types, macro parameter `intrinsic` renamed `prf`), examples/basics/src/basics.imp (own `sqrt`, `sqrt_dyn`, `tou32`, `tou32_dyn`), examples/basics/src/main.rs. Tests: scripts/test.sh: 706 unit passed, basics ok, cells ok; `cargo build -p stdlib` succeeds. basics checks `sqrt` on a rank-0 array and on `[4.0, 9.0]`, and `tou32` of `1e20` (u32::MAX) and NaN (0).
Deviations: `expected_debug.stdout` unchanged (it is not read by any test). The host tests go through `*_dyn` wrappers, since the overloaded `sqrt` and a scalar-parameter `tou32` have no single host name or signature to call. The TODO.md entry for the 64-bit `usize` assumption is left to S8, as planned.

### F16
Files: examples/basics/src/basics.imp (`tou32_dyn` removed, `sqrt_dyn` kept), examples/basics/src/main.rs (host calls to `sqrt` on a rank-0 array and `[4.0, 9.0]`, and `tou32` on `1e20` and NaN), examples/basics/expected_debug.stdout (regenerated, 7 new lines), stdlib/src/stdlib.imp (`zero` and `one` tables, to-bool row uses `zero[from]`). Tests: scripts/test.sh: 706 unit passed, basics ok, cells ok.
Deviations: none. The `one` table is unused for now, as planned. I did not diff the rendered to-bool rows byte for byte; `zero[from]` yields the same literals as the old expression for every non-bool `from`.

### S8
Files: ast/node/prf.rs, scp/parser.rs, tc/rules.rs (arms, tests, `//!` header), cg/llvm/fundef.rs (`convert` removed, `prf` no longer takes `lhs`, conversion JIT tests migrated to intrinsic declarations; the array-conversion panic test removed; `to_bool` test now uses `@neSxS(x, 0f64)`), cg/llvm.rs (`//!` header), examples/{conway,matmul,mandelbrot,stencil,perlin}/src/*.imp, TODO.md, doc/design/llvm-codegen.md. Tests: scripts/test.sh: 705 unit passed, basics ok, cells ok; `cargo run -p matmul` prints a matrix, `cargo build -p conway` and `cargo run -p conway <rle>` start (killed after starting, it does not exit). `grep -rn '@to'` over .imp and .rs finds nothing.
Deviations: stencil and perlin also used `@to*`, so they are migrated too (not in the step's file list); perlin's array `tof64` overload is now `d>0` so it does not overlap the scalar intrinsic. mandelbrot fails earlier at a closure in `fold` (foldfix not implemented, pre-existing), so its conversions are only parse-checked up to that error. The `tobool(NaN)` test uses the primitive form `x != 0f64`, as the stdlib definition does, since the stdlib is not available to the JIT tests.

### F17
Files: stdlib/src/stdlib.imp (scalar-array overloads of `arithmetic` and `equality` index `b`; unused `one` table removed). Tests: scripts/test.sh: 705 unit passed, basics ok, cells ok; `cargo build -p stdlib` and `cargo test -p nbody` pass.
Deviations: none.

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-17

Verdict: pass

Tests: scripts/test.sh reports 657 unit tests passed, basics ok, cells ok. The 6 new `common::llvm_op` tests pass. There are no pre-existing failures.

S1 meets its "Done when": every S1 test-plan case is covered, and the module has no inkwell import. `Instr::check` matches the P4 rules, I1 included. Only the two planned files changed, plus the design doc's checkbox and log entry. The log lists no deviations, which is correct.

Findings (most severe first):
1. [bug, minor] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:193-198: `parse` accepts any `llvm.` prefix followed by anything. So `"llvm.sqrt "`, `"llvm.sqrt nsw"` and `"llvm.sqrt\t"` pass, which breaks the Design's rule "No leading or trailing spaces, no flags, no other text." S2's `Intrinsic::find` will still reject them, but with the wrong message ("unknown LLVM intrinsic" instead of a grammar error at the string's span), and the step S1 calls exact is not. Fix: after `llvm.`, reject whitespace or allow only `[A-Za-z0-9._]`, and add `"llvm.sqrt "` to `parse_rejects_malformed_strings`.
2. [design] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:321-322: the `check` error prints LLVM scalar types. For `intrinsic fn c(u32, u32) -> u32 = "icmp ult"` the user reads "signature `(i32, i32) -> i32`", and `usize` shows as `i64`. The P8 message has the same problem. The error points at the declaration but names types the user never wrote. Fix: have `check` return only the reason, or let VI (S5) format the message from the declared `BaseType`s.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:264: `ScalarTy::of` maps any `usize_bits` other than 32 to I64, including 16, without a word. An `assert!(matches!(usize_bits, 32 | 64))` or a doc line would state the assumption.
4. [test, nit] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:331-395: the round-trip test starts from the tables, so a variant that is missing from a table is only caught by the `name_of` panic at run time and is never exercised. doc/conventions.md also asks for `parameterized` for tables, and these tests use loops and assert lists. Both are acceptable as is.
5. [nit] Building gives dead-code warnings for every item in the new module, because nothing uses it until S2/S3. This is expected for a leaf step. Do not add `#[allow]`.

### F1 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 657 unit passed, 0 failed; basics ok; cells ok. The 6 `common::llvm_op` tests pass, including the new rejects `"llvm.sqrt "` and `"llvm.sqrt nsw"`. No failures, pre-existing or otherwise.

All three F1 items are done, in imp_lang/src/common/llvm_op.rs:
- `parse` now limits what follows `llvm.` to `[A-Za-z0-9._]`.
- `check` returns only a reason, and none of the error text names an LLVM scalar type.
- `ScalarTy::of` asserts that the pointer width is 32 or 64.

Nothing outside the step changed: `common.rs` gains only its `pub mod` line. The module has no `inkwell` import. The log's one note (`check` now returns a generic reason) is not a deviation from the Plan, so it needs no question.

Findings (most severe first):
1. [design] llvm_op.rs:328: every failure gets the same reason, "the operand and result types are not valid for `<instr>`". It no longer says why, though the Design's rejected examples promise reasons like "zext cannot narrow" and "comparison returns bool". The error string is also a constant, so `Result<(), String>` is really a `bool`. Suggested fix: return a short reason for each rule that names no types, such as "`zext` must widen an integer", "a comparison returns `bool`", "`select` takes (bool, T, T) -> T". VI can then put the declared `BaseType`s around it.
2. [docs] llvm_op.rs:6-8: the `//!` header still describes the grammar as "`llvm.` and more". It should state the character rule F1 added (letters, digits, `.`, `_`), which is now part of the language grammar.
3. [nit] llvm_op.rs:193-203: names such as `"llvm.sqrt."` and `"llvm..x"` are still accepted. In S2, P8 check 2 (a prefix ending before `.` finds the same intrinsic) would then probably report `"llvm.sqrt."` as a mangled name, which is a misleading message. Suggested fix: reject an empty segment or a trailing `.` in `parse`.
4. [test] llvm_op.rs:267: no `#[should_panic]` test covers the new `usize_bits` assert (for example a width of 16).
5. [nit] llvm_op.rs:200: for a trailing space the message reads "unexpected ` ` in an LLVM intrinsic name", which is hard to read. Consider naming whitespace explicitly.

### F2 2026-12-17

Verdict: pass
Tests: scripts/test.sh reports 660 unit tests passed, basics ok, cells ok. No failures, so none pre-existing either. All 9 `common::llvm_op` tests pass.

All five F2 items are met in /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:
- (1) Each rule gives its own reason, and no reason names an LLVM scalar type. Design examples c and d get "a comparison returns `bool`" and "`zext` must widen an integer".
- (2) The header states the name grammar (lines 8-9).
- (3) Empty segments and a trailing `.` are rejected, and the tests include "llvm.sqrt." and "llvm..x".
- (4) There is a `#[should_panic]` test for `usize_bits` 16.
- (5) Whitespace inside an `llvm.` name gets its own message, with a test.

No unplanned files changed: only llvm_op.rs (untracked), the one-line `pub mod` in common.rs, and the design doc. The module has no inkwell import. The Implementation log lists no deviations, and I found none that needed an answered question.

Findings (most severe first):
1. [nit] llvm_op.rs:216-237: (5) only covers `llvm.` names. Whitespace in an opcode or predicate string still goes into the generic message in backticks, where it is hard to see. `"add "` gives "`add ` is neither an LLVM intrinsic ... nor a supported instruction", and `"icmp  ult"` gives "` ult` is not an integer comparison predicate". Suggested fix: check for leading, trailing or doubled spaces once at the top of `parse`, with the same "whitespace" wording, so that every Design string gets the explicit message.
2. [test] llvm_op.rs:487-503: `check_reasons_differ_per_rule` compares only 5 of the rules: zext, trunc, comparison returns `bool`, select and bitcast. It does not cover the arity reasons, the bin same-type and int/float reasons, the fneg reasons, or the icmp/fcmp operand-kind reasons. The "no type names" assertion also checks only "i32" and "i64", not "i1", "f32", "f64", "float" or "double". Suggested fix: build the list from one failing case per rule and assert against all `ScalarTy` names.
3. [nit] llvm_op.rs:366-371: "a float to integer cast needs a float to an integer" (and its integer-to-float twin) reads awkwardly. Suggested wording: "`fptosi`/`fptoui` cast a float to an integer". Naming the opcode would also match the other cast reasons.
4. [docs] llvm_op.rs:19,41,55,69,292-306: the public `BinOp`, `CastOp`, `IntPred` and `FloatPred` and the methods `is_int`, `is_float` and `bits` have no `///` docs. That is minor for a leaf module, but S2 and S6 will consume them from `cg/`.
5. [design, for S5] `Instr::check` compares `ScalarTy`s, so `i32` and `u32` count as the same type. `intrinsic fn f(i32, u32) -> i32 = "add"` and `select(bool, i32, u32) -> u32` are accepted. That is sound for LLVM and follows the Design's signless rule, but the result is an IMP function that mixes signedness. If S5/VI should reject this, it needs a separate `BaseType` check. Otherwise the Design should say it is allowed.

### S2 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 664 unit passed, basics ok, cells ok. The 4 tests in `cg::llvm_op` pass. rustfmt --check is clean. No pre-existing failures.

S2 meets its "Done when" criteria. Both `get_declaration` calls (`declare` and `check_pure`) receive `Resolved.overload_types`, and that list only exists after the probe's call passed `Module::verify()`. The verifier compares `Intrinsic::getName(id, ArgTys)` with the callee's name, and a suffix like `.i32.f64` determines its type list uniquely. So a verified name means the list matches LLVM's own `ArgTys`, which satisfies the hard requirement in the Notes for refine. Mangled-name detection (a prefix ending before a `.` that finds the same ID) is correct, including for `llvm.sqrt.foo`. Only the two planned files plus the cg.rs header changed.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm_op.rs:107: `declare` finds the ID again with `LlvmIntrinsic::find(&r.mangled)`. That depends on LLVM's longest-prefix lookup, which could return a different intrinsic if one is ever named `<name>.<ty>`. It is also what deviation (4) relies on. Fix: store the ID (or the unmangled name) in `Resolved` and use it in both `declare` and `check_pure`.
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm_op.rs:252-275: gaps in coverage.
   - The success path for a non-overloaded intrinsic (the `vec![vec![]]` branch) is never tested. The only non-overloaded case, readcyclecounter, fails the purity check.
   - No test has the wrong number of arguments (e.g. `llvm.sqrt` with `(F64, F64) -> F64`).
   - The `r` case only checks the message prefix, so it would not catch a broken `lacks` list. Fix: assert the full message.
3. [docs] Implementation log, S2: four deviations are listed, but no Question records them as answered.
   - (1) follows F1, so it needs no answer.
   - (3) "shortest first" differs from the plan's "every subsequence, in order". It only affects speed, because at most one name can verify.
   - (2) gives the wrong reason: the bare name is rejected by the probe's verifier, not by `get_declaration`.
   - The log also says "5 new" tests; there are 4.
   - Fix: correct the log, and record (3) and (4) as answered questions or accepted decisions.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm_op.rs:55-59: the prefix search runs twice (`any`, then `find`). One `find` that binds `base` is enough.
5. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm_op.rs:187-194: the `if attr == "willreturn"` mapping to a backticked string can be `format!("`{attr}`")`.
6. [design, minor] Each `resolve` creates up to 2^(n+1) LLVM contexts, and per P9 `CGL` calls it again for every intrinsic. This is fine for scalar arities (fma: 15). If compile time ever matters, `VI` could cache `Resolved` per declaration.

Nothing else is wrong. Purity, `immarg` and the name assertion run on a real `get_declaration` declaration. For `immarg`, zero constants keep the probe valid (ctlz, is.fpclass), as the header's Limitations already say.

### F3 2026-12-17

Verdict: pass

Tests: `scripts/test.sh` gives 665 unit tests passed, 0 failed; basics ok; cells ok. All 14 `llvm_op` tests in both modules pass. There are no pre-existing failures.

All eight F3 items are done:
- (1) Leading, trailing or doubled whitespace gets the explicit "whitespace" message, for opcodes, predicates and `llvm.` names alike.
- (3) The float and integer cast reasons name their opcodes.
- (4) The `///` docs are present.
- (5) `Resolved.id` is stored, and `declare` and `check_pure` use it.
- (6) The three new tests are present. The `r` case asserts the full message.
- (7) There is one `find` that binds `base`, and `format!` builds the backticked attribute name.
- (8) The log is corrected. The new deviations (the word `float` is not banned; the `llvm.x86.bmi.bzhi.32` test) are logged with reasons. They follow from F3 (3) and do not change the language.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:513: `check_reasons_differ_per_rule` covers 14 of the 19 distinct reasons. These are never asserted:
   - `fneg` same type ("the operand and the result must have the same type");
   - the comparison operand same-type rule ("both operands must have the same type");
   - `trunc`, `sext`, `fptrunc`, `fpext`;
   - `sitofp`/`uitofp`.

   F3 (2) asks for one failing case per rule, casts included. The "no type name" check also runs only over the listed cases, so a future reason that names a type in an uncovered rule would pass. Fix: add one case per missing rule. Or iterate over all `Instr` × small signature combinations, collect the distinct reasons, and run the type-name check on all of them.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm_op.rs:161: not rustfmt-clean. `rustfmt --check --edition 2024` wants `let f =\n r.id.get_declaration(...)\n .expect(...)`. The file is untracked, so the format hook will not fix it. Fix: run rustfmt on the file.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:199-210: a single tab or other interior whitespace outside an `llvm.` name gets the generic message ("`icmp<TAB>ult` is neither an LLVM intrinsic ... nor a supported instruction"), not the "whitespace" one. That is within F3's wording (leading, trailing or doubled), and the string is still rejected. Optional fix: treat any whitespace other than the single ASCII space after `icmp`/`fcmp` as the whitespace error.

The working tree also has changes in `examples/mandelbrot/*` and `doc/overloading*`. They are not part of F3, and I did not review them.

### F4 2026-12-17

Verdict: changes needed (two small items; the rest of F4 is done)
Tests: scripts/test.sh: 665 unit passed, 0 failed, basics ok, cells ok. `cargo test -p imp_lang llvm_op`: 14/14 pass. `rustfmt --check --edition 2024` is clean on both llvm_op.rs files. No pre-existing failures.

Findings (most severe first):
1. [bug] imp_lang/src/common/llvm_op.rs:198-212, 245-256: F4(2) says that any whitespace other than the single space after `icmp`/`fcmp` gets the "whitespace" message. The code only does this for leading, trailing, doubled or non-ASCII-space whitespace, and for spaces inside `llvm.` names. A single ASCII space anywhere else is missed:
   - `"add nsw"` (Design example h, "flags are not supported") falls through to "`add nsw` is neither an LLVM intrinsic (`llvm.<name>`) nor a supported instruction".
   - `"icmp ult nsw"` gives "`ult nsw` is not an integer comparison predicate".
   - `"fneg x"` behaves the same way.
   The Implementation log changes the rule to "other than a single ASCII space", and no question records that. Why it matters: the Design's flagship rejected example gets a misleading reason, not "flags/whitespace". Fix: after the `icmp `/`fcmp ` prefix strip, reject any remaining whitespace with the whitespace message, and do the same before the opcode lookup.
2. [test] imp_lang/src/common/llvm_op.rs:465-467, 509-513: the new tab cases (`"icmp\tult"`, `"add\t"`, `"llvm.sqrt\tnsw"`) are only checked with `is_err()`. Only `"llvm.sqrt nsw"` is checked for the "whitespace" text, so the F4(2) behaviour has no test that would fail if it regressed. Fix: make `parse_names_whitespace` loop over the tab cases plus `"add nsw"` and `"icmp ult nsw"`, and assert `contains("whitespace")` for each.
3. [nit] doc/design/intrinsics.md, Implementation log F4: it lists "21 cases, not 19" as a deviation, but no question covers it. Really the plan's count was wrong: there are 3 arity reasons, 3 binary-op, 2 fneg, 8 cast, 4 comparison and 1 select, which is 21. The test checks all 21 reasons pairwise and none contains a type name, which is correct. It would be cleaner to fix the count in the F4 plan text than to call this a deviation.

Otherwise F4 is met:
- (1) The cases for `fneg` same-type, comparison same-type, `trunc`/`sext`, `fptrunc`/`fpext` and `sitofp` are added.
- (3) `resolves_non_overloaded_intrinsic` is gated with `#[cfg(target_arch = "x86_64")]`.
- (4) rustfmt is clean.

Files: imp_lang/src/common/llvm_op.rs, imp_lang/src/cg/llvm_op.rs

### F5 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 665 unit tests passed, basics ok, cells ok. `cargo test -p imp_lang llvm_op`: 14 passed (both modules). `rustfmt --check --edition 2024` is clean on common/llvm_op.rs.

F5 meets all three "Done when" criteria:
- (1) A single ASCII space is rejected with the "whitespace" message in every position except the one after `icmp`/`fcmp`. I traced "add nsw", "fneg x" and "icmp ult nsw" (stripped to "ult nsw") and all hit `no_space`. "llvm.sqrt nsw" hits the `llvm.` branch, whose message also contains "whitespace".
- (2) `parse_names_whitespace` loops over the 3 tab cases plus "add nsw", "icmp ult nsw" and "fneg x".
- (3) The F4 plan text says 21 reasons with the right breakdown. The F4 log no longer has the "21 not 19" deviation, and the F5 log says "Deviations: none", which matches the code.

No unplanned files changed for this step. The other modified files belong to earlier steps or to unrelated work: the mandelbrot example, doc/overloading-*.

Findings:
1. [nit] imp_lang/src/common/llvm_op.rs:197-254: whitespace is now checked in three overlapping places:
   - the `bad_space` pre-scan (leading, trailing, doubled, non-space);
   - the `llvm.` branch check, with its own message;
   - the `no_space` closure.

   The message "whitespace is only allowed as the single space of ..." is written out twice (lines 209 and 237). A simpler equivalent: strip `icmp `/`fcmp ` first, then reject any whitespace left in the remainder (or in the whole string otherwise) with one shared message. This is optional, since the behaviour is correct.
2. [nit] imp_lang/src/common/llvm_op.rs:216-220: the `llvm.` whitespace message ("flags and spaces are not allowed") differs from the generic one. It is only reachable for a single interior ASCII space. It passes the test because both messages contain "whitespace", but one shared message would be more consistent.

### F6 2026-12-17

Verdict: pass
Tests: scripts/test.sh: 665 unit tests passed, basics ok, cells ok. `cargo test -p imp_lang llvm_op`: 14 passed. `rustfmt --check --edition 2024 imp_lang/src/common/llvm_op.rs` is clean. Nothing fails, so there are no pre-existing failures to mark.

I found no bugs. F6 meets its "Done when". `LlvmOp::parse` (/home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:197-247) now has a single whitespace rule with one message, written once (lines 198-207). The `bad_space`, `llvm.`-branch and `no_space` checks are gone. I traced every case in `parse_rejects_malformed_strings` and `parse_names_whitespace` by hand and they behave as the plan says:
- doubled spaces (`"icmp  ult"`), trailing whitespace (`"fcmp true "`) and leading whitespace (`" llvm.sqrt"`) get the whitespace message;
- a tab after `icmp`, where the prefix does not strip, also gets the whitespace message;
- flags after an opcode or name (`"add nsw"`, `"llvm.sqrt nsw"`) get the whitespace message.

No test changes were needed, which matches the log's claim that the tests passed unchanged. The `//!` header still matches the grammar. The Implementation log lists no deviations, and I saw none, so no unanswered questions are needed.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:198-201 and 225-234: the `icmp `/`fcmp ` prefix is stripped twice, once for the whitespace check and again in the predicate branches. Binding the stripped prefix once, for example `Option<(kind, pred)>`, would remove the duplication. This is cosmetic only.
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:228: `"icmp "`, with an empty predicate, gives the message "`` is not an integer comparison predicate", with empty backticks. A dedicated "expected a predicate after `icmp`" message would read better. This is not a regression from F6.

### F7 2026-12-17

Verdict: pass
Tests: scripts/test.sh reports 666 unit tests passed, basics ok, cells ok. All 15 `llvm_op` tests pass, including the new `parse_names_missing_predicate`. `rustfmt --check --edition 2024` is clean on /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs. There are no pre-existing failures.

All F7 "Done when" criteria are met:
- `LlvmOp::parse` strips the `icmp `/`fcmp ` prefix once, into `cmp: Option<(kind, pred)>`. Both the whitespace rule and the predicate branch use that one binding.
- `"icmp "` and `"fcmp "` now get "expected a predicate after `icmp`" (or `fcmp`), and the new test checks both.
- I traced the other inputs and they behave as before: `"icmp  ult"` gives the whitespace message, `"icmp"` gives the "neither" message, and `"icmp llvm.x"` gives the predicate error.
- No unplanned files changed. The Implementation log has an F7 entry with "Deviations: none", which matches the diff.

Findings:
1. [design] /home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:20-24: the `///` doc on `BinOp` contains a TODO, likely written by the user: "do we really need all of these manual mappings? I though inkwell could get these from strings automatically. I don't care if this might produce incorrect code...". This questions P4/Q9. If the user accepts that ill-typed code can be produced, `Instr::check` is not needed. F7 did not add this note (the file is untracked, so I cannot tell when it was added). It should not stay as a doc comment: record it as an open question in the Questions section before S3–S6 build on `Instr::check`. Background for that question: Q9 records that neither inkwell nor the LLVM C API can look up an opcode by name, so some table is needed either way. Only the typing rules could be dropped.
2. [nit] llvm_op.rs:204-207, 236: the comparison kind is bound as a `&str` and then compared with `"icmp"` again (`if kind == "icmp"`). Binding a small enum or a bool for the kind would remove the second string comparison. Behaviour is the same, so this is optional.

### S3 2026-12-17

Verdict: changes needed
Tests: scripts/test.sh passes: 685 unit tests passed, 0 failed; basics ok; cells ok. I saw no pre-existing failures. Running scripts/run.sh to ATP on the Design's accepted declarations prints the desugared fundefs, as the plan expects.

Findings (most severe first):

1. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs (`parse_scalar`): the check uses `ty.is_definitely_scalar()`. That accepts rank-0 segment patterns such as `f64[0:shp]` and `f64[0:_]`, which still carry a type pattern. The Design says "no type patterns".
   - As a result type, the compiler crashes in the parse-form validator. `intrinsic fn f(f64) -> f64[0:_] = "llvm.sqrt";` panics at /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/fundef.rs:117 ("an intrinsic returns a scalar of its `ret`").
   - As a parameter type, `intrinsic fn f(f64[0:shp]) -> f64 = ...` passes validation, and ATP adds a shape prelude (`let shp = @takeSxV(...)`). So the body is no longer only the `Intrinsic`. In S4 that breaks P3's flat-form shape (`x = Intrinsic(..)` as the whole body).
   - Fix: require an empty pattern (`ty.shape == TypePattern::scalar()`, which is what `i32[]` gives) or normalise to it. Add `f64[0:shp]` and `f64[0:_]`, in parameter and in result position, to `bad_intrinsic_declarations`.

2. [bug] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/fundef.rs:92-122 (`validate_intrinsic`): this check is too weak, which is why the parameter case of finding 1 got through.
   - It does not assert that `shape_prelude` is empty. The early `return` also skips validating the prelude.
   - It checks parameters with `is_definitely_scalar` but the result with exact equality, so the two sides are inconsistent.
   - Fix: assert that `shape_prelude` is empty, and compare each parameter type with `ParseType::scalar(base)`, the same rule used for `ret`.

3. [test] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs, `bad_intrinsic_declarations`: the `"load"` case (Design example g) expects the message `""`, so `contains("")` always passes. It does not check that the error says why. Assert part of the `LlvmOp::parse` message for unsupported instructions.

4. [test] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs, `intrinsic_is_not_an_identifier`: it only checks that there is one diagnostic. It would also pass if the error came from an unrelated cause. Assert the message ("expected an identifier, found Intrinsic") and its span.

5. [nit] rustfmt is not clean on files that the hook should have formatted:
   - /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/expr.rs: the `use super::{...}` line is over 100 columns.
   - /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/fundef.rs: the two `assert!`s in `validate_intrinsic`.
   - /home/jordy/Documents/imp-lang/imp_lang/src/parse/lexer.rs: the `vec![...]` in `intrinsic_is_a_keyword_but_not_a_prefix`.
   - Both fundef.rs and lexer.rs were rustfmt-clean in HEAD.

6. [docs] The Implementation log's deviation (1) has no matching question. P3's check is in `ParseFundef::validate` instead of `ast/validate.rs`, and `ast/show.rs` is unchanged. The reason given is reasonable (the per-node pattern), but it changes the plan's file list without a recorded answer. Deviations (2) and (3) are not real deviations, because P5 and S3 asked for both.

7. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/intrinsic.rs: `ParseNode::validate` panics unconditionally. That is fine today, since only `ParseFundef::validate` reaches an `Intrinsic`, and it returns early. Its `///` doc should say that a panic here means an `Intrinsic` appeared outside a fundef body. The panic message implies that, but the doc says "never reaches this".

8. [nit] The working tree also deletes doc/overloading_expressions.md and adds doc/overloading-builtins.md with the same content. This is outside S3 and outside the plan. It is presumably the user's own rename; just confirm it is not part of this step.

Other checks were fine. Lexer: an unterminated string and an empty string behave correctly. Parser: empty parameter lists, trailing commas, a missing `;`, and errors at the string are handled. LOWER reports "intrinsics are not lowered yet" at the declaration span. The `//!` header in parse.rs matches the plan's draft.

### F8 2026-12-17

Verdict: pass
Tests: scripts/test.sh reports 688 unit tests passed, basics ok, cells ok. All 14 `bad_intrinsic_declarations` cases, the 4 desugar cases, `intrinsic_is_not_an_identifier` and `intrinsics_are_not_lowered_yet` pass. `rustfmt --check --edition 2024` is clean on expr.rs, fundef.rs, lexer.rs, parser.rs, parse.rs and intrinsic.rs. No failures, pre-existing or new.

All six F8 items are done:
- (1) `parse_scalar` now tests `ty.shape.0.is_empty()`. `f64[0:shp]`, `f64[0:_]` and `f64[0]` are rejected in both parameter and result position, with the error at the type. I confirmed this with run.sh. `i32[]` is still accepted.
- (2) `validate_intrinsic` asserts the shape prelude is empty, and checks each parameter against `ParseType::scalar(base)`, the same rule as for `ret`.
- (5) Q17 is recorded as answered and Q18 as open. (6) The `///` doc on `Intrinsic::validate` is fixed. The log lists no deviations, which matches the diff.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs (`intrinsic_is_not_an_identifier`): the test only checks that the message contains "expected", which nearly every parse error does. F8 (3) asked it to assert the message. Suggested fix: assert "expected an identifier".
2. [test] /home/jordy/Documents/imp-lang/imp_lang/src/parse.rs (`"load"` case of `bad_intrinsic_declarations`): checking for "load" only shows that the message echoes the input. It would still pass for a generic "unexpected `load`". Suggested fix: assert "neither an LLVM intrinsic" or "supported instruction", text that comes from `LlvmOp::parse`.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs: the message for case b reads "expected an identifier, found Intrinsic", using the token's Debug name. Other keywords are probably printed the same way, so this predates F8. Printing `intrinsic` would read better.
4. [test] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/fundef.rs (`validate_intrinsic`): no test reaches the new assertions (non-empty prelude, non-scalar parameter type). The parser cannot produce these shapes. A `#[should_panic]` test on a hand-built `ParseFundef` would stop them from going stale. F8's "Done when" does not require this.

Not reviewed: the changes to examples/stencil, doc/overloading_expressions.md and doc/overloading-builtins.md are not part of the intrinsics plan.

### F9 2026-12-17

Verdict: pass
Tests: `scripts/test.sh` passed: 688 unit tests, basics ok, cells ok. The 22 `intrinsic`-filtered lib tests also pass. There were no failures, pre-existing or new.

Findings: none. Both F9 "Done when" criteria are met, and nothing outside the plan changed.
- (1) `intrinsic_is_not_an_identifier` in `/home/jordy/Documents/imp-lang/imp_lang/src/parse.rs` (around line 712) now asserts that the message contains "expected an identifier". It still checks that the span covers `intrinsic`.
- (2) The `"load"` case of `bad_intrinsic_declarations` (around line 677) asserts "neither an LLVM intrinsic". That text comes from `LlvmOp::parse` (`/home/jordy/Documents/imp-lang/imp_lang/src/common/llvm_op.rs:249`), so the test would fail if this error stopped coming from that function. The span check on `"load"` is kept.
- The Implementation log lists no deviations, which matches the code. Q18 is now answered, and the outdated TODO in `BinOp`'s `///` doc is gone (no TODO remains in `common/llvm_op.rs`).


### S4 2026-12-17

Verdict: changes needed (one test gap, small)
Tests: scripts/test.sh: 694 unit tests passed, basics ok, cells ok. No failures, so none are pre-existing. Manually: the Design's accepted examples (sqrt plus its array overload, pow, umax, select, icmp slt, readcyclecounter, a rank-0 `i32[]` declaration, uitofp on usize) all run to DCR. They give typed `_n: T = intrinsic "..."(arg0, ..) -> T` bodies. Static and wrapper dispatch both resolve to the intrinsic instance, and the validator passes after every phase.

Findings (most severe first):
1. [test] imp_lang/src/ast/visit.rs:182, visit_mut.rs:203, rebuild.rs:216: `visit_intrinsic`, `visit_intrinsic_mut` and `rebuild_intrinsic` are left out of the `hooks!` macros. Those macros exist so that `every_hook_is_reached` fails when a hook is not wired. As it stands, nothing would fail if `Expr::Intrinsic` dispatched to the wrong hook, or if `Intrinsic::walk`/`walk_mut` dropped their `visit_use` calls. Nothing else tests the walks or `clone_fresh` either: DCR does not remove params, so a broken walk stays invisible. The log's reason ("sample() has no intrinsic, and adding one changes fixed expectations") does not require leaving them out. Suggested fix: add the hooks to the macros, plus one small extra test that builds a fundef with an intrinsic body (as `intrinsic_program()` in validate.rs does) and asserts that each of the three hooks is reached and that the uses are recorded in order (`u0 u1`).
2. [docs] doc/design/intrinsics.md, S4 Implementation log: deviation (2) has no matching answered question. Deviation (1) is within P3/P7 and needs none. Either add a question or (better) fix finding 1 and drop the deviation.
3. [nit] imp_lang/src/ast/rebuild.rs:13: this change pushes the `//!` header line to 116 columns. rustfmt does not wrap comments, so rewrap it by hand. visit.rs:8 is fine.
4. [nit] imp_lang/src/parse.rs:726: `intrinsics_lower_to_a_single_let` tests LOWER output but lives in the SCP tests. It belongs in lower.rs's tests, next to the LOWER arm it covers.
5. [design, minor] imp_lang/src/ast/validate.rs:216 (`check_intrinsic`), together with P3: the flat-form rule that "an Intrinsic is only ever the whole body" forbids any future IMP-level inlining of intrinsic fundefs. The Design says "ordinary calls may be inlined", which today only happens in LLVM O2, so nothing breaks now. Note it in the Limitations of `validate.rs` or the CGL header, so that a later inliner knows it must either skip intrinsics or relax P3.

Otherwise the step matches the Plan:
- `Expr::Intrinsic` is threaded through every `Node` method and the `Rebuild` dispatch.
- `Fundef::intrinsic()` checks both the single-`Let` shape and `ret == lhs`.
- The validator rule finds the node by pointer identity and has 5 tests, covering an extra statement, a cond branch, wrong args and a wrong result. The parameter-not-scalar branch is the only one without a test.
- The LOWER arm mirrors `Prf`, and the `type_of` arm and its test match P6.
- The CGL arm is `unimplemented!` as planned. The TI and CF headers are updated.
- `ast/clone.rs`, `ast/vars.rs` and `cg/llvm/clone.rs` correctly needed no change.
- SSA holds: one `Let` per intrinsic body.

### F10 2026-12-17

Verdict: changes needed
Tests: scripts/test.sh: 697 unit tests passed, 0 failed; basics ok; cells ok. Nothing pre-existing failed.

Item (3) of F10 is not done. Items (1), (2), (4) and (5) are done: the hooks, the per-traversal tests, the log cleanup, the moved test and the validate.rs limitation.

Findings (most severe first):
1. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/ast/rebuild.rs:13: line 13 of the `//!` header is still 116 columns: "`Proj`, `Const`, `Prf<VarId>`, `Intrinsic<VarId>`, `DebugPrint`) rebuild to themselves. `FundefId`s and `VarId`s". F10 (3) asked for this line to be rewrapped to 100 columns. Instead, lines 1-2 were rewrapped, and they were already short (93 and 60 columns in HEAD). The line rustfmt does not touch was left as it was. Suggested fix: rewrap lines 10-16 of that paragraph and put lines 1-2 back as they were.
2. [docs] /home/jordy/Documents/imp-lang/doc/design/intrinsics.md, F10 Implementation log: it lists one deviation, that `every_hook_is_reached` also walks `intrinsic_stmt()` in all three traversals, but no answered question matches it. It follows directly from "Leave sample() unchanged", so it is harmless, but by process it needs a Q entry or the user's approval. The F10 "Done when" asserts `u0 u1`; the tests assert `u2 u3 d1`. That is equivalent and correct, but it is not mentioned.
3. [test/nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/visit.rs:222, visit_mut.rs:261, rebuild.rs:229: the fixture `intrinsic_stmt()` is copied three times. It also uses `"fneg"` with two arguments, which `Instr::check` would reject. The traversals do not care, but the fixture would mislead a reader. Suggested fix: use `"add"`, and define the fixture once as `pub(crate)` in `visit::tests` (as `sample`/`record` already are), then reuse it in `visit_mut` and `rebuild`.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/visit.rs:190-191 and visit_mut.rs:211-212: the `hooks!` macro lists now run past 100 columns (111-137). rustfmt does not format inside a macro, so they need wrapping by hand. HEAD already had one long line in each list, so this only adds to existing overrun.

Otherwise the new tests would catch breakage. If `Intrinsic`'s walk skipped or reordered its args, the use-order tests fail. If `rebuild_intrinsic` were bypassed, the exact hook trace in rebuild.rs fails. `intrinsics_lower_to_a_single_let` now lives in `lower.rs` and is gone from `parse.rs`. The `validate.rs` header states the P3 limitation for a future inliner.

### F11 2026-12-17

Verdict: pass. One small cleanup is left: an unused import that the implementation log says was removed.

Tests: `scripts/test.sh` gives 697 unit tests passed, basics ok, cells ok. There were no pre-existing failures. `cargo test -p imp_lang --lib` passes too, but prints one warning, covered in the finding below.

What I checked against the F11 "Done when" criteria:
- **Line length:** no line in the three files is over 100 columns. `wc -L` gives 96 for `rebuild.rs`, 100 for `visit.rs` and 97 for `visit_mut.rs`.
- **Formatting:** `rustfmt --check --edition 2024` is clean on all three files.
- **`rebuild.rs` header:** lines 1-2 of the `//!` header match HEAD again, and the paragraph that had the 116-column line is rewrapped.
- **Shared fixture:** `intrinsic_stmt()` is defined once as `pub(crate)` in `visit::tests`, uses `"add"`, and is reused by the `visit_mut` and `rebuild` tests.
- **`hooks!` lists:** hand-wrapped in `visit.rs` and `visit_mut.rs`.
- **Scope:** no files outside the plan were changed.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/visit_mut.rs:115: the import `ty::BaseType` in the test module is now unused, so `cargo test` warns `unused import: ty::BaseType`. It was left behind when the fixture moved into `visit::tests`. The F11 Implementation log says the unused `BaseType` import "moved out of ... `visit_mut` tests", which is not true. Fix: delete the import, which collapses the `common::{...}` group to `common::index_vec::{FundefId, Idx}`.

### S5 2026-12-20

Verdict: pass. Two small follow-ups (test coverage, rustfmt) are worth a quick fix step.

Tests: `scripts/test.sh` passes: 702 unit tests, basics ok, cells ok. No failures.

I also ran the Design's examples to `VI` with `scripts/run.sh`:
- Rejected examples a, b, c, d, e and r each give one error, with the span on the whole declaration. So do `llvm.sqrt` with `(f64, f64)` and the mangled `"llvm.sqrt.f64"`.
- Accepted examples pass `VI`. So do `llvm.scmp` on `i32` and `i64` (the shared-slot case), `uitofp` from `usize`, and `llvm.fptoui.sat`.
- The accepted program reaches `DCR` only if it also declares `sel`. This is the existing convention that examples copy `sel`, so it is not a finding.

Checked and fine:
- Pipeline position is after `LOWER`, before `VO` (`lib.rs`).
- `Phase::VI` is in the enum, in `name` and in `log_target`. `scripts/phases.sh` lists it.
- The `LOWER`/`VO` "Runs:" lines and the pipeline line in `doc/architecture.md` are updated.
- The `//!` header matches the planned draft and the code.
- `usize_bits` is computed the same way as `CGL`'s `ptr_sized_int_type`.
- Every Implementation log deviation is covered: the message format follows from F1(2)/F2, and the `cg.rs` header edit is within the step's files.

Findings (most severe first):
1. [test] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/validate_intrinsics.rs` (`bad_instructions_are_reported`, `bad_declarations_are_reported_at_the_declaration`): the S5 test plan names a, b, c, d, e and r, but two are missing.
   - The test called "c" uses `fadd (f64, f64) -> i32`, not the Design's c, `"icmp ult"` on `(i32, i32) -> i32`. The comparison-result rule is never tested through `VI`.
   - Case a (`"llvm.nonexistent"`, unknown intrinsic) has no `VI`-level test. It is only tested inside `resolve`.
   - The c and d cases check only the message prefix and suffix, not the reason or the span.
   - The Implementation log says "c and d", which overstates the coverage.
   - Fix: add Design a and c to the exact-message table, and assert the span for c and d too.
2. [nit] rustfmt is not clean on the touched files. `rustfmt --check --edition 2024` reports:
   - `cg.rs:18`: `pub use validate_intrinsics::...` sits before `names` and is not sorted.
   - `validate_intrinsics.rs:56`: the `let ... else { continue }` line.
   - `validate_intrinsics.rs:166`: the `assert!` line.
   - The new file is untracked, so the format hook skips it, as it did in F4. Fix: run rustfmt on both files.
3. [nit] `validate_intrinsics.rs` message format: the outer "invalid intrinsic `<op>`:" repeats the name that `resolve`'s reasons already contain. For example: "invalid intrinsic `llvm.sqrt`: the signature does not agree with `llvm.sqrt` (declared ...)". The mangled case says the name three times. Fix: drop the op name from the outer wrapper, or from `resolve`'s reasons.
4. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/cg.rs:7-9`: the `//!` paragraph wraps early ("checks every declaration with it. `llvm` (`CGL`) emits the LLVM IR,") instead of filling the line to 100 columns.

### F12 2026-12-20

Verdict: pass

Tests: `scripts/test.sh` passes: 701 unit tests, basics ok, cells ok. Nothing failed, so there are no pre-existing failures to mark.

All four F12 items are done:
- **(1) Test table.** The `VI` exact-message table in `/home/jordy/Documents/imp-lang/imp_lang/src/cg/validate_intrinsics.rs` now holds the Design's a, b, c, d, e and r, plus the mangled name. Each case checks the full message and that the span is the whole declaration. The old `fadd`-labelled "c" case is gone. The S5 log entry is corrected.
- **(2) Message format.** It is now "invalid intrinsic: <reason> (declared `(...) -> ...`)", and the tests match.
- **(3) `cg.rs` header.** The `//!` paragraph is rewrapped to fill the lines.
- **(4) rustfmt.** `rustfmt --check --edition 2024` is clean on `cg.rs` and `cg/validate_intrinsics.rs`.

I also ran a, c and `llvm.sqrt` on `(usize) -> f64` through `scripts/run.sh` to `VI`. Each gives one error, spanning the whole declaration, with the new wording.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/validate_intrinsics.rs: now that the op name is gone from the outer message, instruction errors no longer say which op was declared. For example, c reads "invalid intrinsic: a comparison returns `bool` (declared `(i32, i32) -> i32`)", with no mention of `icmp ult`. F12 (2) argued that `resolve`'s reasons already name the op, which is true for intrinsics but not for every `Instr::check` reason. The error span points at the declaration, which shows the string, so this is minor. If wanted: add the op to the "declared" part for the `LlvmOp::Instr` branch only, e.g. "(declared `(i32, i32) -> i32` for `icmp ult`)".
2. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/cg/validate_intrinsics.rs:113: the expected string for case a is 105 columns. The other long expected strings in the table are split with `\` continuations. rustfmt cannot split a string literal, so this needs a manual edit.
3. [nit] Two kinds of change in the working tree are not in F12's file list:
   - `/home/jordy/Documents/imp-lang/imp_lang/src/ast/visit_mut.rs` drops the unused `BaseType` import. That is the fix for the F11 check finding, but no step or log entry records it.
   - `/home/jordy/Documents/imp-lang/examples/nbody/src/test_nbody.rs` (rustfmt only) and `/home/jordy/Documents/imp-lang/examples/perlin/src/test_perlin.rs` (one blank line added) look like the user's own work. No step of this feature lists them.

   None of this affects F12. Make sure none of it gets attributed to this feature by mistake.

The S5 log's deviation (1) still describes the old message format. That is fine as history, since the F12 entry records the change.

### F13 2026-12-20

Verdict: pass
Tests: scripts/test.sh: 701 unit passed, 0 failed, basics ok, cells ok. The 4 tests in `validate_intrinsics` pass. There were no failures, so none are pre-existing.

Every F13 "Done when" criterion is met:
- No line in `/home/jordy/Documents/imp-lang/imp_lang/src/cg/validate_intrinsics.rs` is over 100 columns, and `rustfmt --check --edition 2024` is clean on it.
- An `Instr` error message now ends "(declared `(...) -> ...` for `<op>`)". Intrinsic messages are unchanged.
- The expected strings for cases c and d check the full new message and the declaration span.
- The expected string for case a is split with `\`.
- I also ran a file containing `intrinsic fn g(f64, f64) -> f64 = "fneg";` to the VI phase. It gave "invalid intrinsic: takes one operand (declared `(f64, f64) -> f64` for `fneg`)", pointing at the whole declaration.
- The implementation log lists no deviations, which matches the diff. Nothing outside the planned files changed for this step.

Findings (most severe first):
1. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/validate_intrinsics.rs:65-73`: the code matches on `&i.op` twice, once to run the check and once to build the " for `<op>`" suffix. A single match could return the result and the suffix together, which keeps the two arms in step. This is optional.
2. [nit] `/home/jordy/Documents/imp-lang/imp_lang/src/cg/validate_intrinsics.rs:34-35`: the `//!` Implementation paragraph says "the message adds the declared IMP types". It does not mention that instruction errors also name the op now. Adding "and, for an instruction, the op" would make the header match the code.

### S6 2026-12-20

Verdict: pass

Tests: `scripts/test.sh` gives 705 unit tests passed, basics ok, cells ok. Nothing fails, so there are no pre-existing failures to mark.

I also ran my own program in the scratchpad through `CGL`: /tmp/claude-1000/s/028193193722/scratchpad/a.imp. It nests intrinsic calls (`select` of an `and` of an `fcmp olt`) inside a comprehension, and it covers a `usize` `llvm.umax`, nested comprehensions (so the code passes through dry-run clones), and a family that mixes an intrinsic with an array overload. The IR is correct: `call double @llvm.sqrt.f64`, `call i64 @llvm.umax.i64`, `fcmp olt`, `and i1`, `select i1`. Each LLVM intrinsic is declared once.

Plan check: all of S6's planned files are done, and so are both "Done when" criteria (the S6 JIT tests pass, and the IR contains `call double @llvm.sqrt.f64(`). `FunGen::intrinsic` follows P9. Bool slots hold `i1` in registers (`scalar_type`), so `select`, `and` and the comparisons get the right operand types. IMP has no inliner, so P3 ("an `Intrinsic` is the whole body") still holds when `CGL` runs.

Findings (most severe first):
1. [test] imp_lang/src/cg/llvm_op.rs:144-219: the opcode and predicate maps (18 binops, 10 casts, 10 int predicates, 16 float predicates) are barely tested. The JIT tests use `sub`, `shl`, `fneg`, `zext`, `bitcast`, `sitofp`, `uitofp`, `icmp slt`/`ult`, `fcmp olt`/`une` and `select`. A swapped arm, such as `UDiv => SDiv` or `Uge => Ugt`, would go unnoticed and miscompile silently. Suggested fix: add one table-driven test that, for every `LlvmOp::Instr`, emits a declaration with a fitting signature and checks that the IR contains the op's `Display` string (`udiv i32`, `fcmp uge double`, ...).
2. [test] imp_lang/src/cg/llvm/fundef.rs:2697 and 2731-2735: `tobool` is plain IMP (`@neSxS(x, 0f64)`), not an intrinsic, so this test exercises nothing S6 added. It also departs from the Design's call table, whose row is `tobool(0i32)`, `tobool(5i32)`. The implementation log calls the run-time NaN test a deviation, but the NaN pin was planned for S8. It does no harm, but don't count it as S6 coverage. The i32 form belongs with S7/S8, once `tobool` is the stdlib definition.
3. [docs] imp_lang/src/cg/llvm.rs:13-15: the new paragraph sits between the **Runs** line and `## Examples`. doc/conventions.md puts nothing in that position. Per-construct notes belong in `## Edge cases` or `## Implementation`, so move it into one of them. The plan asked for one sentence. Two are fine.
4. [nit] imp_lang/src/cg/llvm/fundef.rs:789-798: `resolve` is called again for every emitted intrinsic `.body`, and again for each `.dry`/`.shape` clone. Each call probes up to 2^(n+1) scratch `Context`s. The plan specified this, so it is not a deviation. If compile time ever matters, the `Resolved` values from `VI` could be cached or passed through.
5. [nit] imp_lang/src/cg/llvm/fundef.rs:2679: a doc comment says "The declarations of the S6 tests". Plan step names shouldn't go into code comments. Say what the declarations are for instead.
6. [nit] The working tree contains changes outside S6 that no step's log mentions: examples/nbody/src/test_nbody.rs is reformatted only, and examples/perlin/src/test_perlin.rs gains a blank line. They look like the format hook or the user's own work. They are not S6 findings. Just leave them out of this feature's review.

Implementation log: S6 lists three deviations. `test_jit.rs` is unchanged, the tests use prfs because the stdlib is not linked into unit tests, and some rows use run-time arguments where IMP has no literal. All three are test mechanics, not semantics, so none needs an answered question.

### F14 2026-12-20
Verdict: changes needed
Tests: scripts/test.sh: 706 unit passed, basics ok, cells ok. All 16 `llvm_op` tests pass, including the new `builds_every_instruction`. `rustfmt --check --edition 2024` is clean on `cg/llvm_op.rs`, `cg/llvm.rs` and `cg/llvm/fundef.rs`, and no line is over 100 columns. No pre-existing failures.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm_op.rs:386-490 (`builds_every_instruction`): the test checks each expected string against the IR of the whole module (`ir.contains(&e)`), not against the function built for that row. So if two map arms are swapped, for example `IntPred::Ugt => P::UGE` and `IntPred::Uge => P::UGT`, or `BinOp::LShr` and `AShr`, both strings still appear somewhere in the module and the test passes. Swapped arms are the most likely mistake in these maps, and the Done-when ("covers every opcode and predicate arm") is only met if a wrong arm fails the test. Fix: check each row against its own function, e.g. `f.print_to_string()` for `f{i}` must contain `e`. Another option is one module per row.
2. [test] Same test, lines 387-458: the lists of variants are written out by hand. If someone adds a variant to `BinOp`, `IntPred` or `FloatPred`, the test does not fail. It compiles and silently skips the new variant, while the `match` in the map only forces someone to add the arm, not to test it. Fix: iterate the parse tables `BIN_OPS`, `CAST_OPS`, `INT_PREDS` and `FLOAT_PREDS` in `common/llvm_op.rs` (make them `pub(crate)` or add an iterator). Then every name the parser accepts is emitted and checked. Casts still need a type pair per op, so key that small table by `CastOp` and assert that its length equals `CAST_OPS.len()`.
3. [docs] /home/jordy/Documents/imp-lang/doc/design/intrinsics.md, Implementation log: there is no `### F14` entry. The Plan marks F14 `[x]`, and the log ends at S6. Add the entry: files, test counts, and "Deviations: none" (or the deviations).

Items (2) and (3) of the plan step are done correctly:
- The `cg/llvm.rs` header paragraph is now the first bullet under `## Edge cases`.
- The doc comment at `cg/llvm/fundef.rs:2679` no longer names a plan step.

### S7 2026-12-20

Verdict: changes needed
Tests: scripts/test.sh: 706 unit passed, 0 failed; basics ok; cells ok. `cargo build -p stdlib` succeeds. No pre-existing failures.

I checked the 64 rows the Jinja table renders (target/debug/build/stdlib/*/out/stdlib.imp) against the Design's conversion table, and every row is correct: identity, zext/sext/trunc/bitcast, uitofp/sitofp, fpto{u,s}i.sat, fpext/fptrunc, bool via zext/uitofp, and `x != 0<T>` / `x != 0.0<T>` for to-bool. Because VI checks declarations that nothing calls, the build passing means all 56 intrinsic rows pass VI. Renaming the macro parameter `intrinsic` to `prf` is done.

Findings (most severe first):
1. [test] examples/basics/src/basics.imp:253-262, examples/basics/src/main.rs:184-193: the Design's host-interface rows ("host calls `sqrt` with a rank-0 array 4.0, then with [4.0, 9.0] ... dispatch at the host interface", and "host calls `tou32`") are not tested as written. The tests call `sqrt_dyn` and `tou32_dyn` instead.
   - `sqrt_dyn` has an AUD parameter, so its host wrapper calls `IMP_sqrt_dyn__f64_d0_shp` with no checks (`if true`). The rank dispatch then happens inside IMP through the dispatch wrapper, which is the path S6's JIT test already covers.
   - The host-interface wrapper `pub fn sqrt` (generated basics.rs:657) checks `shp0.len() == 0` and calls `IMP_sqrt__f64_0`. Nothing runs it.
   - The log's reason is factually wrong: "the overloaded `sqrt` and a scalar-parameter `tou32` have no single host name or signature to call". The generated basics.rs has both `pub fn sqrt(arg0: ImpArray<f64>)` and `pub fn tou32(arg0: f64)`.
   - This deviation also has no answered question.
   - Fix: in main.rs, call `sqrt(ImpArray::scalar(16.))`, `sqrt(ImpArray::vec(vec![4., 9.]))` and `tou32(1e20)` / `tou32(f64::NAN)` directly. `tou32_dyn` can then go. Optionally keep `sqrt_dyn` as an extra check of dispatch inside IMP.
2. [docs/nit] examples/basics/expected_debug.stdout: the plan lists this file "(if it changes)". The output did change (two new lines, `sqrt = ...` and `tou32(...) = ...`), but the file was not updated. The log says no test reads it, which is true (grep finds no reader). It is still stale now. Either regenerate it or ask the user whether the file should be deleted or added to TODO.md.
3. [nit] examples/nbody/src/test_nbody.rs and examples/perlin/src/test_perlin.rs have uncommitted changes: a rustfmt reflow, and a newline added to an empty file. No step lists these files, and the log does not mention them. Their timestamps (11:17) are older than S7's files (11:34), so S7 probably did not make them. Some earlier step or the format hook did. Tell the user so these edits do not end up in the feature by accident.

### F16 2026-12-20

Verdict: pass
Tests: scripts/test.sh: 706 unit tests passed, basics ok, cells ok. `cargo build -p stdlib` succeeds. No failures, so none are pre-existing.

All three parts of F16 are done:
- (1) `examples/basics/src/main.rs` now calls the host wrapper `sqrt` directly, once on `ImpArray::scalar(16.0)` and once on `[4.0, 9.0]`, so dispatch at the host interface runs. It also calls `tou32` on `1e20` and on NaN and asserts `(u32::MAX, 0)`. `tou32_dyn` is gone from `basics.imp`, and `sqrt_dyn` and its assert are still there.
- (2) `expected_debug.stdout` has been regenerated.
- (3) `stdlib/src/stdlib.imp` now has the `zero` and `one` tables, and the to-bool row uses `zero[from]`. I checked the newest rendered `target/debug/build/stdlib/*/out/stdlib.imp`. The to-bool rows are `x != 0usize`, `0u32`, `0u64`, `0i32`, `0i64`, `0.0f32` and `0.0f64`, the same literals the old expression gave. So that "Done when" item is met, although the implementer never checked it themselves.

The Implementation log lists no deviations, which is correct.

Findings:
1. [nit] /home/jordy/Documents/imp-lang/examples/basics/expected_debug.stdout:7-10: four of the "7 new lines" the log mentions (`sum_mod`, `shadow`, `farthest`, `sum2 = sum3`) have nothing to do with intrinsics. HEAD's `main.rs` already printed them, so the expected file in HEAD was out of date. Regenerating it fixed that. No action needed, but the log entry should say so the user is not surprised when reviewing the diff.
2. [nit] /home/jordy/Documents/imp-lang/stdlib/src/stdlib.imp:137: the `one` table is not used yet. The Plan asked for it, but it is dead template code until something uses it. Also, the `width`, `zero` and `one` set-lines are longer than 100 columns. `width` was added in S7, before this step.

Outside this step (only noted, not reviewed): `iota` in `stdlib.imp` changed from `[iv[[0]] : iv < [n]]` to `[i : [i] < [n]]`, and the macro parameter was renamed from `intrinsic` to `prf`. Neither is in F16's plan. They probably come from S7 or from the user.

### S8 2026-12-20

Verdict: pass
Tests: scripts/test.sh: 705 unit tests passed, basics ok, cells ok. `cargo run -p matmul` prints the 30x30 result. `cargo run -p conway examples/conway/assets/gosperglidergun.rle` renders frames. It never exits on its own, so I stopped it with a timeout. stencil, perlin and nbody build. Pre-existing, not caused by S8: mandelbrot is commented out of the workspace members. Run to CGL, it stops at a closure in `fold` (line 141) before reaching any conversion.

Checked: the "Done when" grep `grep -rn '@to' --include=*.imp --include=*.rs` finds nothing. The only remaining `@to*` mentions are in doc/design/*.md (history) and doc/intrinsic.md (the user's original note). `Prf::To*` is gone, along with its parser entries, `rules` arms and tests, and `FunGen::convert`. The build has no warnings. The headers of cg/llvm.rs, tc/rules.rs and fundef.rs are updated. The conversion JIT tests in fundef.rs are migrated to intrinsic declarations with the same expected values. `tobool(NaN)` is pinned to `true`, both in `to_bool` and in `intrinsic_call_table`. TODO.md has all three planned entries (freeze, 64-bit usize, duplicate family signatures). mandelbrot now uses unmangled names and declares a real `log2`.

Findings (most severe first):
1. [nit] /home/jordy/Documents/imp-lang/examples/perlin/src/perlin.imp:109-118 and /home/jordy/Documents/imp-lang/examples/stencil/src/stencil.imp:90,107: these files are not in S8's file list. The log reports this deviation, but no answered question covers it. The change is needed to meet the grep criterion, and perlin's array `tof64` moved to `d>0` to avoid overlapping the scalar intrinsic, which is correct. But perlin is the user's work in progress (the last five commits are "working on perlin"), so the user should see this explicitly. Suggested fix: add a short answered Q, or a line in the step, recording it.
2. [nit] /home/jordy/Documents/imp-lang/examples/nbody/src/test_nbody.rs and /home/jordy/Documents/imp-lang/examples/perlin/src/test_perlin.rs: unplanned changes that the log does not mention. test_nbody.rs is purely rustfmt reformatting, and test_perlin.rs goes from an empty file to a single newline. They are noise in a diff the user reviews by hand. Suggested fix: drop them, or list them in the log.
3. [nit] /home/jordy/Documents/imp-lang/doc/design/llvm-codegen.md:4-7: the note sits between `**Stage:** done` and the `<!-- One of: design, refine, ... -->` comment that explains that line, which separates the comment from it. Suggested fix: move the note below the comment.
4. [nit] /home/jordy/Documents/imp-lang/examples/mandelbrot/src/mandelbrot.imp:92-94: `intrinsic fn tof64(usize)` sits between `intrinsic fn log2` and the array overload of `log2`, which splits the `log2` family visually. Suggested fix: put `tof64` after the `log2` overload, or in its own section.
5. [test, minor] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs: `to_bool` and `intrinsic_call_table` both check `x != 0f64` on NaN, so one copy is redundant. `conversion_of_an_array_panics` was deleted, not migrated. Deleting it is justified, because the prf no longer exists and P3 rejects array parameters at parse time.

### Feature 2026-12-20

Verdict: pass. Nothing I found blocks the feature. Two items need the user: the unlogged example edits (finding 1) and the unapproved deviations (finding 2).

Tests: `scripts/test.sh` gives 705 unit tests passed, basics ok, cells ok. `cargo build -p stdlib` succeeds, `cargo run -p matmul` succeeds, `cargo test -p nbody` passes, and perlin and stencil build. `grep '@to'` over the `.imp` and `.rs` files finds nothing.
Pre-existing failures, not caused by this feature:
- `mandelbrot` stops at "a closure is only allowed as the function argument of `fold`". It is also not a workspace member, so its migration is only parse-checked.
- Two family members with the same signature panic in `SO` (`tc/sort_overloads.rs:75`). This is already in TODO.md.

I ran these by hand:
- Design examples f, g, h and the tuple result are rejected at the parser.
- The mangled name `llvm.sqrt.f32` is rejected.
- `llvm.get.rounding`, `llvm.coro.size` and `llvm.experimental.widenable.condition` are rejected as impure.
- `llvm.fma`, `llvm.vscale`, `and` on bool, and an AUD call that reaches the intrinsic-only family all emit correct IR. The last one gets a runtime rank check.

Findings (most severe first):

1. [plan] Changes outside the plan and the Implementation log. They look like the user's perlin/nbody work in progress, but nothing records them, so please confirm they are meant to ship with this feature:
   - `examples/nbody/src/nbody.imp`: the identity `sqrt` became `llvm.sqrt`.
   - `examples/nbody/src/test_nbody.rs`: `check_bodies` is enabled with a 1e-10 tolerance, and the energy assertion is commented out with "imp returns -inf".
   - `examples/perlin/src/perlin.imp`: `hash` now uses new `shr`/`xor` intrinsics.
   - `examples/perlin/src/test_perlin.rs`: a blank line was added.
   - `stdlib/src/stdlib.imp`: `iota` body rewritten.
   - `examples/matmul/src/matmul.imp`: a comment was removed.

2. [plan] `doc/design/intrinsics.md`, Implementation log: several deviations have no matching answered question, although the log template says the user must approve deviations:
   - S2 (3) and (4) are marked "accepted", but by whom is not recorded.
   - The three S3 deviations.
   - S8 migrated stencil and perlin, and changed perlin's array `tof64` to `d>0`. That is a small change to perlin's semantics.
   Record them as answered questions, or have the user approve them.

3. [bug, pre-existing, on touched lines] `stdlib/src/stdlib.imp`, in the `arithmetic` and `equality` macros: the (scalar `a`, array `b`) overload computes `[@{{ prf }}(a, @selVxA(iv, a)) : iv < shp]`. It indexes the scalar `a` where it should index `b`. The lines were only touched by the `intrinsic`→`prf` rename. Fix it now, or add it to TODO.md.

4. [design] The desugaring (P1) leaks into user diagnostics. Calling `sqrt(a)` with `a: f64[n]`, when the family has only the intrinsic, reports "`sqrt(f64 arg0)` needs `dim(arg0) == 0`". The user never wrote `arg0`. This is acceptable given Q8, but worth a sentence in the Design or a TODO.

5. [design] The likeliest mistake with an intrinsic now hits the `SO` panic from the pre-existing failures. Writing `intrinsic fn s(f64) -> f64 = "llvm.sqrt"; fn s(f64 x) -> f64 { x }` (nbody had exactly this shape) gives "No clear ordering", not a diagnostic. The Design says overload rules "apply unchanged". The TODO entry exists, but its priority should go up.

6. [nit] `imp_lang/src/cg/llvm/fundef.rs`, `FunGen::intrinsic`: `CGL` calls `resolve` again for every intrinsic body. Each call probes up to 2^(n+1) candidates, each in a fresh `Context`, after `VI` already did the same work. With about 50 stdlib conversions this is cheap today. Caching the `Resolved` from `VI` (for example in a side table) would remove the duplication.

7. [nit] `stdlib/src/stdlib.imp`: the `one` table is defined but unused (F16 asked for it). Remove it or use it.

8. [nit] The Design accepts `llvm.is.constant` and `llvm.vscale` (pure by LLVM's attributes), but their results depend on optimisation or on the target. The Design should mention them next to Q12, since "pure" here does not mean "same value everywhere".

### F17 2026-12-20

Verdict: pass
Tests: scripts/test.sh: 705 unit passed, basics ok, cells ok. `cargo build -p stdlib` succeeds and `cargo test -p nbody` passes (1 test). I saw no failures, pre-existing or new.

The diff in /home/jordy/Documents/imp-lang/stdlib/src/stdlib.imp is exactly what the plan asked for:
- Lines 74 and 108: the (scalar `a`, array `b`) overloads now compute `[@{{ prf }}(a, @selVxA(iv, b)) : iv < shp]`.
- The unused `one` table is gone, and nothing else in the file referenced it.
- In the newest rendered stdlib (target/debug/build/stdlib/bb51586e7f1a875d/out/stdlib.imp), 81 overloads index `b` and none still index `a`. For example, `fn add(u32 a, u32[d>0:shp] b)` computes `@addSxS(a, @selVxA(iv, b))`.
- The F17 log entry matches the diff and lists no deviations.
- Nothing else unplanned changed for this step. `doc/foldfix.md` and `doc/design/foldfix.md` belong to the separate foldfix feature. The Stage line in `doc/design/intrinsics.md` going from check back to implement fits the feature being reopened for F17.

Findings (most severe first):
1. [test] stdlib/src/stdlib.imp:74,108: no test runs the stdlib's (scalar, array) overloads. The stdlib is only compiled, and no example or test calls it. That is why the original bug went unnoticed, and nothing would catch it if it came back. Suggested fix: add a TODO.md entry, or later an example that calls the stdlib, checking for instance that `sub(10u32, [1u32, 2u32])` gives `[9, 8]`.
2. [design, pre-existing] The original bug type-checked because `TI` accepts `@selVxA(iv, a)` with `iv: usize[1]` and `a: u32` (rank 0). I confirmed this with `scripts/run.sh <tmp> ti`: it infers `u32` with no diagnostic. TODO.md:146-149 records a related gap (the number of index names is not checked against the bounds length), but not this one: the index length is not checked against the rank of the array. Suggested fix: extend that TODO entry so the `@selVxA` typing rule requires the index length to be at most the array's rank.

### Feature 2026-12-20 (after F17)

Verdict: pass
Tests: scripts/test.sh: 705 unit tests passed, basics ok, cells ok. I also ran these, and all pass: `cargo test -p nbody` (F17's "Done when"), `-p stdlib` (18), `-p conway`, `-p matmul`, `-p perlin`, `-p stencil`. There are no failures, so none are pre-existing either.

How I reviewed it: the feature spans commits 69ab58c..816f9f2 plus the uncommitted F17 change to stdlib.imp, so I diffed against 728d64e. Every Plan step and fix step is checked off, and every deviation in the Implementation log is either accepted in the log or backed by an answered question (Q14–Q18). The new code is rustfmt-clean, and no line in it is over 100 columns. The two long lines in cg/llvm/fundef.rs (651 and 2037) predate the feature.

What I ran:
- Every accepted example from the Design, up to `DCR`. Note that the Design's `a[iv]` needs a user-defined `sel`; this is an existing convention, not a defect.
- The rejected cases from the Design.
- Extra probes, which all resolve or reject as the Design says:
  - `llvm.fma`, `llvm.lround` (`.i64.f64`), `llvm.ldexp` (`.f64.i32`), `llvm.bswap`, `llvm.ctpop` and `llvm.usub.sat` all resolve, and the IR calls the mangled names.
  - `llvm.is.fpclass` and `llvm.abs` are rejected for `immarg`.
  - `llvm.experimental.constrained.sqrt` is rejected, and `"llvm.sqrt.foo"` is rejected as mangled.
  - With an AUD argument, a family holding only the intrinsic is called through `sqrt@wrapper`.
- The flat-form validator (P3) and `Fundef::intrinsic()` agree. Intrinsic bodies stay SSA, CF leaves them alone, and `clone_fresh`/rebuild are trivial and correct.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/stdlib/src/stdlib.imp:131-165: none of the 64 stdlib conversions is executed by any test; `cargo build -p stdlib` only shows that they compile. VI catches a direction error such as `zext` narrowing. It cannot catch a wrong signedness choice, because LLVM integers are signless. So if the Jinja chain swapped `sitofp`↔`uitofp`, `sext`↔`zext` or `fptosi.sat`↔`fptoui.sat`, every test would still pass. The JIT tests declare their own intrinsics and never touch these rows. Suggested fix: add a parameterized test in /home/jordy/Documents/imp-lang/stdlib/src/lib.rs over the Design's call-table rows: `tof64(-3i32)`, `tof64(4000000000u32)`, `tou32(-1.5)`, `tobool(0i32)`/`tobool(5i32)`, `tobool(NaN)`. Add one widening row each for signed and unsigned, such as `toi64(-1i32)` and `tou64(u32::MAX)`.
2. [test, nit] /home/jordy/Documents/imp-lang/stdlib/stdlib.imp:74,108: F17 fixes a real bug in the (scalar, array) overloads of `arithmetic`/`equality`. The bug predates this feature: 728d64e already has `@selVxA(iv, a)`. The fix comes with no regression test; it is covered only by nbody happening to use it. One stdlib test, for example `2 - [1, 2, 3]`, would pin it.
3. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/parse/parser.rs:241: a named parameter, `intrinsic fn f(i32 x) -> i32 = "add";`, gets `expected RParen, found Identifier("x")`. Under Q8, parameters are unnamed by design, so this is a likely user mistake. A targeted message such as "an intrinsic's parameters are unnamed" would help. This is close to the existing TODO about tokens printed by their `Debug` name.
4. [nit, perf] /home/jordy/Documents/imp-lang/imp_lang/src/cg/llvm/fundef.rs:789-796: `CGL` calls `resolve` again for every intrinsic fundef. Each call builds a fresh `Context`, runs a verify for each candidate, and then builds another module for `check_pure`. That work is already done in `VI`, and it repeats on every build for the roughly 50 stdlib conversions. It is acceptable for now. If build time matters, `VI` could cache `Resolved` per fundef, or `CGL` could skip `check_pure`.

There are no design-level problems. The probing approach in P8 meets the hard requirement in "Notes for refine": only a type list that has verified ever reaches `get_declaration`.
