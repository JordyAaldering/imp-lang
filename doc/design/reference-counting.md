# reference-counting

**Stage:** implement
<!-- One of: design, refine, implement, check, done. Update it when a stage finishes. -->

## Summary

IMP never frees memory today, and every replacement of an element (`let a[i] = s;`) copies the
whole array. Reference counting frees an array as soon as its last use is over, and lets an
operation overwrite its argument when nobody else holds it. It is a compiler-internal feature:
no new syntax, and no program changes its result. It is visible only in memory use, in running
time, and at the host boundary. The model is SaC's (`resources/sac-reference-counting-lecture.pdf`,
summarised under Design).

## Questions

<!-- One line per question, starting with "- ". Never delete a question; mark it answered.
  Q1 [open] <question> (asked in: design)
  Q2 [answered] <question> → <answer, in the user's words where possible>
-->

- Q1 [answered] What does the first version cover: only freeing, also in-place `@setVxAxS`, or also
  buffer reuse by comprehensions? → Counting is used "just to figure out whether we can reuse an
  array in `arr = @setVxAxS(iv, arr, x)`". No reuse by comprehensions or `@reshapeVxA`. It also frees
  arrays (Q5).
- Q2 [answered] Do functions consume every array argument (SaC), or does the compiler infer which
  parameters are only read and borrow those? → Inferred per parameter. Taking `&` in the
  generated Rust wrappers was first wanted too, and later dropped as a requirement (Q7).
- Q3 [answered] What does the host hold: a shared counted handle, a unique array, or a `Vec` that is
  copied at the boundary? → A shared counted handle.
- Q4 [answered] Are counts atomic? → No. With shared handles, `ImpArray` is then not `Send` or `Sync`.
- Q5 [answered] Does the first version also free an array when its count reaches 0? → Yes.
- Q6 [answered] Is the shared host handle part of the first version, or a follow-up? → First version.
- Q7 [answered] When does a host function take `&ImpArray<T>`, given that an inferred `&` makes the
  host signature depend on the function's body? → Never, for now: "If clone is O(1) anyway I don't
  actually care, then we should just reuse the reference counting mechanisms. It simplifies the
  usage." Kept as an idea, not a requirement.
- Q8 [answered] Is an array one block that `ImpArray::new` copies the `Vec` into, or a counted
  descriptor that points to the `Vec`'s own buffer? → A descriptor plus a data buffer. "This becomes
  relevant later when we add slices: multiple descriptors can point into the same data buffer."
- Q9 [answered] How do tests and users see that arrays are freed and updated in place? → Counters in
  debug builds.
- Q10 [answered] Is `imp::stats` unavailable in a release build of the host, or present with every
  counter 0? → Unavailable.
- Q11 [answered] A recursive function that only reads an array parameter borrows it, so every caller keeps
  its temporary alive until the recursion returns. Is O(depth) memory acceptable? → No. A
  parameter is also owned if a recursive call in tail position passes a different array for it.
- Q12 [answered] Are references counted by explicit `retain`/`release` statements in the flat form, under a
  new invariant `Counted`, or decided inside `codegen::llvm`? → Explicit statements, in a new pass
  `refcount` with a new invariant.
- Q13 [answered] Is an array in generated code a pointer to its descriptor, or a value that holds rank, shape
  and data pointer next to that pointer? And does the host boundary pass descriptor pointers? → A
  value with the fields and the descriptor pointer. The host boundary passes only the latter.
- Q14 [answered] Q11's rule for "a recursive call in tail position passes a different array": does it cover
  mutual recursion, and is a parameter that only swaps places with another one "different"? → Owned
  if the caller would otherwise have to release the array after the call, also in mutual recursion.
  Swapping two borrowed parameters does not count.
- Q15 [answered] Do the `.shape` clones of dry runs stay, now that a returned shape needs an owner? → No,
  they are removed first. A dry run then also computes the data of its one cell.

## Design

<!-- Stage: design. Written with the user. Language-level only: syntax, semantics, typing,
     examples (with expected results), edge cases, interaction with the host language and with
     existing features, alternatives considered and why they were rejected. No Rust. -->

### Background: the model from the lecture

Conceptually, a call copies its arguments into every use in the body, and every operation
consumes its operands. Reference counting delays those copies. A variable with `m` uses holds
`m` references, a use gives one up, and an array is freed when its count reaches 0. An update
overwrites its operand when the count is 1, and otherwise copies it first. Counting costs O(1)
per operation, which is negligible for large flat arrays but not for one element selection.

IMP has no cyclic data, because arrays hold only scalars, so counting frees everything.

### Invariants

- A program's result does not depend on reference counting. An update never changes an array
  that is still in use elsewhere.
- Surely-scalar values are passed by value and are never counted.
- A run-time abort ends the process, so nothing is freed on that path.

### What must hold for today's programs

- `fn dup(i32[n] a) -> (i32[n], i32[n]) { (a, a) }` is a double free in the host today (TODO.md).
  It must become valid.
- `let a[i] = s;` is a call to the user's `set`, and `arr[iv]` one to the user's `sel`. In-place
  updates must therefore work through a call, and counting must not make `sel` slow inside a
  comprehension.
- An array built by the host is a Rust `Vec`, whose buffer has no room for a count.

### Ownership of parameters (Q2)

A use **consumes** an array if it gives the reference away:

- the array operand of `@setVxAxS`;
- an argument for an owned parameter;
- the result of a block: a function body, a branch of a conditional, or a comprehension or closure
  body, also as a component of a tuple;
- the `init` of a `while` or the neutral of a `fold`.

Every other use only reads. A parameter is **owned** if the function body consumes it, also under
another name, in one branch, or as part of a tuple. Uses inside comprehension bodies and closures
do not make it owned (see Captures). It is also owned if a recursive call in tail position, also a
mutually recursive one, passes an array for it that the caller would otherwise have to release after
the call (see Recursion). Otherwise it is **borrowed**. The compiler infers this for
every UDF, with a fixpoint for recursion that starts from borrowed. It is not written in the source
and does not affect typing, overloading or dispatch.

- Consuming an array that is still needed, or that is borrowed, takes an extra reference first.
  The result of a block is therefore always owned: in the comprehension
  `[if j == idx { row } else { arr[j] } : [j] < [n]]`, the first branch takes a reference to `row`,
  which is released again once the cell is copied.
- An array is needed as long as any name or tuple component that refers to it is still used.
  `let b = a;`, `(a, 0)` and `t.0` make a new name for the same array. They do not copy it.
- What the closures of a `while` or `fold` capture, and the array that a `fold` reduces, are needed
  until the construct ends. So `while(a, cond, |s| set(0, s, a[1]))` starts with an extra
  reference to `a`, and its first update copies.
- An array passed to a borrowed parameter is needed until the call returns. The caller keeps its
  reference, and releases it after the call if that was the last use. So if one call passes `x` to
  both an owned and a borrowed parameter, or to two owned ones, the callee sees a count above 1.
- A borrowed argument needs no counting, unless the call is its last use.
- A dispatch wrapper's parameter is owned if it is owned in any UDF of the family. If the chosen
  UDF borrows it, the wrapper releases it after the call. The host interface owns every array
  argument and does the same.

