# Xoshiro random number generators

This example generates uniformly distributed point pairs using xoshiro256 and writes them to a binary file for the [pi](../pi/) and [kmeans](../kmeans/) examples.

The output path is required:

```sh
cargo run --release -p xoshiro -- --output points.postcard --samples 1000000 --seed 42
```

The file contains a serde-encoded `ImpArray<f64>` of shape `[samples, 2]`, with each coordinate in `[0, 1)`.
The default sample count is 100,000, if no seed is provided, a random one is generated.
