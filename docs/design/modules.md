# modules

**Stage:** implement
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

An IMP module can import functions from another IMP module, which lives in another crate. The host
crate lists that crate under `[dependencies]`, and the IMP source says `import stdlib { +, sel };`.
Every example now starts with its own copy of a mini-stdlib, which this removes. The line with which
Rust includes the generated wrapper becomes a macro call. The stdlib gets the operators, math and fast
selections that the examples now define for themselves.

## Questions

- Q1 [answered] May a module add instances to a family that it imports, such as its own
  `sel(usize[2], f64[h,w])` next to the stdlib's? (asked in: design) → No. It would be unclear whether
  the stdlib's own calls of `sel` reach the specialisation, which would change the stdlib's behaviour
  from the outside. Overloads with a different base signature are allowed, such as `sel` on a later
  struct type `Complex`: dispatch wrappers are generated per base signature, so they cannot conflict.
- Q2 [answered] Does `export all` (or no `export`) include imported functions, and how does a module
  re-export? (asked in: design) Tentative: disallow re-exports for now. They are wanted in general:
  the stdlib could be split into several `.imp` files, with a `stdlib.imp` that imports and re-exports
  them all, so that users still write `import stdlib all;`. Concern: no `export` means `export all`,
  so if that included imports, every module that imports the stdlib would put all of it in its host
  interface. An explicit form for re-exports avoids this. → Agreed: no re-exports for now, and an
  explicit form for them later.
- Q3 [answered] Does the Rust side get a module, `imp::module!(mandelbrot);` and then
  `mandelbrot::render(..)`, or the functions directly in scope? (asked in: design) → A module.
- Q4 [answered] Only modules from other crates, or also sibling files of the same crate? (asked in:
  design) → Other crates only. Same-crate imports come later, as they need logic for the dependency
  order.
- Q5 [answered] Is an import compiled from source in every importer, or read from a serialised AST?
  (asked in: design) Proposed: from source. → Agreed: from source.
- Q6 [answered] What does `export { + }` mean when a module imports `+` and also defines families of
  it, like conway's `+` on `bool`s? (asked in: design) → Follows from Q2, not discussed separately: it
  exports the families that the module defines itself. Rust and IMP still dispatch over the same
  instances, since an instance can never be added to an imported family (Q1).

- Q7 [answered] How does the stdlib get fast scalar selections before the examples migrate? (asked in:
  design review) Proposed: add `sel(usize[2], T[2:shp])` and `sel(usize, T[n])` to the stdlib as part of
  this feature. The instance for every rank follows when `sort_overloads` can order it. → Agreed.
- Q8 [answered] Does `export` control both the host interface and what other modules can import? (asked in:
  design review) Proposed: yes, one notion of public. The cost is that a helper meant only for IMP
  importers also gets a Rust function. → Yes, one notion.
- Q9 [answered] Is it acceptable that a program can hold only one version of each module? (asked in: design
  review) Proposed: yes. It follows from `links`. → Yes.
- Q10 [answered] Does this feature also add what the stdlib lacks, such as `&&`, shifts and `sqrt`?
  (asked in: design) → Yes, include it.
- Q11 [answered] May the generated wrapper contain `use ::stdlib as _;`, to silence Cargo's warning about a
  dependency that Rust never uses? It does not compile when the host renames the dependency or the
  library has another name than its package. (asked in: refine) Proposed: yes, and document
  the limit. → No: the host writes `use stdlib as _;` itself.
- Q12 [answered] Is an importer one `Program` with the functions of all modules, and a scope per module, or is
  each module typed on its own and merged afterwards? (asked in: refine) Proposed: one `Program`. Merging
  needs all ids renumbered and a module that two others import merged once. → One `Program`.
- Q13 [answered] Does `compile` loop over `read` and `parse`, or does a new phase `load` read and parse the
  imported modules? (asked in: refine) Proposed: the loop. `Ctx` stays read-only for passes, and `-b parse`
  and `-d parse` work as now. → The loop.
- Q14 [answered] Are functions that no export reaches skipped in `codegen`, or removed by a new pass? (asked in:
  refine) Proposed: skipped. Earlier passes cost about 0.04 s for the whole stdlib. → Removed by a new pass.
- Q15 [answered] Is the stdlib's new math scalar-only? (asked in: critique of the Plan) Perlin also has
  `floor` on an array, which is an instance of an imported family (Q1). Proposed: no, unary functions
  also get an instance on `T[d>0:shp]`, as the stdlib's `+` has. → Agreed.
- Q16 [answered] What does a shift by a negative amount, or by the width or more, give? (asked in: critique
  of the Plan) LLVM's `shl`, `lshr` and `ashr` give poison. Proposed: 0, or the sign fill for `>>` on a
  signed integer. → Agreed.
- Q17 [answered] May two modules with the same name clash at link time when they do not declare `links`?
  (asked in: review of the Plan) Proposed: yes, document it. The alternative is the package name in every
  symbol. → Agreed.

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

## Design

### Importing

```imp
import stdlib { +, -, sel };
import stdlib all;
import stdlib all except { % };
```

The forms mirror `export`. Functions, intrinsics and operators can be listed, and a name stands for all
the families that the other module exports under it, so `tof64` is the conversion from every base
type. The name after `import` is an IMP identifier. An `import` may stand anywhere between the functions, and its order does not matter. A module may import
from several modules, with one statement for each. `import` becomes a keyword.

Only functions that the other module exports can be imported. A function that is not imported does not
exist for the importer, although imported functions may call it.

A selection `a[i]` calls `sel`, and `let a[i] = s` calls `set`, so a list must name these even though
they do not appear in the source. When they are missing, the error suggests importing them.

