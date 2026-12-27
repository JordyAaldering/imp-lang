# The Mandelbrot set

![Mandelbrot zoom](mandelbrot.gif)

This example renders the Mandelbrot set by repeatedly applying a complex quadratic function to the coordinates of each pixel.
Points are coloured according to how quickly the iteration escapes, with points in the set shown in black.

The Mandelbrot set is useful as a compact example of complex dynamics and fractals.
It also exposes large-scale parallelism because every pixel can be calculated independently.

```sh
cargo run --release -p mandelbrot
```

Drag with the left mouse button to zoom into a region, right click to return to the previous view.

To automatically zoom toward a complex coordinate, specify its real and imaginary parts:

```sh
cargo run --release -p mandelbrot -- --zoom=-0.75,0.1 --zoom-speed 1.15
```

The zoom speed is the magnification factor per second.

Record a GIF without opening a window:

```sh
cargo run --release -p mandelbrot -- --zoom=-0.75,0.1 --record mandelbrot.gif --frames 300
```
