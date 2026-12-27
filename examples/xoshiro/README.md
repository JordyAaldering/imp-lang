# Xoshiro random number generators

![]()

This example generates pseudorandom numbers with the xoshiro256 family and converts them to uniform and normal distributions.
It also creates multiple generator states that are widely separated in the sequence, allowing independent workers to generate streams in parallel.

Reliable random number streams are useful in simulations, testing, games, and procedural generation.
Jumping ahead in the sequence avoids sharing mutable generator state while keeping the parallel computation deterministic.

```rust
cargo run --release -p xoshiro
```

The program prints raw values, samples from the supported distributions, and four independent generator states.
