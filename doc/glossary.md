# Glossary

Use these terms exactly in code, docs, and conversation. When a term changes, update it here
first. Markers:

- *(proposed)*: suggested by Claude and not yet accepted by the user.
- *(code)*: the name the code uses today, where it differs from the term.

## Process

- **Stage**: one step of the collaboration workflow: design, refine, implement, check.
  Never call this a phase.
- **Design doc**: `doc/design/<feature>.md`. The single source of truth for a feature across
  all stages.
- **Open question**: an entry `Q<n> [open]` in a design doc's Questions section. Work that
  depends on an open question must not proceed.

## Compiler structure

See [architecture.md](architecture.md) for how these fit together.

- **Phase**: one compiler pass, listed in the `Phase` enum and called in `lib.rs::compile`.
  Identified by its abbreviation (`TI`, `DR`, ...).
- **Traversal**: a struct implementing `Traverse` that walks the AST. Most phases are one
  traversal. *(After ast-refactor: a struct implementing `Visit`, `VisitMut`, or `Rebuild`.)*
- **AST**: the tree representation from parsing up to `ATP`. Operands are nested expressions,
  and variables are names. Not generic. *(Planned by ast-refactor. Today "AST" means every
  representation.)*
- **IR**: the flat SSA representation from lowering to codegen. Every operand is a `VarId`, and
  nested regions (comprehension, fold, and cond bodies) are blocks. Generic over an invariant.
  *(Planned by ast-refactor.)*
- **Codegen representation** *(proposed)*: a planned third representation, lowered from
  `IR<Typed>`, with fewer structural rules, made for code generation (explicit memory
  operations, loop nests). Not designed yet. *(Planned by ast-refactor.)*
- **Lowering**: a translation from one representation to the next. `LOWER` translates the AST
  to the IR, replacing `FLT` and `SSA`. *(Planned by ast-refactor.)*
- **Side table**: per-variable data that lives inside one phase, stored as a `VarMap<T>` beside
  the IR instead of on `VarInfo`. Never passed between phases. *(Planned by ast-refactor.)*
- **Phase driver** *(proposed)*: the part of `compile` that runs each phase and handles `-b`,
  `-d`, validation, and diagnostics around it. *(Planned by ast-refactor.)*
- **Invariant**: the type parameter that fixes what is known at a point in the pipeline. After
  ast-refactor only the IR has one: `Untyped` and `Typed`. Today, on the AST: `ParsedAst` (names are strings, types optional), `UntypedAst` (SSA, variables
  linked to `VarInfo`), `TypedAst` (every variable typed, every call dispatched to a `FundefId`).
- **Flattening**: rewriting nested expressions so that every operand is an identifier (`FLT`).
- **SSA**: every variable is assigned exactly once (`SSA` phase). The `ssa` link of a `VarInfo`
  points to its defining expression.
- **Shape prelude** *(code: `Fundef::shape_prelude`)*: the assignments that `ATP` generates at
  the start of a function body to compute the values of pattern variables from the arguments,
  such as `let d = @dimA(a);` or `let n = @selVxA([0], @shapeA(b));`. It is not written by the user.
  See the note under type patterns: today it computes each variable from its *first*
  occurrence, which is not the intended semantics.

## Arrays and shapes

- **Host language**: the language that calls IMP and performs all effects (currently Rust).
- **Host interface**: the generated wrapper (`cg/codegen_ffi.rs`) through which the host calls
  IMP functions, built on `imp_core::ImpArray`. It is the only place where IMP checks types at
  runtime: it checks the arguments against the UDFs' type patterns and returns `Err` if none
  match. Otherwise it calls the matching UDF's UDF wrapper.
- **Array**: every value is an array. A scalar is an array of rank 0. The one exception is a
  tuple result (below).
- **Tuple** *(proposed; planned by ast-refactor)*: a flat tuple of arrays, built by `(x, y)`
  and taken apart by a projection `t.0` or by `let a, b = e;` (which the parser expands into
  projections). Used for the result of a function or conditional with several results. Not
  nested, not an array element, not an argument (rejected by `TI`, not the parser). The host
  sees a Rust tuple of `ImpArray`s.
