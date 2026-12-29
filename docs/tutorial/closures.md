# Closures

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
