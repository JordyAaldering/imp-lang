# Closures

Originally I assumed only the fold would need closures, so we made a unique syntax:

```imp
fold(neutral, foo, arr)

fold(neutral, bar(x, _, y, _, z), arr)
```

Where `foo` has two arguments and `bar` has five.

Where the two folded values are placed in the holes.
This was already odd and potentially unclear, but was I price I was willing to pay at that point.
However, now the plan is to also add a `foldfix` for loop operations.
Here, we again need the same thing, where we potentially need to capture surrounding variables.
Rather than again going with this weird syntax, I think a more natural evolution is to now introduce closures:

```imp
fold(neutral, foo, arr)

fold(neutral, |a, b| bar(x, a, y, b, z), arr)
```

`a` and `b` could even be tuples, which is especially relevant for `foldfix`.

```imp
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

Problems start to appear when we try to pass arrays into closures.
Scalars like in the example above are simple; we can just copy them.
However, we can't clone an entire array into each iteration of a closure.
They must be passed by reference.

Actually, will that be a huge problem?
With reference counting, we should automatically send everything by reference I think, only cloning the data when needed.
For closures we could in the very least give a warning when the user tries this, if not an error.
I don't yet have a good idea for what this should look like.
Perhaps for an initial implementation we should pick whatever is easiest, probably just passing a reference to the passed arrays from the outer scope, and copying known scalars.
This might break, but it gives us a starting point.
I really want some more nice examples, like Mandelbrot, before I start improving the compilation process.
I first need a bunch of examples to play around with the syntax, now that it is still relatively cheap to adjust.

The above is a main point of concern for the design of closures that we should carefully consider, but I'm sure there are more issues.

How do we deal with this within LLVM?
Trampolines?

## Outcome

This note is superseded by [design/closures.md](design/closures.md).
Closures are second-class: they may appear only as the function argument of a built-in construct (`fold` and `while`), and they are always inlined where the construct calls them.
There is no function pointer and no environment, so no trampolines are needed.
Captured arrays are not copied.
A closure takes exactly one parameter in a `while`: a name, or a tuple pattern `|(t, v)|` whose elements may be annotated or be `_`, which binds nothing. See [design/while.md](design/while.md). A `fold` closure cannot use a tuple pattern.