### Meaning of an imported function

An imported function keeps its meaning. Names in its body refer to the module that defines it, so the
stdlib's `sum` uses the stdlib's `+`, whether or not the importer imports `+` or defines its own:

```imp
import stdlib { sum };

fn + (i32 a, i32 b) -> i32 { @subSxS(a, b) }

fn total(i32[n] a) -> i32 { sum(a) }        // total([1, 2, 3]) is 6
fn minus(i32 a, i32 b) -> i32 { a + b }     // minus(5, 3) is 2
```

### Overloading an imported name

The overload set of a name in a module holds the families it defines and the ones it imports. A
family comes from exactly one module:

- A module may define another family of an imported name, such as `+ (bool, bool)` next to the stdlib's.
- Defining an instance of an imported family is an error, and so is importing the same family from two
  modules. `except`, or a list without the name, resolves both.

The base types of the results are not part of a base signature, so this also applies when only those
differ. The stdlib's `iota(usize)` returns `usize[n]`; a module that wants `f64[n]` excludes it:

```imp
import stdlib all except { iota };

fn iota(usize n) -> f64[n] { [tof64(i) : [i] < [n]] }

fn ramp(usize n) -> f64[n] { iota(n) * 2f64 }     // ramp(3) is [0, 2, 4]
```

Consequences:

- A fast path for an imported family, such as `*` on two `f64[2]`s, cannot be added under the same name.
  Excluding `*` to define it loses `*` on every base type. Give the fast path its own name, as
  mandelbrot's `complex_mul` does, or add it to the stdlib. The tutorial recommends such fast paths
  in two places (operators, overloading), and must say that they only work for a module's own families.
- With `import stdlib all`, a function that is later added to the stdlib can conflict with one of the
  importer's. This is a compile error, never a silent change of meaning. A list avoids it.

### Exports

`export` only concerns the families that a module defines itself. `export all`, or no `export`, leaves
out imported functions. In a list, a name stands for the module's own families, and a name of which
the module only has imported families is an error, also after `except`. A module that defines no
functions itself has nothing to export, which is an error if it has an `import`. Re-exports come later, with an explicit form.

### Where a module comes from

The name after `import` is the name under which the other crate builds its module
(`build_module(file, name)`). That crate must be a direct `[dependencies]` entry of the host crate. A
crate that offers a module for importing names it once in its `Cargo.toml`, as `links = "imp_<name>"`,
so a crate offers at most one module. `build_module` keeps its signature.

Cargo allows one package per `links` name in a dependency graph. Module names are therefore unique in
a program, and two versions of the stdlib cannot be used together. Cargo does not check this for a module
whose crate has no `links`: two such modules with the same name can fail to link, and one of them must be
renamed (Q17).

An imported module may have imports of its own. They are not visible to the importer. Cargo
forbids cyclic dependencies, so imports cannot be cyclic either.

### The host side

```rust
imp::module!(mandelbrot);

let pixels = mandelbrot::render(xres, yres, cmin, cmax, depth)?;
```

The macro replaces `include!(concat!(env!("OUT_DIR"), "/mandelbrot.rs"))` and declares a Rust module.
It accepts attributes and a visibility, as `mod` does. A library crate that wants its functions at the
top level, such as the stdlib, writes:

```rust
imp::module!(stdlib);
pub use stdlib::*;
```

Cargo warns about a dependency that Rust code never uses, which is the case for a crate that is only
imported in IMP. The host silences this with one line:

```rust
use stdlib as _;
```

Imported functions do not appear in the host interface. A run-time error or `debug_print` inside one
names the file and line of the module that defines it. Whether `debug_print` and the debug checks are
on in imported code follows the importer's build. Two modules in one program may define functions
with the same name and base signature without a link error, as long as the modules have different names.

### Compile errors

| Code | Error |
|---|---|
| `import nolib all;` | no direct dependency offers a module `nolib`; the message says that the other crate needs `links = "imp_nolib"` |
| `import stdlib { nothing };` | `stdlib` exports no `nothing`; the same for an unknown name after `except` |
| `import stdlib { +, + };` | repeated name |
| `import stdlib { };` | empty list |
| `import stdlib all except { ... };` with every name | nothing is imported |
| two `import` statements for `stdlib` | a module is imported once |
| `import stdlib { + };` and `fn + (f64[2] a, f64[2] b) -> f64[2]` | instance of an imported family |
| two modules that both give `+ (f64, f64)` | family imported twice |
| `import stdlib { + };` and `export { + };` or `export all except { + };` without an own `+` | re-export |
| an `import` but no functions of its own | nothing is exported |

An error inside an imported module is reported in that module's own file.

### Performance

Imported functions are compiled into the importing module, so calls to them inline like local ones, and
imported functions that no exported function reaches cost no LLVM time.

The host still depends on the stdlib's crate, whose build compiles all its exported functions, although
no importer uses that object. This takes about 6.5 s with a debug build of the compiler. The examples
now pay it on a clean build and after a change to the stdlib.

The stdlib's general `sel` would make the examples slower. It concatenates index vectors and builds a
cell, where the examples have a `sel` for exactly the shapes they use.
`estimate_pi` of `pi` has 6 `malloc` call sites with the stdlib's `sel`, against 2 now. Q1 rules out a
fast path in the example itself, so it has to come from the stdlib (Q7):

- The stdlib gets `sel(usize[2], T[2:shp]) -> T` and `sel(usize, T[n]) -> T` for every base type `T`, before
  the examples migrate. With the first, `estimate_pi` is back at 2 call sites.
