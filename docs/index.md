# The IMP Book

IMP is a small functional array language that lives inside a Rust program. An IMP module has no
IO and no state: it takes arrays, computes, and returns arrays. Everything else is done by the
host language, which is currently Rust.

```imp
fn matmul(f64[u,v] a, f64[v,w] b) -> f64[u,w] {
    [sum([
        a[[i,k]] * b[[k,j]] : [k] < [v]
    ]) : [i,j] < [u,w]]
}
```

The types say that the inner extents of `a` and `b` must agree, and which shape the result has.
(`sum`, `*` and selection are themselves ordinary IMP functions, left out here.)

This book has three parts:

- The [Tutorial](tutorial/index.md) teaches the language, chapter by chapter. Start here if you
  want to write IMP programs.
- [Development](develop/index.md) is for people who work on IMP itself. It describes the
  architecture of the compiler and the coding conventions.
- [Rules](rules/index.md) defines the language precisely, with grammars and formal semantics.

The [Glossary](glossary.md) defines the terms that all three parts use.

IMP is in development, and so is this book. The source code and example programs are
[on GitHub](https://github.com/JordyAaldering/imp-lang).
