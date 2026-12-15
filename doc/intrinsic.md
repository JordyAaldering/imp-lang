# LLVM Intrinsics

## Motivation

The compiler currently needs to implement primitive operations individually. This is manageable for basic arithmetic, but becomes increasingly cumbersome as the language grows. Even relatively simple mathematical operations such as `sqrt`, `log`, and `exp` require dedicated implementations.

Rather than implementing and maintaining all these operations ourselves, we can leverage LLVM's existing functionality.

LLVM provides instructions and intrinsics for many common operations. These are understood by LLVM's optimiser and can often be optimised more effectively than ordinary function calls.

The proposed solution is to introduce `intrinsic` function declarations in `imp`. These associate an ordinary `imp` function signature with an LLVM intrinsic or instruction.

## Built-in primitive operations

LLVM intrinsics do not replace all built-in operations. `imp` should retain a small set of fundamental primitive operations, such as:

- Arithmetic: addition, subtraction, multiplication, division, modulo.
- Comparisons: equality, inequality, and ordering comparisons.
- Boolean operations.
- Basic operations on indices and dimensions.

These operations are fundamental to the language and should be implemented directly by the compiler rather than exposed through intrinsic declarations.

An important reason for this distinction is **specialisation based on argument shapes**.

Performance in an array language often depends heavily on knowing the shapes of arrays at compile time. Operations involving dimensions, indices, and shape calculations are particularly important because they influence how computations are generated and optimised.

For example, consider calculating the total number of elements in an array:

```rust
let size = shape[0] * shape[1] * shape[2];
```

If the dimensions are known during compilation, the compiler should be able to simplify this expression, propagate constants, and specialise the resulting computation accordingly.

Keeping fundamental operations built into the compiler makes it easier to apply such optimisations directly, without relying on LLVM to discover all relevant properties through function calls or intrinsic mappings.

The distinction is therefore:

- **Built-in primitives:** Fundamental language operations that the compiler understands directly and can use during specialisation and optimisation.
- **Intrinsics:** Additional operations, such as mathematical functions, that are mapped to existing LLVM functionality to avoid implementing and maintaining them ourselves.

The built-in primitive set should remain deliberately small. It contains operations that are fundamental to the language or particularly important for compiler optimisations, rather than every operation that happens to have a corresponding LLVM instruction.

The primitives currently also contain type conversions.
These can probably be replaced by intrinsics.
This is not a problem for the type checker, because the intrinsic would be defined as:

```rust
intrinsic fn tobool(i32 x) -> bool = "...";

intrinsic fn tobool(f64 x) -> bool = "...";
```

So the type checker still knows the resulting type.
This does assume that the user did not make a mistake in the llvm identifier.
This will most likely only exist in the standard library anyway, or for advanced users, so I don't consider it an issue yet.

## Syntax

An intrinsic is declared similarly to an ordinary function, but its implementation is identified by a string:

```rust
intrinsic fn sqrt(f64 x) -> f64 = "llvm.sqrt.f64";
intrinsic fn exp(f64 x) -> f64 = "llvm.exp.f64";
intrinsic fn log(f64 x) -> f64 = "llvm.log.f64";
```

The string identifies the LLVM operation to generate. The compiler is responsible for translating the declaration into the corresponding LLVM instructions or intrinsic calls.

There is no implementation body in the `imp` source code.

Intrinsic declarations are intended primarily for the standard library. Users can use these functions just like ordinary functions, without needing to know about their LLVM implementations.

## Restrictions

Intrinsics are deliberately restricted to scalar arguments and scalar return values.

In particular, they cannot directly accept or return:

- Arrays or tensors.
- Tuples.
- Other compound `imp` data structures.

This avoids having to translate between `imp`'s internal data representations and LLVM function arguments.

If users want to apply an intrinsic to an array, they should use a tensor comprehension:

```rust
intrinsic fn sqrt(f64 x) -> f64 = "llvm.sqrt.f64";

fn sqrt_array(f64[n] values) -> f64[n] {
    [sqrt(values[i]) | i < n]
}
```

This keeps the intrinsic implementation independent of array dimensionality and representation.

It also leaves array execution entirely under the compiler's control. For example, the compiler can eventually merge adjacent tensor comprehensions into a single loop, avoiding intermediate arrays and unnecessary memory operations.

The scalar-only restriction does not prevent the compiler from using LLVM vector operations internally. Vectorisation can remain an optimisation performed by the compiler.

## Purity