- `sel(usize[d], T[d:shp]) -> T`, for every rank, is rejected: `typecheck::sort_overloads` finds no order
  with `sel(usize[o], T[o:oshp,i:ishp])`, although it is the case `i = 0` and so more precise. TODO.md
  has this limitation of `sort_overloads`. Until it is lifted, code that selects scalars at any rank,
  such as stencil's `sel(usize[n], f64[n:_])`, uses the general `sel`, or excludes `sel` and keeps its own.

Compare the examples with `tools/performance` before and after they migrate.

### Examples

The stdlib gets the operators and math that the examples define for themselves:

- `&&`, `||` and `!` on `bool`, and unary `-` on signed integers and floats;
- `&`, `|`, `^`, `<<` and `>>` on two integers of the same type, where `>>` keeps the sign of a signed one;
- `sqrt`, `exp`, `log`, `log2`, `sin`, `cos`, `abs`, `floor` and `round` on `f32` and `f64`.

`!`, unary `-` and the math functions work on a scalar and, element by element, on an array (Q15). The
binary operators in this list are scalar-only.

Every shift amount has a defined result (Q16). When it is negative, or at least the width of the type,
`<<` gives 0, and `>>` gives 0, or -1 for a negative signed integer: `1u32 << 40u32` is 0 and
`-8 >> 40` is -1.

Every example then imports what the stdlib has, and keeps only functions of its own, such as conway's
`+` on `bool`s and matmul's `iota`. For `pi`, the whole mini-stdlib becomes the line below, and its
tests must still give the same results:

```imp
import stdlib { +, *, /, <=, sel, tof64 };
```

### Documentation

Besides the two passages on fast paths: operators.md says that there are no imports yet,
first-module.md and host-interface.md show the `include!` line, and the exports section needs imports.

### Alternatives

- Adding instances to an imported family: rejected, see Q1.
- A local definition that silently replaces an imported one: rejected. A forgotten `except` would change
  which function a call reaches.
- Linking against the other module's object: rejected. Calls to imported functions could not inline like
  local ones, see Performance.
- Importing a serialised AST: rejected in favour of source (Q5).
  - It saves little. Everything before code generation takes about 0.14 s for the whole stdlib, even with a
    debug build of the compiler. The slow part is LLVM, at over 6 s, and removing unreached functions
    avoids that.
  - Optimising before the import gains little. Constant folding and dead code removal are cheap already, and
    inlining and choosing instances from known shapes depend on the caller.
  - It costs more: every AST node needs serialising, the format needs a version, the file must match the
    importer's debug settings, and error messages still need the source.

  Cargo is not the obstacle, as it could pass the path of an AST file just as well. Loading an import
  stays behind one function, so this can change if the passes before code generation become slow.
- Qualified calls, such as `stdlib::sum(a)`: not needed yet, and they do not fit operators. Nothing
  here prevents them later.

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

## Plan

### Decisions

**AST**

- D1. One `Program` holds the functions of every loaded module (Q12). `Fundef` gets
  `module: ModuleId`, and `Program` gets `modules: IndexVec<ModuleId, Module>`; module 0 is the one
  being compiled (the **root module**). Its functions come first, so its `FundefId`s, its link names
  and the current test output do not change.
- D2. `Module<I> { name, scope: I::Scope }`. In `Untyped` the scope has two maps from a name and base
  signature to a `FamilyId`: `visible` for the family that a call in this module reaches, own or
  imported, and `hidden` for the families that an imported module exports but the import leaves out,
  for the suggestion in the "no function" error. `typecheck::type_infer` looks a call up in the scope
  of the caller's module, which gives an imported function its own meaning. In `Typed` and `Counted`
  the scope is `()`, as for `Annotations`: calls are resolved by then, and D9 renumbers the families.
  `Rebuild` gets a `rebuild_scope`.
- D3. `Program::families` becomes `IndexVec<FamilyId, Family>` with
  `Family { name, signature, udfs }`. Two modules can define the same name and base signature, so
  that pair is no longer a key.
- D4. `Program::exports` becomes `IndexSet<FamilyId>`, the root module's exported families. By name, an
  exported `+` of conway's would also export the stdlib's.
- D5. `ParseExport` and the new `ParseImport` share `ParseNames { All, Only(..), AllExcept(..) }`.

**Loading and spans**

- D6. `compile` runs `read` and `parse` once per module, the root first, then each module that an
  `import` names and that is not loaded yet (Q13). The loop is in a new file `imports.rs`. An unknown
  module or unreadable file is reported at the `import`, and so is a module that imports itself, which
  only the CLI makes possible. Modules are compared by canonical path for this, as the CLI names the root `IMP<stem>`.
  One function loads an import, so that another format than source stays possible (see Alternatives).
- D7. `Span` stays two `u32`s. All files share one offset space: `Ctx::sources` (a `Sources`) gives
  each file a base offset and maps a span back to its file and line. The root has base 0, so its spans
  do not change. Between two files one offset stays unused, so that an empty span at the end of a file
  does not belong to the next one. A file id in every `Span` would grow it from 8 to 12 bytes and touch every place that
  makes one.
  `Sources` replaces `Ctx::file` and `Ctx::line_starts`, and `diag::render` takes it, so one
  diagnostic can label two files.
- D8. `Ctx::imports` maps module names to paths, and says which ones the root may import. The CLI fills
  it with `--import <name>=<path>`, the golden runner with every file in `imp_lang/tests/modules/`.

**Unused functions and code generation**

