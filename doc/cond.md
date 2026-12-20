# Conditionals

We support an extended conditional expression.

```imp
let res = if cond {
    let b = a + a;
    let c = b - 1;
    c
} else {
    5
};
```

```imp
let (x, y) = if cond {
    let b = a + a;
    let c = b - 1;
    (c, c)
} else {
    (5, 5)
};
```

Similarly to tensor comprehensions, each branch must end with an expression, which is the returned value.

For now, we return only a single value.

For now, we disallow side effects.
Namely, in the true-branch, b and c must not yet exist.
Or more generally, any variables defined in either conditional scope must be uniquely named.

As a really simple starting point, we can just allow only:
```imp
let res = if cond { expr } else { expr };
```
(So no local statements)

## Allowing 'side effects' (future work)

In the future, it is possible to allow this with relatively simply rewrite rules.
Say `b` would be a variable in the outer scope of the first example, then we can rewrite the conditional internally as:

```imp
let (res, b) = if cond {
    let b2 = a + a;
    let c = b2 - 1;
    (c, b2)
} else {
    (5, b)
};
```

This is syntactic sugar, so I save it for in the future.
We need to get the language in a somewhat stable state first.
