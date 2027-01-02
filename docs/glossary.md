# Glossary

This page defines the terms that this book, the code, and its documentation use. The sections on
the language come first. [Compiler structure](#compiler-structure) and [Process](#process) are for
people who work on IMP.

When you work on IMP, use these terms exactly. When a term changes, update it here first. Markers:

- *(proposed)*: suggested, but not yet accepted.
- *(code)*: the name the code uses today, where it differs from the term.

## Arrays and shapes

- **Host language**: the language that calls IMP and performs all effects (currently Rust).
- **Host interface**: the generated wrapper (`codegen/ffi.rs`) through which the host calls
  IMP functions, built on `imp::ImpArray`. It checks the match conditions of each UDF on
  the arguments and returns `Err` if none match. Otherwise it calls the matching UDF's UDF
  wrapper.
- **Module** *(proposed)*: one `.imp` file, compiled under a name by `build_module`.
- **Export**: a function that the host can call, and that other modules can import *(proposed)*. A
  module's `export` statement lists them by name, and a name stands for all its families; without a
  statement every function that the module defines is exported. See [The host
  interface](tutorial/host-interface.md#exports).
- **Import** *(proposed)*: a function that a module takes from a module in another crate with an
  `import` statement. It keeps the meaning it has there. A name stands for all the families that the
  other module exports under it.
- **Array**: every value is an array. A scalar is an array of rank 0. The one exception is a
  tuple result (below).
- **Tuple**: a flat tuple of arrays, built by `(x, y)`
  and taken apart by a projection `t.0` or by a tuple pattern `let (a, b) = e;` (which the
  parser expands into projections; `_` binds nothing). Used for the result of a function or conditional with several results. Not
  nested, not an array element, not an argument (rejected by `typecheck::type_infer`, not the
  parser). The host sees a Rust tuple of `ImpArray`s.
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
  - `AKV`: value known (Array of Known Value)
  - `AKS`: shape known (Array of Known Shape)
  - `AKD`: rank known (Array of Known Dimensionality)
  - `AUDGN`: rank unknown but at least N (Array of Unknown Dimensionality Greater than N)
  - `AUD`: nothing known (Array of Unknown Dimensionality)

## Type patterns

- **Type pattern**: the shape part of a type, made of comma-separated axis patterns, such as
  `i32[d>0:shp]`, `i32[o:oshp,i:ishp]`, or `usize[n]`.
- **Axis pattern**: one component of a type pattern. There are two kinds:
  - **Extent pattern** *(code: `AxisPattern::Extent`)*: exactly one axis, either a fixed
    extent (`5`), an extent variable (`n`), or a wildcard (`_`). Return types may not contain a
    wildcard.
  - **Segment pattern** *(code: `AxisPattern::Segment`)*: a run of axes `d:shp`,
    where `d` is the segment's rank (fixed, such as `3:shp`, or a variable with an optional
    lower bound, such as `d>0:shp`), and `shp` is the segment's shape. The bound is strict and
    only `>` exists: `d>k:shp` has at least k+1 axes, so a bounded segment is never a scalar.
    Either name may be `_`: `_:_` is any number of axes, `_>0:_` at least one.
    Return types may not contain a wildcard.

  Reason for the names: the old code's `Dim` names meant "one axis", but everywhere else `dim` means *rank*
  (`@dimA`, `d`). "Extent" and "segment" avoid that clash.
- **Pattern variable**: a name introduced by a type pattern, such as `n`, `d`, or `shp`. It
  is in scope in the function body. By kind: **extent variable** (`n` in `[n]`),
  **rank variable** (`d` in `d:shp`), and **shape variable** (`shp` in `d:shp`).
- **Match conditions** *(code: `derivation::Test`)*: the conditions under which an argument
  tuple matches an instance: each argument's rank equals the sum of its axis pattern ranks,
  fixed extents agree, every occurrence of a pattern variable agrees with its derived value
  (extents, ranks, shapes, argument values), and every bound holds. A failed condition is a
  non-match, so dispatch tries the next instance. Checked statically where shape (or value)
  knowledge proves it, otherwise at run time in every build.
- **Derivation rules** *(code: `derivation::derive`)*: the rules that compute pattern
  variables from argument ranks, shapes and values, by subtraction only, repeated until
  nothing changes: a `usize` argument used in a pattern is derived from its value; an argument's one
  segment of unknown rank gets `dim(a)` minus the other ranks; extents and shapes are read at
  derived positions. A signature is accepted only when the rules derive every variable in its
  argument patterns and the rank of every axis pattern. One implementation in
  `common/derivation.rs` serves `typepattern::validate`, `typepattern::analyse`,
  `typecheck::type_infer` and dispatch, so they cannot disagree.
- **Defining occurrence** / **checking occurrence**: implementation terms, not
  semantics. The occurrence from which the compiler computes a pattern variable's value is its
  defining occurrence; every other occurrence becomes a match condition. Which one defines a
  variable never changes which tuples match. In `foo(int[d1:shp1,d2:shp2] a, int[d1] b)`,
  `d1` is defined by the extent of `b`, which fixes how `a` splits.
- **Value occurrence**: an argument name used in a type pattern, such as `n` in
  `foo(usize n, i32[n] a)` or `shp` in `t(usize[k] shp, i32[k:shp,_:_] a)`. A `usize`
  argument may stand for an extent or a rank, a `usize[k]` argument for a shape. An argument
  may not occur in its own pattern. Only occurrences in argument patterns affect matching,
  and so dispatch then depends on argument values. In return patterns an argument is static
  information only (`iota(usize n) -> usize[n]`).
- **Body variable**: a name bound by a `let` at the top level of a function body and used in its
  return type, such as `o` in `fn cat(usize[n] a, usize[m] b) -> usize[o] { let o = n + m; ... }`.
  It has exactly one definition at the top level. A caller sees it as unknown, as `_` in
  `usize[o]`, and as `_:_` in `i32[d:s]` when both are body variables. A copy of an argument or a
  pattern variable, `let o = n;`, is not a body variable but another name for `n`.
- **Ambiguous split**: a signature whose pattern variables the derivation rules
  cannot all derive, such as `foo(int[d1:shp1,d2:shp2] a)` alone, or `foo(int[d:s,d:t] a)`
  (unique, but it needs division). Such a signature is rejected by `typepattern::validate`, which
  names the rank variables that could not be derived. *(code: `DeriveError::Underived`.)*

## Overloading and dispatch

- **Overload set**: all functions with the same name. They may differ in argument
  count, base types, and type patterns, as long as no two instances are ambiguous (see
  below).
- **Operator overload**: a function named by an operator's symbol, `fn + (f64 a, f64 b) -> f64`.
  `a + b` is a call to `+`, dispatched like any other call. It has as many parameters as the
  operator has operands: two, one for `!`, and either for `-`. In link names and in the host
  interface it has a word instead (`+` is `add`, unary `-` is `neg`; `common/operator.rs`).
- **Family** *(code: `Program::families`, keyed by name and `BaseSignature`, indexed by
  `FamilyId`)*: the functions of one overload set with the same **base signature**, which is
  the argument count plus the base type of each argument. Families are decided statically.
  All members of a family return the same number of results, with the same base type per
  result (checked by `typecheck::validate_overloads`), but their return shapes may differ. Base
  types are checked at compile time; shapes in general cannot be. Arguments are never tuples, so
  tuples do not affect which family a call reaches.
- **UDF** *(user-defined function)*: one user-written definition in
  a family. A family is an ordered list (really a DAG, by precision) of UDFs. All overloads of a
  family are defined in the same file.
- **Instance**: one member of a family: a UDF, or a specialisation of one. Instances
  differ only in their type patterns. Which instance a call reaches depends on the argument
  shapes, so it is decided statically only when enough shape knowledge is available.
- **More precise**: instance A is more precise than instance B when every argument tuple A
  accepts is also accepted by B, and not the other way around. Examples: `int` is more precise
  than `int[d:shp]`, and `int[5]` than `int[n]`. Precision is judged over the whole
  signature, so shared pattern variables count: `foo(int[n] a, int[n] b)` is more precise than
  `foo(int[n] a, int[m] b)`. Overlapping instances are allowed when one is
  more precise. See
  [Overloading and dispatch](tutorial/overloading.md).
- **Ambiguous instances**: two instances that overlap while neither is more precise, such as
  `foo(int[5] a, int[n] b)` and `foo(int[n] a, int[5] b)`. Rejected at compile time, unless a
  third instance covers exactly their overlap (here `foo(int[5] a, int[5] b)`).
- **Dispatch**: choosing the instance a call refers to, trying more precise instances first.
  Static when shape (and, for value occurrences, value) knowledge proves the match. Otherwise
  a **dispatch wrapper** (generated by `codegen::llvm`) checks the match conditions at runtime,
  calls the UDF wrapper of the most precise matching UDF, and aborts if none match. When static
  knowledge proves that no instance matches, the call is a compile error. At the host boundary, the host interface dispatches over the UDFs itself and
  returns `Err` if none match.

## Expressions

- **Tensor comprehension** *(code: `Tensor`)*: `[expr : lb <= iv < ub; ...]`, which builds
  an array from one or more partitions. It plays the role of SaC's genarray with-loop. The
  result's shape is the element-wise maximum of the partitions' `ub`s. The element at `iv` is
  the value of the first partition (in source order) whose range contains `iv` (priority). An
  element that no partition covers is zero (coverage is not checked yet). See
  [Tensor comprehensions](tutorial/comprehensions.md).
- **Partition** *(code: `Partition`)*: one `expr : lb <= iv < ub` unit of a tensor
  comprehension: a body, evaluated at every index vector `iv` in its range, and the range.
  Each partition binds its own `iv`. Not SaC's "generator" or "part", whose meanings differ
  slightly.
- **Range**: the `lb <= iv < ub` of a partition, the index vectors `iv` with `lb <= iv < ub`
  on every axis. `lb` is optional and defaults to zeros. A range with `lb >= ub` on some axis
  is empty.
- **Closure**: an anonymous function `|a, b| body`, where `body` is an
  expression or a block. Closures are second-class: a closure may appear only directly as the
  function argument of a built-in construct (`fold`, `while`). It is always inlined
  where the construct calls it, so no closure value exists at run time. It may use every
  variable in scope (captures). See [Closures](tutorial/closures.md).
- **Fold**: `fold(neutral, foldfun, arr)`, a reduction of the cells of `arr` (see Frame and
  Cell) with an associative, commutative `foldfun` whose identity is `neutral`. `foldfun` is a
  closure or a bare function name, primitive or operator. `arr` may be any array expression, including a
  tensor comprehension. See [fold](tutorial/fold.md).
- **While**: `while(init, cond, update)`, a built-in construct that replaces the
  state by `update(state)` while `cond(state)` is `true`, and returns the first state for which
  it is `false`. `cond` and `update` are one-parameter closures or bare function names,
  primitives or unary operators (`-` negates). Formerly
  called foldfix or fixpoint. See [while](tutorial/while.md).
- **State**: the value that a `while` carries from one iteration to the next: one
  array or a flat tuple of arrays, with exactly `init`'s static type.
- **Tuple pattern**: `(t, v)`, which binds each component of a tuple, in a `while`
  closure parameter or a `let` (`let (a, b) = e;`). Each element is optionally annotated
  (`usize t`) or `_`, which binds nothing. See [while](tutorial/while.md).
- **Frame**: the leading `rank(arr) - rank(neutral)` axes of the array in
  `fold(neutral, f, arr)`. The fold iterates over the frame. Usual APL/J/SaC term.
- **Cell**: one sub-array over the trailing axes of an array, below its frame. In
  `fold(neutral, f, arr)`, a cell is `arr[iv]` over the trailing `rank(neutral)` axes, for an
  index `iv` in the frame; it has the neutral's shape and is what `f` combines. In a tensor comprehension or array literal,
  a cell is the value of one body or element: the result's shape is the frame shape
  (`max(ub...)`, or the element count) followed by the cell shape, and all cells must have the
  same shape.
- **Dry run**: one evaluation of a comprehension's first partition body at
  `iv = 0 * ub`, done only to learn the cell shape when no body runs and `typecheck::type_infer`
  does not know the cell shape statically. Its value is discarded and it never prints. Every
  out-of-range selection in it yields zeros without touching memory. Whether it is performed at all
  is unspecified, because the compiler may compute the cell shape another way.
- **Body annotation**: a type on an assignment in a body, `let T y = e;`. It is a static
  assertion that the compiler proves or rejects with a compile error, and it never adds a
  runtime check. `y` keeps the inferred type of `e`. For now its extents are constants and
  wildcards only. Introducing new pattern variables
  (`let i32[n] y = x;`) is a planned follow-up.
- **debug_print** *(code: `DebugPrint`)*: a debug-only statement that prints a variable. It is not
  part of IMP's semantics: release builds drop it, and when it runs is unspecified (it may be
  moved, and inside a comprehension the order is unspecified). Dead code removal treats it as
  a root.
