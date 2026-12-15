# Generic functions

How are we going to implement generic function in imp?
Pretty important; already writing the standard library is a huge pain.
However, I have absolutely no idea how we can do this right.

Sure, type-classes are cool, but they add a bunch of boilerplate and complexity:

```imp
fn add<T>(T[d:shp,n] a, T[d:shp,n] b) -> T[d:shp,n]
where
    T: add(T[n], T[n]) -> T[n]
{
    { a[iv] + b[iv] | iv < shp }
}
```

Do we really need such a complicated approach?
Perhaps we can just naively assume that the programmer made no mistakes, and then we can always error out during monomorphization if it turns out the function cannot be defined for the given arguments.
Then, the syntax could be simpler:

```imp
fn add<T>(T[d:shp,n] a, T[d:shp,n] b) -> T[d:shp,n] {
    { a[iv] + b[iv] | iv < shp }
}

Then, so long as vector-addition is defined for the type T, we get the higher-dimensional addition for free.
This is probably highly complex to implement, might lead to weird edge cases or unclear behaviour to the user.
How would this work with respect to modules?
