# IMP tutorial

IMP is a small functional array language that lives inside a Rust program. An IMP module has
no IO and no state: it takes arrays, computes, and returns arrays. Everything else (reading
files, drawing windows, keeping state between calls) is done by the **host language**, which is
currently Rust.

This split is what makes IMP fast. A function without effects can be evaluated in any order, so
the compiler is free to reorder, merge, parallelise and specialise computations. Rust is good at
effects and IMP doesn't have to be.

## 1. A first module

An IMP module is one `.imp` file. Here is one that adds two vectors:

```imp
fn + (i32 a, i32 b) -> i32 {
    @addSxS(a, b)
}

fn + (i32[n] a, i32[n] b) -> i32[n] {
    [a[iv] + b[iv] : iv < [n]]
}

fn sel(usize[1] idx, i32[n] arr) -> i32 {
    @selVxA(idx, arr)
}
```

The host crate compiles it from its `build.rs`:

```rust
fn main() {
    imp_lang::build::build_module("src/vecadd.imp", "vecadd");
}
```

Its source then includes the generated Rust bindings:

```rust
include!(concat!(env!("OUT_DIR"), "/vecadd.rs"));

use imp::*;

fn main() {
    let a = ImpArray::vec(vec![1, 2, 3]);
    let b = ImpArray::vec(vec![10, 20, 30]);
    let c = add(a, b).unwrap();
    assert_eq!(c.data(), &[11, 22, 33]);
}
```

`Cargo.toml` needs `imp` (the runtime) as a dependency and `imp_lang` (the compiler) as a
build dependency. The examples in [examples/](examples/) are set up this way.

The compiler emits LLVM IR, which LLVM optimises (its `O2` pipeline) and compiles to native
code inside `build.rs`. The result is a static library linked into the host, so a call into
IMP is an ordinary native call, plus a check of the argument shapes (section 12).

## 2. Values

Every value is an **array**. An array has a **base type** (its element type), a **rank** (its
number of axes) and a **shape** (the vector of its extents, one per axis). A scalar is an array
of rank 0 with shape `[]`.

| Rank | Example | Shape |
|---|---|---|
| 0 | `5` | `[]` |
| 1 | `[1, 2, 3]` | `[3]` |
| 2 | a 2×3 matrix | `[2, 3]` |

The base types are `bool`, `usize`, `u32`, `u64`, `i32`, `i64`, `f32` and `f64`.

A literal's suffix gives its type: `3i32`, `2.5f64`, `7u64`. Without a suffix, an integer
literal is a `usize` and a real literal is an `f32`. A `usize` literal cannot be negative, so
write `-1i32`. A real literal has a fraction, an exponent, or both: `1.5`, `1e5`, `2.5E-3f64`.
Booleans are `true` and `false`.

An array literal lists its elements: `[1, 2, 3]` is a `usize[3]`, `[x]` is a one-element
vector, and `[]` is the empty array.

The one value that is not an array is a **tuple**, a flat group of arrays (section 5).

### How arrays are stored

Having one kind of value means one function can work on arrays of every rank (section 3).
It does not mean every scalar pays for being an array. When the compiler knows that a value is
a scalar, it keeps it as a plain machine value, in a register. Any other array is a buffer of
elements plus its shape.

The elements are stored in **row-major** order: the last axis is contiguous in memory, as in C
and Rust. In an `f64[m,n]`, the elements `a[[i,0]]`, `a[[i,1]]`, ... are neighbours, and
`a[[0,j]]`, `a[[1,j]]`, ... are `n` elements apart. A CPU loads memory in cache lines of
typically 64 bytes, so reading along the last axis is much faster than reading down a column.
The matrix multiplication in [examples/matmul](examples/matmul/) uses this: it transposes `b`
once, so that the inner loop reads both matrices along their last axis.

## 3. Functions and type patterns

A function declares the type of each argument and of its result:

```imp
fn rows(i32[m,n] a) -> usize {
    m
}
```

The part in brackets is a **type pattern**. It describes the shape that the argument must have,
and it names parts of that shape so that the body can use them. `i32[m,n]` accepts any `i32`
matrix. It binds the **extent variables** `m` and `n` to its number of rows and columns, and
the body can use them as `usize` values.

