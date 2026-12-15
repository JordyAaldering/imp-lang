//! We have multiple options for the nbody function:
//!
//! 1. 3 arguments; f64[nbodies,3] positions, f64[nbodies,3] velocities, and f64[nbodies] masses
//! 2. 7 arguments; splitting positions and velocities into separate x,y,z arrays
//!    This is faster, but less convenient to write.
//! 3. 1 argument; a struct containing all of the above
//!    This struct could then be generated as AoS or SoA, depending on a pragma on the struct
//!    definition. This is the most convenient and the fastest, but requires significant
//!    effort to implement in the compiler.
//!
//! For now, we go with option 1. It is convenient, fast enough, and is a better test
//! because it mixes 2d and 3d arrays in the same function call.
//!
//! Later, we could have three variants.
//! That provides us with more tests, and a good way to check if all compute
//! the same result

include!(concat!(env!("OUT_DIR"), "/nbody.rs"));

use imp_core::*;

fn main() {
    println!("Hello, world!");
}
