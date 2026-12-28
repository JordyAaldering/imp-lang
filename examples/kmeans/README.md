# K-means clustering

This example groups two-dimensional points using k-means.
imp assigns each point to its nearest centroid, computes new means, and repeats until the assignments stop changing.
Rust reads the points and shows a scatter plot: points share their cluster's colour, and a `+` marks its mean.

Generate a point file with the [xoshiro](../xoshiro/) example, then run:

```sh
cargo run --release -p xoshiro -- --output assets/points.postcard --samples 10000 --seed 42
cargo run --release -p kmeans -- assets/points.postcard --clusters 5
```

The input is a serde-encoded `ImpArray<f64>` of shape `[n, 2]` with coordinates in `[0, 1)`.
The xoshiro points are uniform, so the resulting groups are partitions rather than natural clusters.
`--clusters` defaults to 5 and must be between 1 and 12 and no greater than `n`.

The first points initialize the centroids; the first centroid wins distance ties.
Empty clusters keep their previous centroid and have no mean marker.
The example reports an error if assignments have not stabilized after 1,000 iterations.
