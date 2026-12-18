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

use std::f64::consts::PI;

use imp_core::*;

const N_BODIES: usize = 5;
const SOLAR_MASS: f64 = 4.0 * PI * PI;
const YEAR: f64 = 365.24;

fn main() -> Result<(), ImpError> {
    let n = std::env::args_os()
        .nth(1)
        .and_then(|s| s.into_string().ok())
        .and_then(|n| n.parse().ok())
        .unwrap_or(1000);

    let mut pos = ImpArray::new(
        vec![N_BODIES, 3],
        vec![
            // Sun
            0.0, 0.0, 0.0,
            // Jupiter
            4.84143144246472090e+00,
            -1.16032004402742839e+00,
            -1.03622044471123109e-01,
            // Saturn
            8.34336671824457987e+00,
            4.12479856412430479e+00,
            -4.03523417114321381e-01,
            // Uranus
            1.28943695621391310e+01,
            -1.51111514016986312e+01,
            -2.23307578892655734e-01,
            // Neptune
            1.53796971148509165e+01,
            -2.59193146099879641e+01,
            1.79258772950371181e-01,
        ],
    );

    let mut vel = ImpArray::new(
        vec![N_BODIES, 3],
        vec![
            // Sun
            0.0, 0.0, 0.0,
            // Jupiter
            1.66007664274403694e-03 * YEAR,
            7.69901118419740425e-03 * YEAR,
            -6.90460016972063023e-05 * YEAR,
            // Saturn
            -2.76742510726862411e-03 * YEAR,
            4.99852801234917238e-03 * YEAR,
            2.30417297573763929e-05 * YEAR,
            // Uranus
            2.96460137564761618e-03 * YEAR,
            2.37847173959480950e-03 * YEAR,
            -2.96589568540237556e-05 * YEAR,
            // Neptune
            2.68067772490389322e-03 * YEAR,
            1.62824170038242295e-03 * YEAR,
            -9.51592254519715870e-05 * YEAR,
        ],
    );

    let mass = ImpArray::vec(vec![
        // Sun
        SOLAR_MASS,
        // Jupiter
        9.54791938424326609e-04 * SOLAR_MASS,
        // Saturn
        2.85885980666130812e-04 * SOLAR_MASS,
        // Uranus
        4.36624404335156298e-05 * SOLAR_MASS,
        // Neptune
        5.15138902046611451e-05 * SOLAR_MASS,
    ]);

    println!("{:?}", &pos);

    for _ in 0..n {
        (pos, vel) = timestep(pos, vel, mass.clone(), 0.01)?;
    }

    println!("{:?}", &pos);

    Ok(())
}