```imp
fn f(i32[n] a, i32[n] b) -> i32 {  // a: owned, b: borrowed
    let c = set(0, a, 9);
    c[0] + b[0]
}
fn g(i32[n] x) -> i32 { f(x, x) }  // the update copies: b still needs x

fn h(i32[n] a) -> i32 {
    let b = a;
    let c = set(0, b, 9);          // copies: a is the same array, and is used below
    c[0] + a[0]
}
```

`g([1, 2])` and `h([1, 2])` are both `10`.

### Updating in place (Q1)

`@setVxAxS(iv, arr, x)` overwrites `arr`'s data when this is the last use of `arr` and its count
is 1. Otherwise it copies, as it does today. The names do not matter: `let b = @setVxAxS(iv, a, x);`
is also in place if `a` is not used afterwards.

```imp
fn set(usize i, i32[n] arr, i32 s) -> i32[n] { @setVxAxS([i], arr, s) }  // arr: owned
fn sel(usize i, i32[n] arr) -> i32 { @selVxA([i], arr) }                 // arr: borrowed

fn incr(i32[n] a) -> i32[n] {      // a: owned
    let a[0] = a[0] + 1;           // in place if the caller gave up its only reference
    a
}

fn both(i32[n] a) -> (i32[n], i32[n]) {
    let b = set(0, a, 9);          // copies: a is used below
    (a, b)
}
```

`incr([1, 2])` is `[2, 2]`, and `both([1, 2])` is `([1, 2], [9, 2])`, in both cases as today.

- **while**: the state is owned, and each iteration hands it to `update`. A loop that sets one
  element per iteration therefore copies at most once, on the first iteration, provided that the
  state does not also keep the old array and `cond` only reads the state.
- **fold**: the neutral is owned and becomes the first accumulator. `f` consumes the accumulator
  according to the ownership of its parameter, as in any call, so it may update it in place. An
  accumulator or cell that `f` only reads is released after that step. With an empty frame the
  neutral itself is the result. A bare function name behaves like the closure that calls it.
- **Captures**: a comprehension body or closure may run many times, so it borrows what it
  captures, and consuming a capture takes an extra reference in every run. `[set(0, a, x)[0] : [x] < [n]]` copies `a` for every `x`.
- **Row replacement**: the overload `let m[1] = row;` is a comprehension, so it still copies.
- **Out of bounds**: unchanged. The check comes before the write.
- **debug_print** is a use. Printing `a` after an update of `a` makes that update copy. The result
  is the same.

### Recursion (Q11)

```imp
fn go(usize i, i32[n] a) -> i32 {             // a: owned
    if i == 0 { a[0] } else { go(i - 1, a + 1) }
}
fn find(usize i, i32[n] a, i32 x) -> usize {  // a: borrowed
    if a[i] == x { i } else { find(i + 1, a, x) }
}
```

`go` only reads `a`. If it borrowed `a`, every caller would have to keep its `a + 1` until the
recursion returns, and `i` steps would hold `i` arrays. Because `a` is owned, each step releases its
array before the tail call, so the number of live arrays does not depend on `i`. `find` passes its
borrowed `a` along, so there is nothing to release after the call: it borrows `a` and does no
counting. The same holds when two borrowed parameters swap places. `go(3, [1, 2])` is `4`.

A recursive call that is not in tail position does not make a parameter owned. IMP makes no promise
about stack space: recursion still uses it, as doc/tutorial.md says.

### Freeing (Q5)

An array is freed when its count reaches 0, directly after its last use and not at the end of the
function. This holds per path: in `if c { set(0, a, 1) } else { [1] }`, the second branch releases
`a`. An owned parameter is released by the callee, a borrowed one by the caller. A `while`
releases the old state after each iteration, and a comprehension releases each cell after copying
it into the result. An unused array is released immediately.

The buffer of a comprehension's index vector `iv` is overwritten in every iteration. The loop holds
a reference to `iv` for as long as it runs. `iv` is thus always still needed, so a consuming use
takes an extra reference, no callee can free it, and an update copies it. No other reference to
`iv` outlives the iteration, because the cell is copied into the result.

An array of static type `T[_:_]` that turns out to have rank 0 is counted like any other. So is an
empty array.

### Memory layout (Q8)

An array is a **descriptor**, which holds the count, the rank, the shape and a pointer to a separate
**data buffer**. In this version every data buffer belongs to exactly one descriptor, so a count of
1 means that the data is not shared.

- `ImpArray::new(shp, vec)` takes over the `Vec`'s buffer without a copy.
- A buffer must be released by the allocator that made it: IMP's own buffers with libc `free`, a
  `Vec`'s buffer by Rust, with its original capacity and element type. The descriptor holds what
  that needs, also when IMP drops the last reference. Today every buffer is released with `free`,
  which is undefined behaviour for a `Vec`.
- The descriptor itself is always allocated and freed by IMP's runtime, for host arrays too.
- An empty host array has no data buffer: its data pointer is null, and `new` drops an empty `Vec`.
  An empty array made by IMP has a buffer of one byte, as today, which is freed like any other.
- **Requirement:** reading elements of a borrowed array in a loop must not load the descriptor for
  every element. The rank, shape and data pointer cannot change while the array is borrowed. The
  `matmul` and `stencil` examples must not become slower. A small vector such as `[idx]` in `set`
  now costs two allocations unless it is optimised away. Refine decides how.
- **Slices (later).** With several descriptors on one buffer, a count of 1 no longer proves that the
  data is unshared. `resources/TFP27_slices.pdf` (section 3.1) keeps one count per descriptor and
  chains them: a slice's descriptor has a parent, the descriptor it was taken from, and holds a
  reference to it. An update is in place only if every count in the chain is 1. Releasing the last
  reference to a slice also releases its reference to the parent. This fits the layout above
  without moving the count, so the parent field is added together with slices, not now.

### Counters (Q9)

In a debug build of the host (see doc/tutorial.md section 12), each thread counts:

| `imp::stats::get()` | Counts |
|---|---|
| `allocated` | arrays created, by the host or by IMP, including temporaries, boxed scalars and copies |
| `freed` | arrays whose count reached 0 |
| `updates_in_place` | `@setVxAxS` that overwrote its array |
| `updates_copied` | `@setVxAxS` that copied it first |
| `live()` | arrays that exist now on this thread |

`imp::stats::reset()` sets the first four to 0. It does not change `live()`. Per-thread counters are exact because an `ImpArray`
cannot leave its thread, and they keep parallel Rust tests apart. `allocated` and `freed` depend on
optimisations and dry runs, so tests should rely on `live()` instead, and on the update counters only
where no dry run happens. In a release build
`imp::stats` does not exist, so using it is a Rust compile error, and a check can never pass because
nothing was counted (Q10). Tests that use it need `#[cfg(debug_assertions)]`.
IMP's code must count under exactly the condition under which `imp::stats` exists. Today
`build_module` looks at Cargo's `PROFILE` instead, which can differ from `debug_assertions`.

Expected for the examples above, in a debug build, counting updates only:

