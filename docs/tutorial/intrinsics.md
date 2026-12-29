# Intrinsics

An **intrinsic** declares a function that is implemented by an LLVM operation instead of an
IMP body:

```imp
intrinsic fn sqrt(f64) -> f64 = "llvm.sqrt";
intrinsic fn tof64(usize) -> f64 = "uitofp";
```

The string names an LLVM intrinsic without its type suffix (`"llvm.sqrt"`, the suffix is
derived from the signature), or an LLVM instruction (`"uitofp"`, `"icmp ult"`). The compiler
rejects names it does not know or that do not fit the signature.

Intrinsics take unnamed scalar arguments and return one scalar. Otherwise an intrinsic is an
ordinary member of its family, so it can be overloaded with IMP functions. Lift it to arrays
with a comprehension:

```imp
fn sqrt(f64[d>0:shp] arr) -> f64[d>0:shp] {
    [sqrt(arr[iv]) : iv < shp]
}
```

Intrinsics are assumed to be pure. Conversions between base types are intrinsics too: see the
`to<T>` functions in
[stdlib/src/stdlib.imp](https://github.com/JordyAaldering/imp-lang/blob/main/stdlib/src/stdlib.imp).

## Why intrinsics

LLVM already knows what `llvm.sqrt` means. It can evaluate it on constants, it often compiles
it to a single instruction (`sqrtsd` on x86), and it can vectorise a loop of square roots into
an instruction that computes several at once. A square root written by hand in IMP would get
none of this, and writing a correct one is hard. Intrinsics give IMP a maths library without
the compiler having to implement it.

Intrinsics are scalar-only so that loops over arrays stay in IMP, where the compiler can see
them. That keeps optimisations such as merging two adjacent comprehensions into one loop
possible (planned), which a call to an opaque array function would prevent.
