# N-body simulation

![N-body simulation](nbody.gif)

This example simulates the gravitational motion of the Sun and the four giant planets.
Each body contributes an acceleration to every other body, after which their velocities and positions are advanced by a small time step.
Initially, the sun's velocity is adjusted so that the total momentum is zero.

N-body simulations are used in astrophysics and other fields to study systems whose objects interact over a distance.
They are also a useful example of repeatedly applying one computation to all pairs in a set of objects.

```sh
cargo run --release -p nbody
```

The window shows the XY projection of the simulation, with trails for each body.
The sun is yellow, Jupiter orange, Saturn pale yellow, Uranus cyan, and Neptune blue.
`-t` or `--delta-time` sets the simulated time per step in years (default: 0.05).

Record a GIF without opening a window:

```sh
cargo run --release -p nbody -- --record nbody.gif --frames 300
```