| Host code | In place | Copied |
|---|---|---|
| `incr(a)` | 1 | 0 |
| `incr(a.clone())` | 0 | 1 |
| `both(a)` | 0 | 1 |
| `g(a)`, `h(a)`, and `f(a.clone(), a)` | 0 | 1 |
| a `while` that sets each of `n > 0` elements once, called with `a` | n | 0 |
| the same, called with `a.clone()` | n - 1 | 1 |

After the host drops every handle, `live()` is 0 in each case, and also after `dup(a)`.

### Host boundary (Q3, Q4, Q6, Q7)

`ImpArray<T>` is a counted handle to an IMP array:

- `clone()` takes a reference and dropping gives it up. Both are O(1).
- Host functions take every array by value, as today. Passing `a` gives the reference up, so IMP
  may update the array in place. Passing `a.clone()` keeps it, so an update copies.
- Results are handles. They are no longer copied.
- `data()` and `shape()` return read-only slices, as today. A handle never gives mutable access,
  so an update can never be seen through another handle.
- A call that returns `Err(NoMatchingUdf)` releases its arguments.
- `dup(a)` returns two handles to one array with count 2, which is no longer a double free.
- `ImpArray` is not `Send` or `Sync`, because counts are not atomic. To move an array to another
  thread, the host copies its data into a `Vec`.

```rust
let a = ImpArray::vec(vec![1, 2]);
let b = incr(a.clone())?;   // copies: a is still held
let c = incr(a)?;           // in place
```

### Docs that become outdated

- doc/tutorial.md section 4: "Each `set` currently copies the whole array".
- doc/tutorial.md section 12: `clone()`, uncopied results, not `Send`, and `imp::stats`.
- TODO.md: the double free of `dup`.
- The potts and pathfinding examples say that nothing is freed yet.

### Alternatives considered

- **Every parameter owned (SaC).** One rule and no analysis, but each `arr[iv]` is a call to a
  user's `sel`, so every element read would count twice, with a branch that blocks vectorisation.
- **One block for count, shape and data.** One allocation per array instead of two, but building
  an array from a `Vec` copies it, and slices could not share the data.
- **Unique host handles.** Would keep `ImpArray` sendable, but `clone()` and shared results copy.
- **Atomic counts.** Every count operation is slower, also in sequential programs. Parallel
  comprehensions can later avoid counting captured arrays instead (the lecture's bi-modal scheme).
- **`&ImpArray` for borrowed parameters in the host.** Saves one O(1) `clone()`. If it follows
  from the inferred ownership, editing a function's body can change its Rust signature.
- **Reuse by comprehensions and `@reshapeVxA`.** Later work. Comprehensions need an analysis that
  no element is read after it was overwritten.


## Plan

### Decisions

1. **Counting is explicit in the flat form (Q12).** A new pass `refcount` runs after
   `optimise::dead_code_removal` and turns `Program<Typed>` into `Program<Counted>`. It adds
   `retain p;` and `release p;` statements and stores per parameter whether it is owned. Codegen
   takes only `Program<Counted>`, and the optimisations only `Program<Typed>`, so neither can run on
   the wrong side of counting. Ownership inference and insertion are one pass, because the inferred
   table is needed only there (`refcount.rs`, `refcount/ownership.rs`, `refcount/insert.rs`).
2. **Two new `Inv` slots.** `Inv::Ownership` (`()`, for `Counted` a `Vec<Ownership>` with one entry
   per parameter) is the type of `Fundef::ownership`. `Inv::RefCount` (`Never`, for `Counted` the
   node `RefCount`) is the payload of a new variant `Stmt::RefCount`. `enum Ownership { Owned,
   Borrowed }`; a surely-scalar parameter is always `Borrowed`. `Rebuild` gets the required methods
   `rebuild_ownership` and `rebuild_ref_count`.
3. **References belong to places.** `Place { var: VarId, elem: Option<usize> }` is an array variable,
   or one array component of a tuple variable. Scalars and scalar components have no place.
   `x = t.0` does no counting: `x` is another name for the place `t.0`, and its uses are uses of
   `t.0`. So `|s| (set(0, s.0, 1), s.1)` updates in place, and a projection inside a
   comprehension costs nothing. A tuple, a conditional, a call or a loop makes new places.
4. **Consuming uses are marked in the walks.** `Visit` gets the hook `visit_consume(VarId)`, whose
   default calls `visit_use`, so existing traversals do not change. `Tuple` (every element),
   `Block` (`ret`), `While` (`init`), `Fold` (`neutral`) and `Prf::SetVxAxS` (the array) call it.
   `Call` depends on its callee, so `refcount` and the validator override `visit_call`. An array
   passed for a surely-scalar parameter is only read.
5. **Hidden reads.** `codegen::llvm` reads pattern variables that only the *types* of a
   comprehension's cells name (`closed_cell_shape`). A `Tensor` therefore also reads every
   variable named in the type of each partition's `body.ret`. Without this, an update could
   overwrite a shape vector that is still needed.
6. **Tail calls (Q14).** A parameter is also owned if a tail call within a cycle of the call graph
   (also a mutual one, and through a dispatch wrapper) passes it an array that the caller would have
   to release after the call: anything but a borrowed parameter of the caller. A surely-scalar
   argument counts too, because its box is such an array: `go(i - 1, sum(a))` makes `a` owned if `go`
   takes an array there. A call is in tail position if it defines the `ret` of the body, or of a branch of a `Cond` in tail position.
7. **Array value (Q13).** `%ImpArray = { len, dim, ptr shp, ptr data, ptr desc }`, by value. The first
   four fields never change while the array lives, so only counting touches `desc`. The descriptor is
   one `malloc` block, `{ count, len, dim, data, vec_bytes, vec_align, shp[dim] }`: the shape lies
   inside it, so an array costs two allocations, as today. `data` is stored after the loops that
   fill it, so that LLVM still knows that the new buffer aliases nothing.
   Measured on a C model with clang 23 `-O2`: the `[idx]` of `sel` and `set` leaves no allocation, and a
   `sel` loop is vectorised. This covers only vectors of static length in a `sel` that is inlined.
   In today's optimised IR of `matmul`, the rank-polymorphic `sel` (`cat(idx, iv)`) still allocates
   and is not inlined, so the steps check the real IR (see Test plan). No special stack allocation of
   small vectors is planned.
8. **Freeing a buffer.** `vec_bytes == 0`: libc `free`. Otherwise `imp_rt_free_vec(data, bytes, align)`
   calls `std::alloc::dealloc` with the `Vec`'s layout. A non-generic function suffices, since
   the descriptor holds the layout. Its declaration in the IR is `nounwind` and
   `memory(argmem: readwrite, inaccessiblemem: readwrite)`, so that LLVM does not assume that it
   writes shapes or other arrays. `imp.alloc` still allocates one byte for 0 bytes: returning null
   stops LLVM from removing unused allocations of run-time length (measured on a C sketch).
9. **Host boundary.** `ImpArray<T>` is `#[repr(transparent)]` around `NonNull<Desc>`, which also makes
   it neither `Send` nor `Sync`. Thunks take and return descriptor pointers, so the generated
   `extern "C"` block and the tuple structs use `ImpArray<T>` directly; `into_raw`, `from_raw` and
   the out-pointer of array results disappear (a tuple result keeps its out-pointer).
   `ImpArrayRaw` remains only as the view inside `ImpRtVal`. The generated `IMP_RT` also names
   `imp_rt_free_vec`, so that the linker keeps it.
10. **Dry runs (Q15).** The `.shape` clones are removed before the feature steps.
11. **One condition for debug builds.** `build_module` uses `CARGO_CFG_DEBUG_ASSERTIONS` instead of
    `PROFILE`, for `debug_print`, the checks and the new `Ctx::stats`. Tested with cargo 1.100.1 on
    dev, release, release with `debug-assertions = true` and dev with `false`: it always equals the
    host's `cfg(debug_assertions)`. If a profile override gives the `imp` crate another setting, the
    generated Rust does not compile, because it names `imp_rt_count`. Cargo sets the variable to
    an empty string, so test whether it is set, not its value. A cargo that does not set it would
    silently turn the checks off, so `imp_lang` gets `rust-version = "1.100"`, the version tested.
12. **Counters.** With `ctx.stats`, IMP calls `imp_rt_count(code)`, with an enum shared like
    `FailKind`. `imp::stats` and `imp_rt_count` exist only under `cfg(debug_assertions)`. A
    comprehension's stack `iv` and the stack views below are not arrays that were created, so they do
    not count. The heap `iv` of a static `iv < []` does, because it can be the result.
    `live()` does not see buffers that belong to no array, so `imp::stats` also has a
    `#[doc(hidden)]` `live_buffers()`, for our own tests: plus 1 for every non-null `imp.alloc`,
    minus 1 when such a buffer is freed, by IMP or by the host.
13. **Who releases what in codegen.** Statements handle all variables. Codegen itself releases only
    what has no variable: a scalar boxed for a borrowed array parameter (after the call), an
    array unboxed to a scalar at a consuming use, a call's result that is unboxed to a scalar (in the
    caller, a wrapper or a thunk), a comprehension's or dry run's cell after its use, the operand of
    `@setVxAxS` after a copy, a borrowed argument in a thunk, and a wrapper's owned argument that the
    chosen UDF borrows or takes as a scalar. The unboxed call result is the path of every `arr[iv]`:
    `sel` returns `i32[i:ishp]`, and the caller's variable is an `i32`.
    Codegen also frees the buffers that belong to no array: the frame shape when the cells are not
    all scalars, the shape from `closed_cell_shape`, and the run-time length `iv` of a loop or a dry
    run.
