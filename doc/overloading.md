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
