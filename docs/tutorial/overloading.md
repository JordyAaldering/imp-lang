# Overloading and dispatch

Functions with the same name form an **overload set**. Within it, the functions with the same
number of arguments and the same base type per argument form a **family**. Which family a call
reaches depends on the base types only, so it is always known at compile time. All functions
of a family return the same number of results with the same base types; only the shapes may
differ.

Base types decide how values are stored in memory and which machine instructions work on them,
so the compiler must always know them. Shapes are often only known at run time, so they are
allowed to vary within a family.

Within a family, the functions (**instances**) differ only in their type patterns. They may
overlap as long as one of every two overlapping instances is **more precise**: it accepts a
strict subset of what the other accepts.

```imp
fn foo(i32 x) -> usize { 0 }          // a scalar
fn foo(i32[5] x) -> usize { 5 }       // a vector of length 5
fn foo(i32[n] x) -> usize { 1 }       // any other vector
fn foo(i32[d:shp] x) -> usize { 9 }   // anything else
```

A call reaches the most precise instance whose **match conditions** hold for the arguments:
the ranks fit, the fixed extents agree, every repeated variable has one value, and every
bound holds. This is **dispatch**. When no instance matches, the program aborts at run time,
or compilation fails when the compiler can prove that no instance matches. A call never
reaches an instance that does not accept its arguments.

Precision is a property of the whole signature. `foo(i32[n] a, i32[n] b)` is more precise
than `foo(i32[n] a, i32[m] b)`, although each argument on its own is equally precise.

Two instances that overlap without one being more precise are **ambiguous**:

```imp
fn foo(i32[5] a, i32[n] b) -> i32 { 0i32 }
fn foo(i32[n] a, i32[5] b) -> i32 { 1i32 }   // two length-5 vectors: neither wins
```

A third instance that covers exactly their overlap, `foo(i32[5] a, i32[5] b)`, resolves this.

## The cost of dispatch

When the compiler knows enough about the argument shapes, it picks the instance at compile
time and the call is direct, so LLVM can inline it. Otherwise the call goes through a
**dispatch wrapper**, which tests the match conditions in order of precision and then calls
the instance. Those tests are a few comparisons on the shapes, cheap compared to most array
work, but they run on every call and they prevent inlining. In a hot inner loop, such as the
body of a comprehension, it pays to give the arguments known shapes. A value occurrence
(`r(usize n, i32[n] a)`) also makes dispatch read the argument's value.

Precise instances are also how you specialise code by hand. An `f64[2]` instance next to an
`f64[n]` one, or a `matmul(f64[4,4] a, f64[4,4] b)` next to the general one, gives the compiler
constant shapes to unroll and vectorise. Callers don't change: they get the fast instance
whenever their arguments fit it.
