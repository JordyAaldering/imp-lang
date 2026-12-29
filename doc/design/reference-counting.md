# reference-counting

**Stage:** done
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
- Q16 [answered] Are the deviations logged under S3 (two) and S6 (five) acceptable? → Yes, all of them.
- Q17 [answered] After S7b the timings are 18 to 22% over S1's, above the limit of 10%. The S7b check timed
  S1, S6 and S7b interleaved: S1 and S6 are equal, so the cause is S7, and the log's S7a column puts it
  in S7a. Most of it looks like page faults on leaked descriptors. Is the excess accepted until S14
  frees them, with S14's timings as the gate? (asked in: implement) → Yes. S14 times the three tests
  again and compares them with S1's; if they are still over 10%, look at the user time first.
- Q18 [answered] Are the deviations logged under S7a (two) and S7b (one) acceptable? S7a (1), boxed scalars
  keep a real descriptor until S14 adds the views, is a choice; the others are edits outside the
  steps' file lists. (asked in: implement) → Yes, all of them.
- Q19 [answered] Is F3's deviation acceptable, `1i32` in the S7a (5) test where the plan has `1`? → Yes.
- Q20 [answered] Are the deviations logged under S8, S9, S10 and S12 acceptable? S8 (1) is a choice: decision 12 counts
  every `imp.alloc` in `live_buffers()`, but the code leaves out descriptors, which `live()` already
  covers. The others are a golden flag `stats` and edits outside the steps' file lists. (asked in:
  implement) → Yes, all of them. Decision 12 now says that `live_buffers()` leaves out descriptors.
- Q21 [answered] `CLAUDE.md` does not mention `Counted` or the phase `refcount`. May it be updated, and in
  which step: F4 or S16? (asked in: implement) → Yes, in S16.
- Q22 [answered] A tail call that passes an array for a surely-scalar parameter only reads it, so the
  insertion rules release it after the call, and a wrapper does the same (decision 13). Then
  `fn go(bool c, i32 x, i32[d:s] y) -> i32 { if c { x } else { go(c, wide(y), y) } }`, where `wide`
  returns `i32[d:s]`, holds one array per step, against Q11. Should the array be released before the
  call, once its scalar is loaded? This changes decisions 4 and 13, S13, S14, and possibly S12's
  check. (asked in: implement) → Yes. Passing an array for a surely-scalar parameter is a consuming
  use: the scalar is loaded, the array released, and then the call is made. An array that is used
  again gets an extra `retain`.
- Q23 [answered] Decision 4 consumes an array passed for a surely-scalar parameter. Through a dispatch
  wrapper, S13 takes that to mean surely scalar in every UDF of the family (or owned by one). If
  only some UDFs take a scalar there and none owns it, the wrapper borrows, so a tail call from the
  scalar UDF keeps one array per step, against Q11. Is that acceptable? (asked in: implement)
  → No. It follows from Q11 and Q22: a call consumes an argument if any UDF that it may run owns the
  parameter or surely takes a scalar there (decided by the fixer).
- Q24 [answered] Are the deviations logged under S13 acceptable? (1) Edits outside the step's file list:
  `call_consumes` and `Place::of`, shared by the insertion and the balance check, the dropped
  `allow(dead_code)`, and a JIT test of `dup`. (2) Two existing tests changed, since `refcount` now
  counts in their programs. → Yes, all of them.
  (asked in: implement)
- Q25 [answered] Are the deviations logged under S14 acceptable? (1) An edit outside the step's file
  list: the doc of `array_type` in `rt.rs`. (2) Changes to existing tests: the hand-counted programs
  in `fundef.rs` own their parameters, and `stack` and `take_drop` return shape and data. (3) The
  limitation about `(a, a)` in the header of `fundef.rs` is removed, since S13 fixed it.
  → Yes, all of them.
  (asked in: implement)
- Q26 [answered] Are the deviations logged under S15 acceptable? (1) Edits outside the step's file
  list: the two `Counter` variants in `rt.rs`, and the headers of `llvm.rs` and `clone.rs`. (2) The
  new helper `FunGen::count_of`, shared by `retain` and the update. → Yes, both.
  (asked in: implement)
- Q27 [answered] Are the deviations logged under F8 acceptable? (1) The `while` test's step is
  `set(0, s, @addSxS(s[0], a[1]))` instead of `set(0, s, a[1])`. (2) A second header line of
  `llvm.rs` is rewrapped. → Yes, both.
  (asked in: implement)
- Q28 [answered] The potts window still pauses after `MAX_STEPS = 2000`, which was there only because nothing
  was freed. Remove the limit? → Yes, remove `MAX_STEPS`. (asked in: implement)
