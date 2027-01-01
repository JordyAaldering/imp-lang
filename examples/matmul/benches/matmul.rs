use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/matmul.rs"));
}

/// A matrix whose elements are their row-major index.
fn matrix(rows: usize, cols: usize) -> ImpArray<f64> {
    let data = (0..rows * cols).map(|k| k as f64).collect();
    ImpArray::new(vec![rows, cols], data)
}

fn matrices(u: usize, v: usize, w: usize) -> (ImpArray<f64>, ImpArray<f64>) {
    (matrix(u, v), matrix(v, w))
}

#[library_benchmark]
#[bench::u30_v30_w30(args = (30, 30, 30), setup = matrices)]
fn naive_matmul((a, b): (ImpArray<f64>, ImpArray<f64>)) -> ImpArray<f64> {
    module::naive_matmul(a, b).unwrap()
}

#[library_benchmark]
#[bench::u30_v30_w30(args = (30, 30, 30), setup = matrices)]
fn transpose_matmul((a, b): (ImpArray<f64>, ImpArray<f64>)) -> ImpArray<f64> {
    module::transpose_matmul(a, b).unwrap()
}

library_benchmark_group!(
    name = benches,
    benchmarks = [naive_matmul, transpose_matmul]
);

main!(library_benchmark_groups = benches);
