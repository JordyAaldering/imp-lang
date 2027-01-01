use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

mod expected {
    use crate::planet::*;

    fn shift_mut_ref<'a, T>(r: &mut &'a mut [T]) -> Option<&'a mut T> {
        if r.len() == 0 {
            return None;
        }
        let tmp = std::mem::replace(r, &mut []);
        let (h, t) = tmp.split_at_mut(1);
        *r = t;
        Some(&mut h[0])
    }

    pub fn advance(bodies: &mut [Planet; 5], dt: f64) {
        let mut b_slice: &mut [_] = bodies;

        loop {
            let bi = match shift_mut_ref(&mut b_slice) {
                Some(bi) => bi,
                None => break,
            };

            for bj in b_slice.iter_mut() {
                let dx = bi.x - bj.x;
                let dy = bi.y - bj.y;
                let dz = bi.z - bj.z;

                let d2 = dx * dx + dy * dy + dz * dz;
                let mag = dt / (d2 * d2.sqrt());

                let massj_mag = bj.mass * mag;
                bi.vx -= dx * massj_mag;
                bi.vy -= dy * massj_mag;
                bi.vz -= dz * massj_mag;

                let massi_mag = bi.mass * mag;
                bj.vx += dx * massi_mag;
                bj.vy += dy * massi_mag;
                bj.vz += dz * massi_mag;
            }

            bi.x += dt * bi.vx;
            bi.y += dt * bi.vy;
            bi.z += dt * bi.vz;
        }
    }

    pub fn offset_momentum(bodies: &mut [Planet; 5]) {
        let mut px = 0.0;
        let mut py = 0.0;
        let mut pz = 0.0;

        for bi in bodies.iter().skip(1) {
            px += bi.vx * bi.mass;
            py += bi.vy * bi.mass;
            pz += bi.vz * bi.mass;
        }

        let sun = &mut bodies[0];
        sun.vx = -px / sun.mass;
        sun.vy = -py / sun.mass;
        sun.vz = -pz / sun.mass;
    }

    pub fn energy(bodies: &[Planet; 5]) -> f64 {
        let mut bodies = bodies.iter();
        let mut e = 0.0;
        loop {
            let bi = match bodies.next() {
                Some(bi) => bi,
                None => break,
            };

            e += (bi.vx * bi.vx + bi.vy * bi.vy + bi.vz * bi.vz) * bi.mass / 2.0;

            for bj in bodies.clone() {
                let dx = bi.x - bj.x;
                let dy = bi.y - bj.y;
                let dz = bi.z - bj.z;
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                e -= bi.mass * bj.mass / dist;
            }
        }
        e
    }
}

fn check_bodies(
    i: usize,
    expected: &[Planet; 5],
    pos: &ImpArray<f64>,
    vel: &ImpArray<f64>,
    mass: &ImpArray<f64>,
) {
    for (((expected, pos), vel), mass) in expected
        .iter()
        .zip(pos.data().chunks(3))
        .zip(vel.data().chunks(3))
        .zip(mass.data())
    {
        assert!(
            (expected.x - pos[0]).abs() < 1e-10,
            "Iteration {}, expected x: {}, got {}",
            i,
            expected.x,
            pos[0]
        );
        assert!(
            (expected.y - pos[1]).abs() < 1e-10,
            "Iteration {}, expected y: {}, got {}",
            i,
            expected.y,
            pos[1]
        );
        assert!(
            (expected.z - pos[2]).abs() < 1e-10,
            "Iteration {}, expected z: {}, got {}",
            i,
            expected.z,
            pos[2]
        );
        assert!(
            (expected.vx - vel[0]).abs() < 1e-10,
            "Iteration {}, expected vx: {}, got {}",
            i,
            expected.vx,
            vel[0]
        );
        assert!(
            (expected.vy - vel[1]).abs() < 1e-10,
            "Iteration {}, expected vy: {}, got {}",
            i,
            expected.vy,
            vel[1]
        );
        assert!(
            (expected.vz - vel[2]).abs() < 1e-10,
            "Iteration {}, expected vz: {}, got {}",
            i,
            expected.vz,
            vel[2]
        );
        assert!(
            (expected.mass - *mass).abs() < 1e-10,
            "Iteration {}, expected mass: {}, got {}",
            i,
            expected.mass,
            *mass
        );
    }
}

