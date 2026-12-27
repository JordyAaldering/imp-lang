# Cell sorting with the Cellular Potts Model (CPM)

![]()

This example simulates two kinds of biological cells separating from an initially mixed arrangement.
The Cellular Potts Model represents individual cells as groups of pixels on a grid and evolves them according to differences in adhesion and a preference for maintaining their size.
As the simulation runs, cells of the same kind cluster together and their boundaries change continuously.

CPMs are useful for studying spatial biological processes such as cell sorting, tissue development, and cell migration.
They make it possible to model irregularly shaped cells while keeping simple rules for interaction and movement.

```rust
cargo run --release -p potts
```

White pixels are the surrounding medium, dark and light pixels are the two cell kinds, and grey lines mark cell boundaries.
