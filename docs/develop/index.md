# Development

This part is for people who work on IMP itself. It describes how the compiler and runtime are
structured, the reasons behind those choices, and the conventions for the source code.

You do not need it to use the language; for that, read the [Tutorial](../tutorial/index.md). For what a
program means, rather than how it is implemented, see the [Rules](../rules/index.md).

- [Architecture](architecture.md): the pipeline, the two forms of the AST, and the phase driver.
- [Testing](testing.md): the unit, golden and system test layers, and the golden-case format.
- [Memory checking](memory-checking.md): running the tests under AddressSanitizer and Valgrind.
- [Performance benchmarks](performance.md): instruction counts, and how pull requests are checked for
  regressions.
- [Code conventions](conventions.md): how the compiler's source code is documented, structured and
  tested.

More chapters will follow.

## Building

The compiler needs LLVM 23 with its headers. So does building a host, as `imp_lang` is a build
dependency. It is found through `llvm-config-23` or `llvm-config` on the `PATH`. If LLVM 23 is not
there, set `LLVM_SYS_231_PREFIX` to its installation directory, such as `/usr/lib/llvm-23`.
