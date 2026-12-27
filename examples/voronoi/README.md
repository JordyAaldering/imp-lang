# Animated Voronoi diagram

![]()

This example animates a Voronoi diagram built from moving sites.
Every pixel is assigned to its nearest site, partitioning the plane into regions whose boundaries change as the sites move.

Voronoi diagrams are useful for modelling nearest-neighbour regions in mapping, biology, robotics, and procedural graphics.
Computing every pixel from the same collection of sites makes this a clear example of a parallel spatial query.

```rust
cargo run --release -p voronoi
```

Each region has its own colour.