14. **Reads of a boxed scalar** by array primitives, bounds and folds use a view: a stack slot and a null
    `desc`. The array operand of `@setVxAxS` is consumed, not read, so there a scalar is boxed with a
    real descriptor. A call argument may escape with an extra reference (through a closure that returns
    a capture), so it always gets a real descriptor.
15. **The index vector** has a descriptor in an entry-block `alloca` with count 1, held by the loop, so
    no callee can bring it to 0. Its data stays on the stack for a static length. For a run-time
    length it is a buffer that is freed after the loop. With a static `iv < []` the body's value is the
    result itself, so a `usize` array case keeps a heap `iv`, which is released after the body.

### Insertion rules

A forward pass over the fundef, including nested bodies, first maps every variable to its place,
because a backward walk meets the uses of `x` before `x = t.0`. `insert` then walks each block
backwards with the set of places that are live after the current statement. It overrides
`rebuild_block`, whose default walks forwards, and `rebuild_fundef`, to know which fundef's
ownership `rebuild_ownership` must return. Each place in scope is owned by this block or borrowed. Borrowed are: borrowed parameters,
`iv`, the parameter of a `while`'s `cond`, everything a comprehension body or closure captures, and
in a branch every place that is still live after the `Cond`. Per statement and place, with `c`
consuming uses and `r` reads (every use inside a nested comprehension body or closure is a read).
The first two rules apply only to places that the statement uses, so `c + r > 0`:

- Borrowed, live afterwards, or `r > 0`: `c` times `retain` before the statement. Otherwise `c - 1` times
  (`c > 0` here).
- Owned, not live afterwards, and `r > 0`: `release` after the statement.
- A place that the statement defines and nobody uses: `release` after the statement.
- `Cond`: a place that is owned, used in a branch and not live afterwards moves into both branches.
  A branch that does not use it starts with `release`.
- The block's `ret`: borrowed places get a `retain` at the end, owned ones move out. An owned
  parameter (of the fundef or a closure) that is never used is released at the start.

### Draft header: `refcount.rs`

```rust
//! # Reference counting (`refcount`)
//!
//! Makes reference counting explicit: decides which parameters each UDF owns, and inserts
//! `retain` and `release` statements, so that every reference to an array is given up exactly
//! once on every path. See doc/design/reference-counting.md for the model.
//!
//! **Runs:** after `optimise::dead_code_removal`, before `codegen::llvm`. **Input:**
//! `Program<Typed>`.
//! **Establishes:** `Program<Counted>`: `Fundef::ownership` says per parameter whether the
//! callee gets the caller's reference (owned) or only reads the array (borrowed), and the counts
//! are balanced, which the validator checks. No optimisation may run afterwards.
//!
//! ## Examples
//!
//! ```imp
//! // before
//! fn both(i32[n] a) -> (i32[n], i32[n]) { b = set(0, a, 9); t = (a, b); return t; }
//! // after: `set` owns its array, and `a` is used again
//! fn both(own i32[n] a) -> (i32[n], i32[n]) {
//!     retain a;  b = set(0, a, 9);  t = (a, b);  return t;
//! }
//! ```
//!
//! ## Edge cases
//!
//! - References belong to places: an array variable or an array component of a tuple. A projection
//!   is another name for the component, and is not counted.
//! - A comprehension body or closure borrows what it captures; consuming a capture retains it in
//!   every run.
//! - A comprehension reads the pattern variables that its cells' types name, since `codegen::llvm`
//!   computes the cell shape from them.
//! - A tail call in a recursive cycle makes a parameter owned if the caller would otherwise release
//!   the argument after the call, so that the number of live arrays does not grow with the depth.
//!
//! ## Implementation
//!
//! `ownership.rs`: a fixpoint over all UDFs, from all borrowed. `insert.rs`: a forward pass that
//! maps variables to places, then a `Rebuild<Typed, Counted>` that walks every block backwards
//! with the live places.
//!
//! ## Limitations
//!
//! - `@reshapeVxA`, comprehensions and row replacement always build a new array.
```

Changes to existing headers: `codegen::llvm` (input `Program<Counted>`, the array value, the host
ABI, who releases what, no `.shape` clones; the limitation "Memory is never
freed" goes), `codegen/llvm/{clone,tensor,fold,while_,fundef}.rs`, `codegen::ffi` (`ImpArray` in the
extern block), `optimise::dead_code_removal` (runs before `refcount`), `build.rs`, `imp/src/rt.rs`,
`ast/{inv,visit,rebuild,validate}.rs`, and doc/architecture.md (third invariant, new statement).

### Test plan

- **Golden cases** in `imp_lang/tests/refcount/`, `-b refcount` output: every example of the Design (`f`/`g`,
  `h`, `incr`, `both`, `dup`, `go`, `find`), the row `set`, a capture consumed in a body, `init`
  also captured, a `fold` over its own neutral, `t.0` updated while `t.1` lives, one-branch
  consumption, an unused parameter, a shape vector that only a cell type names, mutual tail recursion,
  two swapped borrowed parameters, a tail call that passes a scalar for an array parameter, and an
  array that is dead for several statements before the end (released once).
- **Validator:** hand-made unbalanced programs panic (missing release, double release, use after
  consumption, branches that disagree).
- **JIT tests** check results as today. From S14 on, dropping a `Jit` asserts that `live()` and
  `live_buffers()` are what they were when it was made, so every existing test is also a leak test.
  The assertion exists only under `cfg(debug_assertions)`, and is skipped when
  `std::thread::panicking()`, since a panic in a drop would then abort the whole test process.
  New cases: `arr[iv]` through `sel`, nested comprehensions with array cells (closed and not), a dry
  run with a run-time length `iv`, `iv` as the result of `iv < []`, and `@setVxAxS([], a, x)` on a scalar.
- **Counters:** the Design's table, row by row, as a `rstest` table.
- **Host:** unit tests in `imp` for `Vec`s with spare capacity, empty `Vec`s, `clone` and drop.
- **System tests:** `cargo test --workspace`, in debug and release, in every step marked (W).
- **Speed:** `#[ignore]`d timing tests of `matmul` and `stencil`, in release, compared with
  S1's numbers after S7b, S14 and S16. At most 10% slower is acceptable; anything worse goes to the
  user. S1 to S13 leak, so their times include page faults, and freeing alone can make S14 faster.
  S16 is therefore also compared with S14.
