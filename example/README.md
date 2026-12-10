TODO: having the examples as actual binaries is a bit odd.
We should put them in `examples/` instead. That also makes it easier to have multiple examples.
For each `example.rs` we should have a similarly named `example.imp`.
If we get to modules, they should be named e.g. `foo_a.imp` and `foo_b.imp` for `foo.rs`.

Or perhaps, since most examples might as well serve as tests we can put them in the `tests/` directory instead.
I think that is a better idea.
