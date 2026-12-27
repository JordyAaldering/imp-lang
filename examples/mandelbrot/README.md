# The Mandelbrot set

![]()

This example renders the Mandelbrot set by repeatedly applying a complex quadratic function to the coordinates of each pixel.
Points are coloured according to how quickly the iteration escapes, with points in the set shown in black.

The Mandelbrot set is useful as a compact example of complex dynamics and fractals.
It also exposes large-scale parallelism because every pixel can be calculated independently.

```rust
cargo run --release -p mandelbrot
```

Drag with the left mouse button to zoom into a region, right click to return to the previous view.
