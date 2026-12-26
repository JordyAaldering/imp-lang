use super::*;

use std::time::{Duration, Instant};

use rstest::*;

mod expected {
    use ndarray::prelude::*;

    pub fn binomial_weights(n: usize) -> Vec<f64> {
        assert!(n > 0, "stencil size must be positive");

        let mut weights = Vec::with_capacity(n);
        let mut value = 1.0;

        for k in 0..n {
            weights.push(value);
            if k < n - 1 {
                value *= (n - 1 - k) as f64 / (k + 1) as f64;
            }
        }

        weights
    }

    pub fn binomial_kernel(row: Vec<f64>) -> Array2<f64> {
        let n = row.len();
        Array2::from_shape_fn((n, n), |(i, j)| row[i] * row[j])
    }

    pub fn normalize(kernel: Array2<f64>) -> Array2<f64> {
        let sum = kernel.sum();
        kernel / sum
    }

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

    use ndarray::{Array2, ArrayView2};

    pub fn wrapping_stencil(arr: Array2<f64>, kernel: ArrayView2<'_, f64>) -> Array2<f64> {
        let (rows, cols) = arr.dim();
        let (kh, kw) = kernel.dim();
        let r = kh / 2;

        let mut output = arr.clone();

        for i in 0..rows {
            for j in 0..cols {
                let mut sum = 0.0;

                for ki in 0..kh {
                    for kj in 0..kw {
                        let input_i = (i as isize + ki as isize - r as isize)
                            .rem_euclid(rows as isize)
                            as usize;
                        let input_j = (j as isize + kj as isize - r as isize)
                            .rem_euclid(cols as isize)
                            as usize;

                        sum += arr[(input_i, input_j)] * kernel[(ki, kj)];
                    }
                }

                output[(i, j)] = sum;
            }
        }

        output
    }

    pub fn stencil(arr: Array2<f64>, kernel: ArrayView2<'_, f64>) -> Array2<f64> {
        let (rows, cols) = arr.dim();
        let (kh, kw) = kernel.dim();
        let r = kh / 2;

        let mut output = arr.clone();

        for i in r..rows - r {
            for j in r..cols - r {
                let mut sum = 0.0;

                for ki in 0..kh {
                    for kj in 0..kw {
                        let input_i = i + ki - r;
                        let input_j = j + kj - r;
                        sum += arr[(input_i, input_j)] * kernel[(ki, kj)];
                    }
                }

                output[(i, j)] = sum;
            }
        }

        output
    }
}

fn matrix(rows: usize, cols: usize) -> Result<ImpArray<f64>, ImpError> {
    let shp = ImpArray::vec(vec![rows, cols]);
    let data = iota(rows * cols)?;
    reshape(shp.clone(), data)
}

#[rstest]
#[case::ones(1, 1, 1)]
#[case::square(10, 10, 5)]
#[case::small(20, 30, 7)]
#[case::large(100, 200, 3)]
fn test_stencil(#[case] rows: usize, #[case] cols: usize, #[case] size: usize) {
    assert!(size % 2 == 1);
    assert!(rows >= size);
    assert!(cols >= size);

    let nd_row = expected::binomial_weights(size);
    let row = binomial_weights(size).unwrap();

    assert_eq!(vec![nd_row.len()], row.shape());
    assert_eq!(nd_row.as_slice(), row.data());

    let nd_kernel = expected::binomial_kernel(nd_row);
    let kernel = outer_product(row).unwrap();

    assert_eq!(nd_kernel.shape(), kernel.shape());
    assert_eq!(nd_kernel.as_slice().unwrap(), kernel.data());

    let nd_kernel = expected::normalize(nd_kernel);
    let kernel = normalize(kernel).unwrap();

    assert_eq!(nd_kernel.shape(), kernel.shape());
    assert_eq!(nd_kernel.as_slice().unwrap(), kernel.data());

    let nd_arr = expected::matrix(rows, cols);
    let arr = matrix(rows, cols).unwrap();

    assert_eq!(nd_arr.shape(), arr.shape());
    assert_eq!(nd_arr.as_slice().unwrap(), arr.data());

    let expected = expected::stencil(nd_arr, nd_kernel.view());
    let actual = stencil(arr, kernel).unwrap();

    assert_eq!(expected.shape(), actual.shape());
    assert_eq!(expected.as_slice().unwrap(), actual.data());
}

#[rstest]
#[case::ones(1, 1, 1)]
#[case::square(10, 10, 5)]
#[case::small(20, 30, 7)]
#[case::large(100, 200, 3)]
fn test_wrapping_stencil(#[case] rows: usize, #[case] cols: usize, #[case] size: usize) {
    assert!(size % 2 == 1);
    assert!(rows >= size);
    assert!(cols >= size);

    let nd_row = expected::binomial_weights(size);
    let row = binomial_weights(size).unwrap();

    assert_eq!(vec![nd_row.len()], row.shape());
    assert_eq!(nd_row.as_slice(), row.data());

    let nd_kernel = expected::binomial_kernel(nd_row);
    let kernel = outer_product(row).unwrap();

    assert_eq!(nd_kernel.shape(), kernel.shape());
    assert_eq!(nd_kernel.as_slice().unwrap(), kernel.data());

    let nd_kernel = expected::normalize(nd_kernel);
    let kernel = normalize(kernel).unwrap();

    assert_eq!(nd_kernel.shape(), kernel.shape());
    assert_eq!(nd_kernel.as_slice().unwrap(), kernel.data());

    let nd_arr = expected::matrix(rows, cols);
    let arr = matrix(rows, cols).unwrap();

    assert_eq!(nd_arr.shape(), arr.shape());
    assert_eq!(nd_arr.as_slice().unwrap(), arr.data());

    let expected = expected::wrapping_stencil(nd_arr, nd_kernel.view());
    let actual = wrapping_stencil(arr, kernel).unwrap();

    assert_eq!(expected.shape(), actual.shape());
    assert_eq!(expected.as_slice().unwrap(), actual.data());
}

/// Prints the fastest of 5 calls of `stencil`, not counting making the inputs.
#[test]
#[ignore = "timing"]
fn time_stencil() {
    let row = binomial_weights(5).unwrap();
    let kernel = normalize(outer_product(row).unwrap()).unwrap();

    let best: Duration = (0..5)
        .map(|_| {
            let arr = matrix(150, 150).unwrap();
            let kernel = kernel.clone();
            let start = Instant::now();
            let res = stencil(arr, kernel);
            let time = start.elapsed();
            res.unwrap();
            time
        })
        .min()
        .unwrap();
    println!("stencil: {best:?}");
}
