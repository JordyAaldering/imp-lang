# Examples

Every example is a Rust crate with an imp module in `src/<name>.imp`.
The module does the computation.
The Rust code in `src/main.rs` is the host: it handles input, output and windows.

Run an example, or its tests, from anywhere in the repository:

```sh
cargo run --release -p <name>
cargo test -p <name>
```

| Example | Description |
| --- | --- |
| [`conway`](conway/) | Conway's Game of Life. |
| [`kmeans`](kmeans/) | K-means clustering of two-dimensional points. |
| [`mandelbrot`](mandelbrot/) | The Mandelbrot set, coloured by escape time. |
| [`matmul`](matmul/) | Matrix multiplication with two data layouts. |
| [`nbody`](nbody/) | Gravitational simulation of the Sun and four giant planets. |
| [`pathfinding`](pathfinding/) | Shortest paths on a grid with the Bellman-Ford algorithm. |
| [`perlin`](perlin/) | Two-dimensional Perlin noise. |
| [`pi`](pi/) | Monte Carlo estimation of pi using random points. |
| [`potts`](potts/) | Cell sorting with the Cellular Potts Model. |
| [`stencil`](stencil/) | Image blurring with a 5×5 binomial kernel. |
| [`voronoi`](voronoi/) | A Voronoi diagram of moving points. |
| [`xoshiro`](xoshiro/) | Random point generation with xoshiro256+. |
