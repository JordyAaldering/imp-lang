use super::*;

use std::time::{Duration, Instant};

use rstest::*;

mod expected {
    use ndarray::prelude::*;

    pub fn matrix(rows: usize, cols: usize) -> Array2<f64> {
        Array::from_shape_simple_fn((rows, cols), {
            let mut i = 0;
            move || {
                let v = i as f64;
                i += 1;
                v
            }
        })
    }
}

#[rstest]
#[case::empty(0, 0, 0)]
#[case::small(2, 0, 3)]
#[case::large(7, 8, 9)]
fn test_naive_matmul(#[case] u: usize, #[case] v: usize, #[case] w: usize) {
    let nd_a = expected::matrix(u, v);
    let a = matrix(u, v).unwrap();

    assert_eq!(nd_a.shape(), a.shape());
    assert_eq!(nd_a.as_slice().unwrap(), a.data());

    let nd_b = expected::matrix(v, w);
    let b = matrix(v, w).unwrap();

    assert_eq!(nd_b.shape(), b.shape());
    assert_eq!(nd_b.as_slice().unwrap(), b.data());

    let expected = nd_a.dot(&nd_b);
    let actual = naive_matmul(a, b).unwrap();

    assert_eq!(expected.shape(), actual.shape());
    assert_eq!(expected.as_slice().unwrap(), actual.data());
}

#[rstest]
#[case::empty(0, 0, 0)]
#[case::small(2, 0, 3)]
#[case::large(7, 8, 9)]
fn test_transpose_matmul(#[case] u: usize, #[case] v: usize, #[case] w: usize) {
    let nd_a = expected::matrix(u, v);
    let a = matrix(u, v).unwrap();

    assert_eq!(nd_a.shape(), a.shape());
    assert_eq!(nd_a.as_slice().unwrap(), a.data());

    let nd_b = expected::matrix(v, w);
    let b = matrix(v, w).unwrap();

    assert_eq!(nd_b.shape(), b.shape());
    assert_eq!(nd_b.as_slice().unwrap(), b.data());

    let expected = nd_a.dot(&nd_b);
    let actual = transpose_matmul(a, b).unwrap();

    assert_eq!(expected.shape(), actual.shape());
    assert_eq!(expected.as_slice().unwrap(), actual.data());
}

/// IMP counts under the condition under which `imp::stats` exists, also when that is not the
/// default of the profile.
#[test]
#[cfg(debug_assertions)]
fn imp_counts_its_arrays() {
    let a = matrix(2, 3).unwrap();
    let b = matrix(3, 2).unwrap();
    imp::stats::reset();
    let _res = naive_matmul(a, b).unwrap();
    assert!(imp::stats::get().allocated > 0);
}

/// Prints the fastest of 5 calls of `f` on two 50x50 matrices, not counting making the inputs.
fn time_matmul(name: &str, f: fn(ImpArray<f64>, ImpArray<f64>) -> Result<ImpArray<f64>, ImpError>) {
    let best: Duration = (0..5)
        .map(|_| {
            let a = matrix(50, 50).unwrap();
            let b = matrix(50, 50).unwrap();
            let start = Instant::now();
            let res = f(a, b);
            let time = start.elapsed();
            res.unwrap();
            time
        })
        .min()
        .unwrap();
    println!("{name}: {best:?}");
}

#[test]
#[ignore = "timing"]
fn time_naive_matmul() {
    time_matmul("naive_matmul", naive_matmul);
}

#[test]
#[ignore = "timing"]
fn time_transpose_matmul() {
    time_matmul("transpose_matmul", transpose_matmul);
}
