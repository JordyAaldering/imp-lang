# Image blurring with a stencil

![]()

This example blurs an image by applying a 5 by 5 binomial stencil.
Each output pixel is a weighted combination of its neighbourhood, smoothing abrupt changes in colour while preserving the overall shape of the image.

Stencil computations are a common pattern in image processing, scientific simulation, and edge detection.
They are useful for expressing operations that repeatedly combine local data across a grid.

```rust
cargo run --release -p stencil
```

The program reads `assets/netherrack.png` and writes the blurred image to `assets/blurred.png`.
