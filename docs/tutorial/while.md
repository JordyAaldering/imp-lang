# while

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
- Values that do not change between iterations do not belong in the state: the closures capture
  them (see [Closures](closures.md)).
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

## Why while is so restricted

A `while` compiles to a plain loop: `cond` and `update` are inlined, there are no calls and no
stack growth. Because the state has one fixed type, the compiler knows its shape in every
iteration, and a scalar state such as `(usize, f64)` can stay in registers. An unrestricted
loop with `break` and mutable variables would give the compiler much less to work with.

Whether a run-time abort inside `cond` or `update` happens is unspecified, as for `fold`. This
allows the compiler to move work that does not depend on the state out of the loop. It does not
do this yet.
