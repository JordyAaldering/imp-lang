# N-body simulation

![]()

This example simulates the gravitational motion of the Sun and the four giant planets.
Every body contributes an acceleration to every other body, after which their velocities and positions are advanced by a small time step.

N-body simulations are used in astrophysics and other fields to study systems whose objects interact over a distance.
They are also a useful example of repeatedly applying one computation to all pairs in a set of objects.

```rust
cargo run --release -p nbody -- 1000
```

The optional argument is the number of time steps.
The program prints the positions before and after the simulation.
