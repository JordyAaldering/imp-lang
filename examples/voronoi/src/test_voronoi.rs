use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

use rstest::*;

mod expected {
    use std::f64::consts::TAU;

    pub fn generate_sites(n: usize, time: f64) -> Vec<[f64; 2]> {
        (0..n)
            .map(|i| {
                let phase = i as f64 * TAU / n as f64;
                let frequency = 0.35 + (i % 4) as f64 * 0.12;
                let radius_x = 0.35 + (i % 3) as f64 * 0.12;
                let radius_y = 0.30 + (i % 4) as f64 * 0.08;
                let angle = phase + time * frequency;
                [radius_x * angle.cos(), radius_y * (angle * 1.3).sin()]
            })
            .collect()
    }

    /// Row-major [height, width, 2] grid of coordinates.
    pub fn gen_coordinates(
        width: usize,
        height: usize,
        minimum: [f64; 2],
        maximum: [f64; 2],
    ) -> Vec<[f64; 2]> {
        let dx = maximum[0] - minimum[0];
        let dy = maximum[1] - minimum[1];

        (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    [
                        minimum[0] + (x as f64 / width as f64) * dx,
                        minimum[1] + (y as f64 / height as f64) * dy,
                    ]
                })
            })
            .collect()
    }

    /// Index of the closest site; the first one wins on ties.
    pub fn nearest_site(point: [f64; 2], sites: &[[f64; 2]]) -> usize {
        let mut best_index = 0;
        let mut best_distance = 1e30;

        for (i, site) in sites.iter().enumerate() {
            let dx = point[0] - site[0];
            let dy = point[1] - site[1];
            let distance = dx * dx + dy * dy;

            if distance < best_distance {
                best_index = i;
                best_distance = distance;
            }
        }

        best_index
    }

    pub fn voronoi_map(coordinates: &[[f64; 2]], sites: &[[f64; 2]]) -> Vec<usize> {
        coordinates
            .iter()
            .map(|&point| nearest_site(point, sites))
            .collect()
    }
}

#[rstest]
#[case::empty(0, 0, 0.0)]
#[case::single_row(7, 1, 0.0)]
#[case::small(10, 8, 0.0)]
#[case::moved(16, 12, 2.5)]
#[case::large(100, 80, 10.0)]
fn test_voronoi(#[case] width: usize, #[case] height: usize, #[case] time: f64) {
    let expected_coordinates = expected::gen_coordinates(width, height, MIN, MAX);

    let minimum = ImpArray::vec(MIN.to_vec());
    let maximum = ImpArray::vec(MAX.to_vec());
    let coordinates = gen_coordinates(width, height, minimum, maximum).unwrap();

    let expected_values = expected_coordinates
        .iter()
        .flat_map(|&c| c)
        .collect::<Vec<_>>();
    assert_eq!(vec![height, width, 2], coordinates.shape());
    assert_eq!(expected_values.as_slice(), coordinates.data());

    let expected_sites = expected::generate_sites(SITE_COUNT, time);
    let sites = generate_sites(SITE_COUNT, time).unwrap();
    assert_eq!(vec![SITE_COUNT, 2], sites.shape());
    assert_eq!(expected_sites.as_flattened(), sites.data());

    let expected = expected::voronoi_map(&expected_coordinates, &expected_sites);
    let actual = voronoi_map(coordinates, sites).unwrap();

    assert_eq!(vec![height, width], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

/// Hand-picked sites, so the expected answer does not depend on `expected`.
#[test]
fn test_voronoi_quadrants() {
    let minimum = ImpArray::vec(vec![-1.0, -1.0]);
    let maximum = ImpArray::vec(vec![1.0, 1.0]);
    let coordinates = gen_coordinates(4, 4, minimum, maximum).unwrap();

    // Sites in the four quadrants: (-,-), (+,-), (-,+), (+,+).
    let sites = ImpArray::new(vec![4, 2], vec![-0.5, -0.5, 0.5, -0.5, -0.5, 0.5, 0.5, 0.5]);

    // Grid coordinates are -1.0, -0.5, 0.0, 0.5 on both axes; at 0.0 the
    // distances tie and the lower index wins.
    #[rustfmt::skip]
    let expected = vec![
        0, 0, 0, 1,
        0, 0, 0, 1,
        0, 0, 0, 1,
        2, 2, 2, 3,
    ];

    let actual = voronoi_map(coordinates, sites).unwrap();

    assert_eq!(vec![4, 4], actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

#[test]
fn test_colorize() {
    let sites = ImpArray::new(vec![2, 3], vec![0, 1, 2, 2, 1, 3]);
    let indices = color_indices(sites, 3).unwrap();
    assert_eq!(&[0, 1, 2, 2, 1, 0], indices.data());
    let actual = colorize(indices, ImpArray::vec(vec![10, 20, 30])).unwrap();

    assert_eq!(vec![2, 3], actual.shape());
    assert_eq!(&[10, 20, 30, 30, 20, 10], actual.data());
}

#[test]
fn test_unpack_rgb() {
    let actual = unpack_rgb(ImpArray::vec(vec![0x123456, 0xFF0001])).unwrap();

    assert_eq!(vec![2, 3], actual.shape());
    assert_eq!(&[0x12, 0x34, 0x56, 0xFF, 0x00, 0x01], actual.data());
}
