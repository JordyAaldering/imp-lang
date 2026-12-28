# Conway's Game of Life

![Conway's Game of Life](conway.gif)

This example simulates Conway's Game of Life, a cellular automaton in which each cell lives or dies according to the number of living cells around it.
Simple local rules produce still lifes, oscillators, moving patterns, and other complex behaviour.

The Game of Life is useful for exploring emergence and cellular automata.
It also provides a compact example of a computation performed independently over a grid.

```sh
cargo run --release -p conway -- assets/gosperglidergun.rle
```

The example reads a pattern in RLE format and displays it in a window.
Cells are coloured by how long they have been alive.

Record a GIF without opening a window:

```sh
cargo run --release -p conway -- assets/gosperglidergun.rle --record conway.gif --frames 300
```
