use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

use rstest::*;

mod expected {
    /// Index of the closest centroid; the first one wins on ties.
    fn nearest(point: &[f64], centroids: &[f64]) -> usize {
        let mut best_index = 0;
        let mut best_distance = f64::INFINITY;

        for (i, centroid) in centroids.chunks_exact(2).enumerate() {
            let dx = point[0] - centroid[0];
            let dy = point[1] - centroid[1];
            let distance = dx * dx + dy * dy;

            if distance < best_distance {
                best_index = i;
                best_distance = distance;
            }
        }

        best_index
    }

    fn assign(points: &[f64], centroids: &[f64]) -> Vec<usize> {
        points
            .chunks_exact(2)
            .map(|point| nearest(point, centroids))
            .collect()
    }

    /// Lloyd's algorithm, starting from the first k points.
    pub fn kmeans(points: &[f64], k: usize) -> (Vec<usize>, Vec<f64>) {
        let mut centroids = points[..2 * k].to_vec();
        let mut labels = assign(points, &centroids);

        loop {
            let mut sums = vec![0.0; 2 * k];
            let mut counts = vec![0usize; k];
            for (point, &label) in points.chunks_exact(2).zip(&labels) {
                sums[2 * label] += point[0];
                sums[2 * label + 1] += point[1];
                counts[label] += 1;
            }
            for c in (0..k).filter(|&c| counts[c] > 0) {
                centroids[2 * c] = sums[2 * c] / counts[c] as f64;
                centroids[2 * c + 1] = sums[2 * c + 1] / counts[c] as f64;
            }

            let next = assign(points, &centroids);
            if next == labels {
                return (labels, centroids);
            }
            labels = next;
        }
    }
}

/// Reproducible coordinates in [0, 1), from the SplitMix64 generator.
fn random_points(n: usize) -> Vec<f64> {
    let mut state = 42u64;
    (0..2 * n)
        .map(|_| {
            state = state.wrapping_add(0x9E3779B97F4A7C15);
            let z = (state ^ (state >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            let z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        })
        .collect()
}

fn array(values: &[f64]) -> ImpArray<f64> {
    ImpArray::new(vec![values.len() / 2, 2], values.to_vec())
}

#[test]
fn test_kmeans_reassigns_points_and_computes_means() {
    let points = array(&[0.0, 0.0, 0.2, 0.0, 0.8, 0.8, 0.9, 0.9]);
    let initial = array(&[0.0, 0.0, 0.2, 0.0]);
    let (labels, centroids, converged) = kmeans(points, initial, 100).unwrap();

    assert!(converged);
    assert_eq!(labels.data(), &[0, 0, 1, 1]);
    for (actual, expected) in centroids.data().iter().zip([0.1, 0.0, 0.85, 0.85]) {
        assert!((actual - expected).abs() < 1e-12);
    }
}

#[rstest]
#[case(1, 1)]
#[case(10, 3)]
#[case(12, 12)]
#[case(1000, 5)]
#[case(2000, 12)]
fn test_kmeans_matches_reference(#[case] n: usize, #[case] k: usize) {
    let points = random_points(n);
    let (expected_labels, expected_centroids) = expected::kmeans(&points, k);

    let initial = array(&points[..2 * k]);
    let (labels, centroids, converged) = kmeans(array(&points), initial, MAX_ITERATIONS).unwrap();

    assert!(converged);
    assert_eq!(labels.data(), expected_labels);
    assert_eq!(centroids.shape(), &[k, 2]);
    for (actual, expected) in centroids.data().iter().zip(expected_centroids) {
        assert!((actual - expected).abs() < 1e-12);
    }
}

#[test]
fn test_nearest_outside_unit_square() {
    let centroids = array(&[0.0, 0.0, 1.0, 1.0]);
    assert_eq!(nearest(5.0, 5.0, centroids).unwrap(), 1);
}

#[rstest]
#[case::bottom_left(0.0, 0.0)]
#[case::top_left(0.0, 0.999)]
#[case::bottom_right(0.999, 0.0)]
#[case::top_right(0.999, 0.999)]
fn test_marker_is_clipped_at_edges(#[case] x: f64, #[case] y: f64) {
    let point = array(&[x, y]);
    let buffer = render(&point, &ImpArray::vec(vec![0]), &point).unwrap();

    // Everything that is drawn stays close to the centroid, so nothing wraps around.
    let pixel = project(point, RESOLUTION).unwrap();
    let (cx, cy) = (pixel.data()[0], pixel.data()[1]);
    for (index, _) in buffer.iter().enumerate().filter(|&(_, &c)| c != 0xFFFFFF) {
        assert!((index % RESOLUTION).abs_diff(cx) <= 7);
        assert!((index / RESOLUTION).abs_diff(cy) <= 7);
    }
    assert_eq!(buffer[cx + cy * RESOLUTION], COLORS[0]);
}

#[test]
fn test_ties_empty_clusters_and_iteration_limit() {
    let points = array(&[0.0, 0.0, 0.0, 0.0]);
    let centroids = array(&[0.0, 0.0, 0.0, 0.0]);
    let (labels, means, converged) = kmeans(points.clone(), centroids.clone(), 100).unwrap();

    assert!(converged);
    assert_eq!(labels.data(), &[0, 0]);
    assert_eq!(means.data(), &[0.0, 0.0, 0.0, 0.0]);

    let means = super::means(
        array(&[0.0, 0.0, 0.5, 0.0]),
        ImpArray::vec(vec![0, 0]),
        array(&[0.0, 0.0, 0.9, 0.9]),
    )
    .unwrap();

    assert_eq!(means.data(), &[0.25, 0.0, 0.9, 0.9]);

    let (_, _, converged) = kmeans(points, centroids, 0).unwrap();

    assert!(!converged);
    assert_eq!(nearest(0.5, 0.0, array(&[0.0, 0.0, 1.0, 0.0])).unwrap(), 0);
}

#[test]
fn test_read_points() {
    let points = array(&[0.2, 0.3, 0.7, 0.8]);
    let bytes = postcard::to_stdvec(&points).unwrap();

    assert_eq!(read_points(&bytes).unwrap().data(), points.data());

    for invalid in [
        postcard::to_stdvec(&ImpArray::<f64>::new(vec![0, 2], vec![])).unwrap(),
        postcard::to_stdvec(&ImpArray::vec(vec![0.2f64, 0.3])).unwrap(),
        postcard::to_stdvec(&array(&[1.0, 0.5])).unwrap(),
        postcard::to_stdvec(&array(&[f64::NAN, 0.5])).unwrap(),
        [bytes.clone(), vec![0]].concat(),
        vec![255],
    ] {
        assert!(read_points(&invalid).is_err());
    }
}

#[test]
fn test_project() {
    let points = array(&[0.0, 0.0, 1.0, 1.0, 0.26, 0.74]);
    let pixels = project(points, 11).unwrap();

    assert_eq!(pixels.shape(), vec![3, 2]);
    assert_eq!(pixels.data(), &[0, 10, 10, 0, 3, 3]);
}
