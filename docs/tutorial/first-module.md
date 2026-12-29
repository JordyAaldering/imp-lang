# A first module

An IMP module is one `.imp` file. Here is one that adds two vectors:

```imp
fn + (i32 a, i32 b) -> i32 {
    @addSxS(a, b)
}

fn + (i32[n] a, i32[n] b) -> i32[n] {
    [a[iv] + b[iv] : iv < [n]]
}

fn sel(usize[1] idx, i32[n] arr) -> i32 {
    @selVxA(idx, arr)
}
```

The host crate compiles it from its `build.rs`:

```rust
fn main() {
    imp_lang::build::build_module("src/vecadd.imp", "vecadd");
}
```

Its source then includes the generated Rust bindings:

```rust
include!(concat!(env!("OUT_DIR"), "/vecadd.rs"));

use imp::*;

fn main() {
    let a = ImpArray::vec(vec![1, 2, 3]);
    let b = ImpArray::vec(vec![10, 20, 30]);
    let c = add(a, b).unwrap();
    assert_eq!(c.data(), &[11, 22, 33]);
}
```

`Cargo.toml` needs `imp` (the runtime) as a dependency and `imp_lang` (the compiler) as a build
dependency. The examples in
[examples/](https://github.com/JordyAaldering/imp-lang/tree/main/examples/) are set up this way.

The compiler emits LLVM IR, which LLVM optimises (its `O2` pipeline) and compiles to native code
inside `build.rs`. The result is a static library linked into the host, so a call into IMP is an
ordinary native call, plus a check of the argument shapes (see [The host
interface](host-interface.md)).
