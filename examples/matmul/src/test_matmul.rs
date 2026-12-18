use super::*;

use parameterized::parameterized;

mod nd {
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

#[parameterized(
    u = { 0, 2, 7 },
    v = { 0, 0, 8 },
    w = { 0, 3, 9 },
)]
fn test_naive_matmul(u: usize, v: usize, w: usize) {
    let nd_a = nd::matrix(u, v);
    let a = matrix(u, v).unwrap();

    assert_eq!(nd_a.shape(), a.shape());
    assert_eq!(nd_a.as_slice().unwrap(), a.data());

    let nd_b = nd::matrix(v, w);
    let b = matrix(v, w).unwrap();

    assert_eq!(nd_b.shape(), b.shape());
    assert_eq!(nd_b.as_slice().unwrap(), b.data());

    let expected = nd_a.dot(&nd_b);
    let actual = naive_matmul(a, b).unwrap();

    assert_eq!(expected.shape(), actual.shape());
    assert_eq!(expected.as_slice().unwrap(), actual.data());
}

#[parameterized(
    u = { 0, 2, 7 },
    v = { 0, 0, 8 },
    w = { 0, 3, 9 },
)]
fn test_transpose_matmul(u: usize, v: usize, w: usize) {
    let nd_a = nd::matrix(u, v);
    let a = matrix(u, v).unwrap();

    assert_eq!(nd_a.shape(), a.shape());
    assert_eq!(nd_a.as_slice().unwrap(), a.data());

    let nd_b = nd::matrix(v, w);
    let b = matrix(v, w).unwrap();

    assert_eq!(nd_b.shape(), b.shape());
    assert_eq!(nd_b.as_slice().unwrap(), b.data());

    let expected = nd_a.dot(&nd_b);
    let actual = transpose_matmul(a, b).unwrap();

    assert_eq!(expected.shape(), actual.shape());
    assert_eq!(expected.as_slice().unwrap(), actual.data());
}
