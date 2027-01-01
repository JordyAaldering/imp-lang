use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

use rstest::*;

mod expected {
    use crate::terrain::{BANDS, COLORS, MAX_HEIGHT, MIN_HEIGHT};

    /// Mix two colors, from `a` at 0 through `b` at 1.
    fn mix(a: u32, b: u32, t: f64) -> u32 {
        [16, 8, 0].into_iter().fold(0, |color, shift| {
            let (a, b) = (
                f64::from((a >> shift) & 0xFF),
                f64::from((b >> shift) & 0xFF),
            );
            color | ((a + (b - a) * t).round() as u32) << shift
        })
    }

    pub fn palette() -> Vec<u32> {
        (0..COLORS)
            .map(|i| {
                let ratio = i as f64 / (COLORS - 1) as f64;
                let height = MIN_HEIGHT + ratio * (MAX_HEIGHT - MIN_HEIGHT);
                let band = BANDS
                    .iter()
                    .position(|&(top, ..)| height < top)
                    .unwrap_or(BANDS.len() - 1);
                let (top, low, high) = BANDS[band];
                let bottom = if band == 0 {
                    MIN_HEIGHT
                } else {
                    BANDS[band - 1].0
                };
                mix(low, high, ((height - bottom) / (top - bottom)).min(1.0))
            })
            .collect()
    }

    const S: f64 = 0.70710678118;
    const GRADIENT_X: [f64; 8] = [1.0, -1.0, 0.0, 0.0, S, -S, S, -S];
    const GRADIENT_Y: [f64; 8] = [0.0, 0.0, 1.0, -1.0, S, S, -S, -S];

    /// Integer arithmetic wraps, as in the generated code.
    pub fn hash(x: usize, y: usize, seed: usize) -> usize {
        let h = x
            .wrapping_mul(374761393)
            .wrapping_add(y.wrapping_mul(668265263))
            .wrapping_add(seed.wrapping_mul(2246822519));
        let h = (h ^ (h >> 13)).wrapping_mul(1274126177);
        h ^ (h >> 16)
    }

    fn fade(t: f64) -> f64 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    fn lerp(a: f64, b: f64, t: f64) -> f64 {
        a + t * (b - a)
    }

    /// The [2, h, w] coordinates as two row-major [h, w] planes.
    pub fn coordinates(
        w: usize,
        h: usize,
        scale: f64,
        (offset_x, offset_y): (f64, f64),
    ) -> (Vec<f64>, Vec<f64>) {
        let xs = (0..h)
            .flat_map(|_| (0..w).map(move |x| offset_x + x as f64 * scale))
            .collect();
        let ys = (0..h)
            .flat_map(|y| (0..w).map(move |_| offset_y + y as f64 * scale))
            .collect();
        (xs, ys)
    }

    fn perlin(x: f64, y: f64, seed: usize) -> f64 {
        let x0 = x.floor() as i64 as usize;
        let y0 = y.floor() as i64 as usize;
        let x1 = x0.wrapping_add(1);
        let y1 = y0.wrapping_add(1);

        let dx = x - x.floor();
        let dy = y - y.floor();

        let u = fade(dx);
        let v = fade(dy);

        let dot = |h: usize, dx: f64, dy: f64| GRADIENT_X[h % 8] * dx + GRADIENT_Y[h % 8] * dy;

        let n00 = dot(hash(x0, y0, seed), dx, dy);
        let n10 = dot(hash(x1, y0, seed), dx - 1.0, dy);
        let n01 = dot(hash(x0, y1, seed), dx, dy - 1.0);
        let n11 = dot(hash(x1, y1, seed), dx - 1.0, dy - 1.0);

        let nx0 = lerp(n00, n10, u);
        let nx1 = lerp(n01, n11, u);

        lerp(nx0, nx1, v)
    }

    pub fn perlin_map(xs: &[f64], ys: &[f64], seed: usize) -> Vec<f64> {
        xs.iter()
            .zip(ys)
            .map(|(&x, &y)| perlin(x, y, seed))
            .collect()
    }

    pub fn fractal_map(
        xs: &[f64],
        ys: &[f64],
        octaves: usize,
        persistence: f64,
        lacunarity: f64,
        seed: usize,
    ) -> Vec<f64> {
        let fractal = |x: f64, y: f64| {
            let (mut frequency, mut amplitude) = (1.0, 1.0);
            let (mut range, mut sum) = (0.0, 0.0);
            for i in 0..octaves {
                sum += perlin(x * frequency, y * frequency, seed + i) * amplitude;
                range += amplitude;
                frequency *= lacunarity;
                amplitude *= persistence;
            }
            sum / range
        };
        xs.iter().zip(ys).map(|(&x, &y)| fractal(x, y)).collect()
    }
}