- **Remaining allocations:** at the same steps, count the `malloc` and `calloc` calls per function in
  the `opt -O2` IR of both examples. This shows a lost optimisation that the timings may hide. A
  function with more calls than in S1 must be explained in the implementation log.
- **Memory:** nothing is freed before S13, and temporaries leak until S14, so benchmarks stay small and run with `--test-threads=1`.
  One `matmul` call takes about 0.1 GB at n = 50, but an estimated 20 GB or more at n = 300.

### Steps

- [ ] S1: Baseline timings and the debug condition. An `#[ignore]`d test each for `transpose_matmul`,
  `naive_matmul` (both 50×50) and `stencil` (a size at which all runs together stay below 1 GB)
  prints the best of 5 runs; `scripts/allocs.sh` counts the remaining allocations; `build_module` uses
  `CARGO_CFG_DEBUG_ASSERTIONS`, and `imp_lang` gets its `rust-version`. Files:
  examples/matmul/src/test_matmul.rs, examples/stencil/src/test_stencil.rs, imp_lang/src/build.rs,
  imp_lang/Cargo.toml, scripts/{allocs.sh,README.md}. Done when: the timings and the allocation
  counts are in the implementation log.
- [ ] S2: Remove the `.shape` clones (`CloneKind`, `shape_var`, `shape_position`, `store_shape`,
  `shape_of`, `Cx::shape_t`, the `shape` arguments). Files: imp_lang/src/codegen/llvm/{clone,fundef,dispatch,tensor}.rs,
  llvm.rs, imp_lang/tests/codegen/llvm/ (golden output). Done when: no `.shape` function is emitted and the dry-run tests pass.
- [ ] S3: JIT tests call thunks through one macro in `test_jit.rs`,
  `call!(j, "IMP_f__i32_n"(arr a, 3i32) -> arr i32)`, so that the ABI is written down once. Convert
  fundef.rs and clone.rs. Files: imp_lang/src/codegen/llvm/{test_jit,fundef,clone}.rs. Done when:
  `ImpArrayRaw` is gone from their tests, except where a test needs a malformed array.
- [ ] S4: The same for the other test modules. Files: imp_lang/src/codegen/llvm/{dispatch,tensor,fold,while_}.rs.
  Done when: as S3.
- [ ] S5: The descriptor in the runtime: `imp::desc` with `#[repr(C)] Desc`, `new`, `retain`, `release`,
  and `imp_rt_free_vec`. Not used yet. Files: imp/src/{desc,lib,rt}.rs. Done when: unit tests cover a
  `Vec` with spare capacity, an empty one, and a `malloc`ed buffer.
- [ ] S6 (W): `ImpArray` becomes the counted handle, and the thunk ABI passes descriptors. Bodies do not
  change: the thunk loads today's four fields, and builds a descriptor around a result. So the result
  of `id(a)` gets a second descriptor for `a`'s buffer, and `clone()` must still copy the data in
  this step: if it shared, the host would free the buffer twice after `id(a.clone())`. Files:
  imp/src/{array,rt}.rs, imp_lang/src/codegen/ffi.rs, imp_lang/src/codegen/llvm/{fundef,rt,test_jit}.rs,
  imp_lang/tests/codegen/ (golden output). Done when: all tests pass, also a new one for
  `id(a.clone())`. IMP still frees nothing, and `dup` is still a double free.
- [ ] S7a (W): Bodies use `%ImpArray` with `desc`. `imp.desc(dim)` allocates a descriptor, and the
  shape buffers of results move into it. The heap `iv` of a static `iv < []` gets a real descriptor,
  since it can be the result; any other `iv` has a null `desc` for now, which nothing reads. `clone()`
  now shares. Files: imp/src/array.rs, imp_lang/src/codegen/llvm/{rt,fundef,tensor,fold,clone,dispatch}.rs,
  imp_lang/tests/codegen/llvm/. Done when: all tests pass, a thunk returns the body's descriptor
  unchanged, and `clone()` shares the data pointer.
- [ ] S7b (W): Every other `iv` gets its stack descriptor, and a lazily allocated comprehension result
  tests `desc` instead of `data`. Files:
  imp_lang/src/codegen/llvm/{rt,tensor,clone}.rs, imp_lang/tests/codegen/llvm/. Done when: all tests
  pass, and the timings and allocation counts are compared with S1's in the implementation log.
- [ ] S8: `imp::stats`, `imp_rt_count`, `Ctx::stats` (CLI `--stats`), and counting of `allocated`,
  `freed`, `live()` and `live_buffers()` by both sides. Files: imp/src/{stats,lib,desc,rt}.rs, imp_lang/src/{driver,main,build}.rs,
  imp_lang/src/codegen/{ffi,llvm/rt,llvm/test_jit}.rs. Done when: a JIT test sees the expected
  `allocated`, and `reset()` leaves `live()` alone.
- [ ] S9: The invariant `Counted`, with `Inv::Ownership` and the pass `refcount` as a plain rebuild that
  marks every parameter borrowed; codegen moves to `Counted`. Files: imp_lang/src/ast/{inv,rebuild,show,validate}.rs,
  ast/node/fundef.rs, refcount.rs, phase.rs, lib.rs, test_util.rs, codegen/ (type names only). Done when:
  `-b refcount` prints the program and all tests pass.
