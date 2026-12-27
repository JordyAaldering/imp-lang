# Conway's Game of Life

![]()

This example simulates Conway's Game of Life, a cellular automaton in which each cell lives or dies according to the number of living cells around it.
Simple local rules produce still lifes, oscillators, moving patterns, and other complex behaviour.

The Game of Life is useful for exploring emergence and cellular automata.
It also provides a compact example of a computation performed independently over a grid.

```rust
cargo run --release -p conway -- examples/conway/assets/gosperglidergun.rle
```

The example reads a pattern in RLE format and displays it in a window: white cells are alive and black cells are dead.
Use `--sleep-ms` (or `-s`) to set the delay between generations in milliseconds (default: 100).
