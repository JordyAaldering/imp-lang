# Tensor comprehensions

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

## Why comprehensions instead of loops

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

## Partitions

A comprehension may have several **partitions**, separated by `;`, each with its own body and
range:

```imp
fn cat(usize[n] a, usize[m] b) -> usize[o] {
    let o = n + m;
    [@selVxA([i], a)   : [i] < [n];
     @selVxA([i-n], b) : [n] <= [i] < [o]]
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