#[rstest]
#[case::empty(0, 0, 0)]
#[case::small(2, 3, 0)]
#[case::large(17, 13, 42)]
fn test_hash(#[case] w: usize, #[case] h: usize, #[case] seed: usize) {
    // Large values make the multiplications overflow.
    let xs = (0..w * h).map(|i| i * 7919).collect::<Vec<_>>();
    let ys = (0..w * h)
        .map(|i| usize::MAX - i * 104729)
        .collect::<Vec<_>>();

    let expected = xs
        .iter()
        .zip(&ys)
        .map(|(&x, &y)| expected::hash(x, y, seed))
        .collect::<Vec<_>>();
    let actual = hash(
        ImpArray::new(vec![w, h], xs),
        ImpArray::new(vec![w, h], ys),
        seed,
    )
    .unwrap();

    assert_eq!(vec![w, h], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

#[rstest]
#[case::empty(0, 0, 0.1, (0.0, 0.0), 0)]
#[case::small(10, 10, 0.1, (0.0, 0.0), 0)]
#[case::non_square(7, 12, 0.37, (3.2, 8.9), 1)]
#[case::negative(16, 12, 0.37, (-2.6, -1.9), 7)]
#[case::large(64, 48, 0.05, (-100.3, 20.7), 42)]
fn test_perlin(
    #[case] w: usize,
    #[case] h: usize,
    #[case] scale: f64,
    #[case] offset: (f64, f64),
    #[case] seed: usize,
) {
    let (xs, ys) = expected::coordinates(w, h, scale, offset);
    let coords = coordinates(w, h, scale, offset.0, offset.1).unwrap();

    let expected_coords = xs.iter().chain(&ys).copied().collect::<Vec<_>>();
    assert_eq!(vec![2, h, w], coords.shape());
    assert_eq!(expected_coords.as_slice(), coords.data());

    let expected = expected::perlin_map(&xs, &ys, seed);
    let actual = perlin_map(coords, seed).unwrap();

    assert_eq!(vec![h, w], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

/// Noise is zero on every lattice point, independent of `expected`.
#[test]
fn test_perlin_lattice() {
    let coords = coordinates(5, 4, 1.0, -2.0, -1.0).unwrap();
    let actual = perlin_map(coords, 0).unwrap();

    assert_eq!(vec![4, 5], actual.shape());
    assert!(actual.data().iter().all(|&n| n == 0.0));
}

#[rstest]
#[case::empty(0, 0, 3, 0.5, 2.0, 0)]
#[case::one_octave(10, 8, 1, 0.5, 2.0, 0)]
#[case::octaves(17, 13, 4, 0.5, 2.0, 7)]
#[case::uneven(17, 13, 5, 0.65, 2.7, 42)]
fn test_fractal(
    #[case] w: usize,
    #[case] h: usize,
    #[case] octaves: usize,
    #[case] persistence: f64,
    #[case] lacunarity: f64,
    #[case] seed: usize,
) {
    let (xs, ys) = expected::coordinates(w, h, 0.13, (-1.1, 0.4));
    let coords = coordinates(w, h, 0.13, -1.1, 0.4).unwrap();

    let expected = expected::fractal_map(&xs, &ys, octaves, persistence, lacunarity, seed);
    let actual = fractal_map(coords, octaves, persistence, lacunarity, seed).unwrap();

    assert_eq!(vec![h, w], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

const OPTIONS: Options = Options {
    scale: 0.01,
    offset_x: -1.5,
    offset_y: 2.5,
    octaves: 4,
    persistence: 0.5,
    lacunarity: 2.0,
    seed: 0,
};

/// The point in noise space at a pixel
fn point(options: &Options, x: f64, y: f64) -> [f64; 2] {
    [
        options.offset_x + x * options.scale,
        options.offset_y + y * options.scale,
    ]
}

fn assert_close(expected: [f64; 2], actual: [f64; 2]) {
    let close = expected
        .iter()
        .zip(&actual)
        .all(|(e, a)| (e - a).abs() < 1e-9);
    assert!(close, "expected {expected:?}, found {actual:?}");
}

/// The noise that is grabbed stays below the mouse.
#[test]
fn test_pan() {
    let mut options = OPTIONS;
    options.pan(30.0, -12.0);
    assert_close(point(&OPTIONS, 100.0, 50.0), point(&options, 130.0, 38.0));
}

#[rstest]
#[case::zoom_in(0.005)]
#[case::zoom_out(0.05)]
#[case::beyond_range(10.0)]
fn test_zoom(#[case] scale: f64) {
    let mut options = OPTIONS;
    options.zoom(scale, 100.0, 50.0);
    assert!(Setting::Scale.range().contains(&options.scale));
    assert_close(point(&OPTIONS, 100.0, 50.0), point(&options, 100.0, 50.0));
}

/// Setting a slider to its own position changes nothing, and its ends are valid options.
#[test]
fn test_sliders() {
    for setting in Setting::ALL {
        let mut options = OPTIONS;
        setting.set_ratio(&mut options, setting.ratio(&OPTIONS), (320, 240));
        assert!((setting.ratio(&options) - setting.ratio(&OPTIONS)).abs() < 1e-9);

        for ratio in [-1.0, 0.0, 1.0, 2.0] {
            setting.set_ratio(&mut options, ratio, (320, 240));
            assert_eq!(Ok(()), options.validate(), "{setting:?} at {ratio}");
        }
    }
}

/// Every band of the terrain is visible, from deep water through snow.
#[test]
fn test_terrain() {
    let palette = terrain::palette().unwrap();
    assert_eq!(expected::palette().as_slice(), palette.data());

    let color = |noise| {
        let noise = ImpArray::new(vec![1, 1], vec![noise]);
        let (lo, hi) = (terrain::MIN_HEIGHT, terrain::MAX_HEIGHT);
        let indices = color_indices(noise, lo, hi, terrain::COLORS).unwrap();
        colorize(indices, palette.clone()).unwrap().data()[0]
    };

    assert_eq!(0x0B2A55, color(-1.0));
    assert_eq!(0xFFFFFF, color(1.0));

    let heights = [-0.4, -0.1, 0.0, 0.1, 0.2, 0.3, 0.5];
    let colors = heights.map(color);
    for (i, color) in colors.iter().enumerate() {
        assert!(!colors[..i].contains(color), "{colors:06X?}");
    }
}

#[test]
fn test_unpack_rgb() {
    let actual = unpack_rgb(ImpArray::vec(vec![0x123456, 0xFF0001])).unwrap();

    assert_eq!(vec![2, 3], actual.shape());
    assert_eq!(&[0x12, 0x34, 0x56, 0xFF, 0x00, 0x01], actual.data());
}
