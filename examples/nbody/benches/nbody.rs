use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/nbody.rs"));
}

/// The positions, velocities and masses of `n` bodies, no two of which are at the same position.
fn bodies(n: usize) -> (ImpArray<f64>, ImpArray<f64>, ImpArray<f64>) {
    let pos = (0..3 * n).map(|k| k as f64).collect();
    let vel = (0..3 * n).map(|k| k as f64 * 0.01).collect();
    let mass = (0..n).map(|i| (i + 1) as f64).collect();
    (
        ImpArray::new(vec![n, 3], pos),
        ImpArray::new(vec![n, 3], vel),
        ImpArray::vec(mass),
    )
}

#[library_benchmark]
#[bench::n50(args = (50), setup = bodies)]
fn advance(
    (pos, vel, mass): (ImpArray<f64>, ImpArray<f64>, ImpArray<f64>),
) -> (ImpArray<f64>, ImpArray<f64>) {
    module::advance(pos, vel, mass, 0.05).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [advance]);

main!(library_benchmark_groups = benches);