A type pattern is a list of **axis patterns**. There are two kinds:

- An **extent pattern** stands for exactly one axis: a fixed extent (`5`), an extent variable
  (`n`), or `_`, which accepts any extent and binds nothing.
- A **segment pattern** `d:shp` stands for any number of axes. Its **rank variable** `d` is the
  number of axes, and its **shape variable** `shp` is their extents, a `usize[d]`. A rank may be
  fixed (`2:shp` is exactly two axes) or bounded (`d>0:shp` is at least one axis). Either name
  may be `_`, so `_:_` accepts anything.

A few examples:

| Type | Accepts |
|---|---|
| `i32` | an `i32` scalar |
| `i32[5]` | an `i32` vector of length 5 |
| `i32[n]` | any `i32` vector |
| `i32[n,n]` | any square `i32` matrix |
| `i32[d:shp]` | any `i32` array, including a scalar |
| `i32[d>0:shp]` | any `i32` array that is not a scalar |
| `i32[n,i:ishp]` | any `i32` array with at least one axis; `n` is the first extent |
| `f64[2:shp,2]` | an `f64` array of rank 3 whose last extent is 2 |

Pattern variables are in scope in the body, which makes **rank-polymorphic** code short:

```imp
fn shape(i32[d:shp] a) -> usize[d] {
    shp
}
```

A variable that occurs twice must have the same value both times. `i32[n,n]` accepts only
square matrices, and `dot(i32[n] a, i32[n] b)` accepts only two vectors of the same length.

A shape variable has one rank, so its rank must be written the same way everywhere in a
signature. `fn f(i32[d:s] a, i32[e:s] b)` is an error: write `i32[d:s] b`.
Only `_:s`, which says nothing about the rank, goes with any. A rank variable's bound must also
be the same everywhere: `fn f(i32[d>0:s] a, i32[d:t] b)` is an error, write `i32[d>0:t] b`.

### Why shapes are part of the type

Most optimisations in an array language depend on how much the compiler knows about shapes.
From most to least precise:

| Knowledge | Example type | What the compiler knows |
|---|---|---|
| value known (AKV) | the literal `[1, 2]` | the elements |
| shape known (AKS) | `f64[3,3]` | every extent |
| rank known (AKD) | `f64[m,n]` | the number of axes |
| rank unknown (AUD) | `f64[d:shp]` | nothing |

With a known shape, loop bounds are constants. LLVM can then unroll a short loop completely,
or vectorise it into SIMD instructions that process several elements at once, and the compiler
can choose the right instance of an overloaded function at compile time (section 10). With
only a known rank, the compiler still emits one nested loop per axis. With an unknown rank, it
has to use one flat loop and compute index vectors at run time.

So write the most precise type that is still true. `f64[2]` for a complex number is better than
`f64[n]`, and `f64[m,n]` is better than `f64[d:shp]` when the function only makes sense for
matrices. Rank-polymorphic code is still worth writing. Today the body of
`sum(i32[d:shp] arr)` is compiled once, for an unknown rank, and only gains the caller's shape
when LLVM inlines it. Generating specialised instances of a function for the shapes it is
called with is planned, and then a call with an `i32[4,4]` gets a `sum` compiled for exactly
that shape.

### Arguments in patterns

A `usize` argument may be used in a pattern as an extent or a rank, and a `usize` vector as a
shape. This ties the shape of one argument to the value of another:

```imp
fn iota(usize n) -> usize[n] {
    [i : [i] < [n]]
}
```

This is a **value occurrence**. In an argument's pattern it is a condition on the call
(`r(usize n, i32[n] a)` only accepts an `a` of length `n`). In a return type it is only
information for the caller: `iota(5)` has type `usize[5]`, so a constant argument gives the
caller a known shape.

### Return types

A return type may use the argument's pattern variables, and also names that occur only in the
return type, such as `o` here:

```imp
fn cat(usize[n] a, usize[m] b) -> usize[o] {
    [@selVxA([i], a)   : [i] < [n];
     @selVxA([i-n], b) : [n] <= [i] < [n+m]]
}
```

