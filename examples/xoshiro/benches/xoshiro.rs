use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/xoshiro.rs"));
}

fn arguments(n: usize) -> (usize, ImpArray<u64>) {
    (n, module::srand256(42).unwrap())
}

#[library_benchmark]
#[bench::n10000(args = (10000), setup = arguments)]
fn uniform_points((n, state): (usize, ImpArray<u64>)) -> ImpArray<f64> {
    module::uniform_points(n, state).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [uniform_points]);

main!(library_benchmark_groups = benches);