All intrinsics are implicitly assumed to be pure.

This means that an intrinsic:

- Does not modify externally observable state.
- Does not depend on mutable external state.
- Produces the same result for the same arguments, within its defined numerical semantics.

The compiler can therefore treat intrinsic calls as pure expressions and LLVM can apply optimisations such as common subexpression elimination and dead code elimination where appropriate.

There is no need for an explicit `pure` annotation at this stage.

This assumption is safe because the compiler controls which LLVM operations are exposed through this mechanism. Only operations compatible with these semantics should be registered as intrinsics.

## Compiler implementation

The compiler maintains a mapping between intrinsic identifiers and their LLVM implementations.

When processing an intrinsic declaration, it should:

1. Parse the function name, argument types, return type, and LLVM identifier.
2. Register the function in the symbol table like an ordinary function.
3. Validate that the declared signature is compatible with the corresponding LLVM operation.
4. When generating a call, emit the appropriate LLVM instruction or intrinsic call instead of an ordinary function call.

For example:

```rust
intrinsic fn sqrt(f64 x) -> f64 = "llvm.sqrt.f64";
```

Conceptually generates:

```llvm
%result = call double @llvm.sqrt.f64(double %x)
```

Not every LLVM operation is an intrinsic function. For example, integer addition is an LLVM instruction rather than an intrinsic. The compiler should therefore support mappings to both LLVM intrinsics and LLVM instructions.

The exact mapping mechanism is an implementation detail. Inkwell provides APIs for looking up LLVM intrinsics and generating LLVM instructions, so there is no need to embed arbitrary LLVM IR in source files or parse LLVM IR strings.

Unknown or incompatible intrinsic identifiers should produce a compiler error rather than silently generating an invalid call.

## Standard library

Intrinsics will primarily be exposed through the standard library.

For example, the mathematical functions can be declared there:

```rust
intrinsic fn sqrt(f64 x) -> f64 = "llvm.sqrt.f64";
intrinsic fn exp(f64 x) -> f64 = "llvm.exp.f64";
intrinsic fn log(f64 x) -> f64 = "llvm.log.f64";
intrinsic fn sin(f64 x) -> f64 = "llvm.sin.f64";
intrinsic fn cos(f64 x) -> f64 = "llvm.cos.f64";
```

This keeps the compiler's primitive operation set relatively small while still providing a useful collection of mathematical functions.

Users can also provide ordinary `imp` implementations of these functions when they need different behaviour. Standard-library functions should not have special status that prevents them from being shadowed or replaced.

The compiler must only generate the LLVM intrinsic when the corresponding intrinsic-backed function is actually selected.

## Design considerations

### LLVM dependency

The intrinsic identifier refers directly to LLVM functionality. This is acceptable because the compiler already targets LLVM.

However, it means that the standard library's intrinsic declarations are tied to the LLVM backend. If additional backends are introduced in the future, their implementations may need separate mappings.

### Numerical semantics

LLVM intrinsics do not necessarily have identical semantics to similarly named functions in the C standard library.

In particular, floating-point behaviour, NaNs, infinities, and fast-math optimisations need to be considered.

The initial implementation should favour strict floating-point semantics. Relaxed floating-point optimisation should be a separate decision rather than an implicit consequence of using intrinsics.

### Intrinsic validation

The compiler should maintain a known set of supported intrinsic identifiers and their expected signatures.

This avoids relying on arbitrary strings and ensures that invalid declarations are caught early.

## Future possibilities

The initial implementation should remain deliberately small. Several extensions could be considered later:

- Additional LLVM intrinsic mappings for mathematical and other common operations.
- Support for more scalar types, such as `f32` and different integer widths.
- Target-specific implementations where CPU or GPU architectures provide specialised operations.
- More advanced vectorisation and vector-function mappings.
- Explicit control over floating-point optimisation and numerical guarantees.

User-defined external functions are explicitly out of scope for now. If interoperability with arbitrary external libraries becomes necessary, that can be designed as a separate feature.

## Summary

The `intrinsic` construct provides a simple way to expose LLVM functionality through ordinary `imp` functions.

It avoids implementing and maintaining a large collection of primitive operations, keeps array handling independent of external function interfaces, and allows LLVM to optimise operations whose semantics it already understands.

The initial design is intentionally restricted: scalar arguments and returns, implicit purity, and a compiler-maintained mapping to known LLVM operations. This should cover the immediate needs without introducing unnecessary complexity.