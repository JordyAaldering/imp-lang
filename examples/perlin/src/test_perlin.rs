use super::*;

use rstest::*;

mod expected {
    const S: f64 = 0.70710678118;
    const GRADIENT_X: [f64; 8] = [1.0, -1.0, 0.0, 0.0, S, -S, S, -S];
    const GRADIENT_Y: [f64; 8] = [0.0, 0.0, 1.0, -1.0, S, S, -S, -S];

    /// Integer arithmetic wraps, as in the generated code.
    pub fn hash(x: usize, y: usize) -> usize {
        let h = x
            .wrapping_mul(374761393)
            .wrapping_add(y.wrapping_mul(668265263));
        let h = (h ^ (h >> 13)).wrapping_mul(1274126177);
        h ^ (h >> 16)
    }

    fn fade(t: f64) -> f64 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    fn lerp(a: f64, b: f64, t: f64) -> f64 {
        a + t * (b - a)
    }

    /// The [2, w, h] coordinates as two row-major [w, h] planes.
    pub fn coordinates(w: usize, h: usize, scale: f64) -> (Vec<f64>, Vec<f64>) {
        let xs = (0..w)
            .flat_map(|x| (0..h).map(move |_| x as f64 * scale))
            .collect();
        let ys = (0..w)
            .flat_map(|_| (0..h).map(move |y| y as f64 * scale))
            .collect();
        (xs, ys)
    }

    fn perlin(x: f64, y: f64) -> f64 {
        // Coordinates are non-negative, so truncation is floor.
        let x0 = x as usize;
        let y0 = y as usize;
        let x1 = x0 + 1;
        let y1 = y0 + 1;

        let dx = x - x0 as f64;
        let dy = y - y0 as f64;

        let u = fade(dx);
        let v = fade(dy);

        let dot = |h: usize, dx: f64, dy: f64| GRADIENT_X[h % 8] * dx + GRADIENT_Y[h % 8] * dy;

        let n00 = dot(hash(x0, y0), dx, dy);
        let n10 = dot(hash(x1, y0), dx - 1.0, dy);
        let n01 = dot(hash(x0, y1), dx, dy - 1.0);
        let n11 = dot(hash(x1, y1), dx - 1.0, dy - 1.0);

        let nx0 = lerp(n00, n10, u);
        let nx1 = lerp(n01, n11, u);

        lerp(nx0, nx1, v)
    }

    pub fn perlin_map(xs: &[f64], ys: &[f64]) -> Vec<f64> {
        xs.iter().zip(ys).map(|(&x, &y)| perlin(x, y)).collect()
    }
}

#[rstest]
#[case::empty(0, 0)]
#[case::small(2, 3)]
#[case::large(17, 13)]
fn test_hash(#[case] w: usize, #[case] h: usize) {
    // Large values make the multiplications overflow.
    let xs = (0..w * h).map(|i| i * 7919).collect::<Vec<_>>();
    let ys = (0..w * h)
        .map(|i| usize::MAX - i * 104729)
        .collect::<Vec<_>>();

    let expected = xs
        .iter()
        .zip(&ys)
        .map(|(&x, &y)| expected::hash(x, y))
        .collect::<Vec<_>>();
    let actual = hash(ImpArray::new(vec![w, h], xs), ImpArray::new(vec![w, h], ys)).unwrap();

    assert_eq!(vec![w, h], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

#[rstest]
#[case::empty(0, 0, 0.1)]
#[case::small(10, 10, 0.1)]
#[case::non_square(7, 12, 0.37)]
#[case::large(64, 48, 0.05)]
fn test_perlin(#[case] w: usize, #[case] h: usize, #[case] scale: f64) {
    let (xs, ys) = expected::coordinates(w, h, scale);
    let coords = coordinates(w, h, scale).unwrap();

    let expected_coords = xs.iter().chain(&ys).copied().collect::<Vec<_>>();
    assert_eq!(vec![2, w, h], coords.shape());
    assert_eq!(expected_coords.as_slice(), coords.data());

    let expected = expected::perlin_map(&xs, &ys);
    let actual = perlin_map(coords).unwrap();

    assert_eq!(vec![w, h], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

/// Noise is zero on every lattice point, independent of `expected`.
#[test]
fn test_perlin_lattice() {
    let coords = coordinates(5, 4, 1.0).unwrap();
    let actual = perlin_map(coords).unwrap();

    assert_eq!(vec![5, 4], actual.shape());
    assert!(actual.data().iter().all(|&n| n == 0.0));
}
