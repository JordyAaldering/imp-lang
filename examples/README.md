# Examples

Every example is a Rust crate with an IMP module in `src/<name>.imp`.
The module does the computation.
The Rust code in `src/main.rs` is the host: it handles input, output and windows.

Run an example, or its tests, from anywhere in the repository:

```sh
cargo run --release -p <name>
cargo test -p <name>
```

## Interactive and animated

These open a window, except for `conway`, which prints to the terminal.
Escape closes the window.

- [`conway`](conway/): Conway's Game of Life.
  Takes a pattern in the RLE format, of which there are a few in [conway/assets/](conway/assets/): `cargo run --release -p conway -- --clear examples/conway/assets/gosperglidergun.rle` (this path is relative to the root of the repository).
  Ctrl+C stops it.
- [`mandelbrot`](mandelbrot/): the Mandelbrot set, coloured by escape time.
  Drag with the left mouse button to zoom in on a region, and right click to go back.
- [`pathfinding`](pathfinding/): shortest paths on a grid, with the Bellman-Ford algorithm.
  Left click to place the start and the end in turns, and right click to add or remove a wall.
  Cells are coloured by their distance from the start.
- [`potts`](potts/): cell sorting with the Cellular Potts Model.
  Two kinds of cells start out mixed, and separate because of differences in adhesion.
- [`voronoi`](voronoi/): a Voronoi diagram of moving points.
  Every pixel gets the colour of the point closest to it.

## Numerical

These print their result, except for `stencil`, which writes an image.

- [`matmul`](matmul/): matrix multiplication, in a naive version and one that first transposes the second matrix, so that both are read along their rows.
  Takes the sizes `u v w`, to multiply a `u`×`v` by a `v`×`w` matrix: `cargo run --release -p matmul -- 2 3 4`.
- [`nbody`](nbody/): simulates the gravity between the Sun and the four giant planets.
  Takes the number of time steps.
- [`perlin`](perlin/): two-dimensional Perlin noise.
- [`stencil`](stencil/): blurs an image with a 5×5 binomial kernel.
  Reads `netherrack.png` from [stencil/assets/](stencil/assets/), and writes `blurred.png` next to it.
- [`xoshiro`](xoshiro/): the xoshiro256 random number generators, with uniform and normal distributions, and independent streams for parallel computations.
