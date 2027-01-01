use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/kmeans.rs"));
}

/// Points spread over the unit square, the first `k` of them as the initial centroids, and the
/// maximum number of iterations.
fn arguments(n: usize, k: usize, iterations: usize) -> (ImpArray<f64>, ImpArray<f64>, usize) {
    let points: Vec<_> = (0..n)
        .flat_map(|i| [i as f64 * 0.618034 % 1.0, i as f64 * 0.414214 % 1.0])
        .collect();
    let initial = points[..2 * k].to_vec();
    (
        ImpArray::new(vec![n, 2], points),
        ImpArray::new(vec![k, 2], initial),
        iterations,
    )
}

#[library_benchmark]
#[bench::n1000_k5_i10(args = (1000, 5, 10), setup = arguments)]
fn kmeans(
    (points, initial, iterations): (ImpArray<f64>, ImpArray<f64>, usize),
) -> (ImpArray<usize>, ImpArray<f64>, bool) {
    module::kmeans(points, initial, iterations).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [kmeans]);

main!(library_benchmark_groups = benches);
