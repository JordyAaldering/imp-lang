# Functions and type patterns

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

## Why shapes are part of the type

Most optimisations in an array language depend on how much the compiler knows about shapes.
From most to least precise:

| Knowledge | Example type | What the compiler knows |
|---|---|---|
| value known (AKV) | the literal `[1, 2]` | the elements |
| shape known (AKS) | `f64[3,3]` | every extent |
| rank known (AKD) | `f64[m,n]` | the number of axes |
| rank unknown (AUD) | `f64[d:shp]` | nothing |

With a known shape, loop bounds are constants. LLVM can then unroll a short loop completely, or
vectorise it into SIMD instructions that process several elements at once, and the compiler can
choose the right instance of an overloaded function at compile time (see [Overloading and
dispatch](overloading.md)). With only a known rank, the compiler still emits one nested loop per
axis. With an unknown rank, it has to use one flat loop and compute index vectors at run time.

So write the most precise type that is still true. `f64[2]` for a complex number is better than
`f64[n]`, and `f64[m,n]` is better than `f64[d:shp]` when the function only makes sense for
matrices. Rank-polymorphic code is still worth writing. Today the body of
`sum(i32[d:shp] arr)` is compiled once, for an unknown rank, and only gains the caller's shape
when LLVM inlines it. Generating specialised instances of a function for the shapes it is
called with is planned, and then a call with an `i32[4,4]` gets a `sum` compiled for exactly
that shape.

## Arguments in patterns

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

## Return types

A return type has no wildcards. Every name in it is defined in the **function scope**, which is
the arguments and the top level of the body together. Such a name is an argument, a pattern
variable of an argument, or a **body variable**: a name bound by a `let` at the top level of the
body, such as `o` here:

```imp
fn cat(usize[n] a, usize[m] b) -> usize[o] {
    let o = n + m;
    [@selVxA([i], a)   : [i] < [n];
     @selVxA([i-n], b) : [n] <= [i] < [o]]
}
```

A name bound only inside an `if` branch, a comprehension or a closure does not count. A body
variable must fit its use, as an argument must: a `usize` scalar as an extent or a rank, and a
`usize` vector as a shape. A `let` that only names an argument or a pattern variable, such as
`let o = n;`, makes no body variable: `o` is another name for `n`.

A name that occurs in a type pattern of the signature has **one definition**. A top-level `let`
may not bind a pattern variable again, or an argument that a pattern names, and it may bind a body
variable only once. This includes the indexed `let s[0] = 1;`. A nested block may still shadow
the name, and the body may rebind every other name.

A caller does not see the value of a body variable: here the result of `cat` has type
`usize[_]`. Nothing compares a body variable with the result, so it is a promise by the author.

The compiler checks the rest of the return type against the type of the body. The base type must
always agree. When the body's rank is known, the rank and the constants must be proven, and a
pattern variable must not be shown to be something else:

```imp
fn f(i32[n] a, i32[m] b) -> i32[n] { b }  // error: `i32[m]` contradicts `i32[n]`
```

When the body's rank is unknown, a constant extent or a rank is trusted where the body's type
shows only `_` or `_:_`: a body `u64[_:_]` may be declared `u64[d:shp,4]`. It is still an error
where the body's type shows something else, such as a named extent or segment. A scalar result
must always be proven.

The compiler does not remember that a call checked two extents to be equal. With an
`i32[n] a`, an `i32[5] b` and a `+` that needs equal lengths, `a + b` has type `i32[5]`, so
declare that as the return type instead of `i32[n]`.

Where the body's type shows no difference, the return type is trusted: nothing checks the result
at run time. This is common when the body's type is only `_` or `_:_`, as after most calls on
arrays of unknown rank. The return type is a promise to the caller, which uses it as shape
knowledge, so a wrong return type is undefined behaviour.

## Patterns the compiler cannot split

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