- D9. A new pass `optimise::dead_function_removal` removes the functions that no exported family
  reaches (Q14), by `ast/reach.rs`. That file takes over `Callees` from `refcount/ownership.rs`, which then
  uses it too; `Program::callee_udfs` stays the one definition of what a call may run. `ast/reach.rs` is generic over the
  invariant, as D12 needs it in every one: a new `Inv` method gives the `Callee` of an `I::Callee`, if it
  has one, and an unresolved call reaches nothing. The pass runs first in `optimise`, so that no later pass works on them, and renumbers
  `FundefId`s and `FamilyId`s, keeping their order. Without it, `import stdlib all` takes 6.6 s to
  compile, of which 0.11 s up to `typecheck`.
- D10. The owner that a `VarId` and `Vars` record becomes an `OwnerId`, a separate index type that
  `lower` gives each function once. Now it is the `FundefId`, so D9 would have to rewrite every
  `VarId`. `refcount::insert` and `codegen::llvm::fundef` read the owner as the function's position, and
  get the `FundefId` passed in instead. The validator compares a variable with the owner of its
  fundef's `Vars`, and checks that no two fundefs share an owner.
- D11. The external symbol of a thunk becomes `<module>.IMP_add__f64_0`, set with `#[link_name]` in the
  generated Rust, where the function keeps its current name. Internal symbols of imported functions
  get the same prefix; those of the root module do not change.
- D12. `-b` prints every function of the root module, and of the other modules only the functions that
  its functions reach once calls are resolved, by the same reachability as D9 (`ast/reach.rs`).
  Imported functions and callees print as `stdlib::+@212`. Otherwise every example would print the
  stdlib's 800 functions. Before calls are resolved, no imported function prints. The CLI flag
  `--all-modules` prints every function, and so does `-b` when the validator fails, as the malformed
  function may be one that is left out. For this, `Repr::show` becomes `show(&self, all: bool)`, and at the
  breakpoint `Driver::leave` validates first, still catching the panic, and then shows. The
  `export { .. }` line prints only when a function of the root module is not exported.

**Host side and Cargo** (the `links` metadata, rerun and macro behaviour tested with cargo 1.100.1)

- D13. `build_module` writes `OUT_DIR/<name>.modules`, one line `<name> <absolute path>`
  (tab-separated) for the module and for each module it loads, directly or not. If
  `CARGO_MANIFEST_LINKS` is `imp_<name>`, it prints `cargo::metadata=modules=<that file>`. An importer
  reads every `DEP_IMP_*_MODULES`: the first line of each file is a module it may import, the others are
  only for that module's own imports. The name comes from the file, as Cargo upper-cases the variable.
- D14. `build_module` prints `rerun-if-changed` for every source it loaded.
- D15. `imp::module!` is a `macro_rules!` in `imp` that expands to `mod` and the `include!`. `env!` in it
  reads the host's `OUT_DIR`.
- D16. A host that imports has `use <crate> as _;` in its Rust source (Q11). The examples get it.

### Changes to the `//!` headers

- `imports.rs` is not a pass, so it gets a plain header: "Loads the modules of a program: runs `read`
  and `parse` on the root module, then on every module that an `import` names, each once. Import cycles
  end because a loaded module is not loaded again."
- `parse`: "There is at most one export statement; any number of imports, none with an empty list."
- `lower`: **Input** `Vec<ParseProgram>`, root first. **Establishes**, added: "every module's `scope`
  holds exactly one family per name and base signature; `exports` holds only families of the root
  module." Edge cases, added: the errors on imports and re-exports from the Design.
- `typecheck::type_infer`: a call is looked up in the scope of the module that defines the caller; the
  "no function" error suggests a hidden family.
- `typecheck::resolve_dispatch`: also drops the scopes.
- `optimise::constant_fold`: **Runs** after `optimise::dead_function_removal`.
- `codegen::ffi`: `#[link_name]`.
- `build`: the `.modules` file and the metadata.

The new pass:

