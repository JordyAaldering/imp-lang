# Operators are functions

IMP has no built-in arithmetic on arrays. An operator is a call to a function named by its
symbol, which you define yourself with `fn + (...)`:

- two parameters: `+`, `-`, `*`, `/`, `%`, `&&`, `||`, `&`, `|`, `^`, `<<`, `>>`, `<`, `<=`,
  `>`, `>=`, `==`, `!=`;
- one parameter: `-` (negation) and `!`.

A selection `a[i]` is a call too, to the function `sel(i, a)`.

So `a + b` on two `usize`s only compiles when the module defines a `+` for them. `&&` and `||`
are calls like the others, so both operands are arguments. The space after the symbol is
optional. The functions are ordinary IMP functions, built from **primitive functions** (prfs).
A prf is written with `@`, and its name ends in the kinds of its arguments: `S` is a scalar, `V`
a vector, `A` any array.

```imp
fn + (usize a, usize b) -> usize {
    @addSxS(a, b)
}

fn + (i32[d>0:shp] a, i32[d>0:shp] b) -> i32[d>0:shp] {
    [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < shp]
}
```

The prfs are:

- arithmetic: `@addSxS`, `@subSxS`, `@mulSxS`, `@divSxS`, `@modSxS`, `@negS`;
- logic and comparison: `@andSxS`, `@orSxS`, `@notS`, `@ltSxS`, `@leSxS`, `@gtSxS`,
  `@geSxS`, `@eqSxS`, `@neSxS`;
- arrays: `@dimA(a)` (rank), `@shapeA(a)` (shape), `@selVxA(idx, a)` (the element at index
  vector `idx`), `@setVxAxS(idx, a, s)` (`a` with the element at index vector `idx` replaced by
  the scalar `s`), `@reshapeVxA(shp, a)`, `@takeSxV(n, v)`, `@dropSxV(n, v)`.

There are no prfs for the bitwise operators and shifts. Define those as intrinsics, such as
`intrinsic fn >> (u64, u64) -> u64 = "lshr";`.

Operators bind as in Rust, from tight to loose: `*` `/` `%`, then `+` `-`, `<<` `>>`, `&`, `^`,
`|`, the comparisons, `&&`, `||`.

Because operators are functions, you decide what `+` means on which shapes. The definitions
above make `+` work on scalars and element-wise on two arrays of equal shape, and adding
`fn + (i32[d>0:shp] a, i32 b)` would also add a scalar to every element.

There are no imports yet, so every module defines the operators it uses. The examples start with a
"mini-stdlib" section for this.
[stdlib/src/stdlib.imp](https://github.com/JordyAaldering/imp-lang/blob/main/stdlib/src/stdlib.imp)
generates the full set from templates.

## Why so few primitives

The prfs are small on purpose. The compiler understands each of them completely: it can fold
`@addSxS(2, 3)` to `5`, and it knows that `@shapeA` of an `f64[m,n]` is `[m, n]`. This is what
lets shape knowledge flow through a program. Everything above the prfs is written in IMP, so
the compiler sees through it as well. A small function such as `+` on two `usize`s costs
nothing after optimisation, because LLVM inlines it.

It also means that the language does not fix one meaning per operator. A more precise overload is
a fast path you can add yourself, such as an `f64[2]` multiplication for complex numbers next to
the general element-wise one (see [Overloading and dispatch](overloading.md)).

## Selection

`a[i]` is `sel(i, a)`, so selection is also yours to define. These two definitions give
selection by a whole index vector (`m[[1,2]]`) and by a leading index (`m[1]`, which gives a
row):

```imp
fn sel(usize[o] idx, i32[o:oshp,i:ishp] arr) -> i32[i:ishp] {
    [@selVxA(cat(idx, iv), arr) : iv < ishp]
}

fn sel(usize idx, i32[n,i:ishp] arr) -> i32[i:ishp] {
    [@selVxA(cat([idx], iv), arr) : iv < ishp]
}
```

Selecting a single element is cheap. Selecting a row builds a new array, which is a copy of
that row.

## Replacing an element or a row

`let a[i] = s;` is `let a = set(i, a, s);`, so replacing an element is yours to define as well:

```imp
fn set(usize[d] idx, i32[d:shp] arr, i32 s) -> i32[d:shp] {
    @setVxAxS(idx, arr, s)
}

fn set(usize idx, i32[n] arr, i32 s) -> i32[n] {
    @setVxAxS([idx], arr, s)
}
```

A third overload replaces a whole row, `let m[1] = row;`:

```imp
fn set(usize idx, i32[n,i>0:ishp] arr, i32[i>0:ishp] row) -> i32[n,i>0:ishp] {
    [if j == idx { row } else { arr[j] } : [j] < [n]]
}
```

Here nothing checks `idx`: if it is outside the array, no row is replaced.

An indexed `let` is a `let` like any other: it binds a new `a` that shadows the old one, and
does not change the old array. Under the hood, `@setVxAxS` overwrites the array when nothing
else can still see it, and copies it otherwise:

```imp
fn incr(i32[n] a) -> i32[n] {
    let a[0] = a[0] + 1;    // in place, if the caller gave up its only reference
    a
}

fn both(i32[n] a) -> (i32[n], i32[n]) {
    let b = set(0, a, 9);   // copies, because `a` is used below
    (a, b)
}
```

IMP finds this out with **reference counting**: every array counts how many variables, tuple
components and host handles hold it. An update is in place when it is the last use of the array
and the count is 1. The result is the same either way; only the speed differs. An array is freed
as soon as its count reaches 0, directly after its last use.

So a `while` that sets one element per iteration copies at most once, on the first iteration,
as long as the state does not also keep the old array and `cond` only reads it. A comprehension
body and a closure run many times, so an update of an array that they capture copies it every
time. A row replacement `let m[1] = row;` is a comprehension, so it always copies. To compute
many elements, a comprehension is still the better tool.