- [ ] S10: The node `RefCount` with `Place`, `Inv::RefCount`, `Stmt::RefCount`, and the hooks
  `visit_ref_count` (in all three traversals) and `visit_consume`; `imp.release` and the emission of both
  statements. Files: imp_lang/src/ast/node/{ref_count,stmt,tuple,block,while_,fold,prf}.rs,
  ast/node.rs, ast/{inv,visit,visit_mut,rebuild,show,clone}.rs, codegen/llvm/{rt,fundef,test_jit}.rs,
  codegen/ffi.rs, tests/codegen/ffi/. `imp.release` calls `imp_rt_free_vec`, which therefore gets the
  attributes of decision 8 and joins `IMP_RT` and the JIT's symbol map. Done when: the traversal tests cover the new hooks and `retain t.0;` prints.
- [ ] S11: Ownership inference, shown as `own` in signatures. Files: imp_lang/src/refcount/ownership.rs,
  refcount.rs, ast/node/program.rs (`callee_ownership`: a wrapper owns what any UDF of its family owns),
  tests/refcount/. Done when: the golden signatures match, including mutual recursion and the swap.
- [ ] S12: The balance check for `Program<Counted>`: it runs each block forwards, with the
  number of references per place, which must cover every use, agree between branches, and be 0 at the end.
  The validator does not call it yet, because nothing inserts counting before S13.
  Files: imp_lang/src/ast/{balance,validate}.rs. Done when: hand-made balanced programs pass and the
  unbalanced ones panic.
- [ ] S13 (W): Insertion of `retain` and `release`, and the validator runs S12's check after `refcount`.
  Files: imp_lang/src/refcount/insert.rs, refcount.rs, ast/validate.rs, tests/refcount/. Done when: the
  golden cases match, stdlib and examples pass the balance check, and `dup` returns two valid handles.
  Codegen does not release temporaries yet, so this can leak but not free too early.
- [ ] S14 (W): Codegen releases its temporaries (decisions 13-15), and `Jit` asserts `live()` and
  `live_buffers()` on drop.
  If the diff grows too large, split it: first calls, thunks, wrappers and conversions, then
  comprehensions and folds. Files: imp_lang/src/codegen/llvm/{fundef,dispatch,tensor,fold,clone,test_jit}.rs.
  Done when: every JIT test ends with the `live()` and `live_buffers()` it started with, and the timings
  and allocation counts are compared with S1's in the implementation log.
- [ ] S15 (W): `@setVxAxS` updates in place at count 1, and counts `updates_in_place` and
  `updates_copied`. Files: imp_lang/src/codegen/llvm/fundef.rs, imp/src/stats.rs. Done when: the
  Design's counter table passes.
- [ ] S16 (W): Speed and docs. Files: doc/{tutorial,architecture,glossary}.md, TODO.md, the potts and
  pathfinding comments, the headers listed above. Done when: the timings are at most 10%
  worse than S1's and S14's, the allocation counts are compared with S1's, and the Design's list of outdated docs is done.

## Reviews

<!-- Written by the reviewer subagent at the end of design and refine, verbatim, each under
     "### Design review <date>" or "### Plan review <date>". Below each, note how the
     findings were resolved. -->

### Design review 2026-12-26

Verdict: revise
Reviewed: /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, Design section.
The model and the host semantics are sound. The ownership rules have holes that would let an implementer who follows them literally produce wrong results.

Findings (most important first):
1. [kind: gap] Ownership: the same array passed to an owned and a borrowed parameter in one call. With `fn f(i32[n] a, i32[n] b) -> i32 { let c = set(0, a, 9); c[0] + b[0] }`, `a` is owned and `b` borrowed. For `f(x, x)` as the last use of `x`, "if the caller still needs the array" can be read as "after the call". The count is then 1, the update is in place, and `b[0]` reads 9. State that a borrowed argument is needed until the call returns, so the caller takes an extra reference and releases it afterwards. Add this example with its counters.
2. [kind: gap] Ownership of block results. `if c { a } else { a + 1 }` is a borrowed array in one branch and a fresh one in the other, so the user of the result cannot know whether to release it. The stdlib row `set` does this in a comprehension: `[if j == idx { row } else { arr[j] } : ...]`. "A comprehension releases each cell after copying it" would then free `row`. Suggested rule: a block result is always owned, and yielding a borrowed or captured array takes a reference.
3. [kind: ambiguity] The definition of "owned" does not cover all constructs:
   - Is a parameter owned when it is a `while` `init` or a `fold` neutral? The While bullet implies yes for `while`; the definition and the glossary list neither.
   - Is it owned when its only consuming use is inside a comprehension or closure, as in `[set(0, a, x)[0] : ...]`? The definition says yes, Captures says it is borrowed there. "Borrowed" is better, since that use copies anyway.
   - Is a cell body that yields the parameter a "return"?
4. [kind: gap] `fold` is missing. State who owns the neutral and the accumulator, when old accumulators and cells are released, and whether `fold(zeros, |acc, x| set(i, acc, x), xs)` may update in place. Cover the empty frame (result is the neutral) and bare function names. Without this, folds with array accumulators leak or copy every step.
5. [kind: gap] Index vector `iv`: only "passing to an owned parameter, or returning it" copies. A direct `@setVxAxS([0], iv, 7)`, `iv` as `while` `init`, and `iv` in a tuple are not covered; updating it in place would corrupt the iteration. Say that any consuming use of `iv` copies it.
6. [kind: gap] Memory layout: recording only which allocator made a buffer is not enough. Rust must free a `Vec` with its original capacity and element layout, and a `Vec` may have spare capacity. Otherwise the undefined behaviour stays, or `new` has to shrink the buffer, which can copy. Require the descriptor to keep what Rust needs. Also say who allocates and frees the descriptor, and what an empty `Vec` (no allocation) becomes.
7. [kind: risk] Cost of the descriptor: today an array is an `%ImpArrayRaw` passed by value, so shape and data pointer sit in registers. Behind a descriptor, `arr[iv]` may reload them in every iteration and block vectorisation, the cost that borrowing is meant to avoid. Require that element reads of a borrowed array do no descriptor load per element, and name a benchmark (matmul or stencil). Two allocations per array also affect small index vectors such as `[idx]` in `set`.
8. [kind: ambiguity] Dispatch wrappers: the scalar and row `set` can share a family, and the row `set` only borrows `arr`. The wrapper's parameter is then owned while the chosen UDF borrows it. Say that the wrapper releases it after the call. Also say that the host interface, which dispatches itself, releases borrowed arguments after the call.
9. [kind: gap] Counters: `imp::stats` has no listed functions apart from `live()`, and no stated behaviour in a release build (absent, or 0). Refer to the tutorial's meaning of debug build (the host's). Say whether boxed scalars, `iv` copies and dry runs count; whether a dry run happens is unspecified, so exact allocation counts are too.
10. [kind: nit] While: "copies at most once" also requires that `cond` does not consume the state, for example by calling `set` on it. Add that condition.
11. [kind: nit] doc/tutorial.md section 4 ("Each `set` currently copies the whole array") and section 12 (`clone()`, results, not `Send`) become outdated. List them as docs to update.

