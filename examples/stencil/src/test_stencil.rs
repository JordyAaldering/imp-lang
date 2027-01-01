use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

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

#[test]
fn blur_kernels_are_normalized() {
    for operation in [
        Operation::GaussianBlur,
        Operation::BoxBlur,
        Operation::MotionBlur,
    ] {
        let kernel = operation_kernel(operation, 2).unwrap();
        assert!((kernel.data().iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }
}

#[test]
fn fixed_kernels_have_expected_shapes() {
    for operation in [Operation::Sharpen, Operation::Emboss] {
        assert_eq!(operation_kernel(operation, 1).unwrap().shape(), vec![3, 3]);
    }
}

#[test]
fn outline_detects_internal_color_transitions_in_both_directions() {
    let image = ImpArray::new(vec![3, 6, 1], [0, 0, 255, 255, 0, 0].repeat(3));
    let pixels = outline(image).unwrap();
    let pixels = pixels.data();
    let red = |pixel: u32| (pixel >> 16) & 0xFF;
    assert_eq!(red(pixels[6]), 0);
    assert!(red(pixels[7]) > 0);
    assert!(red(pixels[9]) > 0);
}

#[test]
fn channels_are_rounded_and_clamped() {
    let channel = |value| ImpArray::new(vec![1, 1], vec![value]);
    let pixels = pack_argb(channel(128.0), channel(-3.0), channel(18.5), channel(300.0)).unwrap();

    assert_eq!(pixels.shape(), vec![1, 1]);
    assert_eq!(pixels.data(), &[0x800013FF]);
}

#[test]
fn outline_uses_the_strongest_channel() {
    // Only green has an edge
    let row = [[7, 0, 7, 9], [7, 3, 7, 9], [7, 10, 7, 9]];
    let image = ImpArray::new(vec![3, 3, 4], row.as_flattened().repeat(3));

    // The horizontal Sobel kernel gives 4 * (10 - 0)
    assert_eq!(outline(image).unwrap().data()[4], 0x09282828);
}

#[test]
fn scaled_images_are_blended_over_the_background() {
    let pixels = ImpArray::new(vec![1, 2], vec![0xFF123456, 0x80FF0000]);
    let scaled = scale_image(pixels, 2, 4, 2.0, 0x0000FF).unwrap();

    // (0xFF * 128) / 255 = 0x80 and (0xFF * 127) / 255 = 0x7F
    let row = [0x123456, 0x123456, 0x80007F, 0x80007F];
    assert_eq!(scaled.shape(), vec![2, 4]);
    assert_eq!(scaled.data(), row.repeat(2));
}

/// An image is gray, gray with alpha, RGB or RGBA, which its number of channels tells.
#[rstest]
#[case::gray(vec![1, 2], [0xFF010101, 0xFF020202])]
#[case::gray_alpha(vec![1, 2, 3, 4], [0x02010101, 0x04030303])]
#[case::rgb(vec![1, 2, 3, 4, 5, 6], [0xFF010203, 0xFF040506])]
#[case::rgba(vec![1, 2, 3, 4, 5, 6, 7, 8], [0x04010203, 0x08050607])]
fn channels_are_split(#[case] bytes: Vec<u8>, #[case] expected: [u32; 2]) {
    let image = ImpArray::new(vec![1, 2, bytes.len() / 2], bytes);
    let identity = ImpArray::new(vec![1, 1], vec![1.0]);

    let pixels = original(image.clone()).unwrap();
    assert_eq!(pixels.shape(), vec![1, 2]);
    assert_eq!(pixels.data(), expected);
    assert_eq!(filter(image, identity).unwrap().data(), expected);
}

#[test]
fn unpacked_pixels_are_transparent_or_opaque() {
    let pixels = ImpArray::new(vec![1, 2], vec![0x7F123456, 0x80FF0001]);
    let rgba = unpack_rgba(pixels).unwrap();

    assert_eq!(rgba.shape(), vec![1, 2, 4]);
    assert_eq!(rgba.data(), &[0x12, 0x34, 0x56, 0, 0xFF, 0, 1, 255]);
}
