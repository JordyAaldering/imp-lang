use super::*;

use ndarray::prelude::*;
use parameterized::parameterized;

fn nd_matrix(rows: usize, cols: usize) -> Array2<f64> {
    Array::from_shape_simple_fn((rows, cols), {
        let mut i = 0;
        move || {
            let v = i as f64;
            i += 1;
            v
        }
    })
}

#[parameterized(
    u = { 0, 2, 7 },
    v = { 0, 0, 8 },
    w = { 0, 3, 9 },
)]
fn test_naive_matmul(u: usize, v: usize, w: usize) {
    let nd_a = nd_matrix(u, v);
    let nd_b = nd_matrix(v, w);
    let expected = nd_a.dot(&nd_b);

    let a = matrix(u, v).unwrap();
    let b = matrix(v, w).unwrap();

    assert_eq!(nd_a.shape(), a.shape());
    assert_eq!(nd_a.as_slice().unwrap(), a.data());

    assert_eq!(nd_b.shape(), b.shape());
    assert_eq!(nd_b.as_slice().unwrap(), b.data());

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
    let nd_a = nd_matrix(u, v);
    let nd_b = nd_matrix(v, w);
    let expected = nd_a.dot(&nd_b);

    let a = matrix(u, v).unwrap();
    let b = matrix(v, w).unwrap();

    assert_eq!(nd_a.shape(), a.shape());
    assert_eq!(nd_a.as_slice().unwrap(), a.data());

    assert_eq!(nd_b.shape(), b.shape());
    assert_eq!(nd_b.as_slice().unwrap(), b.data());

    let actual = transpose_matmul(a, b).unwrap();

    assert_eq!(expected.shape(), actual.shape());
    assert_eq!(expected.as_slice().unwrap(), actual.data());
}
