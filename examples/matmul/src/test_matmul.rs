use super::*;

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
