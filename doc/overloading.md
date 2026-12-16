# Overloading

## Modules

Overloading across module boundaries is problematic.

If one defines a new overload in another module, that might change the behaviour in the original module!

Thus, we only allow overloading within a single module.

## Families

The functions of one name that take the same number of arguments with the same base types
form a **family**. Families are decided statically, so every call reaches exactly one family.
All instances of a family return the same number of results, with the same base type per
result; only their return shapes may differ. `VO` checks this:

```imp
fn f(i32 x) -> i32;
fn f(i32[n] x) -> bool;                    // rejected: a different result base type
fn g(i32 x) -> (i32, i32);
fn g(i32[n] x) -> i32;                     // rejected: two results and one result
fn h(i32 x) -> (i32, bool);
fn h(i32[n] x) -> (i32[n], bool);          // allowed: only the shapes differ
```

Arguments are never tuples, so tuples do not affect dispatch.

## Matching

An argument tuple **matches** an instance when one assignment of values to the pattern
variables satisfies every axis pattern of every argument, every bound, and every value
occurrence. Rank and extent variables are naturals in one namespace, and a shape variable is
a `usize` vector whose length is its segment's rank. The compiler computes that assignment with
the **derivation rules**, by subtraction only, repeated until nothing changes:

1. A `usize` argument used in a pattern (a **value occurrence**) is derived from its value,
   and so is a `usize[k]` argument used as a shape (with its length `k`).
2. An extent pattern has rank 1, `k:s` has rank `k`, and `r:s` has rank `r` or `len(s)` once
   either is derived. The one segment of an argument whose rank is still unknown gets
   `dim(a)` minus the ranks of the other axis patterns, which also derives its rank variable.
3. An axis pattern starts at the sum of the ranks to its left.
4. An extent variable at a derived position `p` gets `shape(a)[p]`.
5. A shape variable at a derived position with a derived rank gets that slice of `shape(a)`.

A signature is accepted only when these rules derive every pattern variable of its argument
patterns and the rank of every axis pattern. Otherwise it is an **ambiguous split**, a
compile error naming the rank variables that could not be derived:

```imp
fn sel(usize[o] idx, i32[o:oshp, i:ishp] arr);  // accepted: o from idx, then i = dim(arr) - o
fn k(i32[d1:s1, d2:s2] a);                      // rejected: d1 and d2 each need the other
fn m(i32[d:s, d:t] a);                          // rejected: unique, but needs division
fn r(usize n, i32[n] a);                        // value occurrence: a has length n
fn t(usize[k] shp, i32[k:shp, _:_] a);          // a's leading extents equal shp
```

An argument may not occur in its own pattern (`foo(usize[n] n)`), and only a `usize` scalar
(as an extent or rank) or a `usize` vector (as a shape) may occur in a pattern. A name may
not be used both as a number and as a shape.

The **match conditions** of a call are then: each argument's rank equals the sum of its axis
pattern ranks, every fixed extent agrees, every occurrence of a variable agrees with its
derived value, and every bound holds. Which occurrence defines a variable (its **defining
occurrence**) is an implementation choice; it never changes which tuples match.

A failed match condition is a **non-match**, not an error: dispatch tries the next instance.
A call is dispatched statically only when shape (and value) knowledge proves that the instance
matches and that every more precise instance does not. Otherwise the dispatch wrapper checks
the match conditions at run time, in every build, and aborts when no instance matches. This
also holds for a family with a single instance, so a mismatch is never undefined behaviour.
When static knowledge proves that no instance matches, compilation fails, and the error lists
each instance with its first failing condition:

```imp
sel([0,1,0], m)   // m: i32[2,2]; error: o = 3, but dim(arr) = 2
```

At the host boundary, the host interface checks the same conditions and returns `Err` when no
UDF matches.

Return patterns are static only. They may also use **return-only variables** (`-> usize[o]`)
and argument values (`iota(usize n) -> usize[n]`), and nothing checks the result at run time.
A caller's result type replaces each argument-derived variable whose value is statically known
by that value and every other variable by `_` (or `_:_`): `iota(5)` is `usize[5]`, `iota(n)`
with unknown `n` is `usize[_]`.

See [design/atp-segments.md](design/atp-segments.md) for the full semantics and examples.

## Specificity

The instances of a family may overlap, as long as one of every two overlapping instances is
clearly more precise. Dispatch, both static and in the generated wrapper, tries the more precise
instance first.

```imp
fn foo(i32 x) -> i32;                      // allowed: `i32` is more precise than `i32[d:shp]`
fn foo(i32[d:shp] x) -> i32[d:shp];

fn bar(i32[5] x) -> i32;                   // allowed: `i32[5]` is more precise than `i32[n]`
fn bar(i32[n] x) -> i32;
```

Instance A is **more precise** than instance B when every argument tuple that A accepts is also
accepted by B, and not the other way around.

## Ambiguity

Two instances are **ambiguous** when they overlap but neither is more precise. This happens
when arguments disagree about which instance is more precise:

```imp
fn foo(i32[5] a, i32[n] b) -> i32;
fn foo(i32[n] a, i32[5] b) -> i32;         // rejected: for two length-5 vectors, neither wins
```

Ambiguous instances are rejected at compile time, unless a third instance covers exactly their
overlap. That instance is more precise than both, so it decides every input on which they
disagree:

```imp
fn foo(i32[5] a, i32[n] b) -> i32;
fn foo(i32[n] a, i32[5] b) -> i32;
fn foo(i32[5] a, i32[5] b) -> i32;         // resolves the ambiguity above
```

Julia resolves method ambiguities the same way. It lets a programmer fix an ambiguity locally,
without changing either of the existing instances. Instances that cannot overlap at all
(`foo(i32[5] a)` and `foo(i32[6] a)`) are always fine.

## Precision is a property of the whole signature

Precision is decided over the tuple of all arguments, not per argument. Pattern variables
shared between arguments matter:

```imp
fn foo(i32[n] a, i32[n] b) -> i32;         // more precise: both lengths must be equal
fn foo(i32[n] a, i32[m] b) -> i32;
```

Compared one argument at a time, `i32[n]` and `i32[n]` are equally precise, and so are
`i32[n]` and `i32[m]`. Yet the first instance accepts a strict subset of what the second
accepts, so it is more precise and is tried first. A per-argument comparison would see these
instances as unrelated, although they overlap.

Shared variables and value occurrences are match conditions, but `SO` does not order instances
that differ only in them yet (TODO.md). Until it does, the order between such instances
(`foo(i32[n] a, i32[n] b)` and `foo(i32[n] a, i32[m] b)`, or `r(usize n, i32[n] a)` and
`r(usize n, i32[m] a)`) is unspecified, so the more precise one may be unreachable.