- Q29 [answered] Is the extra allocation in matmul's four `sel` functions acceptable? In
  `naive_matmul` it is one `malloc` per element read (S16's check). → Yes: the measured timings
  already include it. Correct the reason in the S16 log, and add the allocations per `sel` call to
  TODO.md. (asked in: implement)
- Q30 [answered] Is the deviation logged under S16 acceptable? The ignore reason in `test_potts.rs`
  (outside the step's file list) and the error text in potts's `main.rs` now say "too slow" instead
  of "out of memory". → Yes. (asked in: implement)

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
- an array passed for a surely-scalar parameter: the scalar is loaded, the array released, and then
  the call is made (Q22, Q23). This does not make the caller's own parameter owned;
- the result of a block: a function body, a branch of a conditional, or a comprehension or closure
  body, also as a component of a tuple;
- the `init` of a `while` or the neutral of a `fold`.

Every other use only reads. A parameter is **owned** if the function body consumes it, also under
another name, in one branch, or as part of a tuple. Passing it for a surely-scalar parameter does
not count, and a surely-scalar parameter is itself always borrowed. Uses inside comprehension bodies and closures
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
- A dispatch wrapper's parameter is owned if it is owned, or surely a scalar, in any UDF of the
  family. If the chosen UDF borrows it, the wrapper releases it after the call, and if that UDF
  takes a scalar, before the call. The host interface owns every array argument, but releases one
  that is passed for a scalar parameter after the call, not before it. This holds at most one
  rank-0 array per argument.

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
about stack space: recursion still uses it, as docs/tutorial/function-bodies.md says.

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

In a debug build of the host (see docs/tutorial/host-interface.md), each thread counts:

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
   passed for a surely-scalar parameter is consumed (Q22): the caller loads the scalar and gives up
   the reference before the call. This does not make a parameter of the caller owned, so ownership
   inference does not change: a borrowed one gets a `retain` first. A call through a wrapper consumes
   an argument if any UDF of the family owns it or surely takes a scalar there (Q23).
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
    `#[doc(hidden)]` `live_buffers()`, for our own tests: plus 1 for every non-null `imp.alloc`
    except that of a descriptor, which `live()` covers (Q20), minus 1 when such a buffer is freed, by IMP or by the host.
13. **Who releases what in codegen.** Statements handle all variables. Codegen itself releases only
    what has no variable: a scalar boxed for a borrowed array parameter (after the call), an
    array unboxed to a scalar at a consuming use (for a call argument before the call, Q22), a call's result that is unboxed to a scalar (in the
    caller, a wrapper or a thunk), a comprehension's or dry run's cell after its use, the operand of
    `@setVxAxS` after a copy, a borrowed argument in a thunk, and a wrapper's owned argument that the
    chosen UDF borrows (after the call) or takes as a scalar (before the call, Q22). The unboxed call result is the path of every `arr[iv]`:
    `sel` returns `i32[i:ishp]`, and the caller's variable is an `i32`.
    A scalar boxed for an argument that the call consumes is given up by the callee or wrapper, not by
    the caller. Caller and wrapper both decide this with `call_consumes` (Q23).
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
  S16 is therefore also compared with S14. Times are compared by their median over about 10 runs of
  the timing command. When a result is near the 10% limit, S1's code is timed again next to the later
  step. The user provides a second checkout of S1's commit for this, since agents do not write to git.
  The S1 log entry names that commit once the user has made it.
- **Remaining allocations:** at the same steps, count the `malloc` and `calloc` calls per function in
  the `opt -O2` IR of both examples. This shows a lost optimisation that the timings may hide. A
  function with more calls than in S1 must be explained in the implementation log. The counts are
  static call sites: they do not show an allocation that moves into a loop, and inlining moves them
  between functions. S7b, S14 and S16 therefore compare the totals and the timings as well as the
  counts per function.
- **Memory:** nothing is freed before S13, and temporaries leak until S14, so benchmarks stay small and run with `--test-threads=1`.
  One `matmul` call takes about 0.1 GB at n = 50, but an estimated 20 GB or more at n = 300.

### Steps

- [x] S1: Baseline timings and the debug condition. An `#[ignore]`d test each for `transpose_matmul`,
  `naive_matmul` (both 50×50) and `stencil` (a size at which all runs together stay below 1 GB)
  prints the best of 5 runs; `scripts/allocs.sh` counts the remaining allocations; `build_module` uses
  `CARGO_CFG_DEBUG_ASSERTIONS`, and `imp_lang` gets its `rust-version`. Files:
  examples/matmul/src/test_matmul.rs, examples/stencil/src/test_stencil.rs, imp_lang/src/build.rs,
  imp_lang/Cargo.toml, scripts/{allocs.sh,README.md}. Done when: the timings and the allocation
  counts are in the implementation log.
- [x] F1: The findings of S1's check. (1) Time each S1 test over about 10 runs, and log the median and
  the range instead of "within 1.5%". The test plan says to time S1's code again next to the later
  step when a result is near the 10% limit. (2) S7a also adds `imp.desc` to the pattern in
  `scripts/allocs.sh`, and lists the script in its files. (3) The test plan says that the allocation
  counts are static call sites, so S7b, S14 and S16 compare the totals and the timings as well as the
  counts per function. (4) S8 also gets a host test that `imp::stats` counts something under
  `debug_assertions`, and lists its file. (5) The `rust-version` comment becomes "Older versions are
  untested." Points 2 and 4 only change the text of those steps. Files: imp_lang/Cargo.toml,
  doc/design/reference-counting.md. Done when: the log has the new timings, and the test plan, S7a
  and S8 are updated.
- [x] S2: Remove the `.shape` clones (`CloneKind`, `shape_var`, `shape_position`, `store_shape`,
  `shape_of`, `Cx::shape_t`, the `shape` arguments). Files: imp_lang/src/codegen/llvm/{clone,fundef,dispatch,tensor}.rs,
  llvm.rs, imp_lang/tests/codegen/llvm/ (golden output). Done when: no `.shape` function is emitted and the dry-run tests pass.
- [x] S3: JIT tests call thunks through one macro in `test_jit.rs`,
  `call!(j, "IMP_f__i32_n"(arr a, 3i32) -> arr i32)`, so that the ABI is written down once. Convert
  fundef.rs and clone.rs. Files: imp_lang/src/codegen/llvm/{test_jit,fundef,clone}.rs. Done when:
  `ImpArrayRaw` is gone from their tests, except where a test needs a malformed array or the raw buffer.
- [x] S4: The same for the other test modules. Files: imp_lang/src/codegen/llvm/{dispatch,tensor,fold,while_}.rs.
  Done when: as S3.
- [x] S5: The descriptor in the runtime: `imp::desc` with `#[repr(C)] Desc`, `new`, `retain`, `release`,
  and `imp_rt_free_vec`. Not used yet. Files: imp/src/{desc,lib,rt}.rs. Done when: unit tests cover a
  `Vec` with spare capacity, an empty one, and a `malloc`ed buffer.
- [x] S6 (W): `ImpArray` becomes the counted handle, and the thunk ABI passes descriptors. Bodies do not
  change: the thunk loads today's four fields, and builds a descriptor around a result. So the result
  of `id(a)` gets a second descriptor for `a`'s buffer, and `clone()` must still copy the data in
  this step: if it shared, the host would free the buffer twice after `id(a.clone())`. Files:
  imp/src/{array,rt}.rs, imp_lang/src/codegen/ffi.rs, imp_lang/src/codegen/llvm/{fundef,fold,rt,test_jit}.rs,
  (fold.rs: `frame_overflow_aborts` hand-writes the layout of a malformed array; move that to test_jit.rs)
  imp_lang/tests/codegen/ (golden output). Done when: all tests pass, also a new one for
  `id(a.clone())`. IMP still frees nothing, and `dup` is still a double free.
  `Desc::new` checks with a `debug_assert_eq!` that the product of `shp` is `data.len()`, as
  `ImpArray::new` does today. Also change imp/src/desc.rs for this.
- [x] F2: The findings of the checks of S2 to S6, collected here and fixed together after S6.
  Files: those named per finding. Done when: every finding below is fixed and `scripts/test.sh` passes.
  - S6 (1), first, since S6's "Done when" is not met without it: a JIT test in `fundef.rs` that calls
    `fn id(i32[d:s] a) -> i32[d:s] { a }` with `arr a.clone()`, checks the result, drops it, and then
    checks that `a` still reads correctly.
  - S2 (1): `nested_dry_run_and_conditional_use_dry_clones.out` also matches the `id.dry` calls inside
    the definitions of `inner.dry` and `pick.dry`, in output order.
  - S2 (2): `dry_clones_where_needed.out` gets `{{!}} @IMP_f__i32_d0_s.dry`, so that the claim "only
    the clones so reached are requested" is checked.
  - S2 (3): the comment of `dry_run_through_a_wrapper_calls_its_clones.imp` says "calls the `.dry` clone
    of the UDF it picks, both for `mk(a)` and for the `mk(a)` inside `id`."
  - S3 (2): the header of `test_jit.rs` says that `call!` is for thunks that take or return arrays or
    tuples, and that scalar-only thunks may also be called through `Jit::get`.
  - S3 (3): the doc of `call!` says that nothing checks its types against the thunk, and that a mismatch
    is undefined behaviour. Bind the arguments before the `unsafe` block if that stays simple.
  - S4 (3): the comment at `tensor.rs:897-899` ("dropping the result frees them") is true once S6 is
    done; recheck it.
  - S4 (4): one generic `parts` in `test_jit.rs` instead of three copies in the test modules, and
    `ImpArray::new` directly instead of `array`.
  - S5 (1): `malloced_buffer` in `imp/src/desc.rs` asserts `vec_bytes == 0`.
  - S5 (3): `vec_bytes` and `vec_align` get field docs: `vec_bytes == 0` means the buffer is freed with
    `free`, and `vec_align` is then unused.
  - S6 (2): rewrite the comments of `array_result_through_out.imp` and `aud_result_through_out.imp` in
    `imp_lang/tests/codegen/ffi/`, and rename both cases, since no `out` is left in them.
  - S6 (3): `codegen/names.rs:12` and `:41`: an array field of a tuple struct is an `ImpArray<T>`.
  - S6 (4): remove `Type::rs_str` from `common/ty.rs`; `ffi.rs` uses `param.ty.base.rs_str()`.
  - S6 (5): the `dup` entry in `TODO.md`: the two results are two descriptors with one data buffer.
- [x] S7a (W): Bodies use `%ImpArray` with `desc`. `imp.desc(dim)` allocates a descriptor, and the
  shape buffers of results move into it. The heap `iv` of a static `iv < []` gets a real descriptor,
  since it can be the result; any other `iv` has a null `desc` for now, which nothing reads. `clone()`
  now shares. `scripts/allocs.sh` also counts calls of `imp.desc` that were not inlined. Files:
  imp/src/array.rs, imp_lang/src/codegen/llvm/{rt,fundef,tensor,fold,clone,dispatch}.rs,
  imp_lang/tests/codegen/llvm/, scripts/allocs.sh. Done when: all tests pass, a thunk returns the body's descriptor
  unchanged, and `clone()` shares the data pointer.
  Tests replace `lend a` by `arr a.clone()`, and `lend` is removed from `call!`: it takes no reference,
  so it would be a use after free once IMP releases its arguments. Files also: codegen/llvm/test_jit.rs.
- [x] S7b (W): Every other `iv` gets its stack descriptor, and a lazily allocated comprehension result
  tests `desc` instead of `data`. Files:
  imp_lang/src/codegen/llvm/{rt,tensor,clone}.rs, imp_lang/tests/codegen/llvm/. Done when: all tests
  pass, and the timings and allocation counts are compared with S1's in the implementation log.
- [x] F3: The findings of the checks of S7a and S7b, fixed together after S7b.
  Files: those named per finding. Done when: every finding below is fixed and `scripts/test.sh` passes.
  - S7a (1): deviation (1) in the S7a log entry: a boxed scalar took one allocation before S7a (only the
    data) and takes two now. Say which step adds the views of decision 14.
  - S7a (3): the comment of `add_of_an_array_panics` in `fundef.rs` says `%ImpArray`, not `%ImpArrayRaw`.
  - S7a (4): the `dup` entry in `TODO.md`: one descriptor is returned twice for one reference, and with
    `dup(a.clone())` the host's own `a` can dangle too.
  - S7a (5): a JIT test with `fn f(i32[n] a) -> (i32[n], i32) { (a, 1) }` that compares
    `shape().as_ptr()` of the argument and the result, since `store_tuple` has its own code path.
  - S7a (6): rename the helpers `raw`, `raw_of`, `raw_shape` and `load_raw`, which now build or read an
    `%ImpArray`.
  - S7a (7): rewrap the doc of `alloc_cells` in `tensor.rs`.
  - S7b (1): add the check's interleaved timings of S1, S6 and S7b to the S7b log entry.
  - S7b (2): `empty_iv_returned_from_a_function` in `tensor.rs` checks for `%iv_desc`, not `%iv_shp`,
    which no longer exists.
  - S7b (3): a golden case in `imp_lang/tests/codegen/llvm/` that matches the `%iv_desc` alloca, its
    count of 1, and its use as field 4 of the `%ImpArray`. It must fail if `set_iv` stores a null `desc`.
  - S7b (5): the doc of `array_type` in `rt.rs`: every array value has a `desc`; only the unallocated
    result slot in `tensor_of_cells` is null.
- [x] S8 (W): `imp::stats`, `imp_rt_count`, `Ctx::stats` (CLI `--stats`), and counting of `allocated`,
  `freed`, `live()` and `live_buffers()` by both sides. Files: imp/src/{stats,lib,desc,rt}.rs, imp_lang/src/{driver,main,build}.rs,
  imp_lang/src/codegen/{ffi,llvm/rt,llvm/test_jit}.rs, examples/matmul/src/test_matmul.rs. Done
  when: a JIT test sees the expected `allocated`, `reset()` leaves `live()` alone, and a host test
  under `debug_assertions` calls `imp::stats::reset()` after making its inputs, calls an IMP function
  that builds an array, and sees `allocated` > 0. The host test also passes with
  `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo test --release -p matmul`, where `PROFILE` and
  `debug_assertions` differ.
  The three unit tests of `imp::desc` also check that `live()` and `live_buffers()` return to their
  old values.
- [x] S9: The invariant `Counted`, with `Inv::Ownership` and the pass `refcount` as a plain rebuild that
  marks every parameter borrowed; codegen moves to `Counted`. Files: imp_lang/src/ast/{inv,rebuild,show,validate}.rs,
  ast/node/fundef.rs, refcount.rs, phase.rs, lib.rs, test_util.rs, codegen/ (type names only). Done when:
  `-b refcount` prints the program and all tests pass.
- [x] S10: The node `RefCount` with `Place`, `Inv::RefCount`, `Stmt::RefCount`, and the hooks
  `visit_ref_count` (in all three traversals) and `visit_consume`; `imp.release` and the emission of both
  statements. Files: imp_lang/src/ast/node/{ref_count,stmt,tuple,block,while_,fold,prf}.rs,
  ast/node.rs, ast/{inv,visit,visit_mut,rebuild,show,clone}.rs, codegen/llvm/{rt,fundef,test_jit}.rs,
  codegen/ffi.rs, tests/codegen/ffi/. `imp.release` calls `imp_rt_free_vec`, which therefore gets the
  attributes of decision 8 and joins `IMP_RT` and the JIT's symbol map. Done when: the traversal tests cover the new hooks and `retain t.0;` prints.
- [x] S11: Ownership inference, shown as `own` in signatures. Files: imp_lang/src/refcount/ownership.rs,
  refcount.rs, ast/node/program.rs (`callee_ownership`: a wrapper owns what any UDF of its family owns),
  tests/refcount/. Done when: the golden signatures match, including mutual recursion and the swap.
- [x] S12: The balance check for `Program<Counted>`: it runs each block forwards, with the
  number of references per place, which must cover every use, agree between branches, and be 0 at the end.
  The validator does not call it yet, because nothing inserts counting before S13.
  Files: imp_lang/src/ast/{balance,validate}.rs. Done when: hand-made balanced programs pass and the
  unbalanced ones panic.
- [x] F4: The findings of the checks of S8 to S12, collected here and fixed together after S12.
  Files: those named per finding. Done when: every finding below is fixed and `scripts/test.sh` passes.
  - S8 (1): `README.md:118-119` also names the golden flag `stats` and the option `--stats`.
  - S8 (2): once Q20 is answered, decision 12 says that `live_buffers()` counts every buffer from
    `imp.alloc` except a descriptor.
  - S8 (3): rewrap the `//!` lines over 100 columns: `build.rs:5`, `codegen/llvm/rt.rs:3`,
    `codegen/ffi.rs:67`.
  - S9 (1): two `should_panic` tests in `ast/validate.rs` for the `ownership` rule, on a hand-made
    `Program<Counted>`: a wrong number of entries, and an owned scalar.
  - S9 (4): rewrap the doc comments that S9 made longer than 100 columns: `ast.rs:8`,
    `ast/rebuild.rs:7`, `ast/validate.rs:28`, `ast/node/fundef.rs:159` and `:224`.
  - S10 (1): `consuming_uses_go_through_visit_consume` in `ast/visit.rs` also visits a `While`, and its
    doc names `init`.
  - S10 (2): for `imp.release` in `codegen/llvm/rt.rs`: a golden case that matches both `free` calls,
    `imp_rt_free_vec` and the null test, and a JIT test that releases an empty host array
    (`fn f(i32[0] a) -> i32 { 1i32 }` with `release a;`).
  - S10 (3): `a_tuple_component_prints_and_validates` in `ast/node/ref_count.rs` also checks
    `retain t.0;`.
  - S10 (4): in the same file, a test that substitutes the variable through `walk_mut`, and one that
    clones `release t.0;`.
  - S10 (6): the header of `codegen/llvm.rs` lists every declared runtime function (`free`,
    `imp_rt_free_vec`, `imp_rt_count`) and the helper `imp.release`.
  - S11 (2): `tests/refcount/tail_calls.imp` gets a non-tail recursive call that passes a new array,
    which leaves the parameter borrowed.
  - S11 (3): the same file gets a tail call in the `then` of a nested `Cond`.
  - S11 (4): `tests/refcount/` gets a mutual cycle with one direction through a wrapper, and one with
    a direction that is a call in a comprehension body.
  - S12 (1): in `ast/balance.rs`, a `should_panic` test each for: (a) a leak inside a closure or
    comprehension body, and one inside a branch; (b) `init`, and `neutral`, captured by its own
    closure without `retain`; (c) `@setVxAxS(u, u, x)` without `retain u`; (d) `release a; retain a;`;
    (e) a dead place read as `lb`, `ub`, a fold's `arr` or by `debug_print`; (f) a call through a
    wrapper where only a later UDF owns the parameter. And (g) balanced programs that must pass:
    an operand that is another name for a component (`x = t.0`), and a tuple with a scalar component.
  - S12 (2): one of its tests expects the full message, with the rule's name and the fundef.
  - S12 (3): remove the loop over `places(n.cond)`, which never does anything, and its doc sentence.
- [x] S13 (W): Insertion of `retain` and `release`, and the validator runs S12's check after `refcount`.
  S12's check first follows Q22: an array passed for a surely-scalar parameter is consumed, not read
  (decision 4). Files: imp_lang/src/refcount/insert.rs, refcount.rs, ast/{validate,balance}.rs,
  tests/refcount/. Done when: the golden cases include Q22's `go` with no `release` after its tail call, the
  golden cases match, stdlib and examples pass the balance check, and `dup` returns two valid handles.
  Codegen does not release temporaries yet, so this can leak but not free too early.
- [x] F5: The findings of S13's check, and the test gaps of F4's check (see both reports).
  (1) Q23: `call_consumes` consumes an argument if any UDF of the family owns it or surely takes a
  scalar there (`.all(scalar)` becomes `.any(scalar)`). `ownership.rs` keeps its behaviour. State the
  rule in its doc comment, the headers of `refcount.rs` and `balance.rs`, and the `visit_call` docs of
  `balance.rs` and `insert.rs`. The header of `ownership.rs` says that an array passed for a scalar
  does not make the caller's parameter owned.
  (2) A golden case with Q23's `go` family: no `release` after `go@wrapper`, and a caller that still
  needs the array gets a `retain`. A balance test that a mixed wrapper consumes the argument, and
  one that a `release` after that call is rejected.
  (3) `consuming_uses.imp`: correct the comment, and pin `retain a;` directly before `scalar@wrapper(a)`.
  (4) The headers of `codegen/llvm.rs` and `while_.rs` no longer say that memory is never freed, but
  that temporaries still leak. S14 removes that remark.
  (5) Rewrap the overlong header line of `balance.rs`.
  (6) F4 (1): a `should_panic` test for `release t.0; d = g(x);` with `x = t.0`, and a balanced one that
  consumes `x` (`b = set(i, x, s)`, then only `release t.1`).
  (7) F4 (2): one fundef each for a call inside a closure in the call graph, and for a tail call that
  is not the block's last statement (`let x = go(..); debug_print(c); x`).
  (8) F4 (3): a second case of `init_captured_without_retain`, where `cond` captures `init`.
  Files: imp_lang/src/ast/node/program.rs, imp_lang/src/ast/balance.rs, imp_lang/src/refcount.rs,
  imp_lang/src/refcount/{insert,ownership}.rs, imp_lang/src/codegen/llvm.rs,
  imp_lang/src/codegen/llvm/while_.rs, imp_lang/tests/refcount/. Done when: `scripts/test.sh` passes, and
  each new test fails with its rule broken.
- [x] F6: Findings 2 and 4 of F5's check.
  (1) A golden case in `wrapper.imp`: a family `sum(i32[1] x)` / `sum(i32[n] x)` that only reads,
  called with an `i32[_]` parameter. Pin that no `retain` comes before `sum@wrapper(a)`. A balance
  test that a wrapper whose UDFs all borrow the argument does not consume it.
  (2) Reword two comments: in `consuming_uses.imp`, "passing a parameter that way does not make it
  owned", and in `wrapper.imp`, "A call through a wrapper also consumes".
  Files: imp_lang/src/ast/balance.rs (tests), imp_lang/tests/refcount/{consuming_uses,wrapper}.{imp,out}.
  Done when: `scripts/test.sh` passes, and both new tests fail when `call_consumes` returns true for
  every `Callee::Wrapper`.
- [x] S14 (W): Codegen releases its temporaries (decisions 13-15), and `Jit` asserts `live()` and
  `live_buffers()` on drop.
  If the diff grows too large, split it: first calls, thunks, wrappers and conversions, then
  comprehensions and folds. Files: imp_lang/src/codegen/llvm/{fundef,dispatch,tensor,fold,clone,test_jit}.rs,
  and the headers of llvm.rs and llvm/while_.rs (F5 (4)).
  Done when: every JIT test ends with the `live()` and `live_buffers()` it started with, Q22's `go` has a bounded number of live
  arrays at any depth, also through a wrapper. The same holds for these two families (Q23): `go` with the extra overload
  `go(bool c, i32[n] x, i32[d:s] y)`, and `b(bool c, i32 x, i32[1] y)`, `b(bool c, i32 x, i32[n] y)` and
  `b(bool c, i32[n] x, i32[n] y)`, where the second tail-calls `b(c, x, y)` with a boxed `x`. The timings
  and allocation counts are compared with S1's in the implementation log.
- [x] F7: Findings 1, 3, 4 and 5 of S14's check.
  (1) In S14's log, replace "which one is not determined" with the cause: in `sel`, the release of
  `_12` (the shape of `arr`) sits between two copies, so LLVM keeps the buffer of `_13`. Say that this was
  confirmed for one of the four `sel` functions only, and that S16 decides whether it matters.
  (2) In S14's log, say that S14's timings are the baseline from here on, since S1 leaks, and that
  the cost of counting itself is not measured.
  (3) In `run_on_state` of `while_.rs`, assert that the representations of the state and the closure
  parameter are equal, as `fold.rs` does for its cell. Drop the `owns` flag, both
  `release_where_scalar` calls and the header paragraph about them, and make `release_where_scalar`
  private to `represent_as_owned` if nothing else uses it.
  (4) Rewrap the doc of `call_wrapper` in `dispatch.rs`.
  Files: imp_lang/src/codegen/llvm/{while_,dispatch}.rs, the file that defines
  `release_where_scalar`, and S14's log in this doc.
  Done when: `scripts/test.sh` passes, and the allocation counts are the same as S14's.
- [x] S15 (W): `@setVxAxS` updates in place at count 1, and counts `updates_in_place` and
  `updates_copied`. Files: imp_lang/src/codegen/llvm/fundef.rs, imp/src/stats.rs. Done when: the
  Design's counter table passes.
- [x] F8: Findings 2 to 5 of S15's check.
  (1) JIT tests that update an array inside a comprehension, a `fold` and a `while`. Each asserts the
  values and the counters `updates_in_place` and `updates_copied`:
  `[set(0, iv, 7) : iv < u]` with a `usize` `set` (every cell copies, and the loop index survives);
  `[set(0, a, x)[0] : [x] < [n]]` (`n` copies, and `a` is unchanged);
  `fold(a, |x, y| set(0, x, y[0]), c)` (in place for each step);
  `while(a, cond, |s| set(0, s, a[1]))` (exactly one copy, since `init` is also captured).
  If a test shows a wrong value or counter, report it as `STUCK:` instead of changing the expectation.
  (2) The `call_*` helpers of `update_counters` return their results, and the test compares them.
  The `i32` cases of the test `set` run a second time with `a` handed over, so that they also
  update in place.
  (3) The doc of the test `set` says that an operand keeps its value and buffers only when the host
  still holds it. Rewrap the header line of `llvm.rs` that is longer than 100 columns.
  Files: imp_lang/src/codegen/llvm/{fundef,tensor,fold,while_}.rs and imp_lang/src/codegen/llvm.rs.
  Done when: `scripts/test.sh` passes with the new tests, and no code outside tests and docs changed.
- [x] F9: Findings 1, 3 and 4 of F8's check.
  (1) The `iv` update test also runs with a static length (`usize[2] u`), and stores a value that
  depends on `iv[0]`. (2) The capture test also covers a comprehension that is the last use of the
  array. (3) The test `set` asserts that the buffer is reused exactly when `a` is handed over.
  Files: imp_lang/src/codegen/llvm/{tensor,fundef}.rs. Done when: `scripts/test.sh` passes, and only
  tests and docs changed.
- [x] S16 (W): Speed and docs. Files: CLAUDE.md (Q21), doc/{tutorial,architecture,glossary}.md, TODO.md, the potts and
  pathfinding comments, the headers listed above. Done when: the timings are at most 10%
  worse than S1's and S14's, the allocation counts are compared with S1's, it is decided whether
  the extra allocation in matmul's four `sel` functions (S14 log) matters, and the Design's list of
  outdated docs is done.
- [x] F10: The findings of S16's check.
  (1) The S16 log gives the correct reason for accepting the extra `sel` allocation (Q29): in
  `naive_matmul` it is one `malloc` per element read, so two of about 24 per inner iteration, and
  the measured timings include it. Drop the comparison with S1, which leaks. TODO.md gets an item
  for the allocations per `sel` call.
  (2) The glossary entries "Consuming use" and "Owned parameter / borrowed parameter" include the
  rule of Q22 and Q23: an array passed for a surely-scalar parameter is also consumed. They agree
  with the header of `refcount.rs`.
  (3) The tutorial's "Counting arrays in tests" says that dry runs also count in
  `updates_in_place` and `updates_copied`.
  (4) The S16 log refers to Q30 for its deviation.
  (5) architecture.md, "Traversals": the optimisations take `Program<Typed>` and the code generators
  `Program<Counted>`, so neither can run on the wrong side of `refcount`.
  (6) Remove `MAX_STEPS` and its comment from potts, so the simulation no longer pauses (Q28).
  Files: doc/{glossary,tutorial,architecture}.md, TODO.md, examples/potts/src/main.rs, and the S16
  log. Done when: `scripts/test.sh` passes, the potts example builds without new warnings, and
  the only code change is the removal of `MAX_STEPS`.
- [x] F11: Findings 1 to 4 and 7 to 9 of the feature check.
  (1) A host test in matmul, under `debug_assertions`: a refused call (`naive_matmul` on arrays whose
  inner lengths differ) returns `Err(NoMatchingUdf)`, and `imp::stats::live()` is the same after it
  as before its arguments were made.
  (2) A host test in matmul, under `debug_assertions`, of a small new function `incr` in `matmul.imp`
  that updates one element of its argument: `incr(a.clone())` copies and leaves `a` unchanged,
  `incr(a)` updates in place, the counters `updates_copied` and `updates_in_place` say so, and
  `live()` returns to its old value once the results are dropped. If a test shows a wrong value or
  counter, report it as `STUCK:` instead of changing the expectation.
  (3) The Design, "Ownership of parameters": the host interface owns every array argument, but
  releases one that is passed for a scalar parameter after the call, not before it. This holds at
  most one rank-0 array per argument. The generated code does not change.
  (4) `refcount.rs`, "Limitations": a call whose tuple result is taken apart and rebuilt
  (`let (x, y) = f(i - 1, b); (x, y)`) is not a tail call, so arrays released after it stay alive
  at every level of the recursion. TODO.md gets an item for treating this as a tail call.
  (5) Rewrap the overlong header line of `tensor.rs`, and write `i32[_:_]` instead of `i32[*]` in the
  header of `while_.rs`.
  (6) Remove the TODO about `sum(kernel.clone())` from the stencil example (Q7).
  Files: examples/matmul/src/{matmul.imp,test_matmul.rs}, examples/stencil/src/main.rs,
  imp_lang/src/refcount.rs, imp_lang/src/codegen/llvm/{tensor,while_}.rs, TODO.md, and the Design.
  Done when: `scripts/test.sh` and `cargo test --workspace` pass with the new tests, and no compiler
  or runtime code changed outside comments.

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

### S1
Files: examples/matmul/src/test_matmul.rs, examples/stencil/src/test_stencil.rs, imp_lang/src/build.rs,
imp_lang/Cargo.toml, scripts/{allocs.sh,README.md}. Tests: 481 passed, 0 failed; matmul and stencil
tests pass in debug and release.
Commit: not committed yet (filled in once the user has committed S1).
Deviations: none.

Timings: `cargo test --release -p matmul -p stencil -- --ignored --nocapture --test-threads=1`, run
10 times (rustc 1.100.1, 16 cores). Each run prints the best of 5 calls; the table has the median and
the range of those 10 values.

| Test | Size | Median | Range | Peak RSS of the test |
|---|---|---|---|---|
| `naive_matmul` | 50x50 times 50x50 | 111 ms | 111-113 ms | 0.48 GB |
| `transpose_matmul` | 50x50 times 50x50 | 161 ms | 157-163 ms | 0.66 GB |
| `stencil` | 150x150, 5x5 kernel | 167 ms | 166-168 ms | 0.70 GB |

Remaining allocations (`scripts/allocs.sh`):

```
== examples/matmul/src/matmul.imp
   3 IMP_mul__f64_n__f64_n.body
   4 IMP_cat__usize_n__usize_m.body
   6 IMP_sel__usize_o__usize_o0_oshp_i0_ishp
   7 IMP_sel__usize_0__usize_n_i0_ishp.body
   6 IMP_sel__usize_o__f64_o0_oshp_i0_ishp.body
   7 IMP_sel__usize_0__f64_n_i0_ishp.body
   2 IMP_reshape__usize_n__f64_d0_ashp
   2 IMP_iota__usize_0
  11 IMP_naive_matmul__f64_u_v__f64_v_w
   3 IMP_reverse__usize_n.body
   5 IMP_transpose__f64_d0_shp.body
   6 IMP_transpose_matmul__f64_u_v__f64_v_w
  62 total
== examples/stencil/src/stencil.imp
   4 IMP_add__usize_d1_shp__usize_d1_shp.body
   4 IMP_sub__usize_d1_shp__usize_0.body
   4 IMP_div__f64_d1_shp__f64_0.body
   4 IMP_mod__usize_d1_shp__usize_d1_shp.body
   2 IMP_reshape__usize_n__f64_d0_ashp
   2 IMP_binomial_weights__usize_0
   4 IMP_outer_product__f64_n
   1 IMP_normalize__f64_d0_shp
   2 IMP_iota__usize_0
  10 IMP_wrapping_stencil__f64_2_shp__f64_n_n
  10 IMP_stencil__f64_2_shp__f64_n_n
  47 total
```

### F1
Files: imp_lang/Cargo.toml, doc/design/reference-counting.md. Tests: 481 passed, 0 failed.
The new timings replace those in the S1 entry, so that there is one baseline.
After the check, both of its findings were fixed in the text of S8 and the test plan, at the user's request.
Deviations: none.

### S2
Files: imp_lang/src/codegen/llvm.rs, imp_lang/src/codegen/llvm/{clone,fundef,dispatch,tensor}.rs,
imp_lang/tests/codegen/llvm/. Tests: 481 passed, 0 failed.
Deviations: two golden cases are renamed, since their names referred to `.shape` clones:
`shape_and_dry_clones_where_needed` is now `dry_clones_where_needed`, and
`nested_dry_run_and_conditional_use_shape_clones` is now `..._use_dry_clones`.

### S3
Files: imp_lang/src/codegen/llvm/{test_jit,fundef,clone}.rs. Tests: 481 passed, 0 failed.
`call!` also takes `lend a`, for the tests that read an argument again after the call: clone does not
share the buffers yet, so `arr a.clone()` would check nothing.
Deviations: (1) in fundef.rs, most tests whose thunks take and return only scalars still call
`j.get` with a written-out signature, since they name no array type. (2) `boxed_scalar_is_freed` and
`empty_array_is_freed` still use `ImpArrayRaw`: they free the thunk's raw data buffer a second time,
which `call!` does not expose.

### S4
Files: imp_lang/src/codegen/llvm/{dispatch,tensor,fold,while_}.rs. Tests: 481 passed, 0 failed.
Scalar-only thunks in these modules use `call!` as well. `ImpArrayRaw` is gone from all four, also
from the malformed array of `frame_overflow_aborts`, which passes a pointer to its own struct.
Deviations: none.

### S5
Files: imp/src/{desc,lib,rt}.rs. Tests: 484 passed, 0 failed.
`new`, `retain` and `release` are functions of `Desc`, which work on a `NonNull<Desc>`. `new` rejects
zero-sized element types at compile time, since their `Vec` has no allocation to take over. The tests
check the recorded layout, not the deallocation itself: miri is not installed.
Deviations: none.

### S6
Files: imp/src/{array,rt,desc}.rs, imp_lang/src/codegen/{ffi,llvm}.rs,
imp_lang/src/codegen/llvm/{fundef,fold,rt,test_jit}.rs, imp_lang/src/typecheck/type_infer.rs (one
test), imp_lang/tests/codegen/{ffi,llvm}/. Tests: `scripts/test.sh` 485 passed, 0 failed;
`cargo test --workspace` passes in debug (636) and release (632).
The thunk allocates each result's descriptor with a new IR helper, `imp.desc(dim)`, in `llvm/rt.rs`,
and stores `len`, `data` and the shape into it.
Deviations:
(1) `imp.desc(dim)` is the helper that S7a names; it is added here, so S7a reuses it.
(2) Files beyond the step's list: `llvm.rs` (header), the `same` test in `type_infer.rs`, which called
a thunk by hand, and `desc.rs`'s `malloced_buffer` test, whose shape `[]` became `[0]` to satisfy the
new assert.
(3) The golden case `bool_parameter_after_the_out_pointer` returns a tuple now, since an array result
no longer has an out-pointer.
(4) `test_jit.rs` builds a malformed descriptor with `Desc::new` and then overwrites its header,
instead of writing the layout down again. `shape_of_rank` in fundef.rs uses it too. `Lend` is gone:
`lend a` passes a copy of the handle that is never dropped.
(5) `boxed_scalar_is_freed` and `empty_array_is_freed` now release a returned descriptor, and keep the
`Jit` alive meanwhile: dropping it first made glibc report another error than the double free in some
runs.

### F2
Files: imp/src/desc.rs, imp_lang/src/codegen/{ffi,names}.rs, imp_lang/src/common/ty.rs,
imp_lang/src/codegen/llvm/{test_jit,dispatch,tensor,fold,fundef}.rs,
imp_lang/tests/codegen/{ffi,llvm}/, TODO.md. Tests: 486 passed, 0 failed.
The two renamed golden cases are `array_result_by_value` and `aud_result_by_value`. `call!` now binds
its arguments before its `unsafe` blocks.
Deviations: none.

### S7a
Files: imp/src/array.rs, imp_lang/src/codegen/llvm.rs,
imp_lang/src/codegen/llvm/{rt,fundef,tensor,fold,dispatch,test_jit}.rs,
imp_lang/tests/codegen/llvm/, scripts/allocs.sh, TODO.md. Tests: `scripts/test.sh` 486 passed, 0
failed; `cargo test --workspace` passes in debug and release. `scripts/allocs.sh`: matmul 63,
stencil 48.
`rt::raw_type` is now `rt::array_type` (`%ImpArray`), and `rt::view_type` is the four-field view that
`debug_print` passes. `FunGen` gets `new_desc`, `store_desc` and `finish_array`.
Deviations:
(1) A boxed scalar always gets a real descriptor, also where decision 14 wants a view; that takes
two allocations, where it took one before S7a (only the data). S14 adds the views.
(2) `clone.rs` needs no change. `llvm.rs` (header) and `TODO.md` (the `dup` entry, now one descriptor
returned twice) are beyond the step's list.

### S7b
Files: imp_lang/src/codegen/llvm.rs, imp_lang/src/codegen/llvm/{rt,tensor}.rs. Tests:
`scripts/test.sh` 487 passed, 0 failed; `cargo test --workspace` passes in debug (638) and release
(634). `clone.rs` and the golden output need no change.
`rt::init_desc` writes a descriptor's header, for `imp.desc` and for the stack descriptor of `iv`.
Deviations: `llvm.rs` (header) is beyond the step's list.

Timings, as in S1 (10 runs, median and range). **All three are more than 10% over S1's (Q17).**
The S7a column is this tree with only `set_iv` put back, timed just before, so S7b itself costs
nothing measurable.

| Test | S1 | S7a | S7b | S7b range | S7b / S1 |
|---|---|---|---|---|---|
| `naive_matmul` | 111 ms | 137 ms | 135 ms | 133-141 ms | +22% |
| `transpose_matmul` | 161 ms | 192 ms | 191 ms | 186-203 ms | +18% |
| `stencil` | 167 ms | 209 ms | 203 ms | 200-219 ms | +22% |

Remaining allocations: matmul 63 (S1: 62), stencil 48 (S1: 47), both as after S7a. The two
functions with one call more are `transpose_matmul` (6 to 7) and `normalize` (1 to 2): each boxes
the scalar result of `sum` into a descriptor and a data buffer, where S1 allocated only the data.
All other functions are as in S1.

The S7b check timed S1, S6 and S7b interleaved (10 rounds, median of the best of 5):

| Test | S1 | S6 | S7b | S7b / S1 |
|---|---|---|---|---|
| `naive_matmul` | 110 ms | 110 ms | 131 ms | +19% |
| `transpose_matmul` | 158 ms | 157 ms | 189 ms | +20% |
| `stencil` | 166 ms | 165 ms | 199 ms | +20% |

### F3
Files: imp_lang/src/codegen/llvm/{fundef,tensor,fold,clone,rt}.rs,
imp_lang/tests/codegen/llvm/stack_descriptor_of_an_index_vector.{imp,out}, TODO.md. Tests:
`scripts/test.sh` 488 passed, 0 failed; `cargo test --workspace` passes in debug and release.
`raw`, `raw_of`, `raw_shape` and `load_raw` are now `array_value`, `array_of`, `array_shape` and
`load_array`.
Deviations: the source of the S7a (5) test writes `1i32`, since `1` is a `usize`.
After the check, two stale comments were fixed at the user's request: `one_udf_family.imp` still
mentioned `out`, and the doc of `empty_iv_returned_from_a_function` was wrong about its `.dry` case.

### S8
Files: imp/src/{stats,lib,desc,rt}.rs, imp_lang/src/{driver,main,build}.rs, imp_lang/src/codegen/ffi.rs,
imp_lang/src/codegen/llvm.rs, imp_lang/src/codegen/llvm/{rt,fundef,test_jit}.rs,
examples/matmul/src/test_matmul.rs, imp_lang/tests/golden.rs, scripts/run.sh,
imp_lang/tests/codegen/{ffi/counters_stay_in_the_link,llvm/arrays_and_buffers_are_counted_with_stats}.{imp,out},
doc/architecture.md. Tests: `cargo test --workspace` passes in debug and release, and
`CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo test --release -p matmul` passes.
Written in the main session, not by the `implementer` subagent.
Deviations:
(1) The data buffers are counted in `FunGen::alloc`, not inside `imp.alloc`, since `imp.desc` calls
`imp.alloc` too and a descriptor is not a buffer in `live_buffers()`.
(2) The golden cases get a flag `stats`, also in `scripts/run.sh`. The files `llvm.rs`, `fundef.rs`,
`golden.rs`, `run.sh` and `architecture.md` are beyond the step's list.
(3) IMP counts no freed array yet: `imp.release` comes in S10.

### S9
Files: imp_lang/src/ast.rs, imp_lang/src/ast/{inv,rebuild,show,validate}.rs,
imp_lang/src/ast/node/{fundef,closure,while_}.rs, imp_lang/src/{refcount,phase,lib,lower,test_util}.rs,
imp_lang/src/typecheck/resolve_dispatch.rs, imp_lang/src/optimise/dead_code_removal.rs,
imp_lang/src/codegen.rs and codegen/ (type names, headers). Tests: `scripts/test.sh` 490 passed, 0
failed; `cargo test --workspace` passes in debug (642) and release (635).
Written in the main session, not by the `implementer` subagent. The validator also checks that
`ownership` has one entry per parameter and that a surely-scalar parameter is borrowed.
Deviations: the files with a `Fundef` literal or a `Rebuild` impl are beyond the step's list, since the
new slot is required there.

### S10
Files: imp_lang/src/ast/node/{ref_count,stmt,tuple,block,while_,fold,prf}.rs, ast/node.rs,
ast/{inv,visit,visit_mut,rebuild,show,clone,validate}.rs, imp_lang/src/codegen/llvm.rs,
codegen/llvm/{rt,fundef,test_jit}.rs, codegen/ffi.rs, imp_lang/src/{refcount,typecheck/resolve_dispatch,optimise/dead_code_removal}.rs,
imp_lang/tests/codegen/ffi/{runtime,counters}_stay_in_the_link.out. Tests: `scripts/test.sh` 502
passed, 0 failed; `cargo test --workspace` passes in debug (654) and release (644).
The `memory` attribute of `imp_rt_free_vec` is the value 15, checked in the printed IR.
`jit_program` in `test_jit.rs` runs a hand-changed `Program<Counted>`.
Deviations: (1) `show.rs` needs no change, since each node prints itself. (2) `validate.rs`,
`llvm.rs` (header), `refcount.rs`, `resolve_dispatch.rs` and `dead_code_removal.rs` are beyond the
step's list: the new rule `counted place` and the new slot and variant are required there. (3)
`RefCountOp` and `Stmt::RefCount` have `#[allow(dead_code)]` until S13 constructs them.

### S11
Files: imp_lang/src/refcount.rs, refcount/ownership.rs, ast/node/program.rs (`callee_udfs`,
`callee_ownership`), imp_lang/tests/refcount/{design_examples,consuming_uses,tail_calls,wrapper}.{imp,out}.
Tests: `scripts/test.sh` 502 passed, 0 failed; `cargo test --workspace` passes in debug (654) and
release (644). The golden cases are four more, run by the one golden test.
Only a parameter's own `VarId` is followed, without places: parameters are no tuples, and every
other second name for a parameter's array comes after a use that consumes it.
Deviations: none.

### S12
Files: imp_lang/src/ast/balance.rs, imp_lang/src/ast.rs. Tests: `scripts/test.sh` 523 passed, 0
failed; `cargo test --workspace` passes in debug (675) and release (665).
`check_balance` takes all of a statement's consuming uses before it checks the statement's reads, so
a place that one statement both reads and consumes needs a second reference.
Deviations: the module is declared in `ast.rs`, with `allow(dead_code)` until S13 calls it, and
`validate.rs` is unchanged.

### F4
Files: README.md, imp_lang/src/{ast,build}.rs, imp_lang/src/ast/{balance,rebuild,validate,visit}.rs,
imp_lang/src/ast/node/{fundef,ref_count}.rs, imp_lang/src/codegen/{ffi,llvm}.rs,
imp_lang/src/codegen/llvm/{rt,fundef}.rs, imp_lang/tests/{codegen/llvm,refcount}/.
Tests: scripts/test.sh 542 passed; `cargo test --workspace` 694 (debug) and 683 (release) passed.
S8 (2) is not done: it waits for Q20, so decision 12 is unchanged.
No new test showed a bug. The loop over `places(n.cond)` in `balance.rs` is removed.
Each of these new tests or cases failed with its rule broken in place: both `ownership` tests; the
`While::init` mark; `release_frees_the_data_and_the_descriptor` (without either `free`,
`imp_rt_free_vec` or the null test); `release_frees_an_empty_host_array`; `retain t.0;`, `walk_mut`
and the fresh copy in `ref_count.rs`; `non_tail`, `nested` and `mutual_cycles` in `tests/refcount/`;
and in `balance.rs` the new tests for S12 (1) (a) to (g), where the one for (g) caught only some
ways of breaking its rule. Not mutated: the full message of `a_missing_release` (S12 (2)).
Follow-up on the F4 check (tests, goldens and this entry only; no compiler code changed): in
`balance.rs`, a component consumed and a dead one read under its other name, and `init` captured by
`cond`; in `tests/refcount/`, a cycle through a call in a closure (`mutual_cycles`), a tail call
that a `debug_print` follows (`tail_calls`), and the `tail_calls` header. Each new test or case
failed with its rule broken in place: an alias with no places; `visit_consume` skipping an alias;
`init` consumed after `cond`; the call graph skipping closures; the tail call taken from the last
statement only.
Deviations: none.

### S13
Files: imp_lang/src/refcount.rs, refcount/insert.rs, imp_lang/src/ast.rs,
ast/{balance,validate}.rs, ast/node/{program,ref_count,stmt}.rs, imp_lang/src/codegen/llvm/fundef.rs
(tests), imp_lang/tests/refcount/. Tests: `scripts/test.sh` 547 passed, 0 failed; `cargo test
--workspace` passes in debug (699) and release (687), also with `MALLOC_PERTURB_=165`.
The validator runs the balance check through `ValidateInv::check_program`. `Program::call_consumes`
is the Q22 rule, shared by the insertion and the check (see Q23).
Deviations: (1) `ast/node/program.rs` (`call_consumes`), `ref_count.rs` (`Place::of`, shared by the
insertion and the check), `stmt.rs`, `ast.rs` (dropped `allow(dead_code)`) and `codegen/llvm/fundef.rs`
are beyond the step's list. (2) Two tests had to change, since `refcount` now counts in their
programs: the printing test in `ref_count.rs`, and the tuple-component JIT test, which released
`t.0` a second time. The latter now runs the inserted `release`. A JIT test of `dup` is added.

### F5
Files: imp_lang/src/ast/{balance,node/program}.rs, imp_lang/src/refcount.rs,
refcount/{insert,ownership}.rs, imp_lang/src/codegen/llvm.rs, codegen/llvm/while_.rs,
imp_lang/tests/refcount/{consuming_uses,wrapper}.{imp,out}. Tests: `scripts/test.sh` 549 passed, 0
failed. With `call_consumes` back to `.all(scalar)` in a copy, both new balance tests and the
`wrapper` golden case fail.
Deviations: (6) to (8) needed no change, since the follow-up in F4 had already added those tests.

### F6
Files: imp_lang/src/ast/balance.rs (tests), imp_lang/tests/refcount/{consuming_uses,wrapper}.{imp,out}.
Tests: `scripts/test.sh` 550 passed, 0 failed. With `call_consumes` true for every `Callee::Wrapper`,
`a_borrowing_wrapper_does_not_consume` and the `wrapper` golden case fail.
Deviations: none.

### S14
Files: imp_lang/src/codegen/llvm.rs,
imp_lang/src/codegen/llvm/{fundef,dispatch,tensor,fold,while_,clone,rt,test_jit}.rs. Tests:
`scripts/test.sh` 552 passed, 0 failed; `cargo test --workspace` passes in debug (704) and release
(691). Not split.
A thunk, a caller and a wrapper share `FunGen::call_with`, which converts the arguments and
releases what the callee does not take. A thunk's tuple result needs no release, since a field is a
scalar only where every UDF of the family returns one. `test_jit::peak_live` records the peak of
`live()`; with the release of an unboxed argument moved behind the call, the new test of bounded
tail calls fails (102 arrays at depth 100).
Deviations: (1) `rt.rs` (the doc of `array_type`: a view has a null `desc`) is beyond the step's
list. (2) Changes to existing tests: the hand-counted programs in `fundef.rs` now own their
parameters, since the thunk would release a borrowed one a second time; `stack` and `take_drop`
return shape and data, since they dropped their `Jit` while the result was alive. (3) The
limitation in the header of `fundef.rs` about `(a, a)` is removed: it was fixed by S13.

Timings, as in S1 (10 runs, median and range). Not timed against S1's code again, as none is near
the limit. These timings are the baseline from here on, since S1 leaks. The cost of counting itself
is not measured.

| Test | S1 | S14 | S14 range | S14 / S1 |
|---|---|---|---|---|
| `naive_matmul` | 111 ms | 22.5 ms | 22.5-22.5 ms | -80% |
| `transpose_matmul` | 161 ms | 32.2 ms | 32.1-32.2 ms | -80% |
| `stencil` | 167 ms | 36.2 ms | 36.1-39.4 ms | -78% |

Remaining allocations: matmul 67 (S1: 62, S7b: 63), stencil 48 (S1: 47, S7b: 48), the same per
function as before this step. Since S7b, the four `sel` functions of matmul have one call more
each. Without the statements that `refcount` inserts they have S7b's counts, so the releases of S13
keep LLVM from removing one allocation. In `sel`, the release of `_12` (the shape of `arr`) sits
between two copies, so LLVM keeps the buffer of `_13`. This was confirmed for one of the four `sel`
functions only, and S16 decides whether it matters. `transpose_matmul` (7, S1: 6) and `normalize`
(2, S1: 1) are as after S7b.

### F7
Files: imp_lang/src/codegen/llvm/{while_,dispatch,fundef}.rs, and the S14 log. Tests:
`scripts/test.sh` 552 passed, 0 failed; `cargo test --workspace` passes in debug (704).
`scripts/allocs.sh` gives 67 and 48, as after S14.
Deviations: none.

### S15
Files: imp_lang/src/codegen/llvm/{fundef,clone}.rs, imp_lang/src/codegen/llvm.rs,
imp/src/{stats,rt}.rs. Tests: `scripts/test.sh` 561 passed, 0 failed; `cargo test --workspace` passes
in debug and release. The Design's counter table is `update_counters` in `fundef.rs`.
`scripts/allocs.sh` gives 67 and 48, as after S14.
Deviations: (1) `rt.rs` (the two `Counter` variants) and the headers of `llvm.rs` and `clone.rs` are
beyond the step's list. (2) `retain` and the update read the count through a new `FunGen::count_of`.

### F8
Files: imp_lang/src/codegen/llvm/{fundef,tensor,fold,while_}.rs, imp_lang/src/codegen/llvm.rs. Tests:
`scripts/test.sh` 565 passed, 0 failed; `cargo test --release -p imp_lang` passes. Only tests and
docs changed. The new counter tests exist only under `debug_assertions`.
Deviations: (1) The `while` test's step is `|s| set(0, s, @addSxS(s[0], a[1]))`, not the Design's
`|s| set(0, s, a[1])`, so that it runs three times: one copy, then two updates in place. (2) A second
line of the `llvm.rs` header, of 101 columns, is rewrapped too.

### F9
Files: imp_lang/src/codegen/llvm/{tensor,fundef}.rs. Tests: `scripts/test.sh` 565 passed, 0 failed;
`cargo test --release -p imp_lang` passes. Only tests and docs changed, inside existing tests, so
the test count is the same as F8's. Done in the main session, without a checker review.
Deviations: none.

### S16
Files: CLAUDE.md, TODO.md, doc/{tutorial,architecture,glossary}.md,
examples/potts/src/{main.rs,test_potts.rs,potts.imp},
examples/pathfinding/src/{main.rs,pathfinding.imp}. Tests: `scripts/test.sh` 565 passed, 0 failed; `cargo test --workspace` passes in debug (717) and
release (691).
No header needed a change: the ones that the plan lists were updated by the steps that changed them.
Deviations: (1) `test_potts.rs` is beyond the step's list, and the reason of its `ignore` and the
error text in potts's `main.rs` changed along with the comments: a debug build of `test_sorting`
peaked at 52 MB and did not finish within 500 s, so it is slow, not out of memory. No behaviour
changed (see Q30).

Timings, as in S1 (10 runs, median and range).

| Test | S1 | S14 | S16 | S16 range | S16 / S1 | S16 / S14 |
|---|---|---|---|---|---|---|
| `naive_matmul` | 111 ms | 22.5 ms | 22.8 ms | 22.6-27.6 ms | -79% | +1% |
| `transpose_matmul` | 161 ms | 32.2 ms | 32.8 ms | 32.4-40.6 ms | -80% | +2% |
| `stencil` | 167 ms | 36.2 ms | 37.7 ms | 36.2-65.3 ms | -77% | +4% |

Remaining allocations, as in S14: matmul 67 (S1: 62), stencil 48 (S1: 47). The calls beyond S1's are
one in each of the four `sel` functions, one in `transpose_matmul` and one in `normalize`.

The extra allocation in the four `sel` functions is accepted (Q29). In `naive_matmul`, `a[[i,k]]`
and `b[[k,j]]` are calls of `sel` in the innermost loop, so it is one `malloc` per element read,
two of about 24 per inner iteration. The measured timings include it.

### F10
Files: doc/{glossary,tutorial,architecture}.md, TODO.md, examples/potts/src/main.rs, and the S16
log. Tests: `scripts/test.sh` 565 passed, 0 failed; `cargo build --release -p potts` has no
warnings. The only code change is the removal of `MAX_STEPS`.
Deviations: none.

### F11
Files: examples/matmul/src/{matmul.imp,test_matmul.rs}, examples/stencil/src/main.rs,
imp_lang/src/refcount.rs, imp_lang/src/codegen/llvm/{tensor,while_}.rs, TODO.md, and the Design.
Tests: `scripts/test.sh` 565 passed, 0 failed; `cargo test --workspace` passes, with the two new
matmul tests. No compiler or runtime code changed outside comments.
Deviations: none.


## Check report

<!-- Written by the checker subagent from the design, the plan, and the diff only: after each
     implemented step ("### S1 <date>") and for the whole feature in the check stage
     ("### Feature <date>"). Verdict (pass / changes needed / back to design), then findings,
     most severe first. -->

### S1 2026-12-26

Verdict: pass (one docs correction to the log recommended before later steps compare against it)

Tests: scripts/test.sh: 481 passed, 0 failed. `cargo test --workspace` passes in debug and release. No pre-existing failures seen.

What I checked:
- **Debug condition:** I built `matmul` in all four combinations (release, release with debug-assertions, dev, dev without), switching within one target directory. The generated IR has the debug checks exactly when `debug_assertions` is on, and there was no stale output after switching.
- **Allocation counts:** `scripts/allocs.sh` gives 62 for matmul and 47 for stencil, with the same per-function counts as the log. An independent grep of the matmul IR also gives 62. It handles a path with a space, a program with no allocations, a compile error and a missing file correctly.
- **Memory:** peak RSS was 0.48 GB (naive), 0.66 GB (transpose) and 0.70 GB (stencil), matching the log. The 5 stencil runs stay below 1 GB, as the plan asks.
- **Plan:** all S1 files and "Done when" criteria are met, and nothing unplanned is changed. `resources/TFP27_slices.pdf` is untracked but is cited by the Design. The log lists no deviations and I found none.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, Implementation log S1: "the same to within 1.5% over 3 runs" did not hold for `transpose_matmul`. Over 10 runs of the timing test I got 153 to 165 ms, about 8% spread, mostly 158 to 165 against the logged 158. `naive_matmul` (110 to 112) and `stencil` (165 to 169) are stable. S7b, S14 and S16 allow 10%, so noise alone could use up most of that budget. Suggested fix: log a range or median over about 10 runs, and re-measure S1's code next to the later step when a result is near the limit.
2. [severity: design] /home/jordy/Documents/imp-lang/scripts/allocs.sh:22: only calls to `malloc`, `calloc` and `imp.alloc` are counted. S7a adds the allocator `imp.desc`. If LLVM does not inline it, its callers would show fewer allocations than they make, which could hide the regression this script exists to catch. S1's numbers are not affected. Suggested fix: add `imp\.desc` to the pattern in S7a, and add the script to that step's files.
3. [severity: design] Same script: the counts are static call sites per function. They do not show an allocation moving into a loop, and a change in inlining shifts counts between functions. Suggested fix: when S7b and S14 compare with S1, read the totals and timings as well as the per-function rows, and say so in the test plan.
4. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/build.rs:23: no automated test covers the debug condition; reverting to `PROFILE` would pass every test, because the two agree in the default profiles. The plan does not ask for a test here. From S8 a mismatch is a compile error in one direction only (checks and stats on, `imp_rt_count` missing). Optional: a host test in S8 that `imp::stats` counts something under `debug_assertions`.
5. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/Cargo.toml:5-7: "This is the version that was tested" says how the choice was reached, which doc/conventions.md excludes from comments. Suggested: "Older versions are untested."

Side effect: my separate build directory filled the /tmp quota during the review. I deleted it and reran the affected checks. Two files I did not create, `st.ll` and `st.opt.ll`, are still in /tmp/claude-1000/s/539705479471/scratchpad. The repository is unchanged.

### F1 2026-12-26

Verdict: changes needed (one wording fix to S8's text; the rest of F1 is done)
Tests: scripts/test.sh: 481 passed, 0 failed. No pre-existing failures seen. I did not run `cargo test --workspace`.

Checked:
- **(1) Timings:** I ran the logged packages and test flags 10 times in release, plus a `time_` name filter. Differences from the log are within about 2%, well inside the 10% limit. "Within 1.5%" is gone from the log. The rule to time S1's code again is in the test plan.

| Test | My median | My range | Logged median |
|---|---|---|---|
| `naive_matmul` | 109.8 ms | 109-111 ms | 111 ms |
| `transpose_matmul` | 158.4 ms | 154-162 ms | 161 ms |
| `stencil` | 165.2 ms | 165-169 ms | 167 ms |

- **Allocations:** `scripts/allocs.sh` still gives 62 and 47, with the same rows per function as the log. I did not re-measure peak RSS.
- **(2), (3), (5):** S7a's text and file list, the test plan and the `rust-version` comment are updated as F1 asks.
- **(4):** S8 is updated as F1 literally asks, but see finding 1.
- **Scope:** F1's own files are the two it lists. The other changed files belong to S1, and the untracked `resources/TFP27_slices.pdf` is cited by the Design. The log lists no deviations, and I found none.

Findings (most severe first):
1. [severity: test] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md:569-571 (S8): the new host test cannot catch the problem it was added for.
   - **It can pass without IMP counting.** "`imp::stats` counts something" is satisfied by the host side alone, because `allocated` includes arrays created by the host. In the listed file, the `matrix` helper (/home/jordy/Documents/imp-lang/examples/matmul/src/main.rs:20) starts with `ImpArray::vec`. That one array makes `allocated` non-zero even if IMP's code counts nothing, which is what Q10 rules out.
   - **The default profiles do not expose a mismatch.** `PROFILE` and `debug_assertions` agree there, so reverting `build.rs` to `PROFILE` would still pass.
   - **No required run includes it.** `scripts/test.sh` covers only `imp_lang` and `imp`, and S8 is not marked (W).
   - **Suggested text for S8:** "a host test under `debug_assertions` calls `imp::stats::reset()` after making its inputs, calls an IMP function that builds an array, and sees `allocated` > 0. It also passes with `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo test --release -p matmul`." Also mark S8 (W).
2. [severity: nit] same file, lines 506-508 (test plan): "S1's code is timed again next to the later step" does not say where that code comes from. By S7b the tree has moved on, S1 is uncommitted today, and agents may not check out or stash. Suggested fix: record S1's commit in the log once the user has committed it, and say that the user provides the second checkout.

### S2 2026-12-26

Verdict: pass (three optional nits)

Tests: `scripts/test.sh`: 481 passed, 0 failed, no pre-existing failures. `cargo test -p matmul -p stencil` passes in debug and release. The `imp_lang` build gives no warnings.

"Done when" is met:
- **No `.shape` function is emitted.** I checked the IR of `matmul`, `stencil`, and my own programs with nested dry runs, a conditional, and a tuple-returning callee. Every call in dry mode goes to a `.dry` clone.
- **All the names the step lists are gone.** `CloneKind`, `shape_var`, `shape_position`, `store_shape`, `Cx::shape_t`, the `shape` arguments and `FunGen::shape_of` are removed. The `shape_of` left in clone.rs is an unrelated test helper.
- **The dry-run tests pass.** The JIT tests still check the same result shapes.
- **Representation is right.** A `.dry` clone has the original's signature, and its result now goes through `represent_as` in both UDFs and wrappers.
- **Nothing unplanned changed.** The `//!` headers and `///` docs match the code, and no comment refers to the design doc.

Findings (most severe first):
1. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/tests/codegen/llvm/nested_dry_run_and_conditional_use_dry_clones.out: the case says it covers a branch that calls a `.dry` clone and a dry run nested in `inner`'s clone. It only matches the calls of `inner.dry` and `pick.dry`, which come from normal bodies' dry runs. Nothing checks the `id.dry` calls inside `inner.dry` and `pick.dry`. A clone that wrongly called `id.body` would pass this case, and also its JIT test, because `id` behaves the same in both modes. The IR is correct today. Suggested fix: add fragments, in output order, for `define ... @IMP_inner__i32_d0_s.dry(` then `call ... @IMP_id__i32_d0_s.dry(`, and the same for `pick`.
2. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/tests/codegen/llvm/dry_clones_where_needed.imp:1: "only the clones so reached are requested" is no longer checked here, since the only negative line is `.shape`. Suggested fix: add `{{!}} @IMP_f__i32_d0_s.dry` to the `.out`, or drop the claim.
3. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/tests/codegen/llvm/dry_run_through_a_wrapper_calls_its_clones.imp:1-2: "calls the same clone of the UDF it picks: both for ..." is left over from when there were two kinds of clone. Suggested text: "calls the `.dry` clone of the UDF it picks, both for `mk(a)` and for the `mk(a)` inside `id`."

Log deviation: S2 lists the renaming of two golden cases, and no answered question covers it. It follows directly from removing `.shape`, and the plan names that test directory, so I see no need for a design question. The user only needs to know about it.

Design: no new problem. A dry run now also computes the data of its one cell, which Q15 accepts.

### S3 2026-12-26

Verdict: changes needed (small: one docs fix, plus approval of two recorded deviations; no bugs found)
Tests: `scripts/test.sh`: 481 passed, 0 failed. No pre-existing failures.

I compared every converted test in /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs and clone.rs with HEAD. No assertion was lost or weakened. The `set` and `reshape` tests still check that the argument is unchanged and has its own buffers: `lend` gives the buffers back at the end of the call statement, so a thunk that returned them would still cause a double free. The temporaries behind `arr` and `lend` live until the call returns. Fundef, clone and test_jit no longer differ from HEAD outside S1/S2/S3 work.

Findings (most severe first):

1. [severity: design] doc/design/reference-counting.md, S3 log, deviations (1) and (2): neither has a matching answered question, and the log template says the user must approve deviations before check.
   - (2) misses the literal "Done when". `boxed_scalar_is_freed` and `empty_array_is_freed` (fundef.rs:2304-2338) still use `ImpArrayRaw` and hand-written array signatures, although neither needs a malformed array. The reason given is sound: `call!` does not expose the raw data pointer.
   - Consequence: S6 changes this ABI, so these two signatures must be changed by hand there, and `assert_data_freed` must be rewritten or replaced by S5's `release` unit tests.
   - Fix: get the user's approval, extend S3's "Done when" with "or needs the raw buffer", and name the two tests in S6.

2. [severity: docs] imp_lang/src/codegen/llvm/test_jit.rs:4-5: the header says that tests call the thunks "through the host ABI with `call!`, which is the one place that writes it down". That is not true.
   - fundef.rs still has 60 `j.get::<...>` lines. Nearly all are scalar-only signatures; the exceptions are the two tests in finding 1.
   - The scalar ABI does not change in S6, so leaving those tests alone is reasonable, but the header should say so.
   - Fix: for example "Tests call thunks that take or return arrays or tuples with `call!`, the one place that writes down how those are passed; scalar-only thunks may also be called through `Jit::get`." S4 still has to convert dispatch, tensor, fold and while_ before this holds.

3. [severity: nit] test_jit.rs:75-82: `call!` wraps the `unsafe` `Jit::get` and call, so it looks safe, but nothing checks the argument and result types against the thunk.
   - A forgotten suffix (`5` for a `usize`) or a wrong `-> arr T` compiles and is undefined behaviour. The doc says "a number needs its suffix" but not what happens otherwise.
   - The argument expressions are also evaluated inside the macro's `unsafe` block, so an unsafe operation in an argument needs no `unsafe` of its own.
   - Fix: add one sentence, "Nothing checks these types against the thunk; a mismatch is undefined behaviour", and bind the arguments before the `unsafe` block if that stays simple.

4. [severity: nit] test_jit.rs, the `(arr A, arr B)` result arm: no S3 test uses it, so its layout is untested. It is what `dup` will need. Keep it only if S4 or S6 uses it.

Note on later steps: once `clone()` shares the buffer (S7a), `lend a` and `arr a.clone()` become the same thing. `lend` and `Lend` can then be removed, and no later step mentions that.

Disclosure: I ran `touch` on /home/jordy/Documents/imp-lang/imp_lang/src/lib.rs to force a rebuild. I should not have done that in a read-only review. Only its modification time changed; its content is the same as in HEAD.

### S4 2026-12-26

Verdict: pass. S4 meets its "Done when"; the findings below are small and can go into F2, except finding 1, which should be settled before S6 starts.
Tests: `scripts/test.sh`: 481 passed, 0 failed. No pre-existing failures.

What I checked:
- `ImpArrayRaw` is gone from the test modules of dispatch.rs, tensor.rs, fold.rs and while_.rs. The remaining matches are `%ImpArrayRaw` in non-test docs and one comment in fold.rs.
- I compared every converted call with its old signature by reading the diff. Argument order, scalar types and result types agree. The `u8` that checks the raw `bool` byte in a tuple result is kept.
- The number of `#[test]`/`#[case]` and assert lines per module is the same as in HEAD. No expected value was weakened.
- rustfmt is clean on the four files and test_jit.rs.
- The log lists no deviations for S4, and I found none. The non-test changes in dispatch.rs and the `.shape` to `.dry` comment fixes in tensor.rs belong to S2.
- S4 adds no compiler behaviour, so I ran no Design examples.

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fold.rs:343-374, and S6's file list in the Plan: `frame_overflow_aborts` passes a pointer to its own `Raw { len, dim, shp, data }`, a second hand-written copy of the thunk ABI. S6 makes thunks take a descriptor pointer (`{ count, len, dim, data, ... }`), so this struct will then be read with the wrong layout, which is undefined behaviour in the test. S6's files name only `{fundef,rt,test_jit}.rs` under codegen/llvm, not fold.rs. Fix: add fold.rs to S6's files. Preferably also move the malformed-array helper into test_jit.rs, so that the ABI really is written down once.
2. [severity: docs] F2, item "S3 (4)" in /home/jordy/Documents/imp-lang/doc/design/reference-counting.md: it says to remove the `(arr A, arr B)` result arm of `call!` if no test uses it after S6. S4 now uses it at dispatch.rs:633 (`tuple_result_through_a_wrapper`). Fix: drop that item.
3. [severity: docs] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs:897-899: the comment says "dropping the result frees them, which aborts on a stack pointer". Today `ImpArray::from_raw`, called inside `call!`, copies the buffers and frees them at once; dropping the result only frees Rust `Vec`s. The sentence becomes true when `ImpArray` is a counted handle (S6). Fix: write "taking the result over frees them", or leave it and recheck it in S6.
4. [severity: nit] dispatch.rs:409-421, tensor.rs:573-580, fold.rs:180-192: `parts` and `array` are defined three times, and `array` only renames `ImpArray::new`. Fix: put one generic `parts` in test_jit.rs, and call `ImpArray::new` directly.

S3's open finding about `call!` (nothing checks its types against the thunk) now covers these four modules too. It is no worse than the old hand-written signatures.

### S5 2026-12-26

Verdict: pass (no bugs; three small findings that fit in F2 or S6/S8)
Tests: `scripts/test.sh`: 484 passed, 0 failed. `cargo test -p imp --release`: 30 passed. No pre-existing failures.

Extra check, because the log says deallocation itself is untested (no miri): the three `desc` tests pass under nightly AddressSanitizer with leak detection, with no leaks or bad frees. So does a test I added in a scratch copy, for a 64-byte-aligned element type with spare capacity. The `Vec` layout passed to `dealloc` was checked by reading only, since ASan would not necessarily catch a wrong size.

Findings (most severe first):
1. [severity: test] /home/jordy/Documents/imp-lang/imp/src/desc.rs, tests: no test fails if `release` stops freeing the data buffer. In a scratch copy I removed both the `free(data)` and the `imp_rt_free_vec` call, and all three tests still passed; only LeakSanitizer noticed. `malloced_buffer` is the weakest: it asserts only the empty shape, not even `vec_bytes == 0`, which selects the `free` path. The "Done when" is met literally, but the core behaviour is unguarded until counters exist. Suggested fix: assert `vec_bytes == 0` in `malloced_buffer` now, and add to S8 that these three tests check `live()` and `live_buffers()` return to their old values.
2. [severity: design] /home/jordy/Documents/imp-lang/imp/src/desc.rs:46: `Desc::new` is a safe `pub fn` in a public module, but "The product of `shp` must be `data.len()`" is not checked. `Desc::new(&[2, 3], vec![1i32])` is accepted. Once S6 hands descriptors to IMP code, which trusts the shape, this is an out-of-bounds access. `ImpArray::new` has a `debug_assert_eq!` for this today, and S6 rewrites that file. Suggested fix: put the `debug_assert_eq!` in `Desc::new`, so that every constructor is covered, or make sure S6 keeps it in `ImpArray::new`.
3. [severity: nit] /home/jordy/Documents/imp-lang/imp/src/desc.rs:27-37: `vec_bytes` and `vec_align` have no field docs, although `vec_bytes == 0` decides which allocator frees the buffer. The module header explains it, but the field is where codegen authors will look in S7a. Suggested fix: one `///` line each, also saying that `vec_align` is unused when `vec_bytes` is 0.

Checked and fine:
- The field order matches decision 7, and the shape starts directly after the header.
- `new` takes the `Vec`'s buffer without a copy and records its capacity in bytes and its alignment. An empty `Vec` is dropped and gives a null pointer. Rank 0 works.
- `release` frees the buffer before the descriptor, and `free(null)` is harmless.
- `imp_rt_free_vec` has decision 8's signature. Its IR attributes and its place in `IMP_RT` are planned for S10.
- Only the three planned files changed under `imp/`, nothing uses the module yet, and the comments stand alone. The log lists no deviations, and I found none.

### S6 2026-12-26

Verdict: changes needed (one missing "Done when" test, plus stale docs; no bug found in the code)

Tests: `scripts/test.sh` 485 passed, 0 failed. `cargo test --workspace` (debug) has no failures. I did not rerun the workspace tests in release.
I also built a scratch host crate against the real generated Rust, in debug and release, looping 1000 times. It covers `id(a.clone())`, `id(id(a))`, dropping one handle before reading the other, rank 0, empty `[0,3]`, a `Vec` with spare capacity, `@shapeA`, a boxed scalar result, an overload with a scalar UDF, tuple results, an empty comprehension, and `Err(NoMatchingUdf)`. All results are correct. The debug binary is also clean with libasan preloaded. That only intercepts malloc/free, since the code itself is not instrumented.

Findings (most severe first):
1. [test] "Done when: ... also a new one for `id(a.clone())`" is not met, and the log does not mention it.
   - The only new test since S5 is `clone_copies_the_data` (/home/jordy/Documents/imp-lang/imp/src/array.rs), which never calls IMP. No JIT or host test returns an argument that was cloned. The `arr a.clone()` calls in fold.rs:338 and while_.rs:171 return fresh arrays.
   - This is the case the step singles out: if `clone()` shared the buffer now, the host would free it twice.
   - Fix: a JIT test in fundef.rs with `fn id(i32[d:s] a) -> i32[d:s] { a }`. Call it with `arr a.clone()`, check the result, drop it, then check that `a` still reads correctly.
2. [docs] Two golden cases describe the old ABI and contradict their own `.out` files:
   - /home/jordy/Documents/imp-lang/imp_lang/tests/codegen/ffi/array_result_through_out.imp:1: "passed by pointer; an array result comes through `out`".
   - /home/jordy/Documents/imp-lang/imp_lang/tests/codegen/ffi/aud_result_through_out.imp:1: "also uses `out`".
   - Fix: rewrite both comments, and rename the cases (e.g. `array_result_by_value`), since no `out` is left in them.
3. [docs] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/names.rs:12 and :41 still say that an array field of a tuple struct is an `ImpArrayRaw`. It is now an `ImpArray<T>`, one descriptor pointer. Fix both.
4. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/common/ty.rs:185-192: `Type::rs_str` returns `"ImpArrayRaw"` for a non-scalar. Its only remaining caller (ffi.rs:134) has already checked that the type is a scalar, so that branch is dead and names the wrong type. Fix: use `param.ty.base.rs_str()` in ffi.rs, or its `rust_type` helper for both cases, and delete `Type::rs_str`.
5. [nit] /home/jordy/Documents/imp-lang/TODO.md:10 explains the `dup` double free through `ImpArray::from_raw`, which no longer exists. The two results are now two descriptors with the same data buffer. The entry goes away with S13 or S16, so a one-line correction is enough.
6. [design, for later steps] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/test_jit.rs, `lend a`: it passes a bit copy of the handle without taking a reference. This is safe only while IMP frees nothing. Once thunks or owned parameters release their arguments (S13/S14), every `lend` becomes a use after free. S4's log notes that `lend` becomes redundant in S7a, but no step removes it. Fix: add "replace `lend a` by `arr a.clone()` and remove `lend`" to S7a.
7. [process] S6's log lists five deviations, and none has a matching answered question. (1), (3), (4) and (5) look harmless. (2) touches files outside the step's list (`llvm.rs`, `type_infer.rs`); both edits are forced by the ABI change. They need the user's approval, like S3's.

Checked and fine:
- The thunk's IR matches `#[repr(C)] Desc`: field order, and the extents directly after the six-word header.
- `@shapeA` copies the shape, so no result points into the argument's descriptor.
- A null shape is only copied with length 0.
- `NoMatchingUdf` and `unwrap_scalar` drop their arguments.
- `ImpArray` holds a `NonNull`, so it is neither `Send` nor `Sync`.
- `dup` is still a double free and arguments are leaked, both as the step says.

Findings 1 to 5 fit in F2.

### F2 2026-12-26

Verdict: pass
Tests: `scripts/test.sh`: 486 passed, 0 failed. `cargo test --workspace` (debug) exits 0, and `cargo fmt --check` is clean. No pre-existing failures seen. I did not run release tests; F2 is not marked (W).

I checked all 14 findings of F2 against the code:
- **S6 (1):** `result_of_a_cloned_argument` (`/home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs`, about line 2350) calls `id` with `arr a.clone()`, checks the result, drops it and re-reads `a`. From reading, it should fail if `clone()` shared the buffer in this step, because the buffer would be freed before the read and again when `a` drops. I did not mutate the code to confirm.
- **S2 (1), (2), (3):** I compared the golden files with the full IR.
  - The `id.dry` calls inside `inner.dry` and `pick.dry` are matched in order.
  - `{{!}} @IMP_f__i32_d0_s.dry` is checked against the whole output, and the name matches the real mangling, so the check is not vacuous.
  - The wrapper comment has the requested text.
- **S3 (2), (3):** The `test_jit.rs` header and the `call!` doc are as asked. Arguments are bound before the `unsafe` blocks that look up and call the thunk.
- **S4 (3), (4):** The `tensor.rs` comment is rechecked (see finding 1). There is one generic `parts`, and the `array` helper is gone.
- **S5 (1), (3):** The `vec_bytes == 0` assertion and both field docs are in `imp/src/desc.rs`.
- **S6 (2) to (5):** Both golden cases are renamed with matching comments. `names.rs`, `ty.rs`, `ffi.rs` and `TODO.md` are updated, and nothing still refers to the removed `Type::rs_str` or the old case names.

The log lists no deviations, and I found none. The working tree mixes S1 to F2, so I could not separate F2's diff and can only say that I saw nothing unplanned in the files I read.

Findings (most severe first):
1. [severity: nit] `/home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs`, doc comment of `empty_iv_returned_from_a_function` (about line 895): it says of both `ivs` and the `.dry` clone in `none` that "dropping the result frees it, which aborts on a stack pointer". That holds only for `ivs`. The array that `none` returns is its own buffer, and the host never drops the clone's `iv`. For the clone, only the IR check (no `%iv_shp`, no `[1 x i64]`) shows that the data is on the heap. Suggested fix: attribute the drop to `ivs` and the IR check to both. This need not block the step.

### S7a 2026-12-26

Verdict: pass (one question to put to the user, plus small text fixes; no code bug found)

Tests: `scripts/test.sh` 486 passed, 0 failed. `cargo test --workspace` passes in debug and release. `scripts/allocs.sh`: matmul 63, stencil 48 (S1: 62 and 47). No pre-existing failures seen.

"Done when" is met:
- All tests pass.
- `result_of_a_cloned_argument` checks that the thunk returns the same descriptor: the shape pointer is equal, and the shape lies inside the descriptor.
- `clone_shares_the_data` checks the shared data pointer.

Extra run: I linked the generated IR to a small C host at -O0 and -O2. The C host was built with ASan and checked frees at the boundary; the IMP code itself was not instrumented. All results were correct, each with count 1. Cases:
- `iv < []` returning `iv` through a call, and nested in itself
- an outer `iv` (null `desc`) as the value of an inner `jv < []`
- a run-time length `iv`, also with an empty frame
- a tuple of the argument and `@shapeA`, a scalar cell boxed through `id`, and a dry run

By reading, I found no path where a null `desc` reaches a thunk result, a tuple field or `store_desc`: cells are copied out, and an uncovered space goes through the dry run first.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, log entry S7a, deviation (1): it says a boxed scalar "needs two allocations, as before". That is wrong. Before this step, `represent` made only the data buffer (`shp` was null), so it was one allocation; now it is a descriptor plus the data. This also affects scalars boxed only to be read by array primitives, bounds and folds, until decision 14's views exist. S7b compares timings and counts with S1, so a wrong baseline claim could hide the cause of a difference. Fix: correct the sentence, and say which step adds the views (S14 names decisions 13-15; S7b does not mention them).
2. [severity: docs] Same entry: neither S7a deviation has a matching answered question. Q16 covers only S3 and S6. Deviation (1) is a real choice (views now or in S14); (2) only concerns the file list. Fix: ask the user and record the answer.
3. [severity: docs] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs:1972: the comment still says "would be loaded as an `%ImpArrayRaw`". That type is no longer in the IR. Fix: `%ImpArray`.
4. [severity: docs] /home/jordy/Documents/imp-lang/TODO.md, the `dup` entry: "one descriptor with count 1 twice" covers only `dup(a)`. Since `clone()` now shares, `dup(a.clone())` gives three handles on a count of 2, so the caller's own `a` can dangle too. This is a known limitation until S13, but it now reaches an array the host kept. Fix: say "twice for one reference", and mention the kept `a`.
5. [severity: test] The unchanged descriptor is tested only for a single array result. `store_tuple` has its own code path (fundef.rs, about line 944), and no new test checks identity there. Fix: a JIT test with `fn f(i32[n] a) -> (i32[n], i32) { (a, 1) }` that compares `shape().as_ptr()`.
6. [severity: nit] The helpers `raw`, `raw_of`, `raw_shape` and `load_raw` now build or read an `%ImpArray`, while "raw" in `imp` means the four-field `ImpArrayRaw`. Rename them in S7b, or leave them on purpose.
7. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs, doc of `alloc_cells`: rewrap it; a short line is left in mid-sentence.

Unplanned changes: only `llvm.rs` (header) and `TODO.md`, both logged and reasonable. `clone.rs` was listed but needs no change, since it goes through `set_iv`.

My mistake: `$TMPDIR` was unset, so one command wrote `t.imp`, `t.ll` and `err` into the repository root. I checked that they were untracked and mine, and moved them to /tmp/claude-1000/s/527943465333/scratchpad/r. `git status` shows no untracked files now, and no repository file was changed. The reviewer prompt relies on `$TMPDIR`, so set it or name a fallback.

### S7b 2026-12-26

Verdict: pass for the code. No code bug found; add findings 2-5 to F3. Finding 1 answers most of Q17 and needs the user's decision, because the 10% limit is exceeded.

Tests: `scripts/test.sh` 487 passed, 0 failed; no pre-existing failures seen. I did not rerun `cargo test --workspace`. `scripts/allocs.sh`: matmul 63, stencil 48, as logged.
"Done when" is met: tests pass, and timings and counts are compared with S1's in the log. All `iv`s except the heap one go through `set_iv`, including the dry run's. The lazy result tests `desc`. An IR dump of static, run-time length, nested and `iv < []` cases looked right, and O2 accepts the one with checks on.

Findings (most severe first):
1. [severity: design] Q17, /home/jordy/Documents/imp-lang/doc/design/reference-counting.md: the slowdown is real and comes from S7, not the machine or S2-S6. I extracted b51c3ec (plus the timing tests) and HEAD (S1-S6) with read-only `git archive` into the scratchpad. I ran all three builds interleaved, 10 rounds, median best-of-5:

| Test | S1 | S6 | now | now / S1 |
|---|---|---|---|---|
| naive_matmul | 110 ms | 110 ms | 131 ms | +19% |
| transpose_matmul | 158 ms | 157 ms | 189 ms | +20% |
| stencil | 166 ms | 165 ms | 199 ms | +20% |

   The log's own S7a column puts it in S7a; I did not time S7a separately. No checkout from the user is needed.
   Most of it is page faults on leaked memory. From S6 to now, peak RSS and minor faults both grow by about 25% (naive 465 to 580 MB, stencil 682 to 850 MB). Of the extra process time, roughly three quarters or more is system time; user time grows about 10%. The likely reason is that a vector's leaked shape was 8 bytes and its descriptor is 56.
   So freeing in S14 should recover much of it, but that is a prediction. Suggested: record these numbers in the log, and ask the user to accept the excess until S14, with S14's timing as the real gate. If S14 is still over 10%, look at the user-time part.
2. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs:955: `empty_iv_returned_from_a_function` asserts that the IR has no `%iv_shp`. This step renamed that alloca to `iv_desc`, so that half of the assertion can never fail. `[1 x i64]` still catches stack data, but not a stack descriptor with heap data. For `ivs` the drop aborts anyway (I tried it), but the `.dry` clone has only this IR check. Fix: check for `%iv_desc`.
3. [severity: test] No test covers what this step adds. In a scratchpad copy I made `set_iv` store a null `desc` again: all `imp_lang` tests still pass, including the new `index_vector_through_a_call`. Nothing reads `iv`'s descriptor until counting starts, so a mistake would first show in S13/S14. Fix: a golden case in `imp_lang/tests/codegen/llvm/` that matches the `%iv_desc` alloca, its count of 1, and its use as field 4 of the `%ImpArray`.
4. [severity: docs] F3 leaves out S7a's finding 2: S7a's deviations have no answered question, since Q16 covers only S3 and S6. S7b's deviation (`llvm.rs` header beyond the file list) has none either. It is harmless, but ask for all of them in one question.
5. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/rt.rs:23: the doc of `array_type` says "`desc`, if it has one". After this step every array value has one; only the unallocated result slot in `tensor_of_cells` is null. Fix: say that.

Unplanned changes: only the `llvm.rs` header, which is logged and matches the code. Already listed in F3 and still open, so not repeated: the `%ImpArrayRaw` comment at fundef.rs:1972, the `raw*` helper names, and the `alloc_cells` doc.

No repository file was changed. The mutations ran in /tmp/claude-1000/s/527943465333/scratchpad/now, whose tensor.rs still holds one, so do not reuse that copy. The timing binaries are in /tmp/claude-1000/s/527943465333/scratchpad/bin (`s1-*`, `s6-*`, `now-*`; run with `--ignored --nocapture --test-threads=1`). `$TMPDIR` is still unset for the reviewer, so I used the scratchpad.

### F3 2026-12-26

Verdict: pass (two optional nits)
Tests: `scripts/test.sh` 488 passed, 0 failed. `cargo test --workspace` passes in debug and release, and `cargo fmt --check` is clean. No pre-existing failures.

All ten F3 findings are fixed:
- S7a (1): the log entry now says one allocation before S7a and two after, and that S14 adds the views.
- S7a (3), S7a (4), S7a (7), S7b (1), S7b (2) and S7b (5): the text matches the code. `%iv_desc` is a real name in the IR. The only null `desc` I found is the unallocated result slot in `tensor_of_cells`.
- S7a (5): I tested `tuple_field_of_a_cloned_argument` by making `store_tuple` build a new descriptor in a scratch copy. The test fails, as it should.
- S7a (6): no use of `raw`, `raw_of`, `raw_shape` or `load_raw` is left in codegen.
- S7b (3): in the scratch copy, the new golden case fails when `set_iv` builds its value with a null `desc`, and also when the count is 2.

Findings (most severe first):
1. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/tests/codegen/llvm/stack_descriptor_of_an_index_vector.out:6: the case matches the `insertvalue ... ptr %iv_desc, 4`, but not that this value is stored in `iv`'s slot. If `set_iv` still calls `finish_array(desc, ...)` but stores another `%ImpArray` with a null `desc`, the case passes (I tried it). That mutation is contrived, and the plain null `desc` is caught, so "Done when" is met. Optional fix: capture the value, `%{{$v:[0-9]+}} = insertvalue ... ptr %iv_desc, 4`, and add a fragment that matches the `store %ImpArray %{{$v}}, ptr ...` into `iv`'s slot.
2. [severity: nit] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, F3 log entry: its one deviation (`1i32` instead of the plan's `1`) has no matching answered question. It only corrects the plan's snippet, where `1` would be a `usize`, and the test's purpose is unchanged. A quick confirmation from the user is enough.

Outside F3 (a leftover of S6, not in this diff): /home/jordy/Documents/imp-lang/imp_lang/tests/codegen/ffi/one_udf_family.imp:2 still says "binds the array raw and calls through `out`". An array result has no out-pointer since S6. F2's S6 (2) fixed the same wording in two other cases but missed this one.

I found no design-level problems in this step. The repository is unmodified; the mutations were made in a copy under /tmp/claude-1000/s/527943465333/scratchpad/m.

### S8 2026-12-26

Verdict: pass (no bugs; one docs fix, one confirmation and one nit)
Tests: `scripts/test.sh` 490 passed, 0 failed. `cargo test --workspace`: 642 passed in debug, 635 in release. `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo test --release -p matmul`: 7 passed, including `imp_counts_its_arrays`. `cargo fmt --check` is clean.

"Done when" is met. Beyond the suites: in IR with `--stats` for `iv < []`, a run-time length `iv`, a dry run and a boxed scalar, every `imp.alloc` call is followed by a buffer count, except the one inside `imp.desc`, which counts an array. Without the flag, `imp_rt_count` does not appear. Four mutations of `imp` in a scratch copy each fail its tests. Mutations of the codegen side were not run, for lack of space in `/tmp`.

Findings (most severe first):
1. [severity: docs] README.md:118-119: `flags` is described as a list of `checks` and `debug_print`, without `stats`. Fix: add `stats` and `--stats`.
2. [severity: docs] Decision 12 and the S8 log entry: the deviations have no answered question. Decision 12 counts every non-null `imp.alloc`, but the code leaves out descriptors. The code looks right, since `live()` covers them, and S10 and S14 build on it: `imp.release` must count `ArrayFreed` for the descriptor and `BufferFreed` only for the data. Fix: the user confirms, and decision 12 is reworded.
3. [severity: nit] `//!` lines over 100 columns: build.rs:5, codegen/llvm/rt.rs:3, codegen/ffi.rs:67.

Unplanned changes: codegen/llvm.rs, codegen/llvm/fundef.rs, tests/golden.rs, scripts/run.sh, doc/architecture.md and two golden cases. All are needed, and the log names them.

### S9 2026-12-26

Verdict: pass. No code bug found. Finding 1 is worth adding to F4; the others are small.

Tests: `scripts/test.sh` 490 passed, 0 failed. `cargo test --workspace` passes in debug (642) and release (635), as logged. `cargo fmt --check` is clean. No pre-existing failures.
"Done when" is met. On a seven-function program, `-b refcount` prints the same text as `-b optimise`, which is right while everything is borrowed. Decision 1 and the S9 half of decision 2 hold. `RefCounting::params` is set again for every fundef.

No mutation testing: `/tmp` was at its quota, so findings 1 to 4 come from reading and grep.

Findings (most severe first):
1. [severity: test] imp_lang/src/ast/validate.rs:124: nothing tests the new `ownership` rule. `Ownership::Owned` is constructed nowhere, so the scalar half never fires and `own ` (ast/node/fundef.rs:173) is never printed. Fix: two `should_panic` tests on a hand-made `Program<Counted>`.
2. [severity: docs] CLAUDE.md: the layout says the flat form is generic over `Untyped` → `Typed`, and its phases have no `refcount`. No step lists this file. The matching gaps in doc/architecture.md and doc/glossary.md:63-67 are planned for S16. Fix: add CLAUDE.md to S16's files, and consider updating architecture.md in F4.
3. [severity: docs] S9 log entry: the deviation (files beyond the step's list) has no matching answered question.
4. [severity: nit] Doc comments over 100 columns: ast.rs:8, ast/rebuild.rs:7, ast/validate.rs:28, ast/node/fundef.rs:159 and :224. Fix: rewrap.

Design: no new problem. For S11: `rebuild_ownership` does not say which fundef it is for; the pass can take the id from `n.vars.owner()` in `rebuild_fundef`.

Unplanned changes: `ast.rs`, `ast/node/{closure,while_}.rs`, `lower.rs`, `resolve_dispatch.rs` and `dead_code_removal.rs`, all needed for the new slot or header updates, and all logged.

### S10 2026-12-26

Verdict: pass. No code bug found. Findings 1 to 3 are missing tests worth adding to F4.

Tests: `scripts/test.sh` 502 passed, 0 failed. `cargo test --workspace` passes in debug (654) and release (644). `cargo fmt --check` is clean. Of 12 mutations run against `cargo test -p imp_lang` in a copy, 5 were caught and 7 survived (findings 1 to 4).

`imp.release` does what `Desc::release` does; two extra JIT tests (an empty host array, a shared `Vec` with spare capacity) balance. The `memory` attribute is true. `visit_consume` is called for exactly the five uses of decision 4, and walk order is unchanged. `counted place` rejects a scalar variable, a whole tuple, a scalar component and a missing component.

Findings (most severe first):
1. [severity: test] ast/visit.rs, `consuming_uses_go_through_visit_consume`: `While::init` is not covered, and changing it back to `visit_use` (ast/node/while_.rs:52) passes every test. S11 and S13 rely on this mark.
2. [severity: test] codegen/llvm/rt.rs, `define_release`: (a) removing either call of `free` passes every test, because the counters see the count and not the call; S14's leak assertion has the same blind spot. (b) Nothing releases an empty host array through the IR, so removing the null test survives too.
3. [severity: test] ast/node/ref_count.rs, `a_tuple_component_prints_and_validates`: only `release t.0;` is checked, not `retain t.0;`.
4. [severity: test] ast/node/ref_count.rs: `walk_mut` and `clone_fresh` are untested.
5. [severity: docs] S10 log entry: its deviations have no answered question. Fix: add S10 to Q20.
6. [severity: docs] codegen/llvm.rs:6-9: the header omits `free`, `imp_rt_free_vec`, `imp_rt_count` and `imp.release`.

Design: for S12, `counted place` accepts `release x;` where `x = t.0`, although `x` is only another name for `t.0`. The balance check must map `x` to `t.0` or reject the statement, or one reference could be released under both names.

Unplanned changes: `validate.rs`, `llvm.rs`, `refcount.rs`, `resolve_dispatch.rs` and `dead_code_removal.rs`. All are logged and needed, except `llvm.rs`, which is a header update.

### S11 2026-12-26

Verdict: pass. No code bug found. Finding 1 is a gap in the Design/Plan that must be settled before S13/S14 (Q22). Findings 2 to 4 are missing tests for F4.

Tests: `scripts/test.sh` 502 passed, 0 failed. `cargo test --workspace` passes in debug (654) and release (644). `cargo fmt --check` is clean. Of 23 mutations run against the golden test in a copy, 16 were caught and 7 survived (findings 2 to 4). The unit tests were not run on the mutants.

The claim that inference may follow only a parameter's own `VarId` holds. The fixpoint starts from borrowed, only grows, and revisits tail calls. 34 extra fundefs came out right, and that program also passes `codegen::llvm`.

Findings (most severe first):
1. [severity: design] Decisions 4, 6 and 13, and the insertion rules: a tail call that passes an array for a surely-scalar parameter still holds one array per step, in the caller and in a wrapper. S11 does what the plan says. Suggested fix: release the array before the call, once the scalar is loaded.
2. [severity: test] tests/refcount/tail_calls.imp: no non-tail recursive call with a new array; applying the tail rule to every call passes all golden cases.
3. [severity: test] tests/refcount/tail_calls.imp: every tail call is in the `else` of a single `Cond`. Skipping `then`, not following a nested `Cond`, and looking only at the last statement all survive.
4. [severity: test] tests/refcount/: ignoring wrapper calls in the call graph survives, and so does ignoring calls inside comprehensions and closures.

F4: S10 (1) is partly covered now: changing `While::init` back to `visit_use` fails `consuming_uses`. The unit test and its doc still lack it.

Deviations: none logged, none found. The changed files are those of the step.

### S12 2026-12-26

Verdict: pass. No unbalanced program found that the check accepts, and no program from the insertion rules that it rejects. Finding 1 (missing tests) should go into F4 before S13 relies on the check.

Tests: `scripts/test.sh` 523 passed, 0 failed. `cargo test --workspace` passes in debug (675) and release (665). `cargo fmt --check` is clean.

Completeness and soundness, with a throwaway `insert` that follows the insertion rules, in a scratch copy: the check accepted all 230 compilations of `cargo test --workspace` and 27 extra fundefs, and rejected all 7647 variants with one `retain` or `release` deleted, doubled or flipped. Two `debug_print` tests failed in the copy, because the harness's panic messages land in the stderr they compare.

Hidden reads (decision 5) are right, and the check agrees with decision 13. Of 32 mutations of `balance.rs`, 16 were caught and 16 survived; three survivors do not weaken the check.

Findings (most severe first):
1. [severity: test] ast/balance.rs:318: many rules can be dropped without a failing test. (a) `check_given_up` in `nested` and `branch`. (b) Consuming `init` or `neutral` after the closures. (c) Checking reads at the operand instead of after the statement's consuming uses. (d) `need` in `Retain`. (e) The reads of `lb`, `ub`, `Fold::arr` and `debug_print`. (f) A call through a wrapper where only a later UDF owns the parameter. (g) An operand that is another name for a component, and a tuple with a scalar component.
2. [severity: test] ast/balance.rs:550 and the other `should_panic` tests: they check the place and the kind of error, but not the rule's name or the fundef.
3. [severity: nit] ast/balance.rs:249: the loop over `places(n.cond)` never does anything, since a condition is surely a `bool` scalar.
4. [severity: docs] S12 log entry: its deviations have no answered question. Fix: add S12 to Q20.

Design: no new problem. The check does not test that a `release` comes directly after the last use, so a late one (for example after a tail call) passes. S13's golden cases must cover that.

Unplanned changes: only `ast.rs`, as logged.

### F4 2026-12-26

Verdict: pass. No code bug found, no mutation left behind, and every listed finding is fixed except S8 (2), which stays open for Q20. Finding 1 is a missing test worth adding before S13; the others are optional.

Tests: `scripts/test.sh` 542 passed, 0 failed. `cargo test --workspace` passes in debug (694) and release (683). `cargo fmt --check` is clean.

Rewrapped comments: a word-by-word comparison with the state before F4 shows no lost or changed words.

Of 38 mutations run against `cargo test -p imp_lang` in a copy, 33 were caught and 5 survived (findings 1 to 3). Those that survived the checks of S9 to S12 are now caught, except as in findings 1 and 2. The earlier reports do not give the exact mutations, so they were rebuilt from their text.

Findings (most severe first):
1. [severity: test] ast/balance.rs, `an_operand_that_is_a_component`: S12 (1) (g) is only half covered. The test is a balanced program, so it cannot notice a use that is ignored. Two mutations pass every test: `places` returning nothing for an alias, and `visit_consume` skipping an alias. The check would then accept `release t.0; d = g(x);` with `x = t.0`, a use after free. Fix: a `should_panic` test for that program, and a balanced one that consumes `x` (`b = set(i, x, s)`, then only `release t.1`).
2. [severity: test] tests/refcount/: two survivors of S11. (a) Ignoring calls inside closures in the call graph; `each_back` covers only a comprehension body. (b) Finding the tail call only when it is the block's last statement, which differs for `let x = go(..); debug_print(c); x`. Fix: one fundef each.
3. [severity: test] ast/balance.rs, `init_captured_without_retain`: only `update` captures `init`, so consuming `init` between `cond` and `update` survives. Fix: a second case where `cond` captures it.
4. [severity: docs] F4 log entry: it says the new tests for S12 (1) (a) to (g) each failed with their rule broken. For (g) that holds only for some ways of breaking it (finding 1).
5. [severity: nit] tests/refcount/tail_calls.imp, header: "`nested` does so in the `then` of a nested `if`" follows "but not in tail position", so it can be read the wrong way. Fix: "`nested` has its tail call in the `then` of a nested `if`".

Deviations: none logged, none found.

Design: no new problem. Q20, Q21 and Q22 are still open, and Q22 should be settled before S13.

### S13 2026-12-26

Verdict: changes needed (one test comment, one missing test, docs). I found no bug in the inserted counting. Q23 should be answered before S14.

Tests: `scripts/test.sh`: 547 passed, 0 failed. `cargo test --workspace` passes in debug and release, with no pre-existing failures.
Extra checks, all under $TMPDIR:
- I wrote a host crate with 12 more functions: a tuple `while` state, an `iv` updated and returned, fold cells that escape, mixed scalar/array overloads, nested cells of a captured array, a dry run and a triple `dup`. Results are correct and identical with `MALLOC_PERTURB_` unset, 165 and 90. Temporaries still leak, as planned until S14.
- Every example passes the balance check. Stdlib is only compiled through its build script, because `stdlib.imp` does not parse on its own.

"Done when" is met: the golden for Q22's `go` has no `release` after its tail call, the goldens match, and `dup` returns two valid handles (JIT test).

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/program.rs:68: Q23 is real, and I reproduced it.
   - Program: `go(bool c, i32 x, i32[d:s] y)` tail-calls `go(c, wide(y), y)`, next to an overload `go(bool c, i32[n] x, i32[d:s] y)` that is not in the cycle.
   - Output: `_6 = go@wrapper(c, _5, y); release _5;`. That holds one array per step, against Q11. S14's "Done when" (bounded live arrays, "also through a wrapper") fails for this program.
   - Suggested answer: consume if any UDF takes a scalar there, so `.all(scalar)` becomes `.any(scalar)`. In a copy of the repo this removed the `release`, and the balance check still passed.
   - Decision 13 already makes the wrapper release an argument that the chosen UDF takes as a scalar (before the call) or borrows (after it). A UDF that borrows an array there cannot be in the cycle, because the tail-call rule would make it own the parameter. So the number of live arrays stays bounded.
   - Cost: one extra retain/release pair when the argument is borrowed or used again.
2. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/tests/refcount/wrapper.imp: no test covers `call_consumes` for a family with a scalar and an array overload. With `.all` changed to `.any` in the copy, all 455 unit tests passed and 0 of 254 golden cases failed. (The copy also reported one golden discovery error, which I did not investigate.) Add the program from finding 1 with the outcome chosen for Q23.
3. [severity: docs] /home/jordy/Documents/imp-lang/imp_lang/tests/refcount/consuming_uses.imp:3: "an array for a scalar parameter is read" is wrong since Q22: it is consumed, but does not make the caller's parameter owned. The `.out` checks only the signature of `array_for_a_scalar`. Fix the comment and pin `retain a;` directly before `scalar@wrapper(a)`. That is the only golden program where a borrowed parameter is passed for a scalar.
4. [severity: docs] /home/jordy/Documents/imp-lang/imp_lang/src/refcount.rs:29-34: the header says an array passed for a surely-scalar parameter is consumed, and that through a wrapper an argument is owned if any UDF owns it. It omits that through a wrapper the scalar rule needs every UDF to take a scalar there. State it, or the new rule after Q23. `refcount/ownership.rs` should also say that such an argument does not make the caller's parameter owned, since inference and insertion differ there on purpose.
5. [severity: docs] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/while_.rs:18-19 ("Each iteration's old state is not freed") and the limitation "Memory is never freed" in /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm.rs are false since this step: `update` owns its state, and `imp.release` frees. The plan schedules header changes for S16, but `while_.rs` is not in S14's file list, so make sure it is not missed.
6. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/ast/balance.rs:24-25: the Q22 edit left an overlong line in the `//!` header. Rewrap it.

Log check: S13's deviations are edits outside the file list (`program.rs`, `ref_count.rs`, `stmt.rs`, `ast.rs`, tests in `fundef.rs`) and two adapted tests. All are reasonable, but no answered question covers them: Q20 stops at S12. Ask the user to accept them together with Q23.

Traversal design is sound: the overrides are minimal, `alias`, `given` and `current` are reset per fundef, each `Let` is rebuilt once so SSA holds, and new comments contain no `Qn`/`Dn` or `doc/` references. The insertion and the check share `Place::of` and `call_consumes`, so the balance check cannot catch an error in either one. That is one more reason for the test in finding 2.

### F5 2026-12-26

Verdict: pass. F5's code does what Q23 asks, all eight points are met, and I found no bug in it. Finding 1 is a cost of the Q23 rule itself, and should be raised with the user before S14.

Tests: `scripts/test.sh` 549 passed, 0 failed. `cargo test --workspace` (debug) 701 passed, 0 failed. No pre-existing failures. `cargo fmt --check` is clean.
Mutations, run in a scratch copy: 9 of 10 were caught.
- Caught: `.all` for `.any`; only the first or only the last UDF checked; inference using `call_consumes`; call graph skipping closures; tail call taken from the last statement; `init` consumed after `cond`; aliases ignored (two ways).
- Survived: see finding 2.

Findings (most severe first):
1. [severity: design] /home/jordy/Documents/imp-lang/imp_lang/src/ast/node/program.rs:61 (`call_consumes`): `.any(scalar)` also applies to the usual `sel` pair, `sel(usize idx, ..)` next to `sel(usize[n] idx, ..)`.
   - Effect: every `arr[iv]` that stays on the dispatch wrapper now gets a `retain iv;` per element. I compared `-b refcount` output with `.all` and `.any`. The new `retain iv;` appears in the generic `/` of `examples/stencil/src/stencil.imp` (used by `normalize`), and in two comprehensions of `examples/mandelbrot/src/mandelbrot.imp`.
   - After S14 the wrapper also has to release `iv` per element.
   - Why it matters: the Design says that "counting must not make `sel` slow inside a comprehension" and that a borrowed argument needs no counting. These calls are not in a recursive cycle, so Q11 and Q23 gain nothing from it.
   - Scope: stencil's kernel loops did not change, since they call `sel` directly. I did not measure the slowdown, because the release half does not exist yet.
   - Suggested fix: let a mixed wrapper consume only if a UDF that takes a scalar there can reach a tail call through that wrapper within a cycle. Otherwise keep `.all`. This needs a per-family fact that insertion, the balance check and codegen share. The alternative is to accept the cost and have S14 time a rank-generic `arr[iv]` loop, since the matmul and stencil timings may not show it.
2. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/tests/refcount/wrapper.imp: nothing checks that a wrapper only reads when no UDF owns the parameter or takes a scalar there. Making `call_consumes` return true for every `Callee::Wrapper` passes all tests. Insertion and the balance check share the function, so the check cannot notice either.
   Fix: add a family `sum(i32[1] x)` / `sum(i32[n] x)` that only reads, called with an `i32[_]` parameter. Pin that no `retain` comes before `sum@wrapper(a)`. A balance test with an all-borrowed family would also do.
3. [severity: docs] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm.rs:133: "Temporaries still leak" is incomplete. Until S14, an array consumed by a call also leaks if the chosen UDF takes it as a scalar, or if a wrapper consumed it and the chosen UDF borrows it. Such an array can be a named variable or a parameter. F5 makes this more common. S14 removes the remark, so this is optional.
4. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/tests/refcount/consuming_uses.imp:4 and wrapper.imp:3: "passing it does not own it" and "It also consumes" have unclear subjects. Suggested: "passing a parameter that way does not make it owned", and "A call through a wrapper also consumes".

Done when: met. The new Q23 tests fail with `.all`, and the tests for points (6) to (8) fail with their rules broken.

Log check: the one deviation is that (6) to (8) needed no change, because the follow-up under F4 had already added those tests. I confirmed that the tests exist and work. No answered question covers this deviation (Q24 is about S13), but it changes nothing in the outcome.

Comments and headers match the code and contain no `Qn`, `Dn` or `doc/` references. The traversal overrides are unchanged in shape and still minimal. I found no unplanned changes.

### S14 2026-12-26

Verdict: pass (no bugs found; the findings are docs and nits)
Tests: `scripts/test.sh` 552 passed, 0 failed. `cargo test --workspace` passes in debug and in release (ignored timing tests aside). No pre-existing failures.

Verified:
- I traced every reference path in codegen by reading: thunk, direct call, wrapper, `.dry` clone, `Cond`, tuple, `while`, `fold`, open/closed/dry cells, both kinds of `iv`, and `@setVxAxS`. I found no leak, double free or use after free.
- Null-`desc` views only reach reading code. `imp_rt_fail` accepts their null shape, because it handles length 0 separately.
- The bounded-live-arrays test covers Q22's `go`, the `go` overload and the `b` family, as "Done when" asks.
- One run of the timing tests reproduces the log: 22.5, 32.3 and 36.2 ms. `scripts/allocs.sh` gives 67 and 48, also as logged.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, S14 log, "which one is not determined": the test plan says that a function with more allocations than in S1 must be explained. The cause can be found:
   - In `sel(usize[o] idx, f64[o:oshp,i:ishp] arr)`, the statements are `_12 = @shapeA(arr); _13 = @dropSxV(o, _12); release _12; ishp = @takeSxV(i, _13)`.
   - The `free` of `_12`'s buffer sits between two `memcpy`s. It seems to stop LLVM from copying `ishp` straight from `_12`, so `_13`'s buffer stays.
   - I checked this by deleting only that `imp.release` from the unoptimised IR. `opt -O2` then gives 6 `malloc`s instead of 7. Deleting the release of `_7` or of `_13` leaves 7.
   - I tested this one `sel` only. The other three have the same pattern.
   Suggested fix: put this in the log. S16 can then decide whether it matters, for example by computing `ishp` without the intermediate copy.
2. [severity: docs] Same file, S14 log, "Deviations": three are listed, but no question in Questions covers them (Q24 stops at S13). They look harmless to me:
   - (1) an edit to `rt.rs`, which is outside the file list
   - (2) changed existing tests
   - (3) the removed `(a, a)` limitation
   Suggested fix: add a question and let the user answer it, as for earlier steps.
3. [severity: design] Same file, S14 timing table: the comparison with S1 can no longer detect a slowdown. S1 leaks, so S14 is about 80% faster, and a later regression of several times S14's time would still pass "at most 10% slower than S1". S16 is also compared with S14, which covers later steps. The cost of counting itself inside S14 is measured nowhere. Suggested fix: say in the log that S14's numbers are the baseline from here on, and treat finding 1 as the only known cost of counting.
4. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/while_.rs:64-88 and its header ("`update`'s conversion releases an unboxed array, and `cond`'s box is released after its body"): this case cannot occur. `type_infer::while_` gives both closure parameters exactly the state's type, so their representations never differ. The new `owns` flag and both `release_where_scalar` calls in `run_on_state` therefore emit nothing and are untested. Suggested fix: assert that the representations are equal, as `fold.rs` does for its cell, and drop the flag and the header paragraph. `release_where_scalar` can then become private to `represent_as_owned`.
5. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/dispatch.rs:193-198: the doc of `call_wrapper` was not rewrapped ("The result is" / "stored in `lhs`'s slot" is broken mid-line).

### F7 2026-12-26

Verdict: pass (one docs finding and two nits, none blocking)
Tests: `scripts/test.sh` 552 passed, 0 failed. `cargo test --workspace` (debug) passes. No pre-existing failures. I did not run the release tests or the timings.

"Done when" is met: `scripts/allocs.sh` gives matmul 67 and stencil 48, the same totals as S14.

Verified:
- (1) The logged cause is right. In the unoptimised IR of `sel(usize[o], f64[o:oshp,i:ishp])`, I deleted each `imp.release` in turn and ran `opt -O2`. Only deleting the release of `_12` drops the `malloc` count from 7 to 6. The log limits the claim to one of the four `sel` functions, as asked.
- (2) The log names S14's timings as the baseline and says that the cost of counting is not measured.
- (3) The `owns` flag, both `release_where_scalar` calls and the header paragraph are gone. `release_where_scalar` is private, and `represent_as_owned` is its only caller.
- (3) The new assertion holds by construction: `type_infer::while_` gives both closure parameters the state's type, and no later pass changes it. It compares LLVM types, so it also covers tuples per element. No assertion fired on `while`s with array, tuple, boxed-scalar and nested-in-`fold` states. A scalar state whose closure parameter is annotated `i32[_:_]` stays a scalar.
- (4) The doc of `call_wrapper` is rewrapped, and its content matches the code.
- F7's log lists no deviations, and I found no unplanned changes in its files. S14 is also uncommitted, so I separated the two using the step's text.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, step S16: the S14 log now says "S16 decides whether it matters" about the extra allocation in the `sel` functions, but S16's own text does not mention it. Its implementer could miss it, because the totals are only "compared with S1's". Suggested fix: add to S16 "decide whether the extra allocation in matmul's four `sel` functions (S14 log) matters".
2. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/while_.rs:7: the header says that the result "goes through `represent_as`", but the code calls `represent_as_owned` (since S14), which also releases an unboxed array. Suggested fix: name `represent_as_owned`.
3. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/dispatch.rs:193: the first line of the rewrapped doc still breaks one word early ("representation" fits within 100 columns). Can be left as is.

Not part of F7, still open: finding 2 of S14's check. S14's three logged deviations have no answered question (Q24 stops at S13), and F7 deliberately leaves this out. The user still has to be asked.

### S15 2026-12-26

Verdict: pass (one unanswered deviation question and some test gaps; no bug found)
Tests: `scripts/test.sh`: 561 passed, 0 failed. `cargo test --workspace`: 713 passed in debug, 691 in release, 0 failed. There were no pre-existing failures.

Scope: the working tree also holds S14/F7. I looked at those changes only where S15 depends on them.

"Done when" is met. `update_counters` in fundef.rs covers every row of the Design's counter table, plus `dup`, and checks that `live()` returns to its starting value.

What I checked in `FunGen::set` by reading the source:
- The bounds check and the loads of `idx` and `value` come before the write, so `@setVxAxS(a, a, x)` is safe.
- The old array is released only after its data is copied.
- A boxed scalar gets a real descriptor, so its count can be read.
- No parameter carries `noalias` or `readonly`, so LLVM gets no false promise about the in-place write.

I also compiled a scratch program and read its `refcount` output. I did not execute it. It covers a comprehension's `iv`, a captured array, a `while` whose `init` is also captured, a `fold` accumulator, a shape variable, and `a` used as its own index. Wherever the array is still needed, a `retain` comes before the update, so the count is above 1 and the update copies. For the `iv` case I also read the unoptimised IR of the loop, and it matches.

Findings (most severe first):
1. [severity: docs] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, log "### S15": it lists two deviations: (1) edits to `rt.rs` and to the headers of `llvm.rs` and `clone.rs`, outside the step's file list, and (2) the new helper `FunGen::count_of`. No answered question covers them; Q25 stops at S14. Both look harmless and necessary to me. Suggested fix: add a question and have the user answer it, as for the earlier steps.
2. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/{tensor,fold,while_}.rs: I found no JIT test in these files that updates an array inside a comprehension or fold. A wrong in-place write would corrupt results silently there. `update_counters` covers only straight-line code and one `while`. Suggested cases, asserting both values and update counters:
   - `[set(0, iv, 7) : iv < u]` with a `usize` `set`: every cell copies and the loop index survives.
   - `[set(0, a, x)[0] : [x] < [n]]`: `n` copies, and `a` is unchanged. This is the Design's own example under "Captures".
   - `fold(a, |x, y| set(0, x, y[0]), c)`: updated in place for each step. The Design promises this for `fold`, and no counter test checks it.
   - A `while` whose `init` is also captured: exactly one copy. This is the Design's `while(a, cond, |s| set(0, s, a[1]))`.
3. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs, `call_*` helpers of `update_counters`: they discard every result, so the table proves which path ran but not that the result is right (for example `g` = `h` = 10, or `both` = `([1, 2], [9, 2])`). In the test `set`, the `i32` cases of rank 0 to 3 pass `a.clone()`, so they only take the copy path. In place, that test checks only `flag` (rank 1) and `scalar`. Suggested fix: return and compare the results, and run the `i32` cases of `set` a second time with `a` handed over.
4. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs:2387: the doc of the test `set` says "The operand keeps its value and its own buffers". That now holds only when the host keeps a handle, since `flag` is overwritten in place. Suggested fix: "An operand that the host still holds keeps ...".
5. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm.rs:65: this header line is 109 characters long. Rewrap it.

For S16, not a finding against this step: doc/tutorial.md:326 ("Each `set` currently copies the whole array") and the "nothing is freed" remarks in the potts and pathfinding examples are now wrong. S16 already plans the tutorial and example updates.

### F8 2026-12-26

Verdict: changes needed (small: tests, comments and one open question; no bug found)
Tests: `scripts/test.sh`: 565 passed, 0 failed. `cargo test --release -p imp_lang` passes. No pre-existing failures.

"Done when" is met as far as I can tell. F8's items are all there, and I saw no non-test code that belongs to F8. S14, S15 and F7 are also uncommitted, so I separated them by the step texts and the log, not by a diff. I checked the expected values and counters of the four new tests by hand. I also read the `refcount` output of a scratch program with the same shapes: the `retain`s agree with the counters.

Findings (most severe first):
1. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs:728 (`update_of_the_index_vector_copies`): the values cannot show that "the loop's indices survive", which the doc comment claims and the plan asks for.
   - The bound is `usize[d] u`, so the length of `iv` is only known at run time. That takes the flat loop of `index_loops`, which rewrites all of `iv` before every cell. An in-place write of 7 would give the same result, so only the counter `(0, 4)` protects this.
   - A clobbered `iv` does harm in the static path (`axis_loops`): `iv[0]` is stored only once per outer iteration, and `position` reads it for the next cell. There, a wrong in-place write gives a wrong position, so an out-of-bounds write.
   - I found this by reading; I did not run a mutated compiler.
   Suggested fix: also run the test with `usize[2] u`, with the same expected values and counters. To make the values sensitive too, store something that depends on `iv[0]`, such as `iv[0] + 7`.
2. [severity: docs] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, log "### F8": it lists two deviations, and no answered question covers them (Q26 stops at S15).
   - (1) The `while` step is `set(0, s, @addSxS(s[0], a[1]))` instead of `set(0, s, a[1])`. I think this is better than the plan: it also shows that later iterations update in place.
   - (2) A second header line in `llvm.rs` is rewrapped. This is harmless.
   Suggested fix: add a question and have the user answer it, as for the earlier steps.
3. [severity: test] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs:745 (`update_of_a_capture_copies`): `f` returns `(r, a)`, so `a` is still live after the comprehension. The more error-prone case, where the comprehension is the last use of `a` (the plan's plain `[set(0, a, x)[0] : [x] < [n]]`), has no JIT test. Only golden cases cover its `retain` (`capture_consumed` in `insertion.imp`, `captured_by_comprehension` in `consuming_uses.imp`). The comment "also if nothing uses the array afterwards but the result" is unclear, and reads as if that case were covered.
   Suggested fix: add a second fundef that returns only the comprehension, also expecting `(0, 3)`, and reword the comment.
4. [severity: nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/fundef.rs:2408 (test `set`): the comment says that a handed-over operand "is updated in place", but nothing asserts it. If every update copied, this loop would still pass; `update_counters` would catch it, but only for rank 1.
   Suggested fix: save `a.data().as_ptr()` before the call and compare it with `r.data().as_ptr()`, equal exactly when `!kept`. This also works in release.

### S16 2026-12-26

Verdict: changes needed (docs and log only; no code defect found in S16)

Tests: `scripts/test.sh` 565 passed, 0 failed. `cargo test --workspace` passes in debug and release. No pre-existing failures seen.

Timings, re-measured (10 runs, median): naive_matmul 22.6 ms, transpose_matmul 32.2 ms, stencil 36.2 ms. All are within 1% of S14's and far below S1's, so the 10% criterion holds. `scripts/allocs.sh` gives 67 and 48, as logged. I did not rebuild S1; its numbers come from the log. S1 leaks, so the -80% is not evidence about allocation cost.

Findings (most severe first):

1. [docs] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, S16 log: the reason for accepting the extra `sel` allocation is wrong for `naive_matmul`.
   - The log says "one `malloc` per call of `sel` and none per element". In `naive_matmul`, `a[[i,k]]` and `b[[k,j]]` are each an out-of-line call of `IMP_sel__usize_o__f64_o0_oshp_i0_ishp.body` in the innermost loop. It is therefore one extra `malloc` per element read, or two per inner iteration.
   - An LD_PRELOAD counter gives 15.0M mallocs for 5 calls at 50x50, about 24 per inner iteration. The extra ones are about 8% of those, assuming this `sel` is one of the affected four, as the log says.
   - The other argument, "far below S1's times", does not support the decision either, because S1 leaks.
   - Accepting it may still be right: the cost is already in S14's timings, and `sel` makes 7 allocations per call anyway. "It is decided whether it matters" is a Done-when criterion, so the reason should be correct.
   - Fix: rewrite the reason, and add a TODO.md item for the allocations per `sel` call. TODO.md has none, and the Design says counting must not make `sel` slow inside a comprehension.

2. [docs] /home/jordy/Documents/imp-lang/doc/glossary.md, "Consuming use" (new) and "Owned parameter / borrowed parameter" (existing): both miss the rule of Q22 and Q23.
   - An array passed for a surely-scalar parameter is also consumed. Through a wrapper, one UDF that owns the parameter or takes a scalar there is enough.
   - "Every other use only reads" and "borrowed: the caller keeps its reference" therefore contradict the header of `refcount.rs`, which says such a parameter is borrowed but its argument is consumed.
   - Fix: add the scalar case to both entries.

3. [docs] /home/jordy/Documents/imp-lang/doc/tutorial.md, "Counting arrays in tests": the Design's caveat on the update counters is missing.
   - The Design says to rely on `updates_in_place` and `updates_copied` only where no dry run happens, and the header of `stats.rs` says dry runs count too. The tutorial warns only about `allocated` and `freed`, so a reader may assert update counts on an empty comprehension.
   - Fix: add one sentence.

4. [docs] S16 log, deviation (1): no answered question covers it.
   - The edit to `test_potts.rs`, outside the step's file list, and the changed error text in potts's `main.rs` have no matching question. Q28 is open and asks only about `MAX_STEPS`.
   - The change itself looks right: `test_sorting` in a debug build did not finish within my 60 s limit.
   - Fix: ask the user, as Q24 to Q27 did for earlier steps.

5. [nit] /home/jordy/Documents/imp-lang/doc/architecture.md, end of the per-fundef paragraph under "Traversals": "Only the optimisations accept `Program<Typed>`" is false, since `refcount` takes it too. Suggest: "The optimisations take `Program<Typed>` and the code generators `Program<Counted>`, so neither can run on the wrong side of `refcount`."

6. [nit] /home/jordy/Documents/imp-lang/examples/potts/src/main.rs:21: "The simulation then pauses." no longer says why there is a limit. Resolve this with Q28: remove `MAX_STEPS`, or state a reason.

Checked and fine:
- The Design's list of outdated docs is done: tutorial sections 4 and 12, the TODO.md `dup` item, and the potts and pathfinding comments.
- CLAUDE.md covers Q21.
- A search of the sources, examples and docs found no leftover "not freed" or "leaks" claims.
- "Would allocate for every pixel/cell" holds: with `rows` and `cols` taken only from the pattern, potts's `volume` and `neighbor` each keep 2 mallocs per call after `-O2`.

### F10 2026-12-26

Verdict: pass

Tests: `scripts/test.sh` 565 passed, 0 failed. No pre-existing failures seen. `cargo build --release -p potts`, into a scratch target directory, gives no warnings. `cargo test --release -p potts` gives 10 passed.

Findings (most severe first):

1. [severity: nit, outside F10's file list] /home/jordy/Documents/imp-lang/doc/design/reference-counting.md, Design, "Ownership of parameters (Q2)": the list of consuming uses still lacks an array passed for a surely-scalar parameter, and is followed by "Every other use only reads". That is the gap F10 (2) fixed in the glossary. The glossary entry "Owned parameter / borrowed parameter" links to this doc, so the two now disagree. Suggested fix: add the rule of Q22 and Q23 as one bullet, and say that it does not make the caller's parameter owned.

I found nothing wrong in F10 itself. By item:
- (1) The S16 log gives the per-element reason (two of about 24 `malloc`s per inner iteration, included in the timings). It no longer argues from S1. TODO.md has the item. `scripts/allocs.sh` still gives 67 and 48. I did not re-measure the 24; it matches the figure in the S16 check.
- (2) Both glossary entries agree with the header of `refcount.rs` and with `refcount/ownership.rs`, including that passing an array for a scalar parameter does not make the caller's parameter owned.
- (3) The tutorial sentence is true. In a scratch debug host, a comprehension over 0 cells whose body updates an array of unknown static rank reported `updates_copied: 1`, and `live()` was 0 after the drop.
- (4) The S16 log refers to Q30, which is answered.
- (5) The architecture.md sentence is as planned, and correct.
- (6) `MAX_STEPS`, its comment and the pause are gone, with no other reference outside the design doc. Running without a limit looks safe: the 500 steps of `test_sorting` peak at 3.6 MB resident, whereas the old leak of 0.45 MB per step would have reached about 225 MB. I did not open the window itself.

The F10 log lists no deviations, and I found none. The working tree also holds uncommitted earlier steps, so I could not separate F10's diff mechanically. The only code change I can attribute to it is the `MAX_STEPS` removal.

### Feature 2026-12-26

Verdict: pass. I found no bugs. The findings are test gaps, one small design deviation, and nits.

Tests:
- `scripts/test.sh`: 565 passed, 0 failed. `cargo test --workspace` had no failures in debug or release. There were no pre-existing failures.
- Timings, one run each: naive_matmul 22.5 ms, transpose_matmul 32.1 ms, stencil 36.1 ms. These equal S14's numbers.
- I read `refcount/`, `balance.rs`, the runtime (`desc`, `array`, `stats`) and the non-test codegen that counts. I spot-checked the test modules but did not read them in full.
- I ran about 25 extra functions through `-b refcount`: nested and captured updates, aliased and swapped tuples in `while`, one-branch use, cells that are `iv`, and tail calls with extra live arrays. In the output I read, every `retain` and `release` was where the insertion rules put it. I only inspected these programs and did not execute them. Execution is covered by the JIT tests, which also check for leaks in debug builds.

Findings (most severe first):
1. [test] /home/jordy/Documents/imp-lang/examples/xoshiro/src/test_xoshiro.rs:338: the Design says a call that returns `Err(NoMatchingUdf)` releases its arguments, but no test checks it. The only host test of a refused call that I found asserts `is_err()`. The JIT tests call the thunks directly, so they never run the generated family function. By reading `ffi.rs` it is correct, because the arguments are dropped by value. Suggested fix: in matmul's `debug_assertions` test, make a refused call and assert that `imp::stats::live()` is unchanged.
2. [test] /home/jordy/Documents/imp-lang/examples/matmul/src/test_matmul.rs: this is the only host test that uses `imp::stats`, and it only checks `allocated`. `a.clone()` versus handing `a` over, and `live()` returning to its old value, are checked only through the JIT's hand-written ABI macro, not through `build.rs` and the generated Rust. Suggested fix: one host test with `incr(a.clone())`, `incr(a)` and `live()`.
3. [design] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/ffi.rs:418: under "Ownership of parameters", the Design says a wrapper releases an array before the call if the chosen UDF takes a scalar there, and that the host interface "does the same". The generated Rust passes `argN.unwrap_scalar()`, so `argN` is dropped only when the family function returns, after the call. This holds at most one rank-0 array per such argument and does not grow with recursion depth, so it is harmless. Suggested fix: correct the Design sentence, or bind the scalar and drop the array first.
4. [design] Tail calls that return tuples: `let (x, y) = st(i - 1, b); (x, y)` is not a tail call under decision 6, so `st` borrows its array and every level keeps its own `b` alive (`release` comes after the call in my run). This follows the Design, but it is easy to write by accident and brings back the O(depth) memory that Q11 rejected. Suggested fix: list it under "Limitations" in /home/jordy/Documents/imp-lang/imp_lang/src/refcount.rs, or treat re-tupling all components in order as the same value.
5. [docs] Implementation log, S2: its deviation (two renamed golden cases) has no matching answered question. Q16 covers only S3 and S6. The rename is harmless and only needs the user's approval on record. F5 also lists a deviation without a question, but it only says that (6) to (8) needed no change. All other logged deviations have one.
6. [docs] Implementation log, F9: it says it was done "without a checker review". I did not review its test changes separately, beyond the passing suite. The user may want to look at that diff.
7. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/tensor.rs:24: this header line is far over 100 columns. Rewrap it.
8. [nit] /home/jordy/Documents/imp-lang/imp_lang/src/codegen/llvm/while_.rs, header: it uses the type `i32[*]`, which the parser rejects ("expected an axis pattern, found `*`"). Write `i32[_:_]`.
9. [nit] /home/jordy/Documents/imp-lang/examples/stencil/src/main.rs:115: the TODO says `sum(kernel.clone())` should not need a clone. Q7 decided against `&ImpArray` for now, and `clone()` is now O(1). Remove or reword it.

Known and accepted, so not a finding: `sel` allocates its small vectors on every element read in `naive_matmul` (Q29, in TODO.md).

The repository is unchanged. My test programs are in /tmp/claude-1000/s/546690493537/scratchpad.

### F11 2026-12-26

Verdict: pass
Tests: `scripts/test.sh`: 565 passed, 0 failed. `cargo test --workspace`: no failures, and both new matmul tests ran and passed. `cargo test --release -p matmul`: 6 passed, 2 ignored, no warnings; the `debug_assertions` tests are left out there, as intended. No pre-existing failures.

Findings: none in F11.

What I checked, per item:
- (1) `refused_call_releases_its_arguments` goes through the generated Rust family function. It matches on `NoMatchingUdf`, and takes the `live()` baseline before the arguments are made, so a leaked argument would fail it.
- (2) `incr_updates_in_place_only_without_another_handle` checks both update counters for both calls, that `a` is unchanged, both results, and `live()`. A wrong in-place update, a needless copy or a leak would each fail it.
- (3) The new Design sentence matches the code I read in /home/jordy/Documents/imp-lang/imp_lang/src/codegen/ffi.rs: the thunk gets `argN.unwrap_scalar()`, and `argN` is dropped when the family function returns.
- (4) I confirmed the new limitation with `-b refcount`. For a UDF that only reads its array and returns `(i32, i32)`, `let (x, y) = h(i - 1, b); (x, y)` leaves `a` borrowed and puts `release b` after the call. The direct tail call `k(i - 1, b)` makes `a` owned and has no release after the call. The text in `refcount.rs` and the open TODO.md item both describe this correctly.
- (5) The `tensor.rs` header is wrapped, and `while_.rs` says `i32[_:_]`.
- (6) The stencil TODO is gone.
- The log lists no deviations, and I found none.

Limits of this review:
- F11 is uncommitted together with earlier steps, so git cannot isolate its diff. For "no compiler or runtime code changed outside comments" I relied on file modification times (in `imp_lang` and `imp`, only `refcount.rs`, `tensor.rs` and `while_.rs` date from F11) and on the header diffs of those files. I did not review their non-comment changes from earlier steps.
- Findings 5 and 6 of the feature check are outside F11 and still open for the user: S2's deviation has no answered question, and F9 had no checker review.

I changed no source or doc files. The cargo runs only updated `target/`. My test program is /tmp/claude-1000/s/257188005514/scratchpad/t.imp.
