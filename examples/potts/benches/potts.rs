use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/potts.rs"));
}

const SEED: u64 = 42;

/// The cells and their kinds: `blocks * blocks` cells of 6x6 pixels and two kinds, surrounded by 6
/// pixels of medium.
fn state(blocks: usize) -> (ImpArray<usize>, ImpArray<usize>) {
    let cells = module::init_cells(blocks, 6, 6).unwrap();
    let kinds = module::init_kinds(blocks * blocks + 1, 2, SEED).unwrap();
    (cells, kinds)
}

struct Parameters {
    adhesion: ImpArray<f64>,
    lambda: ImpArray<f64>,
    target: ImpArray<f64>,
}

/// The state, and the parameters of `assets/cell-sorting.toml`.
fn simulation(blocks: usize) -> (ImpArray<usize>, ImpArray<usize>, Parameters) {
    let (cells, kinds) = state(blocks);
    let adhesion = vec![0.0, 16.0, 16.0, 16.0, 2.0, 11.0, 16.0, 11.0, 14.0];
    let parameters = Parameters {
        adhesion: ImpArray::new(vec![3, 3], adhesion),
        lambda: ImpArray::vec(vec![0.0, 1.0, 1.0]),
        target: ImpArray::vec(vec![0.0, 40.0, 40.0]),
    };
    (cells, kinds, parameters)
}

fn drawing(blocks: usize) -> (ImpArray<usize>, ImpArray<usize>, ImpArray<u32>) {
    let (cells, kinds) = state(blocks);
    (
        cells,
        kinds,
        ImpArray::vec(vec![0xF1FAEE, 0x1D3557, 0xE9C46A, 0x6C757D]),
    )
}

#[library_benchmark]
#[bench::cells48x48_n37(args = (6), setup = simulation)]
fn step(
    (cells, kinds, parameters): (ImpArray<usize>, ImpArray<usize>, Parameters),
) -> ImpArray<usize> {
    let Parameters {
        adhesion,
        lambda,
        target,
    } = parameters;
    module::step(cells, kinds, adhesion, lambda, target, 10.0, SEED, 0).unwrap()
}

#[library_benchmark]
#[bench::cells48x48_n37(args = (6), setup = drawing)]
fn render(
    (cells, kinds, palette): (ImpArray<usize>, ImpArray<usize>, ImpArray<u32>),
) -> (ImpArray<u8>, ImpArray<u32>) {
    module::render(cells, kinds, palette).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [step, render]);

main!(library_benchmark_groups = benches);
