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
```

Then, so long as vector-addition is defined for the type T, we get the higher-dimensional addition for free.
This is probably highly complex to implement, might lead to weird edge cases or unclear behaviour to the user.
How would this work with respect to modules?

## Polymorphism?

There are some functions that are truly polymorphic (that is, they don't touch the underlying type at all), meaning that one function can work for multiple types.
An example is list reversal, which can be defined for any type of list.
Still, one polymorphic implementation is not enough: types can have different sizes in memory (e.g. `i32` vs `i64`).
I'm not sure if with LLVM we can make a truly polymorphic function.
If not, I don't think it is worth the effort to implement polymorphism if practically speaking we still need to generate many versions.