#[test]
fn test_nbody() {
    let mut expected = [SUN, JUPITER, SATURN, URANUS, NEPTUNE];

    #[rustfmt::skip]
    let mut pos = ImpArray::new(
        vec![5, 3],
        vec![
            SUN.x, SUN.y, SUN.z,
            JUPITER.x, JUPITER.y, JUPITER.z,
            SATURN.x, SATURN.y, SATURN.z,
            URANUS.x, URANUS.y, URANUS.z,
            NEPTUNE.x, NEPTUNE.y, NEPTUNE.z,
        ],
    );

    #[rustfmt::skip]
    let mut vel = ImpArray::new(
        vec![5, 3],
        vec![
            SUN.vx, SUN.vy, SUN.vz,
            JUPITER.vx, JUPITER.vy, JUPITER.vz,
            SATURN.vx, SATURN.vy, SATURN.vz,
            URANUS.vx, URANUS.vy, URANUS.vz,
            NEPTUNE.vx, NEPTUNE.vy, NEPTUNE.vz,
        ],
    );

    let mass = ImpArray::vec(vec![
        SUN.mass,
        JUPITER.mass,
        SATURN.mass,
        URANUS.mass,
        NEPTUNE.mass,
    ]);

    expected::offset_momentum(&mut expected);
    vel = offset_momentum(vel, mass.clone()).unwrap();

    check_bodies(0, &expected, &pos, &vel, &mass);

    for axis in 0..3 {
        let momentum: f64 = vel
            .data()
            .chunks_exact(3)
            .zip(mass.data())
            .map(|(v, m)| v[axis] * m)
            .sum();
        assert!(momentum.abs() < 1e-12, "axis {axis}: {momentum}");
    }

    for i in 1..=10 {
        expected::advance(&mut expected, 0.01);
        (pos, vel) = advance(pos, vel, mass.clone(), 0.01).unwrap();

        check_bodies(i, &expected, &pos, &vel, &mass);
    }

    let nb_e = expected::energy(&expected);
    let e = energy(pos.clone(), vel.clone(), mass.clone()).unwrap();
    assert!(
        (nb_e - e).abs() < 1e-10,
        "Expected energy: {}, actual energy: {}",
        nb_e,
        e
    );
}

#[test]
fn test_project() {
    #[rustfmt::skip]
    let pos = ImpArray::new(vec![4, 3], vec![
        -5.0, 5.0, 99.0,
        5.0, -5.0, 0.0,
        1.2, 0.0, 0.0,
        0.0, 5.1, 0.0,
    ]);

    let (pixels, visible) = project(pos, 5.0, 11).unwrap();
    assert_eq!(&[true, true, true, false], visible.data());
    assert_eq!(vec![4, 2], pixels.shape());
    assert_eq!(&[0, 0, 10, 10, 6, 5], &pixels.data()[..6]);
}

#[test]
fn test_darken() {
    let colors = darken(ImpArray::vec(vec![0xFFFFFF, 0x0408FF, 0x030303])).unwrap();
    assert_eq!(&[0x3F3F3F, 0x01023F, 0x000000], colors.data());
}

#[test]
fn test_advance_and_project() {
    let (pos, vel, mass) = initial_state().unwrap();
    let (next_pos, next_vel) = advance(pos.clone(), vel.clone(), mass.clone(), 0.05).unwrap();
    let (next_pixels, next_visible) = project(next_pos.clone(), 35.0, 720).unwrap();
    let (pos, vel, pixels, visible) = advance_and_project(pos, vel, mass, 0.05, 35.0, 720).unwrap();

    assert_eq!(next_pos.data(), pos.data());
    assert_eq!(next_vel.data(), vel.data());
    assert_eq!(next_pixels.data(), pixels.data());
    assert_eq!(next_visible.data(), visible.data());
}

#[test]
fn test_unpack_rgb() {
    let actual = unpack_rgb(ImpArray::vec(vec![0x123456, 0xFF0001])).unwrap();

    assert_eq!(vec![2, 3], actual.shape());
    assert_eq!(&[0x12, 0x34, 0x56, 0xFF, 0x00, 0x01], actual.data());
}
