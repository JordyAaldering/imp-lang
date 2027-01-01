use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/stencil.rs"));
}

/// A square array whose elements are their row-major index, and a square kernel of equal weights
/// that add up to 1.
fn arrays(size: usize, kernel_size: usize) -> (ImpArray<f64>, ImpArray<f64>) {
    let data = (0..size * size).map(|k| k as f64).collect();
    let weights = kernel_size * kernel_size;
    (
        ImpArray::new(vec![size, size], data),
        ImpArray::new(
            vec![kernel_size, kernel_size],
            vec![1.0 / weights as f64; weights],
        ),
    )
}

#[library_benchmark]
#[bench::arr64x64_w3x3(args = (64, 3), setup = arrays)]
fn stencil((arr, w): (ImpArray<f64>, ImpArray<f64>)) -> ImpArray<f64> {
    module::stencil(arr, w).unwrap()
}

#[library_benchmark]
#[bench::arr64x64_w3x3(args = (64, 3), setup = arrays)]
fn wrapping_stencil((arr, w): (ImpArray<f64>, ImpArray<f64>)) -> ImpArray<f64> {
    module::wrapping_stencil(arr, w).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [stencil, wrapping_stencil]);

main!(library_benchmark_groups = benches);
