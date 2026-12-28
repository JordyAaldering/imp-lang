# Cell sorting with the Cellular Potts Model (CPM)

![Cell sorting](potts.gif)

This example simulates two kinds of biological cells separating from an initially mixed arrangement.
The Cellular Potts Model represents individual cells as groups of pixels on a grid and evolves them according to differences in adhesion and a preference for maintaining their size.
As the simulation runs, cells of the same kind cluster together and their boundaries change continuously.

CPMs are useful for studying spatial biological processes such as cell sorting, tissue development, and cell migration.
They make it possible to model irregularly shaped cells while keeping simple rules for interaction and movement.

```sh
cargo run --release -p potts -- --config assets/cell-sorting.toml
```

White pixels are the surrounding medium, dark and light pixels are the two cell kinds, and grey lines mark cell boundaries.

The TOML file is required and controls the initial block grid, CPM temperature and energy parameters, simulation
timing, and colours. `lambda`, `target`, `palette`, and the rows and columns of `adhesion` all use the same kind ordering, with kind zero reserved for the medium.

This format configures the existing CPM and random block initialization.
Artistoo examples which add custom initialization, boundaries, migration, division, or other constraints need corresponding
host or IMP logic in addition to TOML parameters.
A [single-cell configuration](examples/single-cell.toml) demonstrates configuring a single cell kind.

Record a GIF without opening a window:

```sh
cargo run --release -p potts -- --config assets/cell-sorting.toml --record potts.gif --frames 300 --seed 0
```
