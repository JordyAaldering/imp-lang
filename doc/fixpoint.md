# **Fixpoint**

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

Rather than introducing general-purpose loops, we could provide a more restricted construct: `fixpoint`.

The idea is to express an iterative computation in terms of an initial value, a condition that determines whether iteration should continue, and an update function that produces the next value.

This might be sufficient for many iterative computations in an array language without introducing more generic loop constructs.

## **The&#x20;**`fixpoint`**&#x20;function**

The proposed interface is:

```
fixpoint(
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
fn fixpoint(initial, condition, update) {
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

The previous recursive implementation can be rewritten using `fixpoint`:

```
fn escape_time_and_value(f64[2] c, usize depth) -> (usize, f64[2]) {
    fixpoint(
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

This is also relevant to other higher-order functions in `imp`. For example, the current `fold` syntax is:

```
fold(init, foo(x, _, y, _, z), arr)
```

Here, the underscores indicate the arguments supplied by `fold,` while the other arguments are captured from the surrounding scope.

A more general and arguably clearer approach would be to use lambda functions:

```
fold(init, |a, b| {
    foo(x, a, y, b, z)
}, arr)
```

This makes the arguments and their relationship to the surrounding function explicit.

The same approach works naturally for `fixpoint`, where the condition and update functions are defined locally and can capture values from the surrounding scope. In the Mandelbrot example, both lambdas capture `c` and `depth` as needed.

## **Comparing consecutive values:&#x20;**`fixpoint2`

One possible extension would be to introduce a second function, `fixpoint2`, which allows the condition to compare the previous and current values.

For example, consider an iterative computation that should stop once consecutive values are sufficiently close:

```
let step = 9.9;
fixpoint2(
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

However, this introduces an additional question: what should happen during the first iteration, when there is no previous value? We could skip the condition until the second iteration, but this would make the semantics different from `fixpoint`.

More importantly, **a separate&#x20;**`fixpoint2`**&#x20;is not necessary**.

The update function can simply return additional state alongside the value being iterated. The condition can then inspect that state on the next iteration.

For example, the delta can be stored in a tuple:

```
fixpoint(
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

Therefore, `fixpoint2` should not be implemented. The ordinary `fixpoint` function, together with tuple-based state, is sufficient.

## **Design considerations and future work**

A few aspects are worth considering when implementing `fixpoint`:

- **Type constraints:** The initial value, condition argument, and update argument must have compatible types. The condition must return a boolean, and the update must return the same type as the initial value.
- **Tuple state:** Tuples allow multiple pieces of iteration state to be maintained and updated together. This avoids needing special variants of `fixpoint` for different numbers of state variables.
- **Captured values:** Lambda functions should be able to capture values from their surrounding scope. These values do not need to be included in the iteration state unless they change between iterations.
- **Code generation:** The construct should ultimately compile to an iterative implementation rather than recursive function calls. This avoids relying on recursion for potentially large iteration counts.
- **Array execution:** Since `imp` is an array language, it is worth considering how `fixpoint` behaves when its initial value contains arrays. In particular, different elements might reach their termination conditions at different iterations. This could have implications for execution efficiency and the eventual implementation of parallel execution.

The central design decision is to keep `fixpoint` deliberately small. It provides a general mechanism for repeated computation, but does not expose arbitrary loop control, mutable iteration variables, or separate termination mechanisms.

Whether this is sufficient for all intended use cases remains to be seen. However, it seems like a reasonable starting point before introducing more general loop constructs.