- **Prf**: a primitive function, written `@name` (such as `@addSxS`, `@selVxA`). The suffix
  names the argument kinds: `S` is a scalar, `V` a vector, `A` an array.
- **Intrinsic**: a declaration `intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";`, a body-less
  family member with unnamed scalar arguments and one scalar result, implemented by an LLVM
  operation. It behaves as a UDF and is pure. Always write **LLVM intrinsic** for LLVM's own
  `llvm.*` functions. See [Intrinsics](tutorial/intrinsics.md).
- **LLVM operation**: what an intrinsic's string names: an unmangled LLVM
  intrinsic (`"llvm.sqrt"`, type suffix derived from the signature) or an LLVM instruction
  whose operands and result are all IMP scalars (`"sitofp"`, `"icmp ult"`).

## Memory

- **Reference** / **count**: a claim on an array that keeps it alive. The **count** is the number
  of references. An array is freed when it reaches 0. Surely scalars are not counted.
- **Descriptor**: the counted header of an array: count, rank, shape and a pointer to its
  **data buffer**, which holds the elements.
- **Handle**: what the host holds of an array, an `ImpArray<T>`, with one reference.
- **Place** *(code: `Place`)*: what a reference belongs to: an array variable, or one array
  component of a tuple variable. A projection is another name for the component's place.
