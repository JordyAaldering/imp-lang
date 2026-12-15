# TODO

Known problems and work to look at later. The project is not stable, and this list is the
place for things we noticed but chose not to fix yet. Small items can go through `/quick`, and
larger ones get a design doc. Each phase's `//!` header also lists its limitations.

## Use crates

Use `internment` instead of implementing interning manually?

Use `cucumber` for BDD-style (integration) tests?

## Type patterns

- [ ] `ATP` defines pattern variables at their first occurrence, not at their defining
      occurrence (see glossary). Redesign variable resolution as dependency solving.
- [ ] `CTP` is order-dependent and counts unconstrained rank captures per function instead of
      per argument. `foo(i32[d1:shp1,d2:shp2] a, i32[d1] b)` is rejected but should be accepted.
- [ ] `ATP` binds segment variables to the whole argument (`d = @dimA(a)`), reads extent
      variables at the wrong axis after a variable-rank segment, and declares shape variables
      as scalars.
  - [ ] Once `ATP` binds extents correctly, `CGC` can skip a fold's run-time split check when
        `rules::fold_cells` proves the split (fold-array Q13), and the ignored `CGC` test
        `sumlast_on_2x2x3` should pass.
- [ ] `Phase::CTP` still stands for "check type pattern". Rename it to `VTP`?

## Types

- [ ] User-defined types (UDTs) were removed (llvm-codegen Q28): the parser rejects an
      identifier in base-type position. Reintroduce them with their own design.

## Memory

- [ ] Reference counting for array buffers (llvm-codegen Q32). Until then leaks are
      accepted. Open ownership issues it must settle: `from_raw` frees with libc `free` a
      buffer IMP may hand back from the host (only sound with the `System` allocator), and
      a tuple result `(a, a)` (S21) returns one buffer twice.

## Overloading and dispatch

- [ ] Reject ambiguous instances (doc/overloading.md), such as `foo(int[5] a, int[n] b)` with
      `foo(int[n] a, int[5] b)`. Today `SO` panics through `expect` instead of reporting an
      error, and only for the cases it can see.
- [ ] `SO` compares precision per argument using shape knowledge only. That ignores shared
      pattern variables: `foo(int[n] a, int[n] b)` and `foo(int[n] a, int[m] b)` compare as
      "equal" (treated as disjoint), although the first is more precise and they overlap.
- [ ] `SO` sorts with a comparator that is not a total order (`Equal` for unordered
      instances). `sort_by` may panic on that since Rust 1.81. Use a topological sort of the
      "more precise than" relation instead.
- [ ] Accept an ambiguous pair when a third instance covers exactly their overlap (decided,
      see doc/overloading.md). Not implemented.
- [ ] Symbolic segment bindings (ast-refactor Q52): a call's result type does not keep the
      caller's segment pattern variables, so `a + b` with `a, b: usize[d:shp]` is typed
      `usize[_:_]`, not `usize[d:shp]`. A segment binds only to a fully known shape. Belongs to
      pattern-variable resolution.
- [ ] `rules::fold_cells` never proves a split shared through a segment shape variable: with
      neutral `i32[2:s]` and array `i32[d:shp,2:s]`, the cell is typed `i32[_,_]` and `CGC`
      emits the run-time check. Conservative and sound (fold-array, S2 check finding 3).

## Phases

- [ ] `examples/stencil` `wrapping_stencil`: `(iv + ov - r) % shp` is `usize` arithmetic, so at
      the edge (`iv + ov < r`) it wraps to `2^64 - k`, and `% shp` is then not the periodic
      neighbour unless `shp` divides `2^64`. Write it as `(iv + ov + shp - r) % shp`
      (found in llvm-codegen design).

- [ ] `CF` folds only `u32` arithmetic (`add`, `sub`, `mul`, `div`).
- [ ] `TI` does not check that a binary scalar primitive's operands share a base type
      (`@ltSxS(i32, u32)`), that `@andSxS`/`@orSxS`/`@notS` get `bool`s, that
      `@addSxS`/`@subSxS`/`@mulSxS`/`@divSxS`/`@modSxS`/`@negS` do not (llvm-codegen Q30;
      `TI` already rejects a `bool` first operand of `@modSxS`, so only its second gets
      through), or that a scalar primitive's operands are surely scalars
      (`@addSxS(i32[d:s], i32)`). `CGL` panics on all four as an invariant violation; `TI`
      should reject them (llvm-codegen S7, F7 and S9 checks).
- [ ] `CGC`'s `%` is floored (`codegen_c.rs`, test `modulo_is_floored`), but `@modSxS`
      truncates (llvm-codegen Q19), as `CGL` emits it. The S14 parity check differs on
      negative signed `%` by design; this goes away with the C backend (S15).
- [ ] Generated C never frees memory.
- [ ] `CGC` emits unused shape-prelude variables (`shp_2`, `d_1`, `n_5`, ...), so building
      `examples`/`stdlib` gives dozens of gcc `-Wunused-variable` warnings. Either `CGC` skips
      unread prelude variables or `DCR` drops unused prelude statements (ast-refactor F33
      check, finding 1).
