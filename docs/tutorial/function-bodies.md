# Function bodies

A body is a list of statements followed by the result expression:

```imp
fn twice(i32[n] a) -> i32[n] {
    let b = a + a;
    b
}
```

The examples here assume that the module defines the operators they use; see
[Operators are functions](operators.md).

`let` binds a name. A later `let` with the same name shadows the earlier one, as in Rust;
nothing is ever mutated. Comments start with `//`.

The exception is a name that occurs in a type pattern of the signature. A top-level `let` may not
bind it again (see [Return types](functions.md#return-types)), but a nested block may shadow it.

Because nothing is mutated, every name has exactly one value. The compiler works on this form
directly (static single assignment, SSA), which is also the form LLVM works on. A computation
can be moved, shared or removed without checking whether something changed in between.

## Conditionals

`if` is an expression. It always has an `else`, and each branch is a block that ends in an
expression:

```imp
fn clamp(usize x, usize hi) -> usize {
    if x < hi { x } else { hi }
}
```

The condition must be a `bool` scalar. Functions may be recursive:

```imp
fn factorial(usize n) -> usize {
    if n <= 1 { 1 } else { n * factorial(n - 1) }
}
```

Recursion is a real function call, which uses stack space. For repeated computation on a state of
fixed type, `while` (see [while](while.md)) compiles to a loop instead.

## Tuples

A function or conditional can return several arrays as a tuple:

```imp
fn divmod(usize a, usize b) -> (usize, usize) {
    (a / b, a % b)
}
```

Take a tuple apart with a projection `t.0`, or with a **tuple pattern** in a `let`, where `_`
binds nothing:

```imp
let (q, _) = divmod(17, 5);
```

Tuples are flat. A tuple cannot hold another tuple or be an array element. These limits keep
tuples free: a tuple is just several values, laid out side by side, with no pointer to follow.
An array of tuples would be stored as several arrays anyway. Tuple parameters, such as
`fn f((i32, i32) t)`, are planned but not supported yet.

## Body annotations

`let T y = e;` states the type of `e`. The compiler proves it or reports an error; it never
adds a run-time check. For now an annotation may use fixed extents and `_`, but no new
pattern variables:

```imp
let i32[_] c = a + a;
```

## debug_print

`debug_print(x);` prints the variable `x` in a debug build of the host. A release build drops
it. When it runs is unspecified, and inside a comprehension the order of the prints is too.
That is the price of having no effects: printing is not part of the program's meaning, so it
must not stop the compiler from moving code.
