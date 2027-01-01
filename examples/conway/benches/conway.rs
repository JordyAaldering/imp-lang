use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/conway.rs"));
}

/// A grid in which every third cell is alive, in row-major order.
fn cells(size: usize) -> ImpArray<bool> {
    let data = (0..size * size).map(|k| k % 3 == 0).collect();
    ImpArray::new(vec![size, size], data)
}

#[library_benchmark]
#[bench::cells64x64(args = (64), setup = cells)]
fn step(cells: ImpArray<bool>) -> ImpArray<bool> {
    module::step(cells).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [step]);

main!(library_benchmark_groups = benches);