```rust
//! # Dead function removal (`optimise::dead_function_removal`)
//!
//! Removes the functions that no exported family reaches, such as the functions of an imported
//! module that the importer does not use. Compiling them would take far longer than all other passes.
//!
//! **Runs:** after `typecheck::resolve_dispatch`, before `optimise::constant_fold`.
//! **Input:** `Program<Typed>`.
//! **Establishes:** every UDF is in an exported family or is reached from one through calls, and
//! every family has at least one UDF. `FundefId`s and `FamilyId`s are renumbered in their old order.
//!
//! ## Examples
//!
//! ```imp
//! export { f };
//! fn f(i32 a) -> i32 { g(a) }
//! fn g(i32 a) -> i32 { a }        // kept: `f` calls it
//! fn g(i32[n] a) -> i32[n] { a }  // removed: the call in `f` is resolved to the other `g`
//! fn h(i32 a) -> i32 { h(a) }     // removed: only `h` calls it
//! ```
//!
//! ## Edge cases
//!
//! - A call through a dispatch wrapper reaches every UDF of its family, a resolved call only its UDF.
//!   A family can so lose some of its UDFs, which may make more of its positions scalar.
//! - An exported family keeps all its UDFs, as the host dispatches over them.
//!
//! ## Implementation
//!
//! `ast::reach` marks the UDFs, with a worklist over the callees in each body (`Visit`). Then the
//! fundefs and families are filtered, and a `VisitMut` rewrites every `Callee` to the new ids. The
//! `VarId`s do not change: their owner is an `OwnerId`, not the `FundefId`.
```

### Test plan

- Golden cases, with small modules in `imp_lang/tests/modules/` (the runner skips this directory as a
  pass directory): one per row of the Design's error table; `sum` with the importer's own `+`; another
  family of an imported name; a module that two others import; an import of an import; an error and a
  `debug_print` inside an imported module, which name its file; an unreached
  function, a partly reached family and unused mutual recursion, in
  `tests/optimise/dead_function_removal/`.
- Diagnostics in another file print as `at <file>:L:C` in the summary.
- JIT unit tests for the results of `total`, `minus` and `ramp` in the Design, importing from
  `tests/modules/`.
- Unit tests: `Sources` lookups at file borders, and writing and reading a `.modules` file.
- System tests: the stdlib's tests for its new functions, and the examples' existing tests, unchanged.
  No crate in the repository imports a module that has imports itself, so Cargo's part of that is
  covered by the `.modules` unit test and a one-off check with temporary crates in S12.

### Steps

Refactors, each with the same `scripts/snapshot.sh` output before and after unless noted:

- [ ] S0: `scripts/snapshot.sh` compiles the rendered stdlib; now it stops at line 1 of the template. A
  helper in `scripts/lib.sh` builds the `stdlib` crate and takes its `OUT_DIR` from Cargo's
  `--message-format=json` output, so that no stale copy is used. Files: `scripts/lib.sh`, `snapshot.sh`,
  `README.md`. Done when: the snapshot has the stdlib's output for every pass, under a name without the
  hashed path, and two runs on the same code are identical.
- [ ] S1: `Family` and `exports` by `FamilyId` (D3, D4). Files: `ast/node/program.rs`, `ast/show.rs`,
  `ast/validate.rs`, `lower.rs`, `typecheck/`, `codegen/`, `test_util.rs`, and the tests that build a `Program` in
  `ast/balance.rs`, `ast/node/closure.rs` and `ast/node/while_.rs`. Done when: tests pass and the snapshot
  is identical.
- [ ] S2: `Sources` (D7), with one file. Files: `common/span.rs`, new `common/sources.rs`, `diag.rs`,
  `driver.rs`, `lib.rs`, `parse/`, `codegen/llvm/fundef.rs`, `build.rs`, `main.rs`, `tests/golden.rs`.
  Done when: tests pass, the snapshot is identical, and unit tests parse a source at a base above 0 and
  look up an empty span at the end of a file that is not the last.
- [ ] S3: `modules` and the scope lookup, with one module (D1, D2). Files: `common/index_vec.rs`,
  `ast/inv.rs`, `ast/rebuild.rs`, `ast/node/program.rs`, `ast/node/fundef.rs`, `ast/validate.rs`,
  `lower.rs`, `typecheck/type_infer.rs`, `typecheck/resolve_dispatch.rs`, `refcount/insert.rs`, `ast/show.rs`, and the
  same tests as S1. Done when: tests pass and the snapshot is identical.
- [ ] S4: `OwnerId` (D10). Files: `common/index_vec.rs`, `ast/vars.rs`, `ast/validate.rs`, `ast/show.rs`,
  `lower.rs`, `refcount/insert.rs`, `codegen/llvm/fundef.rs`, `codegen/llvm/dispatch.rs`, tests that
  make a `Vars`. Done when: tests pass and the snapshot is identical.
- [ ] S5: `optimise::dead_function_removal` and `ast/reach.rs` (D9). Files: `phase.rs`, `lib.rs`,
  `optimise.rs`, new `optimise/dead_function_removal.rs`, new `ast/reach.rs`, `ast/inv.rs`, `refcount/ownership.rs`
  (uses it), its golden cases, and
  golden cases that relied on an unexported, uncalled function. Done when: its cases pass, and the
  snapshot differs only in such functions and their numbering.
- [ ] S6: the module name in external symbols (D11). Files: `codegen/names.rs`, `codegen/ffi.rs`,
  `codegen/llvm/fundef.rs`, `codegen/llvm/test_jit.rs`, affected golden files. Done when: `nm` on the
  objects of the stdlib and mandelbrot shows no common `IMP` symbol.

The feature:

- [ ] S7: parse `import` (D5). `lower` rejects it as not supported yet. Files: `parse/`,
  `ast/node/export.rs`, new `ast/node/import.rs`, `ast/node/program.rs`, `lower.rs`. Done when: golden
  cases in `tests/parse/` cover the three forms, the empty list and `import` as a keyword.
- [ ] S8: load modules (D6, D8). Files: new `imports.rs`, `lib.rs`, `driver.rs`, `main.rs`,
  `tests/golden.rs`, `tests/modules/`, `scripts/run.sh`. Done when: an unknown module, a module that
  imports itself, and a parse error inside an imported one, are reported in the right file.
- [ ] S9a: lower several modules with valid imports. Files: `lower.rs`, `codegen/llvm/test_jit.rs`,
  `test_util.rs` (a `Ctx` with imports), `tests/modules/`, golden cases. Done when: the JIT tests of
  `total`, `minus` and `ramp` pass, and there are cases for another family of an imported name, a module
  that two others import, an import of an import, and a compile error, a run-time error and a
  `debug_print` in an imported module, which name its file.
- [ ] S9b: the errors on imports, exports and re-exports. Files: `lower.rs`, `tests/lower/`. Done when:
  every row of the Design's error table has a golden case.
- [ ] S10: printing (D12) and the suggestion in "no function" errors. Files: `ast/show.rs`,
  `ast/node/fundef.rs`, `driver.rs`, `main.rs`, `typecheck/type_infer.rs`, golden cases. Done when: a
  missing `sel` and a missing `set` suggest the import, and `-b lower --all-modules` prints the imported
  functions.
- [ ] S11: `imp::module!` (D15) in the stdlib, the examples and their benches. Benches wrap it in their
  `mod module`, so that benchmark names stay the same. Files: `imp/src/lib.rs`, `stdlib/src/lib.rs`,
  `examples/*/src/main.rs`, `examples/*/benches/*.rs`. Done when: `scripts/test-stdlib.sh` passes and
  no `include!` of a wrapper is left.
- [ ] S12: imports through Cargo (D13, D14, D16). Files: `build.rs`, `stdlib/Cargo.toml`
  (`links`). Done when: the unit test of `.modules` passes, and `pi` with
  `import stdlib all;` in place of its own mini-stdlib builds without a warning (not kept). Also, with temporary crates outside the
  repository: an import of an import, and a module that two others import, build and run, and importing a
  module that is only an indirect dependency is an error. The log has the result.
- [ ] S13: new stdlib functions: the two `sel`s, unary `-`, `&&`, `||`, `!`, the bit operators and the
  math, with the array instances (Q15). The shifts test the amount before they call an intrinsic (Q16).
  The raw shift intrinsics can give poison, so the stdlib gets
  `export all except { shl_unchecked, lshr_unchecked, ashr_unchecked };`. Files: `stdlib/src/stdlib.imp`, `stdlib/src/test_stdlib.rs`. Done when: each has a test,
  with among them `>>` on a negative number, and both shifts by a negative amount, the width, and more.
- [ ] S14: scripts that compile an example pass the rendered stdlib (S0) as `--import`. Files: `scripts/lib.sh`, `run.sh`,
  `snapshot.sh`, `allocs.sh`, `README.md`. Done when: `scripts/allocs.sh` works on an example with an
  import.
- [ ] S15: migrate pi, kmeans, matmul and xoshiro. Files: their `.imp`, `main.rs`
  (`use stdlib as _;`), `Cargo.toml`, and `Cargo.lock`.
  Done when: their tests pass unchanged, and `tools/performance` before and after is in the log, with
  an explanation for each slowdown.
- [ ] S16: migrate conway, mandelbrot, nbody and voronoi. As S15.
- [ ] S17: migrate pathfinding, perlin, potts and stencil. As S15. Stencil keeps its own `sel`;
  perlin uses the stdlib's `floor` for both its scalar and its array version.
- [ ] S18: documentation: a tutorial chapter on imports, the passages that the Design lists,
  `architecture.md` (pipeline, `Ctx`), `testing.md` (`tests/modules/`), `performance.md` (how a benchmark
  includes the wrapper), `CLAUDE.md` (layout), and the
  glossary without *(proposed)*. Done when: `mdbook build docs` succeeds.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2027-01-02

Verdict: revise. The core rules (own meaning, one module per family, no re-exports) are consistent and implementable. Finding 1 needs a decision; the rest are mostly one-sentence fixes.

I ran `pi` and `ramp` on `target/debug/imp_lang` with the rendered stdlib prepended to each, as a stand-in for an import. Both compile. I did not run their tests.

Findings (most important first):
1. [risk] Performance: "may still become slower" is understated, and the remedy only partly works.
   - `pi` on the stdlib's `sel` has 6 `malloc` call sites in `estimate_pi`, against 2 today.
   - Adding `sel(usize[2], f64[2:shp])` to the stdlib brings it back to 2.
   - The general fast path is rejected next to the stdlib's `sel(usize[o], f64[o:oshp,i:ishp])` with "have no order". I tried `sel(usize[d], f64[d:shp]) -> f64` and stencil's `sel(usize[n], f64[n:_])`.
   - `f64[2:shp]` and pi's own `f64[n,2]` also have no order with each other, so the examples' instances cannot all move to the stdlib.
   - Since Q1 rules out a local fix, name the instances that go into the stdlib before migration. `sel(usize[2], T[2:shp])` and `sel(usize, T[n])` are accepted together for `f64`. Also say what rank-generic users such as stencil do.
2. [ambiguity] Exports: "In a list, a name stands for the module's own families" does not say whether this covers `export all except { + }` when `+` is only imported. Suggest: also an error. Add a table row.
3. [gap] Exports: a module with imports but no functions of its own is undefined, both with no `export` and with `export all`. State whether it is an error, as for other exports of nothing.
4. [gap] Importing: `a[i]` and `let a[i] = s` are calls to `sel` and `set`, so they need those names in scope even though neither name appears in the source. This is the likeliest beginner error with a list import. State it, and suggest a hint in the diagnostic.
5. [gap] Where a module comes from: Cargo allows only one package per `links` value in a dependency graph. Module names must therefore be unique across the whole graph, and two versions of the stdlib cannot coexist. State this as a consequence.
6. [gap] Same section: nothing covers a missing `links`, or one that matches no `build_module` name. The importer then sees "no dependency offers a module", which points at the wrong crate. Have that message mention `links`. Also say that the module name must be an IMP identifier (`my-mod` is not importable).
7. [usability] The host side: for a library crate, `imp::module!(pub stdlib);` gives Rust users `stdlib::stdlib::iota(..)`. Show the intended form, for example adding `pub use stdlib::*;`.
8. [gap] The host side: say whose debug setting applies to imported code. Compiling from source implies the importer's.
9. [inconsistency] Glossary, Export: it is still "a function that the host can call", and "without a statement every function is exported". Exports now also decide what can be imported, and exclude imported functions. "Module" has no entry, although the design depends on it.
10. [nit] Importing: "`-` is both subtraction and negation" is true of the rule, but the stdlib defines no unary `-` (potts defines its own). Add it, or use another example.
11. [nit] Meaning of an imported function, Performance: the docs to update should include operators.md's "There are no imports yet" and the `include!` line in first-module.md. The design only mentions the two fast-path passages.

Questions for the user:
- Which `sel` instances go into the stdlib, and must they land before the examples migrate? Is a slowdown in some examples acceptable?
- Should `export` control both the Rust interface and what IMP modules can import? As designed, a helper meant only for IMP importers also gets a Rust function.
- Is one version of each module per dependency graph acceptable?

Resolution: 1 reproduced, the "no order" errors included; rewritten, and the decision is Q7. 2 to 8, 10
and 11 fixed in the Design as suggested. 9: **Module** added and **Export** extended in the glossary, both
marked as proposed. The questions became Q7 to Q9 and are answered.

### Critique 2027-01-02 (Plan)

Most likely to sink it: migrating the examples (S15-S17) shows that "one module per family" plus a scalar-only stdlib math library breaks the most ordinary array code, such as lifting `floor` to an array, and the plan has allowed for only one exception (stencil's `sel`).

I simulated the imports with `target/debug/imp_lang`. I rendered the stdlib, added my version of the S13 functions, prepended it to each example, and removed the example's functions whose families the stdlib has. Scratch files are in `/tmp/claude-1000/s/919455155526/scratchpad` (`sim.py`, `std3.imp`, `shift.imp`).

Findings (most damaging first):
1. [breaks] S13 + S17, perlin: perlin defines `floor(f64)` and `floor(f64[2:shp])`, which are one family (`floor`, `f64`).
   - S13 puts the scalar `floor(f64)` in the stdlib, so perlin's array version becomes "instance of an imported family". Without it, the simulation fails with "no matching instance of `floor` for (f64[_,_])".
   - Perlin must therefore exclude `floor` and redeclare the intrinsic. S17 names only stencil as an exception.
   - The same hits every user who writes `fn sqrt(f64[n] a)` or `exp` on an array next to `import stdlib all`. Confidence: high.
2. [breaks] S13, shifts: `<<` and `>>` become public stdlib functions, so safe Rust functions `stdlib::shl` and `shr`. Nothing in the doc says what a shift amount >= the width does.
   - With the examples' definition (`"shl"`), `fn g() -> u32 { 1u32 << 40u32 }` compiles after `opt -O2` to `ret i32 poison`.
   - The stdlib's conversions deliberately "never produce poison". S13's only named edge test is `>>` on a negative number. Confidence: high.
3. [claim] S1-S4 "Done when the snapshot is identical": `scripts/snapshot.sh` feeds the raw minijinja template `stdlib/src/stdlib.imp` to the compiler, which stops at 1:1 with "expected a function definition, found `{`".
   - The largest program (739 functions, every wrapper and overload order) is thus never compared during four refactors of families, scopes and owners. A changed family order or link name there passes the criterion. Confidence: high.
4. [hard] D12, debugging imported code: `-b` hides imported functions that the root does not reach, and before calls are resolved it has no reachability to use, so `-b lower` or `-b typecheck::sort_overloads` shows none.
   - All of them are still validated and typed. `driver.rs` prints `show` next to a validator failure so that the malformed program is visible. If the broken function is an imported one, the message names a function that is not in the text. The plan has no flag to show everything. Confidence: high on the behaviour, medium on how often it hurts.
5. [hard] S14, "find the rendered stdlib": that file exists only in a hashed Cargo `OUT_DIR`. In this checkout `target/*/build/stdlib-*/out/stdlib.imp` matches nothing.
   - After a clean checkout `run.sh`, `snapshot.sh` and `allocs.sh` on a migrated example need a stdlib build first. After dev, bench and ASan builds there are several candidates, possibly stale.
   - Today `scripts/run.sh` builds only `imp_lang` and works on any example. The plan does not say which file wins or who builds it. Confidence: high that it is unspecified.
6. [cost] D9 saves LLVM time in the importer, but not in the dependency. The host must depend on the `stdlib` crate, whose `build.rs` still compiles every exported function to an object that no IMP importer uses.
   - Measured on the debug compiler: 6.1 s for the stdlib with S13, against 0.04 s for `pi` today. So a clean `pi` build, and every stdlib edit, pays about 6 s. The plan quotes 6.6 s only as the cost that D9 avoids. Confidence: high.
7. [cost] D10/S4: a cross-compiler refactor (new index type, validator rule, codegen and refcount signatures) is justified by "D9 would have to rewrite every `VarId`".
   - `VarId::owner` exists only under `#[cfg(debug_assertions)]` (`common/index_vec.rs`); equality and hashing ignore it. The refactor mostly serves a debug check, and only because D9 renumbers.
   - Renumbering also makes `sel@212` print under another number after `dead_function_removal`, so comparing `-b` output across that pass shows changes that mean nothing. Confidence: high on the facts, medium on the weight.