- **Rank** (also **dimensionality**, written `d`): the number of axes of an array. `@dimA`
  returns it.
- **Extent**: the length of one axis.
- **Shape** (written `shp`): the vector of extents. Its length is the rank.
- **Base type**: the element type, such as `i32`, `usize`, `bool`.
- **Rank polymorphism**: a function defined, or overloaded, for arguments of any rank. This
  gives code reuse, and it is also a performance tool: the shape can be used to restructure
  computation and data for the hardware. Examples are blocking a matrix multiplication (near-BLAS
  performance in SaC, by Thomas Koopman), and matching axis extents to registers, cache sizes,
  or buffer sizes.
- **Shape knowledge**: how much of an array's shape is statically known, ordered from most to
  least precise:
  - `AKV`: value known
  - `AKS`: shape known
  - `AKD`: rank known
  - `AUDGN`: rank unknown but at least N
  - `AUD`: nothing known

## Type patterns

- **Type pattern**: the shape part of a type, made of comma-separated axis patterns, such as
  `i32[d>0:shp]`, `i32[o:oshp,i:ishp]`, or `usize[n]`.
- **Axis pattern**: one component of a type pattern. There are two kinds:
  - **Extent pattern** *(code: `FixedDim`, `VarDim`; renamed by ast-refactor)*: exactly one axis, either a
    fixed extent (`5`) or an extent variable (`n`).
  - **Segment pattern** *(code: `FixedShape`, `VarShape`; renamed by ast-refactor)*: a run of axes `d:shp`,
    where `d` is the segment's rank (fixed, such as `3:shp`, or a variable with an optional
    lower bound, such as `d>0:shp`), and `shp` is the segment's shape. The bound is strict and
    only `>` exists: `d>k:shp` has at least k+1 axes, so a bounded segment is never a scalar.

  Reason for the names: the code's `Dim` names mean "one axis", but everywhere else `dim` means *rank*
  (`@dimA`, `d`). "Extent" and "segment" avoid that clash.
- **Pattern variable**: a name introduced by a type pattern, such as `n`, `d`, or `shp`. It
  is in scope in the function body. By kind: **extent variable** (`n` in `[n]`),
  **rank variable** (`d` in `d:shp`), and **shape variable** (`shp` in `d:shp`).
- **Defining occurrence** / **checking occurrence** *(proposed)*: each pattern variable has
  exactly one defining occurrence, from which its value is computed. Every other occurrence is a
  check, done statically where possible and at runtime otherwise. The defining occurrence is
  not necessarily the first one in the text. It is the occurrence whose value is unambiguous.
  In `foo(int[d1:shp1,d2:shp2] a, int[d1] b)`, `d1` is defined by the extent of `b`. That fixes
  how `a` splits: `shp1` is the first `d1` extents of `a`, and `d2`/`shp2` take the rest. With a
  third argument `int[d1] c`, the occurrence in `c` becomes a check.
- **Ambiguous split** *(proposed)*: a type pattern with more than one segment whose ranks
  cannot all be derived, such as `foo(int[d1:shp1,d2:shp2] a)` alone. Such a pattern is
  rejected. *(code: counted as "unconstrained rank captures" in `CTP`.)*
- **Shape facts** *(code: `ShapeFacts`)*: bindings and equalities between pattern variables
  that `ATP` records. This code is due for cleanup. Do not build on it before then.

## Overloading and dispatch

- **Overload set** *(proposed)*: all functions with the same name. They may differ in argument
  count, base types, and type patterns, as long as no two instances are ambiguous (see
  below).
- **Family** *(code: `OverloadFamilies`, keyed by `BaseSignature`)*: the functions of one
  overload set with the same **base signature**, which is the argument count plus the base type
  of each argument. Families are decided statically. All members of a family have the same
  return base type, but their return shapes may differ. Base types are checked at compile
  time; shapes in general cannot be.
