This will be filled with a bunch of nice examples.
Just a rough idea right now, none of the code will compile.
The syntax is even wrong in some cases.

# Examples

- `Basics` small programs with asserted results; `scripts/test.sh` runs it as the end-to-end test.
- `Bellman-Ford` interactive shortest paths on a grid with obstacles. Every sweep updates the distances of all cells at once, unlike A*, which visits one cell at a time.
- `Cells` a smoke test of the LLVM backend on a real host link; `scripts/test.sh` runs it too. It grows into the examples of the llvm-codegen design.
- `Matmul` a canonical matrix multiplication example; can't do without one :D.
- `Mandelbrot` generates a Mandelbrot set with _imp_ and visualizes the output through Rust.
- `Potts` a Cellular Potts Model of cell sorting: two kinds of cells start out mixed, and separate because of differences in adhesion. Copy attempts run in parallel on a checkerboard, unlike the sequential original. Based on the [Artistoo](https://artistoo.net/examples.html) examples.
- `Stencil` a simple nine-point stencil computation. Reads an image through Rust, applies the stencil with _imp_, and outputs the result through Rust.

Others to add:

- `N-body` simulation of gravitational forces.
- `Blocked matmul` a blocked matrix multiplication, based on the SaC implementation by Thomas Koopman.
- `Game of Life`; obviously!
- Swarm computation

The following have implementations in SaC in the IntegrationTests project (`sac-inttest-copy`):
- fft.sac
- flash.sac
- fmg.sac
- mandelbrot.sac
- matmul.sac
- nbody.sac
- quickhull.sac
- stencil.sac

I've been working on a synthesizer. I think there might be some stuff in there that could work well in _imp_.

Any other cool things we might want???
- Some sort of simulation might be cool
- In Green Software some students worked on a Cell Simulation, that might be a good fit.

voxel light propagation? (like i do in my game: https://github.com/JordyAaldering/bevy-voxel-game-tutorial)