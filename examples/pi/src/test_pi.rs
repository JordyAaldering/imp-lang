use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

fn encoded(shape: Vec<usize>, data: Vec<f64>) -> Vec<u8> {
    postcard::to_stdvec(&ImpArray::new(shape, data)).unwrap()
}

#[test]
fn test_estimate_pi_including_circle_boundary() {
    let points = read_points(&encoded(
        vec![4, 2],
        vec![0.0, 0.0, 0.6, 0.8, 0.9, 0.9, 0.5, 0.5],
    ))
    .unwrap();
    assert_eq!(estimate_pi(points).unwrap(), 3.0);
}

#[test]
fn test_rejects_invalid_input() {
    for bytes in [
        encoded(vec![0, 2], vec![]),
        encoded(vec![2], vec![0.1, 0.2]),
        encoded(vec![1, 3], vec![0.1, 0.2, 0.3]),
        encoded(vec![1, 2], vec![f64::NAN, 0.2]),
        encoded(vec![1, 2], vec![1.0, 0.2]),
        postcard::to_stdvec(&(vec![2usize, 2], vec![0.1f64, 0.2])).unwrap(),
        vec![255],
        [encoded(vec![1, 2], vec![0.1, 0.2]), vec![0]].concat(),
    ] {
        assert!(read_points(&bytes).is_err());
    }
}
