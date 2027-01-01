use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/perlin.rs"));
}

/// Coordinates of pixels that are 0.1 apart, so that they cover several lattice cells.
fn coords(w: usize, h: usize, octaves: usize) -> (ImpArray<f64>, usize) {
    let coords = module::coordinates(w, h, 0.1, 0.0, 0.0).unwrap();
    (coords, octaves)
}

#[library_benchmark]
#[bench::w64_h48(64, 48)]
fn coordinates(w: usize, h: usize) -> ImpArray<f64> {
    module::coordinates(w, h, 0.1, 0.0, 0.0).unwrap()
}

#[library_benchmark]
#[bench::w64_h48_o4(args = (64, 48, 4), setup = coords)]
fn fractal_map((coords, octaves): (ImpArray<f64>, usize)) -> ImpArray<f64> {
    module::fractal_map(coords, octaves, 0.5, 2.0, 0).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [coordinates, fractal_map]);

main!(library_benchmark_groups = benches);