Such a **return-only variable** says "some extent". It has no value and is not in scope in the
body.

The compiler rejects a return type that the body's type contradicts. Constants must be proven,
and a pattern variable must not be shown to be something else:

```imp
fn f(i32[n] a, i32[m] b) -> i32[n] { b }  // error: `i32[m]` contradicts `i32[n]`
```

The compiler does not remember that a call checked two extents to be equal. With an
`i32[n] a`, an `i32[5] b` and a `+` that needs equal lengths, `a + b` has type `i32[5]`, so
declare that as the return type instead of `i32[n]`.

Where the body's type shows no such difference, the pattern variables of the return type are
trusted: nothing checks the result at run time. This is common when the body's type is only `_`
or `_:_`, as after most calls on arrays of unknown rank. They are a promise to the caller, which
uses them as shape knowledge.

### Patterns the compiler cannot split

The compiler must be able to work out every pattern variable from the arguments, using
subtraction only. `fn k(i32[d1:s1, d2:s2] a)` is rejected, because nothing says where the first
segment ends. Adding an argument that fixes one of the ranks makes it fine:

```imp
fn sel(usize[o] idx, i32[o:oshp,i:ishp] arr) -> i32[i:ishp] {
    [@selVxA(cat(idx, iv), arr) : iv < ishp]
}
```

Here `o` comes from the length of `idx`, and `i` is then the rank of `arr` minus `o`. The
"subtraction only" rule keeps the checks cheap: every pattern variable costs at most a
subtraction and a read of the shape, both at compile time and at run time.

## 4. Operators are functions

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

There are no imports yet, so every module defines the operators it uses. The examples start
with a "mini-stdlib" section for this. [stdlib/src/stdlib.imp](stdlib/src/stdlib.imp) generates
the full set from templates.

### Why so few primitives

The prfs are small on purpose. The compiler understands each of them completely: it can fold
`@addSxS(2, 3)` to `5`, and it knows that `@shapeA` of an `f64[m,n]` is `[m, n]`. This is what
lets shape knowledge flow through a program. Everything above the prfs is written in IMP, so
the compiler sees through it as well. A small function such as `+` on two `usize`s costs
nothing after optimisation, because LLVM inlines it.

It also means that the language does not fix one meaning per operator. A more precise overload
is a fast path you can add yourself, such as an `f64[2]` multiplication for complex numbers
next to the general element-wise one (section 10).

### Selection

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

### Replacing an element or a row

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

## 5. Function bodies

A body is a list of statements followed by the result expression:

```imp
fn twice(i32[n] a) -> i32[n] {
    let b = a + a;
    b
}
```

`let` binds a name. A later `let` with the same name shadows the earlier one, as in Rust;
nothing is ever mutated. Comments start with `//`.

Because nothing is mutated, every name has exactly one value. The compiler works on this form
directly (static single assignment, SSA), which is also the form LLVM works on. A computation
can be moved, shared or removed without checking whether something changed in between.

### Conditionals

`if` is an expression. It always has an `else`, and each branch is a block that ends in an
expression:

```imp
fn clamp(usize x, usize hi) -> usize {
    if x < hi { x } else { hi }
}
```

The condition must be a `bool` scalar. Functions may be recursive:

```imp
fn factorial(usize n) -> usize {
    if n <= 1 { 1 } else { n * factorial(n - 1) }
}
```

Recursion is a real function call, which uses stack space. For repeated computation on a
state of fixed type, `while` (section 8) compiles to a loop instead.

### Tuples

A function or conditional can return several arrays as a tuple:

```imp
fn divmod(usize a, usize b) -> (usize, usize) {
    (a / b, a % b)
}
```

Take a tuple apart with a projection `t.0`, or with a **tuple pattern** in a `let`, where `_`
binds nothing:

```imp
let (q, _) = divmod(17, 5);
```

Tuples are flat. A tuple cannot hold another tuple or be an array element. These limits keep
tuples free: a tuple is just several values, laid out side by side, with no pointer to follow.
An array of tuples would be stored as several arrays anyway. Tuple parameters, such as
`fn f((i32, i32) t)`, are planned but not supported yet.

