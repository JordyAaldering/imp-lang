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
//! the same result. The cleanest way to do this is with three separate binaries.
//!
//! It would also be nice if we could visualize the bodies in a flattened 2d view.
mod planet;
#[cfg(test)]
mod test_nbody;

include!(concat!(env!("OUT_DIR"), "/nbody.rs"));

use imp_core::*;

use crate::planet::*;

fn main() -> Result<(), ImpError> {
    let n = std::env::args_os()
        .nth(1)
        .and_then(|s| s.into_string().ok())
        .and_then(|n| n.parse().ok())
        .unwrap_or(1000);

    let mut pos = ImpArray::new(
        vec![5, 3],
        vec![
            SUN.x, SUN.y, SUN.z, JUPITER.x, JUPITER.y, JUPITER.z, SATURN.x, SATURN.y, SATURN.z,
            URANUS.x, URANUS.y, URANUS.z, NEPTUNE.x, NEPTUNE.y, NEPTUNE.z,
        ],
    );

    let mut vel = ImpArray::new(
        vec![5, 3],
        vec![
            SUN.vx, SUN.vy, SUN.vz, JUPITER.vx, JUPITER.vy, JUPITER.vz, SATURN.vx, SATURN.vy,
            SATURN.vz, URANUS.vx, URANUS.vy, URANUS.vz, NEPTUNE.vx, NEPTUNE.vy, NEPTUNE.vz,
        ],
    );

    let mass = ImpArray::vec(vec![
        SUN.mass,
        JUPITER.mass,
        SATURN.mass,
        URANUS.mass,
        NEPTUNE.mass,
    ]);

    println!("{:?}", &pos);

    for _ in 0..n {
        (pos, vel) = advance(pos, vel, mass.clone(), 0.01)?;
    }

    println!("{:?}", &pos);

    Ok(())
}