- [ ] `cargo check --release -p imp_lang --tests` warns about unused imports `BaseType` and
      `Type` in `ast/vars.rs:144`, used only by `#[cfg(debug_assertions)]` tests. Move them into
      the cfg'd tests (ast-refactor F33 check, finding 2).
- [ ] `SCP` overflow edge cases (deferred, ast-refactor Q72): a rank bound `d>k` with
      `k = usize::MAX` panics on `k + 1`; an overflowing literal outside an expression (for
      example an extent) shows the token's Debug name instead of "does not fit its type".
- [ ] Dependent return extents (`fn iota(usize n) -> usize[n]`) are accepted by `CTP` but
      lowered to `_`, so the dependency on the argument's value is lost (ast-refactor Q28, Q81).
- [ ] Float literals have no exponent notation: `1e5f32` lexes as `1` and the name `e5f32`.
- [ ] Fresh names from `let a, b = e;` (`__scp1`, `__scp2`, ...) can clash with user names, and a
      clash silently changes the program: `let __scp1 = x; let a, b = g(x); __scp1` returns the
      tuple, not `x` (deferred, ast-refactor Q76; F10 check, finding 1).
- [ ] Nothing can follow an array literal, conditional or comprehension: `[x].0` and `[x][0]`
      give "expected RBrace, found Dot" (`parse_expr` does not call `parse_operators` after
      them; F10 check).
- [ ] `LOWER`: an unbound name in a body annotation (`let z: i32[nn] = a;`) gets "pattern
      variable `nn` in a body annotation: not supported yet" instead of the unbound-name
      diagnostic used everywhere else (`lower.rs`, `annotate`; ast-refactor F24 check).
- [ ] `TI`: return-type and annotation checks ignore pattern variables (ast-refactor Q92):
      `fn f(i32[n] a, i32[m] b) -> i32[n] { b }` is accepted. Revisit with pattern-variable
      resolution (Q32, Q52).
- [ ] `TI` folds: the cells are checked against the neutral's type (`rules::fold_cells`), but
      each call result only against the current (possibly widened) accumulator. So neutral
      `i32[5]`, a first result `i32[_]`, then a result `i32[6]` is accepted: sound for dispatch,
      but looser than doc/fold.md's `foldfun :: (T[d:shp], T[d:shp]) -> T[d:shp]`. The
      `type_infer.rs` header and `fold` doc should say which type each is checked against
      (ast-refactor F27 check, finding 1).
