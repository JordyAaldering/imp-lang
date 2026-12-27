# Matrix multiplication

![]()

This example multiplies two matrices and prints the result.
It compares a direct expression with a version that first transposes the second matrix, allowing both inputs to be read as contiguous
rows.

Matrix multiplication is a fundamental operation in linear algebra, graphics, statistics, and machine learning.
It is also useful for demonstrating data layout, parallelism, and reductions over arrays.

```rust
cargo run --release -p matmul -- 2 3 4
```

The three arguments are the dimensions `u v w`, multiplying a `u` by `v` matrix with a `v` by `w` matrix.