### Body annotations

`let T y = e;` states the type of `e`. The compiler proves it or reports an error; it never
adds a run-time check. For now an annotation may use fixed extents and `_`, but no new
pattern variables:

```imp
let i32[_] c = a + a;
```

### debug_print

`debug_print(x);` prints the variable `x` in a debug build of the host. A release build drops
it. When it runs is unspecified, and inside a comprehension the order of the prints is too.
That is the price of having no effects: printing is not part of the program's meaning, so it
must not stop the compiler from moving code.

## 6. Tensor comprehensions

A **tensor comprehension** builds an array by evaluating an expression at every index vector
in a range:

```imp
fn iota(usize n) -> usize[n] {
    [i : [i] < [n]]
}
```

The **range** `lb <= iv < ub` is half-open on every axis. Without `lb`, it starts at zeros. The
index vector may be one name (`iv`, a `usize` vector) or a vector of names (`[i, j]`), which
unpacks it:

```imp
fn transpose(i32[m,n] a) -> i32[n,m] {
    [a[[j,i]] : [i,j] < [n,m]]
}
```

Bounds are `usize` vectors. The number of names must be the length of the upper bound, and the
compiler must be able to prove it: `[i,j] < s` is an error for `usize[d] s`, and fine for
`usize[2] s`.

The body may start with `let` statements:

```imp
[
    let t = ts[iv];
    let v = vs[iv];
    t + v
: iv < shp]
```

The body's value at each index is a **cell**, and all cells must have the same shape. The
result's shape is the range's shape followed by the cell shape: a comprehension over `[n]`
whose body is an `f64[3]` gives an `f64[n,3]`. This nests naturally:

```imp
fn matmul(f64[u,v] a, f64[v,w] b) -> f64[u,w] {
    [sum([a[[i,k]] * b[[k,j]] : [k] < [v]]) : [i,j] < [u,w]]
}
```

`[` starts both an array literal and a comprehension. The first element decides which one:
`:` after it makes a comprehension, and `,` or `]` an array literal. So `[x]` is a one-element
vector and `[x : i < n]` a comprehension.

### Why comprehensions instead of loops

A comprehension says what each element is, not in which order to compute the elements. Every
element depends only on its own index, so the elements can be computed in any order, also at
the same time on several cores, in SIMD lanes, or on a GPU. A `for` loop with mutation would
force the compiler to prove that first. IMP runs comprehensions sequentially today, but the
language already allows the rest.

How a comprehension is compiled today, and what that means for you:

- When the cells are surely scalars, the result is allocated once and each element is written
  in place. When the cells are arrays, each cell is computed as its own array and then copied
  into the result. Scalar cells are the fast case.
- When the rank of `iv` is known, the comprehension becomes one nested loop per axis, with the
  last axis innermost. That matches the row-major layout, so the writes are sequential in
  memory.
- All cells must have the same shape. A debug build checks this; in a release build a
  mismatch is undefined behaviour.

### Partitions

A comprehension may have several **partitions**, separated by `;`, each with its own body and
range:

```imp
fn cat(usize[n] a, usize[m] b) -> usize[o] {
    [@selVxA([i], a)   : [i] < [n];
     @selVxA([i-n], b) : [n] <= [i] < [n+m]]
}
```

The result's shape is the element-wise maximum of the partitions' upper bounds. Partitions may
overlap. Then the **first** partition in source order that contains an index wins. This makes
boundary handling easy, at any rank: write the interior first and a fallback that covers
everything after it.

```imp
fn stencil(f64[2:shp] arr, f64[n,n] w) -> f64[2:shp] {
    let r = n / 2;
    [
        sum([w[ov] * arr[iv+ov-r] : ov < [n,n]]) : [r,r] <= iv < shp-r;
        arr[iv]                                  : iv < shp
    ]
}
```

Without overlap, the border of a rank-`d` array needs `2d` separate partitions, so the code
would depend on the rank. With priority, one fallback works for every rank.

