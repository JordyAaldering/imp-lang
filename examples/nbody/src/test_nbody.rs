mod nb {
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

    pub fn offset_momentum(bodies: &mut [Planet; 5]) {
        let mut px = 0.0;
        let mut py = 0.0;
        let mut pz = 0.0;

        for bi in bodies.iter() {
            px += bi.vx * bi.mass;
            py += bi.vy * bi.mass;
            pz += bi.vz * bi.mass;
        }

        let sun = &mut bodies[0];
        sun.vx = -px / SOLAR_MASS;
        sun.vy = -py / SOLAR_MASS;
        sun.vz = -pz / SOLAR_MASS;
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

#[test]
fn test_nbody() {
    // let mut bodies = BODIES;
    // offset_momentum(&mut bodies);
    // println!("{:.9}", energy(&bodies));
    // for _ in 0..1000 {
    //     advance(&mut bodies, 0.01);
    // }
    // println!("{:.9}", energy(&bodies));
}
