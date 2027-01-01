use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/pi.rs"));
}

/// Points spread over the unit square.
fn points(n: usize) -> ImpArray<f64> {
    let data = (0..n)
        .flat_map(|i| [i as f64 * 0.618034 % 1.0, i as f64 * 0.414214 % 1.0])
        .collect();
    ImpArray::new(vec![n, 2], data)
}

#[library_benchmark]
#[bench::n10000(args = (10000), setup = points)]
fn estimate_pi(points: ImpArray<f64>) -> f64 {
    module::estimate_pi(points).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [estimate_pi]);

main!(library_benchmark_groups = benches);
