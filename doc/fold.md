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
    fold({ 0i32 | _ < [n] }, +, arr)
    //   |                   |
    //   |                   Vector-vector addition
    //   Neutral of rank 1: the cells are the rows arr[iv], of type i32[n]
}
```

`sumlast` aborts at run time today for an array of rank above 2: see the `ATP`
segment-binding item in [TODO.md](../TODO.md).

In some cases it is useful to have partial application.
This is not actually possible in our language, but we can mimic it.

For this, we use a special notation for the fold function: `foldfun(x,_,y,_,z)`.
Namely, it is written like a function application (where x, y, and z are local variables),
and where the two underscores are rewritten by the to-be-folded arguments.

Thus, writing `+(_, _)` means the same as just writing `+`.

This is useful in for example the convex hull algorithm, where we want to check which of any two points `u` and `v` is farthest from the line between two locally defined points `p` and `q`.

Here a point is an `f64[2]`, and `dist(p, q, u)` stands for the distance of `u` to the line
through `p` and `q` (not shown).

```
fn frt(f64[2] p, f64[2] q, f64[2] u, f64[2] v) -> f64[2] {
    if dist(p, q, u) > dist(p, q, v) { u } else { v }
}

fn farthest(f64[2] p, f64[2] q, f64[n,2] ps) -> f64[2] {
    let neutral = p; // p has distance 0 so will never be the farthest
    fold(neutral, frt(p, q, _, _), ps)
}
```

Since we don't actually have partial application, the underscores are replaced by the actual arguments during code generation (in the generated loop).
Thus, at that point they are simply function applications.

TODO: in the future, we might be better of implementing lambda functions generally, rather than this weird fix specifically for fold. This would allow us to write `fold(neutral, |x, y| frt(p, q, x, y), ps)` instead of the current `fold(neutral, frt(p, q, _, _), ps)`.
