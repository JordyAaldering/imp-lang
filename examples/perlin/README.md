# Perlin noise

![]()

This example generates a two-dimensional field of Perlin noise.
It combines smoothly interpolated gradients on a regular lattice to produce random values that vary gradually instead of changing independently at every point.

Perlin noise is useful for generating natural-looking textures, terrain, clouds, and motion in games and computer graphics.
It is also suitable for parallel evaluation because each output point can be computed from its surrounding lattice coordinates.

```rust
cargo run --release -p perlin
```

The program prints a 10 by 10 noise map.
