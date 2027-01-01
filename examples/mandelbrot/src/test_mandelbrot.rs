use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

use rstest::*;

const XMIN: f64 = -2.5;
const XMAX: f64 = 1.0;
const YMIN: f64 = -1.3125;
const YMAX: f64 = 1.3125;

mod expected {
    fn norm_sq(v: [f64; 2]) -> f64 {
        v[0] * v[0] + v[1] * v[1]
    }

    fn norm(v: [f64; 2]) -> f64 {
        norm_sq(v).sqrt()
    }

    pub fn gen_complex_array(
        xres: usize,
        yres: usize,
        cmin: [f64; 2],
        cmax: [f64; 2],
    ) -> Vec<[f64; 2]> {
        let dr = cmax[0] - cmin[0];
        let di = cmax[1] - cmin[1];

        (0..yres)
            .flat_map(|y| {
                (0..xres).map(move |x| {
                    [
                        cmin[0] + (x as f64 / xres as f64) * dr,
                        cmin[1] + (y as f64 / yres as f64) * di,
                    ]
                })
            })
            .collect()
    }

    fn escape_time_and_value1(c: [f64; 2], depth: usize) -> (usize, [f64; 2]) {
        let mut t = 0;
        let mut v = c;

        while t < depth && norm_sq(v) <= 4.0 {
            t += 1;
            let [re, im] = v;
            v = [re * re - im * im + c[0], 2.0 * re * im + c[1]];
        }

        (t, v)
    }

    pub fn escape_time_and_value(arr: &[[f64; 2]], depth: usize) -> (Vec<usize>, Vec<[f64; 2]>) {
        arr.iter()
            .map(|&c| escape_time_and_value1(c, depth))
            .unzip()
    }

    pub fn normalize_values(ts: &[usize], vs: &[[f64; 2]]) -> Vec<f64> {
        ts.iter()
            .zip(vs)
            .map(|(&t, &v)| {
                if norm_sq(v) <= 4.0 {
                    0.0
                } else {
                    (t + 1) as f64 - norm(v).log2().log2()
                }
            })
            .collect()
    }
}

#[rstest]
#[case::small(10, 10, 64)]
fn test_mandelbrot(#[case] width: usize, #[case] height: usize, #[case] depth: usize) {
    let cmin = [XMIN, YMIN];
    let cmax = [XMAX, YMAX];
    let mb_arr = expected::gen_complex_array(width, height, cmin, cmax);

    let cmin = ImpArray::vec(cmin.to_vec());
    let cmax = ImpArray::vec(cmax.to_vec());
    let arr = gen_complex_array(width, height, cmin, cmax).unwrap();

    let mb_arr_values = mb_arr.iter().flat_map(|&c| c).collect::<Vec<_>>();
    assert_eq!(mb_arr_values.len(), arr.len());
    assert_eq!(vec![width, height, 2], arr.shape());
    assert_eq!(mb_arr_values.as_slice(), arr.data());

    let (mb_ts, mb_vs) = expected::escape_time_and_value(&mb_arr, depth);
    let (ts, vs) = escape_time_and_value(arr, depth).unwrap();

    assert_eq!(mb_ts.len(), ts.len());
    assert_eq!(vec![width, height], ts.shape());
    assert_eq!(mb_ts.as_slice(), ts.data());

    let mb_vs_values = mb_vs.iter().flat_map(|&c| c).collect::<Vec<_>>();
    assert_eq!(mb_vs_values.len(), vs.len());
    assert_eq!(vec![width, height, 2], vs.shape());
    assert_eq!(mb_vs_values.as_slice(), vs.data());

    let expected = expected::normalize_values(&mb_ts, &mb_vs);
    let actual = normalize_values(ts, vs).unwrap();

    assert_eq!(expected.len(), actual.len());
    assert_eq!(vec![width, height], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

#[test]
fn test_pack_rgb() {
    #[rustfmt::skip]
    let colors = ImpArray::new(vec![2, 2, 3], vec![
        0u8, 0, 0,         255, 255, 255,
        0x12, 0x34, 0x56,  255, 0, 1,
    ]);
    let actual = pack_rgb(colors).unwrap();

    assert_eq!(vec![2, 2], actual.shape());
    assert_eq!(&[0x000000, 0xFFFFFF, 0x123456, 0xFF0001], actual.data());
}

/// Channels are 255 at most, and points in the set are black.
#[test]
fn test_gradient() {
    let depth = 256;
    let ts = ImpArray::new(vec![1, 4], vec![0, 64, 192, depth]);
    let actual = gradient(ts, depth).unwrap();

    let channel = |x: f64| (x * 255.0) as u8;
    let color = |t: f64| {
        let s = 1.0 - t;
        [
            channel(9.0 * s * t * t * t),
            channel(15.0 * s * s * t * t),
            channel(8.5 * s * s * s * t),
        ]
    };
    let expected = [color(0.0), color(0.25), color(0.75), [0; 3]];
    assert_eq!(vec![1, 4, 3], actual.shape());
    assert_eq!(expected.as_flattened(), actual.data());
}

/// Only the last pixel of the region changed.
#[test]
fn test_delta_rgba() {
    let previous = ImpArray::new(vec![2, 3, 3], (0..18).collect());
    let mut colors = previous.data().to_vec();
    colors[17] = 99;
    let colors = ImpArray::new(vec![2, 3, 3], colors);
    let actual = delta_rgba(colors, previous, 1, 1, 1, 2).unwrap();

    assert_eq!(vec![1, 2, 4], actual.shape());
    assert_eq!(&[0, 0, 0, 0, 15, 16, 99, 255], actual.data());
}