- **Consuming use**: a use that gives a reference away, such as returning an array or passing it
  to an owned parameter. An array passed for a surely-scalar parameter is also consumed. A call
  consumes an argument if any UDF it may run owns the parameter or surely takes a scalar there;
  through a dispatch wrapper, one such UDF of the family is enough. Every other use only reads.
- **retain** / **release**: the statements that `refcount` inserts, which take a reference to a
  place and give one up.
- **Owned parameter** / **borrowed parameter**: whether a UDF gets the caller's reference to an
  array argument (owned) or only reads the array (borrowed). A parameter is owned if the body
  consumes it (returns it, updates it with `@setVxAxS`, passes it to an owned parameter, or starts
  a `while` or `fold` with it) outside comprehension bodies and closures, or if a recursive tail
  call passes an array for it that the caller would have to release after the call, and otherwise
  borrowed. A surely-scalar parameter is always borrowed, and passing an array for one does not
  make the caller's parameter owned, although it consumes the array: the caller gives up the
  reference once it has loaded the scalar. For an argument that a call does not consume, the
  caller keeps its reference, and releases it after the call if that was the last use. The call
  itself does no counting. Inferred per UDF, never written in the source, and without effect on
  results or dispatch. See [reference-counting.md](https://github.com/JordyAaldering/imp-lang/blob/main/docs/design/reference-counting.md).

## Planned features

- **Execution-time specialisation** (also **dynamic adaptation**):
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
- **UDF wrapper**: the generated function that selects between a UDF
  and its specialisations. It always succeeds, because the UDF itself matches. Until
  specialisations exist, it is just the UDF.

## Compiler structure

See [Architecture](develop/architecture.md) for how these fit together.

- **Phase**: one module of the pipeline, holding one or more passes (`typecheck`). A variant of
  `Pass` (`phase.rs`), whose payload, for a phase with several passes, is the phase's own pass
  enum (`Typecheck`). `-b <phase>` stops after its last pass, `-d <phase>` traces all its
  passes.
- **Pass**: one call in `lib.rs::compile`, a value of `Pass`. Named `<phase>::<pass>`
  (`typecheck::type_infer`), or just `<phase>` in a phase with one pass (`lower`). A pass in a
  multi-pass phase lives in its own module, `<phase>/<pass>.rs`.
- **Traversal**: a struct implementing `Visit`, `VisitMut`, or `Rebuild` that walks the flat
  form. A pass may run several traversals, or none.
- **AST**: every node of the program, in both its forms (`ast::`). The **parse form** and the
  **flat form** below are its two stages.
- **Parse form**: the nodes from `parse` to `lower`: nested operands, names as
  `Ustr`s. Its types carry a `Parse` prefix (`ParseExpr`). Not generic.
- **Flat form**: the nodes from `lower` to codegen: every operand is a `VarId`, SSA, and nested
  regions (comprehension and cond bodies) are blocks. Its types have plain names (`Expr<I>`).
  Generic over an invariant. Formerly called the IR.
- **Node**: a type reachable from a `Block` with its own variant (`Block`, `Stmt` and its
  variants, `Expr` and its variants, `Tensor`). It has its own file in `ast/node/`, holding
  every form. Its flat form has a hook in each traversal. `Program` and `Fundef` have files
  but are not nodes. The parse form's `Var(Ustr)` is an inline variant, not a node.
- **Codegen representation**: a planned third representation, lowered from
  the flat form (`Program<Typed>`), with fewer structural rules, made for code generation
  (explicit memory operations, loop nests). Not designed yet.
- **Lowering**: a translation from one representation to the next. `lower` translates the
  parse form to the flat form.
- **Side table**: per-variable data that lives inside one pass, stored as a `VarMap<T>` beside
  the flat form instead of on `VarInfo`. Never passed between passes.
- **Phase driver**: the part of `compile` that runs each pass and handles `-b`,
  `-d`, validation, and diagnostics around it (`driver.rs`).
- **Invariant**: the type parameter `I: Inv` of the flat form, which fixes what is known at a
  point in the pipeline: `Untyped` (types being inferred, calls not yet resolved) from `lower`
  to `typecheck::type_infer`, `Typed` (every variable typed, every call resolved to a UDF or a
  dispatch wrapper) from `typecheck::resolve_dispatch` to the last optimisation, and `Counted`
  (reference counting explicit) from `refcount` on. The parse form has no invariant.
- **Flattening**: rewriting nested expressions so that every operand is a variable. Done by
  `lower`.
- **SSA**: every variable is defined exactly once. `lower` establishes it, and the validator
  checks it.
- **Shape prelude**: the `Let`s that `typepattern::analyse` adds at the start of a flat-form
  function body to compute the values of pattern variables from the arguments, such as
  `let d = @dimA(a);`. It is not written by the user. `Fundef::pattern_vars` maps each pattern
  variable to its variable. Each one is computed from its defining occurrence, in derivation order
  (see derivation rules), or is replaced by an equal variable. Checking occurrences are not in the
  prelude, because dispatch checks them.

## Process

- **Stage**: one step of the collaboration workflow: design, refine, implement, check.
  Never call this a phase.
- **Design doc**: `docs/design/<feature>.md`. The single source of truth for a feature across
  all stages.
- **Open question**: an entry `Q<n> [open]` in a design doc's Questions section. Work that
  depends on an open question must not proceed.
- **Golden case** *(proposed)*: a file `<case>.imp` in a pass directory
  (`imp_lang/tests/<phase>/<pass>/`) with one expected file, run by `tests/golden.rs`. A case
  directly in a phase directory stops after the phase's last pass. See
  [Testing](develop/testing.md).
- **Expected file** *(proposed)*: the `.out` or `.err` file of a golden case. It holds
  patterns: fragments of the `show` text (`.out`) or the whole diagnostic summary (`.err`).
- **Fragment** *(proposed)*: a maximal run of non-blank positive lines in an `.out` file.
  Fragments must match in order.
- **Negative line** *(proposed)*: a line of an `.out` file that starts with `{{!}}`. It
  passes when its pattern matches no line of the output. See [Testing](develop/testing.md).
- **Directive** *(proposed)*: a line `//@ <key>: <value>` at the top of a golden case's
  `.imp` file that configures how the case is compiled, such as `//@ flags: checks`. See
  [Testing](develop/testing.md).
