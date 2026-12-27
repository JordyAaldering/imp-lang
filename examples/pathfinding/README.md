# Pathfinding with Bellman-Ford

![]()

This example finds shortest paths through a grid with impassable cells.
Bellman-Ford repeatedly improves the distance of every cell until the shortest distance from the start is known, then traces a route to the destination.

Shortest-path algorithms are useful in navigation, networking, games, and planning.
This grid version makes the progress of the algorithm visible and allows obstacles to be added interactively.

```rust
cargo run --release -p pathfinding
```

Left click to place the start and destination in turns, right click to add or remove a wall.
Cells are coloured by their distance from the start, with the shortest path highlighted.
