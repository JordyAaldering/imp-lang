# Values

Every value is an **array**. An array has a **base type** (its element type), a **rank** (its
number of axes) and a **shape** (the vector of its extents, one per axis). A scalar is an array
of rank 0 with shape `[]`.

| Rank | Example | Shape |
|---|---|---|
| 0 | `5` | `[]` |
| 1 | `[1, 2, 3]` | `[3]` |
| 2 | a 2×3 matrix | `[2, 3]` |

The base types are `bool`, `usize`, `u8`, `u16`, `u32`, `u64`, `i8`, `i16`, `i32`, `i64`, `f32` and
`f64`.

A literal's suffix gives its type: `3i32`, `2.5f64`, `255u8`. Without a suffix, an integer
literal is a `usize` and a real literal is an `f32`. A `usize` literal cannot be negative, so
write `-1i32`. A real literal has a fraction, an exponent, or both: `1.5`, `1e5`, `2.5E-3f64`.
Booleans are `true` and `false`.

An array literal lists its elements: `[1, 2, 3]` is a `usize[3]`, `[x]` is a one-element
vector, and `[]` is the empty array.

The one value that is not an array is a **tuple**, a flat group of arrays (see
[Tuples](function-bodies.md#tuples)).

## How arrays are stored

Having one kind of value means one function can work on arrays of every rank (see [Functions and
type patterns](functions.md)). It does not mean every scalar pays for being an array. When the
compiler knows that a value is a scalar, it keeps it as a plain machine value, in a register. Any
other array is a buffer of elements plus its shape.

The elements are stored in **row-major** order: the last axis is contiguous in memory, as in C and
Rust. In an `f64[m,n]`, the elements `a[[i,0]]`, `a[[i,1]]`, ... are neighbours, and `a[[0,j]]`,
`a[[1,j]]`, ... are `n` elements apart. A CPU loads memory in cache lines of typically 64 bytes,
so reading along the last axis is much faster than reading down a column. The matrix
multiplication in
[examples/matmul](https://github.com/JordyAaldering/imp-lang/tree/main/examples/matmul/) uses
this: it transposes `b` once, so that the inner loop reads both matrices along their last axis.
