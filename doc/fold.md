# Fold syntax

```imp
let x = fold(neutral, foldfun, arr);
```

The third argument is any array: a variable, a call, a selection, or a tensor comprehension
(which is just an array value). The neutral element's rank `dn` splits `arr` into a **frame**
and **cells**: the cells are the trailing `dn` axes and must have the neutral element's shape;
the frame is the rest. The result folds `foldfun` over all cells, starting from `neutral`.

```
neutral :: T[d:shp]
foldfun :: (T[d:shp], T[d:shp]) -> T[d:shp]
arr     :: T[e:frame,d:shp]
x       :: T[d:shp]
```

This is notation, not a type pattern: `ATP` rejects two unconstrained rank captures in one
argument (fold-array Q12), so a function folding a general array writes `arr` as `T[_:_]` or
names only one segment.

`foldfun` must be associative and commutative, and `neutral` an identity of it; the order of
the calls is unspecified. `TI` accepts a cell type that is less precise than the accumulator
type, as long as it is not provably different (ast-refactor Q94), and reports a provable
mismatch as an error. Anything else is checked at run time. See
[design/fold-array.md](design/fold-array.md) for the full semantics, typing, and edge cases.

```
fn sum(i32[d:shp] arr) -> i32 {
    fold(0i32, +, arr)
    //   |     |
    //   |     Scalar-scalar addition
    //   Scalar neutral: every element is a cell
}

fn sumlast(i32[d:shp,n] arr) -> i32[n] {
    fold([0i32 : _ < [n]], +, arr)
    //   |                 |
    //   |                 Vector-vector addition
    //   Neutral of rank 1: the cells are the rows arr[iv], of type i32[n]
}
```

`sumlast` aborts at run time today for an array of rank above 2: see the `ATP`
segment-binding item in [TODO.md](../TODO.md).

In some cases the fold function needs variables from the surrounding scope.
For this, `fold` takes a closure.

Thus, writing `+` means the same as `|a, b| a + b`.

A function argument of `fold` is either a bare function name or operator (`fold(0i32, +, arr)`), or a closure `|a, b| body` (see [design/closures.md](design/closures.md)).
A bare name `g` is shorthand for `|a, b| g(a, b)`.
The closure has exactly two parameters, and its body may use every variable in scope (captures).
The hole syntax `foo(x, _, y, _, z)` was removed: write `|a, b| foo(x, a, y, b, z)`.

This is useful in for example the convex hull algorithm, where we want to check which of any two points `u` and `v` is farthest from the line between two locally defined points `p` and `q`.

Here a point is an `f64[2]`, and `dist(p, q, u)` stands for the distance of `u` to the line
through `p` and `q` (not shown).

```
fn frt(f64[2] p, f64[2] q, f64[2] u, f64[2] v) -> f64[2] {
    if dist(p, q, u) > dist(p, q, v) { u } else { v }
}

fn farthest(f64[2] p, f64[2] q, f64[n,2] ps) -> f64[2] {
    let neutral = p; // p has distance 0 so will never be the farthest
    fold(neutral, |u, v| frt(p, q, u, v), ps)
}
```

The closure is inlined in the generated loop, so there is no function call and no closure value at run time.

### Pitfall: a closure is not a left fold

`f` must be associative and commutative with `neutral` as its identity, and the order of calls is unspecified.
A closure makes it easy to break this by accident, and the compiler cannot detect it.
The number of calls is unspecified too, so whether a run-time abort in the closure body (division by zero, out-of-bounds selection) happens is unspecified.

```
// Wrong: this is a left fold. fold may combine two partial sums with it.
fold(0i32, |acc, x| acc + x * x, a)
// Right: square first, then sum.
fold(0i32, +, [a[iv] * a[iv] : iv < [n]])
```

A sequential left fold may be added later as a separate construct.
