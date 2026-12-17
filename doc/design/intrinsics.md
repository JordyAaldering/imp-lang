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
- Q14 [answered] inkwell 0.11 has no `build_freeze`. Call `LLVMBuildFreeze` unsafely, or
  drop `freeze`? (asked in: refine) → Drop `freeze` in v1 (TODO.md).
- Q15 [answered] Rejected example `e` declared `llvm.ctlz` with one parameter, but `ctlz`
  takes two, so the signature check fires before the `immarg` check. (asked in: refine) →
  Refine corrected the example to `(u32, bool) -> u32`, and named `llvm.readcyclecounter` as
  the example of an impure intrinsic.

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

- [ ] S1: `LlvmOp`, string grammar and instruction typing rules. Files:
  `imp_lang/src/common/llvm_op.rs`, `imp_lang/src/common.rs`. Done when: S1 tests pass and
  the module is LLVM-free (no `inkwell` import).
- [ ] S2: Intrinsic resolution against LLVM (P8). Files: `imp_lang/src/cg/llvm_op.rs`,
  `imp_lang/src/cg.rs`. Done when: S2 tests pass, and every `get_declaration` call takes
  `Resolved.overload_types` (a list that verified).
- [ ] S3: Parse form: lexer string and keyword, `intrinsic` declarations desugared (P1, P5),
  the parse-form `Intrinsic` node with show and validate. `LOWER` reports "intrinsics are not
  lowered yet" at the declaration (removed in S4). Files: `scp/lexer.rs`, `scp/parser.rs`,
  `ast/node/intrinsic.rs`, `ast/node/expr.rs`, `ast/node.rs`, `ast/show.rs`,
  `ast/validate.rs`, `lower.rs`, `scp.rs` (header). Done when: S3 tests pass, and
  `scripts/run.sh` to `ATP` prints the desugared fundef.
- [ ] S4: Flat form: `Expr::Intrinsic`, hooks in `visit.rs`, `visit_mut.rs`, `rebuild.rs`,
  `clone_fresh`, the validator rule (P3), `Fundef::intrinsic()`, the `LOWER` arm, and the
  `rules::type_of` arm (P6). The `CGL` arm is `unimplemented!("intrinsic codegen: S6")`.
  Headers of `TI` and `CF`. Files: `ast/node/intrinsic.rs`, `ast/node/expr.rs`,
  `ast/node/fundef.rs`, `ast/visit*.rs`, `ast/rebuild.rs`, `ast/clone.rs`, `ast/validate.rs`,
  `lower.rs`, `tc/rules.rs`, `cg/llvm/fundef.rs`, `ast/vars.rs`, `cg/llvm/clone.rs` (dry-run
  clone), plus any other exhaustive `match` the compiler points at. Done when: S4 tests pass, and the accepted examples run to `DCR`.
- [ ] S5: Phase `VI` (P7) with its header, `Phase::VI`, one line in `compile`, and the
  headers of `LOWER` and `VO` plus `doc/architecture.md`. Files:
  `cg/validate_intrinsics.rs`, `cg.rs`, `phase.rs`, `lib.rs`, `lower.rs`,
  `tc/validate_overloads.rs`, `doc/architecture.md`. Done when: S5 tests pass, and
  `scripts/phases.sh` lists `VI`.
- [ ] S6: `CGL` emission (P9). Files: `cg/llvm/fundef.rs`, `cg/llvm/test_jit.rs` (if
  needed), `cg/llvm_op.rs`, `cg/llvm.rs` (header). Done when: S6 JIT tests pass, and the IR
  of `sqrt` contains `call double @llvm.sqrt.f64`.
- [ ] S7: Stdlib conversion table (P11) and basics host tests (P12), with the prfs still
  present. Files: `stdlib/src/stdlib.imp`, `examples/basics/src/basics.imp`,
  `examples/basics/src/main.rs`, `examples/basics/expected_debug.stdout` (if it changes).
  Done when: `cargo build -p stdlib` succeeds and `scripts/test.sh` passes.
- [ ] S8: Remove the conversion prfs and migrate the examples. This removes `Prf::To*`, the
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

## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->
