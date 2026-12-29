# Tutorial

This part teaches IMP from the beginning, in chapters that build on each other. It covers both
sides of a program: the IMP module that computes, and the Rust host that calls it.

You should be able to read basic Rust. Experience with array or functional languages helps, but
is not needed.

An IMP module has no IO and no state. Everything else (reading files, drawing windows, keeping
state between calls) is done by the **host language**, which is currently Rust. This split is
what makes IMP fast. A function without effects can be evaluated in any order, so the compiler is
free to reorder, merge, parallelise and specialise computations. Rust is good at effects and IMP
doesn't have to be.

Start with [A first module](first-module.md). For complete IMP modules together with their Rust
hosts, see the
[example programs](https://github.com/JordyAaldering/imp-lang/tree/main/examples).
