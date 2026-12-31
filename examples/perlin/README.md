# Perlin noise

![Perlin noise](perlin.gif)

This example generates a two-dimensional field of Perlin noise.
It combines smoothly interpolated gradients on a regular lattice to produce random values that vary gradually instead of changing independently at every point.

Perlin noise is useful for generating natural-looking textures, terrain, clouds, and motion in games and computer graphics.
It is also suitable for parallel evaluation because each output point can be computed from its surrounding lattice coordinates.

```sh
cargo run --release -p perlin
```

The program displays the noise as a terrain in a window, with a panel of sliders below it.
The noise is the height of the terrain, which is colored as water, sand, grass, forest, rock or snow.
Drag the map to move it, and use the scale slider to zoom in and out around its center.
Press `R` to go back to the initial options, and `Escape` to close the window.

Each option can also be given on the command line:

| Option | Description |
|---|---|
| `--scale` | Distance in noise space between two pixels. Smaller values zoom in. |
| `--offset-x`, `--offset-y` | Position in noise space of the top left corner. |
| `--octaves` | Number of layers of noise that are added together. |
| `--persistence` | Amplitude of each layer relative to the previous one. |
| `--lacunarity` | Frequency of each layer relative to the previous one. |
| `--seed` | Selects a different noise map. |
| `--width`, `--height` | Size of the noise map in pixels. |

```sh
cargo run --release -p perlin -- --scale 0.02 --octaves 6 --seed 42
```

Record a GIF of a moving map, without opening a window:

```sh
cargo run --release -p perlin -- --record perlin.gif --frames 100
```