8. [cost] D9/D12 add `ast/reach.rs`, but `refcount/ownership.rs` already has `Callees` and `reachable`, a worklist over resolved callees, and `codegen::Reached` is another call visitor. The plan mentions neither, so there will be three that must agree on what a wrapper call reaches. Confidence: high.
9. [assumption] Test plan: no crate exercises an import of an import through Cargo, as the plan admits. D13's "the first line may be imported, the others not" rule and the diamond case are exactly what would break there, and the first real user would be the planned split of the stdlib. Confidence: medium.
10. [claim] Q5 and the Design's Alternatives justify compiling from source with "the findings under Plan". The Plan has no findings section, so the reason for the central architecture choice is missing. Confidence: high.

Stupid questions:
- Why renumber at all? What breaks if dead functions keep their ids and are only marked?
- Should stdlib math be scalar-only, when `+` and `<` in the same file come with array instances?
- What does a run-time error inside `sel` tell the user? `stdlib/build.rs` compiles the rendered copy, so it names a line in `target/.../out/stdlib.imp`, not in `stdlib/src/stdlib.imp`.
- What happens when a module imports itself through the CLI, where the root is named `IMP<stem>` and so never counts as already loaded?

Attacks that failed: the two new `sel`s type-check next to the existing ones for all 12 base types. Ten of the 12 simulated examples compile up to `refcount`; matmul failed only because my script also dropped its own `iota`. In those ten, allocation call sites went up only in mandelbrot's general `sel` (0 to 7) and stencil's `normalize` (2 to 3, with the stdlib's `sel`, which the plan does not use there). I did not run the examples' tests or benchmarks, and did not test the Cargo `links` behaviour.
Resolution: agreed with the user.
- 1: Q15, array instances. 2: Q16, defined results; a trial version compiles to a compare and select.
- 3, 5: new step S0, before the refactors; S14 builds on it. 4: D12, `--all-modules`.
- 6: measured at 6.4 s without the S13 functions and 6.6 s with them, so the cost is not new for the
  stdlib, only for the examples. Stated under Performance.
- 7: not adopted. `Vars::owner` exists in release builds too, `refcount::insert` and `codegen` read it as
  the function's position, and `VisitMut::visit_def_mut` cannot rewrite a definition's id.
- 8: D9, `Callees` moves to `ast/reach.rs`. `codegen::Reached` stays: it finds the families that need a
  wrapper, which is another question. 9: a one-off check in S12.
- 10: the references to the findings are removed from Q5 and the Alternatives, which now gives the reasons
  against a serialised AST itself.
- Importing itself: an error, D6. Line numbers of the rendered stdlib: TODO.md.

### Plan review 2027-01-02

Verdict: revise. The structure is sound and covers the whole design. The findings below are local and need no new architecture.

I ran two checks with the existing `target/debug/imp_lang`. `sort_overloads` orders both new `sel` instances with the general ones, and `a[[0,0]]` resolves to the fast one. An intrinsic and an array instance of `floor` can share a name.

Findings (most important first):
1. [gap] D12/S10: the plan does not say how `--all-modules` reaches the printer. `Repr::show(&self)` takes no context, and `Driver::leave` calls `show` before it validates, so "print everything when the validator fails" needs a second `show` or the reverse order. Suggested change: decide the signature (e.g. `show(&self, all: bool)`) and the order in `leave`, and add the trait change to S10.
2. [gap] D9/D12/S5: `Callees` is `Visit<Typed>`, but D12 needs reachability on `Untyped` (after `type_infer`, through `CallTarget::resolved`) and on `Counted`. Suggested change: say that `ast/reach.rs` is generic over `I`, name the accessor from `I::Callee` to `Option<&Callee>`, and say what an unresolved call contributes. Do this in S5, so S10 does not rework it.
3. [gap] Test plan vs steps: these cases belong to no step's "Done when", so a checker cannot tell when they are due: another family of an imported name, a module that two others import, an import of an import, and a run-time error and `debug_print` that name the imported file. Suggested change: put them in S9. S9's file list also lacks the JIT test file and `test_util.rs`, whose helpers build a `Ctx` without imports.
4. [risk] S9 is the largest step: several-module lowering, scopes, import resolution, about ten errors, re-export rules and JIT tests. Suggested change: split it into (a) lowering several modules with valid imports, plus the JIT tests, and (b) the import and export errors, plus their golden cases.
5. [ambiguity] D12: `ast/show.rs` prints an `export { .. }` line when any fundef is not exported. Imported functions never are, so every importer would get that line. Suggested change: decide that only root-module functions count.
6. [ambiguity] S13: the raw shift intrinsics have no names, and the array instances and excluded names depend on them. `<<` already mangles to `shl`, so a raw `shl` gets the symbol `IMP_shl__.._2`. Suggested change: fix the names now, e.g. `raw_shl`, `raw_lshr`, `raw_ashr`, and write out the `export all except` line.
7. [ambiguity] S12: "`pi` with `import stdlib all;` builds" cannot hold for `pi` as it stands, since its own `+` and `sel` are instances of imported families. Suggested change: say that its mini-stdlib is removed for this check.
8. [ambiguity] D7: say that file ranges leave a gap of at least one offset. Otherwise an end-of-input span (`lo == len`) maps to the next file. Name this case in the `Sources` unit test.
9. [risk] D11/D13: `links` makes names unique only among modules that declare it. Two host crates that both build a module `utils` without `links` can still clash on `utils.IMP_f..`, although the Design promises no link error. Suggested change: document the limit.
10. [nit] D6: "compared by path" should say canonicalised, as `./a.imp` and an absolute path name the same file.
11. [nit] S1 and S3 file lists miss the tests that build a `Program` by hand: `ast/balance.rs`, `ast/node/closure.rs`, `ast/node/while_.rs` (S3 also `ast/show.rs`).
12. [nit] S18: `docs/develop/performance.md` tells benchmark authors to include the wrapper from `OUT_DIR`, which S11 makes outdated. Add it to the list.

Questions for the user:
- Is it acceptable that two modules without `links` and with the same name can clash at link time (finding 9), or should the symbol prefix also hold the package name?
Resolution: agreed with the user, all adopted.
- 1, 5: D12. 2: D9 and S5. 3, 4: S9 is split into S9a and S9b. 7: S12. 8: D7 and S2. 10: D6. 11: S1 and
  S3. 12: S18.
- 6: S13 fixes the names, as `shl_unchecked` and so on. The array instances do not depend on them, as
  shifts are scalar-only.
- 9: Q17, the limit is documented in the Design. The clash is possible today too.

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
