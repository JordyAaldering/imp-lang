# The host interface

`build_module(file, name)` compiles `file` into `OUT_DIR` and links it into the host crate.
The host includes `<name>.rs`, which has one Rust function per exported family:

- The function is named after the IMP function. When the name has several exported families,
  the base types of the arguments are appended: `foo_i32` next to `foo_f64`. An operator is named by
  a word:
  `add`, `sub`, `mul`, `div`, `mod`, `and`, `or`, `bitand`, `bitor`, `bitxor`, `shl`, `shr`, `lt`,
  `le`, `gt`, `ge`, `eq`, `ne`, and `neg` and `not` for the unary ones. Both `+` functions in [A
  first module](first-module.md) take two `i32`s, so they are one family and the Rust function is
  just `add`. A Rust keyword is a raw identifier (`r#mod`), or gets a `_` suffix where Rust
  forbids that (`self_`). Two functions with the same Rust name (`foo_i32` for `foo(i32)` next to
  `foo(u32)`, and a function named `foo_i32`) are a compile error.
- An argument that is a scalar in every instance of the family is a plain Rust value (`usize`,
  `f64`, ...). Any other argument is an `ImpArray<T>`, built with `ImpArray::new(shape, data)`,
  `ImpArray::vec(data)` or `ImpArray::scalar(value)`. The data is in row-major order.
- The result is `Result<_, ImpError>`. The function checks the match conditions of each
  instance itself, and returns `Err(ImpError::NoMatchingUdf)` when no instance accepts the
  arguments' shapes.
- A tuple result is a Rust tuple.
- Read a result with `.shape()`, `.dim()`, `.extent(axis)`, `.data()` and `.unwrap_scalar()`.

A debug build of the host also enables `debug_print` and IMP's debug checks, like
`debug_assertions` in Rust.

## Exports

A module chooses which functions the host can call with one `export` statement, anywhere between
its functions. It has three forms:

```imp
export all;
export { blur, + };
export all except { clamp, weights };
```

Without an `export`, everything is exported, as with `export all;`. Functions, intrinsics and
operators can be listed. A name stands for all its overloads, so that Rust and IMP dispatch over the
same instances. A list cannot be empty, and an unknown or repeated name is a compile error. So is
an `export all except` that lists every function, since nothing would be exported.

Functions that are not exported can still be called inside the module. They get no Rust function,
so their names cannot clash in Rust, and LLVM can inline or drop them.

## Sharing arrays with IMP

An `ImpArray<T>` is a counted handle to an array. `clone()` takes another reference and dropping
a handle gives one up. Neither copies the elements. A function takes its array arguments by
value: passing `a` hands the reference over, so IMP may update the array in place, and passing
`a.clone()` keeps it, so an update copies.

```rust
let a = ImpArray::vec(vec![1, 2]);
let b = incr(a.clone())?;   // copies: `a` is still held
let c = incr(a)?;           // in place
```

Results are not copied either, and two of them may be handles to one array. No handle gives
mutable access, so an update is never visible through another handle. `ImpArray::new` takes over
the `Vec`'s buffer without copying it.

Counts are not atomic, so an `ImpArray` is neither `Send` nor `Sync`. To move an array to
another thread, copy its data into a `Vec`.

## Reading and writing arrays

With the `serde` feature of `imp`, `ImpArray<T>` implements serde's `Serialize` and `Deserialize`
for every element type that does:

```toml
imp = { path = "../../imp", features = ["serde"] }
```

An array is written as its shape and its data in row-major order. With `serde_json`:

```rust
let a = ImpArray::new(vec![2, 2], vec![1, 2, 3, 4]);
let json = serde_json::to_string(&a)?;   // {"shape":[2,2],"data":[1,2,3,4]}
let b: ImpArray<i32> = serde_json::from_str(&json)?;
```

Reading gives an error if the shape does not match the number of elements.

## Counting arrays in tests

In a debug build, `imp::stats` counts per thread what happens to arrays:

| `imp::stats::get()` | Counts |
|---|---|
| `allocated` | arrays created, by the host or by IMP, including temporaries and copies |
| `freed` | arrays whose count reached 0 |
| `updates_in_place` | `@setVxAxS` that overwrote its array |
| `updates_copied` | `@setVxAxS` that copied it first |

`imp::stats::live()` is the number of arrays that exist now, and `imp::stats::reset()` sets the
four counters to 0 without changing it. `allocated` and `freed` depend on optimisations, so a
test should rely on `live()`. A dry run, which evaluates a comprehension's body once only to
learn the cell shape, also counts in `updates_in_place` and `updates_copied`, so a test should
rely on those only where no dry run happens. The module does not exist in a release build, so a
test that uses it needs `#[cfg(debug_assertions)]`.

## Shape knowledge at the boundary

The compiler cannot know which shapes the host will pass, so a function called from Rust starts
with no shape knowledge beyond its own type patterns. The calls inside it then often need
dispatch wrappers, and loops have run-time bounds. Two things help:

- Make the work per call large. One call that processes a whole image pays the boundary cost
  once; one call per pixel pays it for every pixel.
- Give exported functions precise types. `f64[yres,xres,2]` tells the compiler more than
  `f64[d:shp]`.

The planned solution is **execution-time specialisation**: the runtime records the shapes each
function is actually called with, and compiles a specialised instance for shapes that recur.
After a few calls of `matmul` with two 500×500 matrices, it would compile `matmul` for exactly
that shape, and later calls would use it.