Priority has a cost today. Each partition is its own loop, and the loops run in reverse source
order, so that earlier partitions overwrite later ones. In the stencil, the fallback first
copies the whole array, and the interior is then written a second time. The compiler may
remove this redundant work later, by subtracting the earlier ranges or by merging the loops,
but only where that cannot change the result.

Every element of the result should be covered by some partition. This is not checked yet: an
element that no partition covers is currently 0, and will become an error. To make this work,
a comprehension with several partitions, or one with a lower bound, is first filled with
zeros.

## 7. fold

`fold(neutral, f, arr)` reduces `arr` with the function `f`, starting from `neutral`:

```imp
fn sum(i32[d:shp] arr) -> i32 {
    fold(0i32, +, arr)
}
```

`f` is a function name, an operator (here `+`), or a closure (section 9).
`arr` may be any array expression, including a comprehension:

```imp
fn dot(i32[n] a, i32[n] b) -> i32 {
    fold(0i32, +, [a[iv] * b[iv] : iv < [n]])
}
```

Today this builds the intermediate array of products first and then sums it. Merging the two
loops into one, so that no intermediate array exists, is planned (SaC calls this with-loop
folding).

The rank of `neutral` decides what is folded. Its trailing axes are the **cells**: `arr`'s
trailing axes, as many as `neutral` has, which must have `neutral`'s shape. The leading axes
are the **frame**, which the fold iterates over. With a scalar neutral every element is a
cell. With a vector neutral the cells are rows:

```imp
fn sumrows(i32[m,n] a) -> i32[n] {
    fold([0i32 : _ < [n]], +, a)
}
```

As with comprehensions, scalar cells are the fast case: an array cell is copied out of `arr`
before `f` gets it.

### Why the order is unspecified

The order in which `f` is applied is unspecified. `f` must therefore be associative and
commutative, with `neutral` as its identity. This is what makes a fold parallel: the compiler
may split `arr` into chunks, fold each chunk separately (on its own core, or in its own SIMD
lane), and then combine the partial results with `f`. Each chunk starts from `neutral`, which
is why `neutral` must be an identity. Today folds run in one sequential loop, but code that
relies on that order breaks as soon as they don't.

Floating-point addition is not exactly associative: `(a + b) + c` may differ from
`a + (b + c)` in the last bits. A sum of `f64`s is therefore only reproducible up to rounding.

The compiler cannot check these properties, so it is easy to get them wrong with a closure:

```imp
// Wrong: this is a left fold, but fold may combine two partial sums with it.
fold(0i32, |acc, x| acc + x * x, a)
// Right: square first, then sum.
fold(0i32, +, [a[iv] * a[iv] : iv < [n]])
```

For the same reason, how often `f` runs is unspecified, and so is whether a run-time abort
inside it (such as a division by zero) happens.

## 8. while

`while(init, cond, update)` repeats a computation. It starts from the **state** `init` and
replaces the state by `update(state)` for as long as `cond(state)` is `true`. The result is
the first state for which `cond` is `false`, which is `init` itself if `cond` is false at once.

```imp
fn gcd(usize a, usize b) -> usize {
    let (g, _) = while((a, b), |(_, b)| b != 0, |(a, b)| (b, a % b));
    g
}
```

- The state is one array or a flat tuple of arrays, and its type is exactly the type of
  `init`. `update` must provably return that type, so a loop cannot change the shape of its
  state. Use recursion for that.
- `cond` must return a `bool` scalar.
- `cond` and `update` take one parameter: a name for the whole state, or a tuple pattern
  with one element per component. Elements may be annotated (`|(usize t, f64[2] v)|`) or `_`.
- Values that do not change between iterations do not belong in the state: the closures
  capture them (section 9).
- There is no `break` and no iteration limit. If `cond` stays `true`, the program does not
  terminate.

A longer example, the Mandelbrot escape time of one point:

```imp
fn escape_time_and_value(f64[2] c, usize depth) -> (usize, f64[2]) {
    while(
        (0, c),
        |(t, v)| { (t < depth) && (norm_sq(v) <= 4f64) },
        |(t, v)| {
            let t = t + 1;
            let v = complex_add(complex_mul(v, v), c);
            (t, v)
        }
    )
}
```