- **UDF** *(user-defined function; planned by ast-refactor)*: one user-written definition in
  a family. A family is an ordered list (really a DAG, by precision) of UDFs. All overloads of a
  family are defined in the same file. Not to be confused with **UDT**.
- **UDT** *(user-defined type; code: `BaseType::Udt`)*: a base type that the user names rather
  than a built-in one such as `i32`.
- **Instance**: one member of a family: a UDF, or a specialisation of one. Instances
  differ only in their type patterns. Which instance a call reaches depends on the argument
  shapes, so it is decided statically only when enough shape knowledge is available.
- **More precise**: instance A is more precise than instance B when every argument tuple A
  accepts is also accepted by B, and not the other way around. Examples: `int` is more precise
  than `int[d:shp]`, and `int[5]` than `int[n]`. Precision is judged over the whole
  signature, so shared pattern variables count: `foo(int[n] a, int[n] b)` is more precise than
  `foo(int[n] a, int[m] b)`. Overlapping instances are allowed when one is
  more precise. See [overloading.md](overloading.md).
- **Ambiguous instances**: two instances that overlap while neither is more precise, such as
  `foo(int[5] a, int[n] b)` and `foo(int[n] a, int[5] b)`. Rejected at compile time, unless a
  third instance covers exactly their overlap (here `foo(int[5] a, int[5] b)`).
- **Dispatch**: choosing the instance a call refers to, trying more precise instances first.
  Static when shape knowledge decides it. Otherwise a **dispatch wrapper** (generated by `CGC`) checks rank
  and shape at runtime, calls the UDF wrapper of the most precise matching UDF, and panics if
  none match. At the host boundary, the host interface dispatches over the UDFs itself and
  returns `Err` if none match.

## Expressions

- **Tensor comprehension** *(code: `Tensor`)*: `{ expr | lb <= iv < ub }`, which builds an
  array by evaluating `expr` at every index vector `iv` in the range. It plays the role of SaC's
  genarray with-loop. The result has shape `ub`. `lb` is optional, and elements at an `iv`
  that is not `>= lb` on every axis are zero.
- **Fold**: `fold(neutral, foldfun, { expr | ... })`, a reduction over a comprehension range.
  See [fold.md](fold.md).
- **Body annotation** *(proposed; planned by ast-refactor)*: a type on an assignment in a
  body, `let y: T = e;`. It is a static assertion that the compiler proves or rejects with a compile
  error, and it never adds a runtime check. `y` keeps the inferred type of `e`. For now its
  extents are constants and wildcards only. Introducing new pattern variables
  (`let y: i32[n] = x;`) is a planned follow-up.
- **debug_print** *(code: `Printf`)*: a debug-only statement that prints a variable. It is not
  part of IMP's semantics: release builds drop it, and when it runs is unspecified (it may be
  moved, and inside a comprehension the order is unspecified). Dead code removal treats it as
  a root.
- **Prf**: a primitive function, written `@name` (such as `@addSxS`, `@selVxA`). The suffix
  names the argument kinds: `S` is a scalar, `V` a vector, `A` an array.

## Planned features

- **Execution-time specialisation** (also **dynamic adaptation** *(confirm if these differ)*):
  because shape information is lost at the host boundary, the runtime records the shapes each
  function is called with. An **oracle** decides when to compile a specialised instance (a
  **specialisation**). For example, after repeated calls of
  `matmul(int[p,q] a, int[q,r] b)` with two 500×500 arrays, it compiles
  `matmul(int[500,500] a, int[500,500] b)`, and the UDF wrapper of `matmul` calls that from
  then on.
  This is related to Grelck et al.'s adaptive specialisation. The design is not started.
- **Specialisation**: an instance generated by the compiler rather than written by the user.
  It belongs to exactly one UDF, and it is not part of the family's list of UDFs, so adding one
  never changes dispatch between UDFs.
- **UDF wrapper** *(planned by ast-refactor)*: the generated function that selects between a UDF
  and its specialisations. It always succeeds, because the UDF itself matches. Until
  specialisations exist, it is just the UDF.
