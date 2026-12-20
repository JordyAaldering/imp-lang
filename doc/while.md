# **while**

## **Language note**

`while(init, cond, update)` is a built-in construct for repeated computation. It replaced the `foldfix` proposed below. The full design is [design/while.md](design/while.md).

```
fn gcd(usize a, usize b) -> usize {
    let (g, _) = while((a, b), |(_, b)| b != 0, |(a, b)| (b, a % b));
    g
}
```

- Starting from the state `init`, it evaluates `cond` on the state. While that gives `true`, the state becomes `update(state)`. The result is the first state for which `cond` gives `false`. With zero iterations the result is `init`.
- The state is one array or a flat tuple of arrays. Its type is exactly the static type of `init`, so `(0, c)` and `(0usize, c)` give the same state.
- `cond` and `update` are closures with exactly one parameter, or bare function names (not operators). The parameter is a name that binds the whole state, or a tuple pattern `|(t, v)|` with one element per component. An element may be annotated (`|(usize t, f64[2] v)|`) or be `_`, which binds nothing.
- `cond` must give a `bool` of rank 0. `update` must provably give the state's type: a result may be more precise than the state only where the state has a wildcard. A loop that changes the shape of its state cannot be written with `while`; use recursion.
- Values that do not change between iterations are captured by the closures and are not part of the state.
- There is no `break`, no `continue` and no iteration limit. If `cond` never gives `false`, the program does not terminate.
- Whether a run-time abort inside `cond` or `update` happens is unspecified, as for `fold`. This allows hoisting work out of the loop.
- To iterate per element, put a tensor comprehension around a `while` on one element: `[escape_time_and_value(cs[iv], depth).0 : iv < [n]]`.
- Tuple patterns also work in `let`: `let (a, b) = e;` and `let (a, _) = e;`. A body annotation is now written `let T y = e;`.

The rest of this note is the original motivation. It uses the name `foldfix` and is kept for history.


## **Motivation**

Currently, `imp` does not have any loop constructs. Repeated computations can be expressed using recursion, but this is not particularly convenient. Consider calculating the escape time of a point in the Mandelbrot set:

```
fn escape_time_and_value_helper(f64[2] c, usize depth, usize t, f64[2] v)
    -> (usize, f64[2])
{
    if t < depth && norm_sq(v) <= 4f64 {
        let v = v * v + c;
        let t = t + 1;
        escape_time_and_value_helper(c, depth, t, v)
    } else {
        (t, v)
    }
}
```

The recursive implementation works, but it introduces several inconveniences:

- The function needs additional arguments to keep track of the iteration state.
- The recursive call makes the actual iteration less apparent.
- Recursion is not necessarily the most natural way to express repeated computations in an array language.

Rather than introducing general-purpose loops, we could provide a more restricted construct: `foldfix`.

The idea is to express an iterative computation in terms of an initial value, a condition that determines whether iteration should continue, and an update function that produces the next value.

This might be sufficient for many iterative computations in an array language without introducing more generic loop constructs.

## **The foldfix function**

The proposed interface is:

```
foldfix(
    initial,
    condition,
    update
)
```

It takes three arguments:

1. **Initial value:** The value from which iteration starts. This can be a scalar or a tuple containing multiple values.
2. **Condition:** A function that takes the current value and returns a boolean indicating whether another iteration should be performed.
3. **Update:** A function that takes the current value and produces the value for the next iteration.

Conceptually, its implementation behaves as follows:

```
fn foldfix(initial, condition, update) {
    let mut value = initial;

    while condition(value) {
        value = update(value);
    }

    value
}
```

This is pseudocode illustrating the semantics, not a proposal to introduce `while` into the language.

The condition is evaluated before each update. Consequently, the initial value is checked as well, and the function returns the last value for which the condition evaluated to false.

Both the condition and update functions receive the same type of value as the initial argument. This makes it possible to keep all iteration state together, for example in a tuple.

## **Example: Mandelbrot escape time**

The previous recursive implementation can be rewritten using `foldfix`:

```
fn escape_time_and_value(f64[2] c, usize depth) -> (usize, f64[2]) {
    foldfix(
        // Initial value
        (0, c),
        // Continue condition
        |(t, v)| {
            (t < depth) && (norm_sq(v) <= 4f64)
        },
        // Update function
        |(t, v)| {
            let t = t + 1;
            let v = v * v + c;
            (t, v)
        }
    )
}
```

The initial value is a tuple containing the iteration counter and the current complex value. Both are updated together on every iteration.

The condition combines the two termination criteria:

- The maximum iteration depth has not been reached.
- The current value has not escaped the Mandelbrot set's escape radius.

As soon as either condition is false, iteration stops and the final tuple is returned.

This keeps the iterative computation in one place without requiring a separate recursive helper function.

## **Lambda functions**

The example uses lambda functions to define the condition and update directly at the call site.

This is also relevant to other higher-order functions in `imp`. For example, `fold` used to take the hole syntax `fold(init, foo(x, _, y, _, z), arr)`, where the underscores were the arguments supplied by `fold` and the other arguments were captured from the surrounding scope.
It was replaced by closures (see [design/closures.md](design/closures.md)):

```
fold(init, |a, b| {
    foo(x, a, y, b, z)
}, arr)
```

This makes the arguments and their relationship to the surrounding function explicit.

The same approach works naturally for `foldfix`, where the condition and update functions are defined locally and can capture values from the surrounding scope. In the Mandelbrot example, both lambdas capture `c` and `depth` as needed.

## **Comparing consecutive values:&#x20;**`foldfix2`

One possible extension would be to introduce a second function, `foldfix2`, which allows the condition to compare the previous and current values.

For example, consider an iterative computation that should stop once consecutive values are sufficiently close:

```
let step = 9.9;
foldfix2(
    100.0,
    |prev, cur| {
        abs(prev - cur) < 0.01
    },
    |prev| {
        prev / step
    }
)
```

The motivation is that some iterative algorithms converge towards a solution rather than terminating based on a property of the current value alone. Comparing consecutive values is a common way of detecting convergence.

However, this introduces an additional question: what should happen during the first iteration, when there is no previous value? We could skip the condition until the second iteration, but this would make the semantics different from `foldfix`.

More importantly, **a separate&#x20;**`foldfix2`**&#x20;is not necessary**.

The update function can simply return additional state alongside the value being iterated. The condition can then inspect that state on the next iteration.

For example, the delta can be stored in a tuple:

```
foldfix(
    (100.0, 0.0),
    |(value, delta)| {
        abs(delta) >= 0.01
    },
    |(value, _delta)| {
        let v = value / step;
        let d = v - value;
        (v, d)
    }
)
```

The first tuple element stores the previous value, while the second stores the current value. The update shifts the current value into the previous position and calculates the next value.

This provides the same functionality without introducing another primitive or different initialization semantics.

Therefore, `foldfix2` should not be implemented. The ordinary `foldfix` function, together with tuple-based state, is sufficient.

## **Design considerations and future work**

A few aspects are worth considering when implementing `foldfix`:

- **Type constraints:** The initial value, condition argument, and update argument must have compatible types. The condition must return a boolean, and the update must return the same type as the initial value.
- **Tuple state:** Tuples allow multiple pieces of iteration state to be maintained and updated together. This avoids needing special variants of `foldfix` for different numbers of state variables.
- **Captured values:** Lambda functions should be able to capture values from their surrounding scope. These values do not need to be included in the iteration state unless they change between iterations.
- **Code generation:** The construct should ultimately compile to an iterative implementation rather than recursive function calls. This avoids relying on recursion for potentially large iteration counts.
- **Array execution:** Since `imp` is an array language, it is worth considering how `foldfix` behaves when its initial value contains arrays. In particular, different elements might reach their termination conditions at different iterations. This could have implications for execution efficiency and the eventual implementation of parallel execution.

The central design decision is to keep `foldfix` deliberately small. It provides a general mechanism for repeated computation, but does not expose arbitrary loop control, mutable iteration variables, or separate termination mechanisms.

Whether this is sufficient for all intended use cases remains to be seen. However, it seems like a reasonable starting point before introducing more general loop constructs.
