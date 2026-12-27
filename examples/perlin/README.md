# Perlin noise

![]()

This example generates a two-dimensional field of Perlin noise.
It combines smoothly interpolated gradients on a regular lattice to produce random values that vary gradually instead of changing independently at every point.

Perlin noise is useful for generating natural-looking textures, terrain, clouds, and motion in games and computer graphics.
It is also suitable for parallel evaluation because each output point can be computed from its surrounding lattice coordinates.

```sh
cargo run --release -p perlin
```

The program displays a black-and-white noise map in a window.
The width and height can be passed with `--width` and `--height`.
Drag the slider along the bottom of the window to adjust the noise scale.