To run a `while` on every element, put it inside a comprehension:
`[escape_time_and_value(cs[iv], depth).0 : iv < shp]`. The comprehension keeps the
per-element computations independent, so they can later run in parallel. One `while` over the
whole array would have to keep iterating until the slowest element is done.

### Why while is so restricted

A `while` compiles to a plain loop: `cond` and `update` are inlined, there are no calls and no
stack growth. Because the state has one fixed type, the compiler knows its shape in every
iteration, and a scalar state such as `(usize, f64)` can stay in registers. An unrestricted
loop with `break` and mutable variables would give the compiler much less to work with.

Whether a run-time abort inside `cond` or `update` happens is unspecified, as for `fold`. This
allows the compiler to move work that does not depend on the state out of the loop. It does not
do this yet.

## 9. Closures

A **closure** `|a, b| body` is an anonymous function. Its body is an expression or a block
`{ ... }`. A closure may use every variable in scope, here `m`:

```imp
fn summod(usize m, usize[n] xs) -> usize {
    fold(0, |a, b| (a + b) % m, xs)
}
```

Closures are deliberately limited. A closure may appear only as the function argument of
`fold` or `while`, and it is always inlined at the place where the construct calls it.

- A `fold` closure takes exactly two parameters, which are names.
- A `while` closure takes exactly one parameter, a name or a tuple pattern.
- A bare name `g` means `|a, b| g(a, b)` in a `fold`, and `|s| g(s)` in a `while`. Operators
  are allowed as bare names in a `fold` only.

In most languages a closure is a value: a pointer to code plus an environment that holds the
captured variables. Calling it is an indirect call, which the optimiser cannot see through, so
it cannot inline or vectorise the loop around it. IMP has no closure values, so none of this
exists: a captured variable is just a variable, and a captured array is not copied. A closure
costs exactly as much as writing its body out by hand.

## 10. Overloading and dispatch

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

### The cost of dispatch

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

## 11. Intrinsics

An **intrinsic** declares a function that is implemented by an LLVM operation instead of an
IMP body:

```imp
intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";
intrinsic fn tof64(usize) -> f64 = "uitofp";
```

The string names an LLVM intrinsic without its type suffix (`"llvm.sqrt"`, the suffix is
derived from the signature), or an LLVM instruction (`"uitofp"`, `"icmp ult"`). The compiler
rejects names it does not know or that do not fit the signature.

Intrinsics take unnamed scalar arguments and return one scalar. Otherwise an intrinsic is an
ordinary member of its family, so it can be overloaded with IMP functions. Lift it to arrays
with a comprehension:

```imp
fn sqrt(f64[d>0:shp] arr) -> f64[d>0:shp] {
    [sqrt(arr[iv]) : iv < shp]
}
```

Intrinsics are assumed to be pure. Conversions between base types are intrinsics too: see the
`to<T>` functions in [stdlib/src/stdlib.imp](stdlib/src/stdlib.imp).

### Why intrinsics

LLVM already knows what `llvm.sqrt` means. It can evaluate it on constants, it often compiles
it to a single instruction (`sqrtsd` on x86), and it can vectorise a loop of square roots into
an instruction that computes several at once. A square root written by hand in IMP would get
none of this, and writing a correct one is hard. Intrinsics give IMP a maths library without
the compiler having to implement it.

Intrinsics are scalar-only so that loops over arrays stay in IMP, where the compiler can see
them. That keeps optimisations such as merging two adjacent comprehensions into one loop
possible (planned), which a call to an opaque array function would prevent.

## 12. The host interface

`build_module(file, name)` compiles `file` into `OUT_DIR` and links it into the host crate.
The host includes `<name>.rs`, which has one Rust function per family:

- The function is named after the IMP function. When the name has several families, the base
  types of the arguments are appended: `foo_i32` next to `foo_f64`. An operator is named by a
  word: `add`, `sub`, `mul`, `div`, `mod`, `and`, `or`, `bitand`, `bitor`, `bitxor`, `shl`, `shr`, `lt`,
  `le`, `gt`, `ge`, `eq`, `ne`, and `neg` and `not` for the unary ones. Both `+` functions in section 1 take two `i32`s, so they
  are one family and the Rust function is just `add`. A Rust keyword is a raw identifier
  (`r#mod`), or gets a `_` suffix where Rust forbids that (`self_`). Two functions with the same
  Rust name (`foo_i32` for `foo(i32)` next to `foo(u32)`, and a function named `foo_i32`) are a
  compile error.
