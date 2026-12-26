# Tensor comprehensions

Tensor comprehensions describe the construction of a tensor by applying an expression to a range of indices.
They are inspired by SaC's with-loops.

```imp
arr = [expr(iv) : lb <= iv < ub];

arr = [expr(iv) : iv < ub];
```

The index variable `iv` is bound by the comprehension and can be used in the expression.
Bounds are specified using half-open intervals: the lower bound is inclusive, and the upper bound is exclusive.
If no lower bound is specified, it defaults to zero.

An array literal also starts with `[`. `[]` is the empty array literal, and `[` followed by a
statement (`let` or `debug_print`) starts a comprehension. Otherwise, after the first
expression, `:` makes a comprehension and `,` or `]` an array literal: `[x]` is a one-element
array, `[x : i < n]` a comprehension. The choice is made once, after the first element, so
`[a, b : i < n]` is an error.

## Tensor body

Each partition ends with an expression, but may be preceded by multiple let-bindings.

```imp
arr = [
    let x = 1;
    let y = 2;
    x + y : iv < shp
];
```

## Index vector unpacking

Often, we want to unpack the index vector into its components for use in the expression.

```imp
arr = [expr(i, j) : [i,j] < [n,m]];
```

Which is syntactic sugar for:

```imp
arr = [
    let usize[2] _ = iv;
    let i = @selVxA([0], iv);
    let j = @selVxA([1], iv);
    expr(i, j) : iv < [n,m]
];
```

The annotation makes the compiler prove that the upper bound has as many elements as there are
names. An upper bound whose length is wrong or not known is an error.

## Partitions

A tensor comprehension can be partitioned into multiple segments, each with its own bounds and expression.
The segments are separated by semicolons.

```imp
arr = [
    expr1(iv) : iv < mid;
    expr2(iv) : mid <= iv < shp
];
```

Partitions may overlap.
If multiple partitions include the same index, the expression of the **first matching partition** (in source order) determines the value of that output element.
Thus, earlier partitions take precedence over later ones.

The resulting tensor's shape is the element-wise maximum of the upper bounds of all partitions.
A partition whose range is empty (`lb >= ub` on some axis) still counts in this maximum.
All bounds of all partitions must have the same length, which is the rank of the resulting tensor's leading axes.

It is required that the union of all partitions covers the entire range of the resulting tensor.
Every output element must be assigned a value by at least one partition.
The resulting tensor's shape determines the range that must be covered.

Coverage is not enforced yet: an element that no partition covers is 0.
This is not the intended final semantics; uncovered elements will become an error.

For example, overlapping partitions are useful when implementing non-wrapping stencil operations.
Rather than explicitly defining separate partitions for the edges of a matrix, we can provide a fallback partition that covers the entire range:

```imp
arr = [
    stencil(iv) : [1,1] <= iv < [n-1,n-1];
    input[iv]   : iv < [n,n]
];
```

The first partition computes the stencil for interior elements, while the second copies the remaining elements from the array `input`.
Although both partitions cover the interior, the first partition takes precedence.

This is particularly useful for rank-polymorphic implementations.
Without overlapping partitions, defining the complement of an interior region would require explicitly describing all edges and corners.
The number of required partitions would grow with the tensor rank.
With partition priority, a single fallback partition suffices regardless of rank.

### Semantics and execution order

Partition priority is part of the language semantics, not an implementation detail.
The compiler must ensure that the result is equivalent to evaluating partitions in reverse order, with earlier partitions taking precedence.

One straightforward implementation is to generate a separate loop for each partition, executing the loops in reverse source order.
Later partitions initialise the output first, and earlier partitions overwrite their results where necessary.

For example:

```imp
arr = [
    stencil(iv) : [1,1] <= iv < [n-1,n-1];
    input[iv]   : iv < [n,n]
];
```

Can initially be implemented conceptually as:

```text
for iv in [0,0] ..
[n,n]:
    arr[iv] = input[iv]

for iv in [1,1] ..
[n-1,n-1]:
    arr[iv] = stencil(iv)
```

This approach is straightforward to implement for both CPU and GPU backends.
It does, however, perform redundant computation and writes in overlapping regions.
It also requires execution ordering: a later partition must not overwrite the result of an earlier partition.

For CPU execution, this can be achieved by synchronising the loops.
For GPU execution, separate kernel launches on the same ordered execution stream can provide the required ordering.

The initial implementation should favour this simple approach over more sophisticated partition analysis.
In particular, there is no need to generate conditionals inside the loops or kernels.

### Potential optimisations

There are several possible optimisations to reduce redundant computation and synchronisation overhead.

- **Explicit partition decomposition:** The compiler could determine the effective, non-overlapping region of each partition by subtracting the regions covered by earlier partitions.
This would allow partitions to execute independently without redundant writes.
- **Loop merging:** Multiple partitions could be merged into a single loop or GPU kernel, with a conditional selecting the appropriate expression.
This avoids separate loop or kernel launches, at the cost of introducing branches.
- **Branch ordering and prediction:** If the compiler can determine that one partition is likely to apply more frequently, it could order the generated conditions to favour that case.
On CPUs, branch prediction may make this approach particularly effective when one case is dominant.
On GPUs, branch divergence and execution characteristics must also be considered.
- **Static overlap analysis:** The compiler could determine whether partitions overlap and whether their execution order can safely be relaxed.
If the compiler can prove that partitions write to disjoint regions, they may execute concurrently.
- **Specialised GPU generation:** Instead of launching a separate kernel for every partition, the compiler could generate a single kernel that handles multiple partitions, potentially using different execution regions or masks.

These optimisations are not required for the initial implementation.
The important requirement is that they preserve the defined partition priority semantics.

In particular, partitions may execute simultaneously only when the compiler can establish that doing so cannot change the result.
Overlapping writes must otherwise respect the specified priority.

## Step and width

Step and width can be specified for each partition to control the iteration over the indices.
The step defines the increment over the index, and the width defines the number of consecutive indices to be included in each step.

The width must not exceed the step, as the step is relative to the start of the partition.
The width is optional and defaults to 1 if not specified.

```imp
arr = [expr(iv) : iv < [50,60] step [10,5]];

arr = [expr(iv) : iv < [50,60] step [10,5] width [5,1]];
```

The step and width are specified independently for each partition.
They determine which indices belong to that partition and therefore also affect which expression takes precedence when partitions overlap.

As with ordinary partitions, the union of all partitions must cover the entire output range.
Overlapping iteration regions are allowed, and the first matching partition determines the resulting value.