Questions for the user:
- May a `fold` update its accumulator in place in the first version, or does it always copy?
- Must `ImpArray::new` never copy, even for a `Vec` with spare capacity, at the cost of a larger descriptor?
- Should `imp::stats` exist in release builds and return 0, or be unavailable?

**Resolution** (by the main session, design approved by the user on 2026-12-26):

- 1, 2, 3, 5, 8: accepted. Ownership is now defined through consuming uses, with the example `f`.
- 4: accepted. In-place accumulators follow from the general rule, so they need no special case. The
  reviewer's example does not type-check as an element update: `x` is a cell with the neutral's
  shape, not a scalar.
- 6: accepted. `new` never copies, as decided in Q8, so the descriptor must hold the capacity.
- 7: accepted as a requirement on refine, with `matmul` and `stencil` as benchmarks.
- 9: accepted. `imp::stats` does not exist in release builds (Q10).
- 10, 11: accepted.


### Design review 2026-12-26 (second round)

Verdict: revise (small: the model is sound and all 11 earlier findings are addressed. Findings 1-3 can still lead to wrong results if read literally.)
Reviewed: /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, Design section. I traced the counter table against the rules, and every row is correct.

Findings (most important first):
1. [kind: ambiguity] Updating in place, "when this is the last use of `arr` and its count is 1": "last use" is not defined under aliases. In `let b = a; let c = set(0, b, 9); a[0]`, or with `let t = (a, 0);` and `t.0`, this is the last use of the name `b`, the count is 1, and `a` is still needed. The mid-body tuple literal and the projection `t.0` are not classified as consuming or reading either. Say that "last use" and "still needed" refer to the array under every name and tuple component, or that each new name or component holds its own reference. Add the alias example with its result.
2. [kind: gap] Ownership / while / fold: the "same array twice" rule covers only calls. `while(a, cond, |s| set(0, s, a[1]))` consumes `a` as `init` while `update` still reads the captured `a` in every iteration. `fold(a, f, arr)` has the same problem when `f` captures `a`, or when `arr` is `a`. Say that captures and the folded array are needed until the construct ends, so `init` or the neutral takes an extra reference.
3. [kind: gap] Freeing, `iv` "is not a counted array": the copy is triggered by a consuming use at the comprehension, but a callee can consume a borrowed parameter through a capture. `fn last(usize[d] v, usize[d] w) -> usize[d] { while(w, |s| s[0] != v[0], |s| v) }` borrows `v`, takes a reference to it and returns it. Called as `last(iv, z)`, the callee cannot know that `v` is `iv`. Require that `iv` passed to a borrowed parameter has a valid descriptor on which the loop always holds one reference. Then it is never freed, and never updated in place while the body runs.
4. [kind: inconsistency] Ownership, first bullet: "in `if c { a } else { a + 1 }` with `a` borrowed" cannot happen for a parameter in a function body. A branch result is a consuming use, so `a` is owned. The case arises only for captures. Use the stdlib row `set` (`[if j == idx { row } else { arr[j] } : ...]`) as the example instead.
5. [kind: gap] Counters, `reset()`: with arrays still alive, a later free gives `freed > allocated`, so `live()` underflows or goes negative. Define `live()` as independent of `reset()`, or specify a signed difference since the reset.
6. [kind: inconsistency] Counters, "debug build": `imp_lang/src/build.rs:22` decides by `PROFILE == "debug"`, while `#[cfg(debug_assertions)]` follows the profile's setting. In a release profile with `debug-assertions = true`, `imp::stats` exists but IMP's code may not count, so a check passes because nothing was counted, which Q10 rules out. Name one condition for both.
7. [kind: risk] Borrowing and recursion: in `fn go(usize i, i32[n] a) -> i32 { if i == 0 { a[0] } else { go(i - 1, a + 1) } }`, `a` is borrowed, so each caller frees its temporary only after the call returns. All intermediate arrays stay alive, O(depth) memory, and the call is no longer a tail call. This contradicts the Summary's "as soon as its last use is over". Accept and document it, or make parameters of self-recursive calls owned.
8. [kind: ambiguity] Freeing, "directly after its last use": say that this is per control-flow path. In `if c { set(0, a, 1) } else { [1] }`, the else branch must release the owned `a`. Also say that the ownership fixpoint starts from "borrowed", since a parameter only passed to itself recursively is otherwise undetermined.
9. [kind: nit] Memory layout, "an empty `Vec` has no buffer": `Vec::with_capacity(8)` is empty but has one. A null pointer would leak it, as `leak_or_null` in `imp/src/array.rs` does today. Say "a `Vec` with capacity 0", or let `new` drop an empty `Vec`.
10. [kind: nit] Glossary, borrowed parameter: "the call does no counting" omits the design's exception, where the caller releases the array after the call if that was its last use.

Questions for the user:
- Is O(depth) memory acceptable for recursive functions that only read an array parameter (finding 7), given that `while` is the recommended loop?
- Should `live()` survive `reset()`, or count only from the last reset?

**Resolution** (by the main session, design approved by the user on 2026-12-26):

- 1, 2, 4, 5, 8, 10: accepted. `live()` is not affected by `reset()`.
- 3: accepted. `iv` is now a counted array on which the loop holds a reference.
- 6: accepted. Checked: `build.rs` uses `PROFILE`. Which single condition to use is for refine.
- 7: accepted. Parameters are owned in tail recursion that passes a different array (Q11).
- 9: accepted, but nothing leaks today: `leak_or_null` drops an empty `Vec`, which frees its buffer.

### Plan review 2026-12-26

By the main session in a fresh context, at the user's request, not by the reviewer subagent.

Verdict: revise
Findings (most important first):
1. [kind: ambiguity] Insertion rules: "Owned, not live afterwards, and `r > 0` or `c == 0`" also matches a place that the statement does not use, so a dead array would be released at every later statement. `c - 1` is -1 for `c = 0`.
2. [kind: gap] Decisions 12, 13: the frame shape (`tensor.rs`), the shape from `closed_cell_shape` and a dry run's `iv` (`clone.rs`) belong to no array. Nobody frees them, and `live()` cannot see it.
3. [kind: gap] Decision 13: a call result that is unboxed (`call_udf`, `call_wrapper`) is not released. That is every `arr[iv]`.
4. [kind: risk] S6: `clone()` shares while the thunk builds a new descriptor per result, so `id(a.clone())` is a double free.
5. [kind: gap] Decision 6: a scalar boxed for a borrowed parameter in a tail call is released after the call, so memory is O(depth), which Q11 rules out.
6. [kind: inconsistency] Decision 14 gives a boxed scalar a null `desc`, and S15 reads the count of `@setVxAxS`'s operand through it.
7. [kind: inconsistency] Decision 12 never counts `iv`, but the heap `iv` of `iv < []` can be the result, so `live()` becomes -1.
8. [kind: risk] Decision 11: confirmed on cargo 1.100.1, but the variable is an empty string, and a cargo that does not set it would silently disable the checks.
9. [kind: gap] Steps: S2 and S6 change golden output that they do not list, and `imp_rt_free_vec` is missing from `IMP_RT` and the JIT's symbol map.
10. [kind: risk] S14: an assertion in `Jit`'s drop aborts the test process when a test already panics, and does not compile in release.
11. [kind: risk] Speed is measured only in S16, and S7 is too large.