- [ ] `CGC` rejects a comprehension with a non-scalar body, so
      `fold({ 0i32 | _ < [n] }, +, { arr[iv] | iv < shp })` no longer compiles to C: since
      fold-array the comprehension is built before the fold (fold-array Q9). Lifting it needs
      the comprehension's result shape before the first body is evaluated, and a rule for an
      empty index space with a non-scalar body (SaC's default element): a language decision.
- [ ] Comprehension coverage is not checked (tensor-partitions Q2, Q6, Q7): an element that no
      partition covers is 0. A statically uncovered element, as in `{ 7 | [2] <= i < [4] }`,
      should be a compile-time error, with one rule for any number of partitions; and once
      coverage is checked, uncovered elements become an error. Needs a coverage proof in `TI`.
- [ ] A comprehension bound such as `[n - 1, n - 1]` with `n = 0` wraps around to `SIZE_MAX`;
      under the max-of-ubs shape that bound then fixes the shape, so the result needs a huge
      allocation. Unspecified for now, like any other wraparound (tensor-partitions Q13).
- [ ] `CGC` zero-fills every comprehension except one with a single partition without `lb`,
      so the stencil idiom (an interior partition plus a fallback `iv < shp`) is always
      zero-filled, although the fallback covers everything. Skipping the fill needs a proof
      that a partition without `lb` has the max `ub`; the other `ub`s (`[n - 1, ...]`) are not
      provably smaller because of wraparound (tensor-partitions D8.4, Q13).
- [ ] The number of names in an index vector is not checked against the length of the
      bounds: `{ j | [i, j] < [m] }` compiles, and `@selVxA([1], iv)` reads past the
      one-element `iv` without a diagnostic (the same hole as a handwritten `@selVxA`). `TI`
      knows `iv: usize[d]` and should require `d` to equal the number of names; a typing rule.
- [ ] A function cannot return a comprehension result of unknown rank: with bounds of unknown
      length (`{ 1 | i < s; 2 | i < t }`, `s, t: usize[_]`) `TI` types the result `i32[_:_]`,
      but `i32[_]` is not provable and `_:_` is an unconstrained rank capture. Needs a rank
      capture for such results (tensor-partitions Q15).
- [ ] With-loop folding: a fold over a comprehension builds the comprehension first and then
      folds it, so `fold(0i32, +, { arr[iv] | iv < shp })` copies `arr`. Fuse the two loops
      (fold-array, Performance model).
- [ ] `CGC`'s "not yet supported" diagnostic for a non-scalar array element repeats once per
      occurrence: `[a, a]` reports the same error twice, both at the parameter (the flat form has
      no use-site spans). Dedupe by `VarId` within one literal (ast-refactor F31 check, finding 2).
- [ ] The test `wildcard_index_vector_is_not_a_reserved_c_name` only checks `" __"`, so `(__2`
      or `[__2` would pass. Check at an identifier boundary (ast-refactor F31 check, finding 3).
- [ ] `CGC`'s `wrapper_prototype` still writes `()` for a family without parameters, unlike the
      `(void)` UDF prototypes. Probably unreachable; reuse the `void` rule or add a comment
      (ast-refactor F31 check, finding 4).
- [ ] `CGRS` does not check generated Rust function names for clashes (`foo_i32` from
      overloading next to a UDF called `foo_i32`) or for Rust keywords. Same problem as Q98
      solved for C names (ast-refactor S20, listed under Limitations in `codegen_ffi.rs`).
- [ ] `CGRS`: `test_reads`/`len_reads`/`axis_reads`/`measure_reads` repeat by hand which
      arguments `test`/`len`/`pos`/`num` read. If a new `Test` variant updates only one side, the
      host gets "cannot find value `shpN`". Merge them into one function that renders the
      condition and records what it reads (ast-refactor F32 check, finding 1).
- [ ] `CGRS`: a position that is a scalar in every UDF still gets `let shp0: &[usize] = &[];`
      and an always-true `shp0.len() == 0` test. Cosmetic (ast-refactor F32 check, finding 3).
- [ ] `CGC` declares the index vector of a statically empty index space (`iv < []`) as
      `size_t iv__data[0] = { };`. A zero-length array and an empty initialiser are a GNU/C23
      extension, not C99/C11; gcc and clang accept it. Use a one-element array or `NULL` data
      instead (ast-refactor F35 check, F36).
- [ ] `CGC` repeats its bound checks: an always-false `if (lb_0.len != lb_0.len)` when `lb` and
      `ub` are the same variable (`lb <= iv < lb`), both a "lower" and an "upper" `dim != 1`
      check on that variable, and a rank check re-run on every iteration when a nested
      comprehension or fold uses a bound already checked outside. Skip a rank/length check on a
      variable already checked in an enclosing scope, or when `lb == ub` (ast-refactor F36
      check, finding 3; F38 check, finding 1).
- [ ] `CGC`'s `lb`/`ub` length-mismatch abort names the IMP function (`self.f.name`), not which
      instance of an overloaded family failed. Use the mangled C name or the signature
      (ast-refactor F36 check, finding 4).
- [ ] The `CGC` test `empty_static_index_vector_gives_the_body_once` asserts on SSA names
      (`size_t _3 = _2;`), so it breaks when numbering changes; the run test already covers the
      behaviour (ast-refactor F36 check, finding 5). Likewise F38's `run_c` test calls the
      mangled name `IMP_count__usize_X0_X` and breaks if the mangling changes (F38 check,
      finding 2).

## Infrastructure

- [ ] `examples/matmul` builds but segfaults at run time in the generated C
      (`IMP_sel__usize_0__usize_n_i0_ishp`, reached via `reverse`/`transpose`). The same
      happens at HEAD before llvm-codegen S5; the C is identical to the CLI's.

- [ ] Snapshot tests (for example with `insta`) of `-b` output per phase, before the AST
      refactor.
- [ ] End-to-end examples with asserted results: IMP programs compiled and run with their
      results checked, beyond the unit tests and `examples/basics` (deferred from
      ast-refactor). `examples/basics` calls `sumlast` only on a rank-2 array: rank 3 and up
      waits for the `ATP` segment-binding item above (ignored test `sumlast_on_2x2x3`).
- [ ] A validator failure at a breakpoint prints twice on stderr: the default panic hook's
      "thread 'main' panicked at ..." and then "error: validator failed after ...". The driver's
      `catch_unwind` keeps the default hook. A temporary `panic::set_hook` would fix it, but the
      hook is process-global, so it must not race with tests running in parallel (ast-refactor
      S12 check, finding 6).
- [ ] Move phases' `match`es in a parent hook to the per-node hooks added by ast-per-node
      (Decision 12: out of scope there, because the refactor must not change behaviour):
      `cg/codegen_c.rs` `Reached::visit_expr` (matches `Expr::Call`) to `visit_call`;
      `opt/dead_code_removal.rs` `HasPrint::visit_stmt` to `visit_let` and `visit_debug_print`;
      `tc/type_infer.rs` `visit_stmt_mut` (only handles `Stmt::Let`) to `visit_let_mut`.
      `opt/constant_fold.rs` `visit_expr_mut` stays: it replaces the whole `Expr`.
- [ ] CLAUDE.md points to `tutorial/` for human-readable explanations, but that directory does
      not exist. Create it or drop the references (ast-per-node S12 check).
