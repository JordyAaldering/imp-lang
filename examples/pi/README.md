# Monte Carlo estimation of pi

This example estimates pi by counting uniform random points in the unit square that also lie inside the unit quarter-circle.
The fraction inside, multiplied by four, estimates pi.

Generate a postcard file with the [xoshiro example](../xoshiro/) and estimate pi:

```sh
cargo run --release -p xoshiro -- --output assets/points.postcard --samples 1000000 --seed 42
cargo run --release -p pi -- assets/points.postcard
```

The input is a serde-encoded `ImpArray<f64>` of shape `[n, 2]`, where `n > 0` and coordinates
are in `[0, 1)`. More samples generally improve the estimate, but it remains a random estimate.