**Resolution** (by the main session): all accepted and applied to the Plan. S7 is split into S7a and S7b, so
the other step numbers did not change. 2 adds the hidden counter `live_buffers()`.

### Critique 2026-12-26

Section: Plan. By the `critic` subagent, verbatim.

**Incident first:** I probably caused the crash. I ran the unmodified `matmul` at n=300 to test S1, capped at 12 GB of address space on this 13.8 GB machine. That run was killed. None of my processes are left, no repository file changed, and my sketches are in `/tmp/claude-1000/s/284801487557/scratchpad`. Do not run S1 as written: it does the same thing, 20 times per test.

```
Most likely to sink it: the speed argument rests on a C model of the easy case (a one-element
`[idx]`), while S7b's `imp.alloc` change stops LLVM removing the run-time-length vectors that
rank-polymorphic code creates per element read, and the baseline that should expose this cannot run.

Findings (most damaging first):
1. [kind: breaks] S1, baseline "best of 20 runs, 300x300": today's code never frees, so it runs out
   of memory. Measured, one call each, IR through `opt -O2`:
     naive_matmul     n=50: 93 MB    n=100: 741 MB, 567 ms
     transpose_matmul                n=100: 1012 MB, 798 ms
   Both do n^3 element work, so n=300 extrapolates to about 20 GB (naive) and up to 27 GB
   (transpose) per call. Nothing is freed until S12-S14, so the comparison after S7b cannot run
   either. "S16: not worse than S1" has no S1. Confidence: high.
2. [kind: breaks] Decision 8 / S7b, "`imp.alloc` of 0 bytes returns null": for a run-time length
   the result becomes `phi(null, malloc)`, and LLVM then keeps the malloc/free pair. C sketch of
   decision 7's layout (clang 23, -O2), a `sel` whose unused `shp` pattern variable is a vector:
     today's `select(bytes == 0, 1, bytes)`:  0 malloc/free calls left, also in a loop
     null for 0 bytes:                        2 left, also inside the loop
     one-element vector, either way:          0 left
   This is the normal case, not a corner. dead_code_removal keeps pattern variables, so
   stencil's `sel(usize[n] idx, f64[n:shp] arr)` runs @shapeA, @dropSxV and @takeSxV per element
   read, all with run-time lengths. Confidence: high for the sketch, medium for the size of the
   effect on real IR (not measured there).
3. [kind: claim] Decision 7, "the `[idx]` of `sel` and `set` leaves no allocation, and a `sel` loop
   is vectorised": not true of the programs the Requirement names. In today's O2 IR,
   `matmul.imp`'s `sel(usize[o], f64[o:oshp,i:ishp])` keeps 6 mallocs and is not inlined;
   naive_matmul contains 2 calls to it. stencil still calls `sel`, `add` and `sub` bodies that
   allocate. These use `cat(idx, iv)` with `iv < ishp`, so lengths are run-time values. The model
   covered neither `cat`, a run-time `iv`, nor a callee that is not inlined. Confidence: high.
4. [kind: cost] Decisions 7, 8, 13: when `sel` is not inlined, its boxed result reaches the caller
   with an unknown count and `vec_bytes`. Each `arr[iv]` then pays a count load, a branch, two
   frees and a cold path to the external `imp_rt_free_vec`. The Plan gives that function no memory
   attributes, so LLVM must assume it can write any escaped memory, including shape contents,
   which are read through `shp`. By-value fields protect the pointers, not the extents.
   Confidence: medium (from reading, not measured).
5. [kind: hard] `insert.rs`, "a Rebuild that walks every block backwards": aliases resolve forwards.
   Walking backwards, a use of `x` comes before `x = t.0`, so the walk does not yet know that `x`
   is the place `t.0`. It needs an earlier alias pass over all nested blocks, which the Plan never
   mentions. `Block::rebuild` also walks forwards, so the default is replaced. Similarly,
   `rebuild_ownership`, if modelled on `rebuild_annotations(a)`, does not say which fundef it is
   for. Confidence: high that it is missing, medium that it hurts.
6. [kind: assumption] Test plan, "a slowdown must show early": the timings are `#[ignore]`d, checked
   by hand, and "beyond noise" has no number. The baseline also spends its time on page faults for
   leaked memory, so freeing alone could make S14 look faster and hide finding 2.
   Confidence: medium.
7. [kind: hard] Steps S7a-S13: ownership is correct only at the end. `dup` stays a double free until
   S12, temporaries leak until S14, and the validator that proves balance arrives in S13, after
   the step it should guard. A wrong `release` in S12 shows up as heap corruption in a (W) run,
   not as a diagnostic. Confidence: high.

Stupid questions:
- What does returning null for 0 bytes buy that is worth an extra branch in every allocation?
- Which size do S1's tests use, given that every version before S14 leaks?
- Why was a C model measured, when `run.sh` plus `opt -O2` shows the real IR in seconds?
- Why materialise an unused `shp` at all? Counting now adds a descriptor and a release to each one.
- Why does the validator come after insertion rather than before it?
```

**What I checked:** I walked these against the insertion rules and found no wrong count: the same array passed twice, `while`/`fold` captures, `iv` as a result, tail calls through wrappers, and tuple projections. I did not run the project's tests. The O2 IR came from the existing `target/debug/imp_lang` binary, without checks.

**Files behind the findings:**
- /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/rt.rs (`define_alloc`)
- /home/jordy/Documents/imp-lang/examples/matmul/src/matmul.imp
- /home/jordy/Documents/imp-lang/examples/stencil/src/stencil.imp
- /home/jordy/Documents/imp-lang/imp_lang/src/optimise/dead_code_removal.rs
- /home/jordy/Documents/imp-lang/imp_lang/src/ast/rebuild.rs
- /tmp/claude-1000/s/284801487557/scratchpad/m.c (sketch for finding 2; build with and without `-DNULL0`)

**Resolution** (by the main session, fixes approved by the user on 2026-12-26):

- 1: accepted. S1 uses n = 50 and the best of 5 runs.
- 2: accepted, and reproduced on the C sketch. `imp.alloc` keeps allocating one byte for 0 bytes. The
  Design now says that only an empty host array has no buffer.
- 3: accepted. Confirmed in the optimised IR of `matmul`. Decision 7 states what the model covers.
- 4: accepted in part. `imp_rt_free_vec` gets memory attributes. The remaining cost is measured in S14.
- 5: accepted. `insert` starts with a forward pass for the aliases.
- 6: accepted. The limit is 10%, and the remaining allocations are counted in the real IR.
- 7: accepted in part. The balance check (now S12) comes before insertion (now S13). Leaking until
  S14 is deliberate.
- Unused pattern variables, such as `shp` in stencil's `sel`, are still computed: the user decided to
  leave this alone.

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
