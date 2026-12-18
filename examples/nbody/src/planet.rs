use std::f64::consts::PI;

pub const YEAR: f64 = 365.24;
pub const SOLAR_MASS: f64 = 4.0 * PI * PI;

#[derive(Clone, Copy)]
pub struct Planet {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub mass: f64,
}

pub const SUN: Planet = Planet {
    x: 0.0,
    y: 0.0,
    z: 0.0,
    vx: 0.0,
    vy: 0.0,
    vz: 0.0,
    mass: SOLAR_MASS,
};

pub const JUPITER: Planet = Planet {
    x: 4.84143144246472090e+00,
    y: -1.16032004402742839e+00,
    z: -1.03622044471123109e-01,
    vx: 1.66007664274403694e-03 * YEAR,
    vy: 7.69901118419740425e-03 * YEAR,
    vz: -6.90460016972063023e-05 * YEAR,
    mass: 9.54791938424326609e-04 * SOLAR_MASS,
};

pub const SATURN: Planet = Planet {
    x: 8.34336671824457987e+00,
    y: 4.12479856412430479e+00,
    z: -4.03523417114321381e-01,
    vx: -2.76742510726862411e-03 * YEAR,
    vy: 4.99852801234917238e-03 * YEAR,
    vz: 2.30417297573763929e-05 * YEAR,
    mass: 2.85885980666130812e-04 * SOLAR_MASS,
};

pub const URANUS: Planet = Planet {
    x: 1.28943695621391310e+01,
    y: -1.51111514016986312e+01,
    z: -2.23307578892655734e-01,
    vx: 2.96460137564761618e-03 * YEAR,
    vy: 2.37847173959480950e-03 * YEAR,
    vz: -2.96589568540237556e-05 * YEAR,
    mass: 4.36624404335156298e-05 * SOLAR_MASS,
};

pub const NEPTUNE: Planet = Planet {
    x: 1.53796971148509165e+01,
    y: -2.59193146099879641e+01,
    z: 1.79258772950371181e-01,
    vx: 2.68067772490389322e-03 * YEAR,
    vy: 1.62824170038242295e-03 * YEAR,
    vz: -9.51592254519715870e-05 * YEAR,
    mass: 5.15138902046611451e-05 * SOLAR_MASS,
};
