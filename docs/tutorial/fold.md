# fold

`fold(neutral, f, arr)` reduces `arr` with the function `f`, starting from `neutral`:

```imp
fn sum(i32[d:shp] arr) -> i32 {
    fold(0i32, +, arr)
}
```

`f` is a function name, an operator (here `+`), or a closure (see [Closures](closures.md)). `arr`
may be any array expression, including a comprehension:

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

## Why the order is unspecified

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
