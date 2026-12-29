# Design

This part describes how IMP works inside: how the compiler and runtime are structured, and the
reasons behind those choices. It covers subjects such as reference counting and the structure of
overloads.

It is meant for people who work on IMP, or who want to know what happens to their program. You do
not need it to use the language; for that, read the [Tutorial](../tutorial/index.md). For what a
program means, rather than how it is implemented, see the [Rules](../rules/index.md).

- [Architecture](architecture.md): the pipeline, the two forms of the AST, and the phase driver.
- [Code conventions](conventions.md): how the compiler's source code is documented, structured and
  tested.

More chapters will follow.