- An argument that is a scalar in every instance of the family is a plain Rust value (`usize`,
  `f64`, ...). Any other argument is an `ImpArray<T>`, built with `ImpArray::new(shape, data)`,
  `ImpArray::vec(data)` or `ImpArray::scalar(value)`. The data is in row-major order.
- The result is `Result<_, ImpError>`. The function checks the match conditions of each
  instance itself, and returns `Err(ImpError::NoMatchingUdf)` when no instance accepts the
  arguments' shapes.
- A tuple result is a Rust tuple.
- Read a result with `.shape()`, `.dim()`, `.extent(axis)`, `.data()` and `.unwrap_scalar()`.

A debug build of the host also enables `debug_print` and IMP's debug checks, like
`debug_assertions` in Rust.

### Sharing arrays with IMP

An `ImpArray<T>` is a counted handle to an array. `clone()` takes another reference and dropping
a handle gives one up. Neither copies the elements. A function takes its array arguments by
value: passing `a` hands the reference over, so IMP may update the array in place, and passing
`a.clone()` keeps it, so an update copies.

```rust
let a = ImpArray::vec(vec![1, 2]);
let b = incr(a.clone())?;   // copies: `a` is still held
let c = incr(a)?;           // in place
```

Results are not copied either, and two of them may be handles to one array. No handle gives
mutable access, so an update is never visible through another handle. `ImpArray::new` takes over
the `Vec`'s buffer without copying it.

Counts are not atomic, so an `ImpArray` is neither `Send` nor `Sync`. To move an array to
another thread, copy its data into a `Vec`.

### Reading and writing arrays

With the `serde` feature of `imp`, `ImpArray<T>` implements serde's `Serialize` and `Deserialize`
for every element type that does:

```toml
imp = { path = "../../imp", features = ["serde"] }
```

An array is written as its shape and its data in row-major order. With `serde_json`:

```rust
let a = ImpArray::new(vec![2, 2], vec![1, 2, 3, 4]);
let json = serde_json::to_string(&a)?;   // {"shape":[2,2],"data":[1,2,3,4]}
let b: ImpArray<i32> = serde_json::from_str(&json)?;
```

Reading gives an error if the shape does not match the number of elements.

### Counting arrays in tests

In a debug build, `imp::stats` counts per thread what happens to arrays:

| `imp::stats::get()` | Counts |
|---|---|
| `allocated` | arrays created, by the host or by IMP, including temporaries and copies |
| `freed` | arrays whose count reached 0 |
| `updates_in_place` | `@setVxAxS` that overwrote its array |
| `updates_copied` | `@setVxAxS` that copied it first |

`imp::stats::live()` is the number of arrays that exist now, and `imp::stats::reset()` sets the
four counters to 0 without changing it. `allocated` and `freed` depend on optimisations, so a
test should rely on `live()`. A dry run, which evaluates a comprehension's body once only to
learn the cell shape, also counts in `updates_in_place` and `updates_copied`, so a test should
rely on those only where no dry run happens. The module does not exist in a release build, so a
test that uses it needs `#[cfg(debug_assertions)]`.

### Shape knowledge at the boundary

The compiler cannot know which shapes the host will pass, so a function called from Rust starts
with no shape knowledge beyond its own type patterns. The calls inside it then often need
dispatch wrappers, and loops have run-time bounds. Two things help:

- Make the work per call large. One call that processes a whole image pays the boundary cost
  once; one call per pixel pays it for every pixel.
- Give exported functions precise types. `f64[yres,xres,2]` tells the compiler more than
  `f64[d:shp]`.

The planned solution is **execution-time specialisation**: the runtime records the shapes each
function is actually called with, and compiles a specialised instance for shapes that recur.
After a few calls of `matmul` with two 500×500 matrices, it would compile `matmul` for exactly
that shape, and later calls would use it.
