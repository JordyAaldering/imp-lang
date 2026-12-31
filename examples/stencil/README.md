# Image processing with a stencil

![Stencil operations](stencil.gif)

This example processes an image by applying a stencil operation.
Each output pixel is a weighted combination of its neighbourhood, smoothing abrupt changes in colour while preserving the overall shape of the image.

Stencil computations are a common pattern in image processing, scientific simulation, and edge detection.
They are useful for expressing operations that repeatedly combine local data across a grid.

```sh
cargo run --release -p stencil -- assets/netherrack.png
```

The image is displayed in a window. Use the operation dropdown to choose Gaussian blur, box blur, motion blur, sharpening, outline finding, embossing, or the original image.
The radius control adjusts the three blur operations.

To record every operation on an image as a GIF, without opening a window:

```sh
cargo run --release -p stencil -- assets/netherrack.png --record stencil.gif
```
