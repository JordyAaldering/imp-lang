use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/voronoi.rs"));
}

/// The size of the image, and two opposite corners of the area that it shows.
fn area(width: usize, height: usize) -> (usize, usize, ImpArray<f64>, ImpArray<f64>) {
    let minimum = ImpArray::vec(vec![-1.0, -0.75]);
    let maximum = ImpArray::vec(vec![1.0, 0.75]);
    (width, height, minimum, maximum)
}

/// The coordinates of the pixels, and `n` sites spread over the same area.
fn coordinates_and_sites(width: usize, height: usize, n: usize) -> (ImpArray<f64>, ImpArray<f64>) {
    let (width, height, minimum, maximum) = area(width, height);
    let coordinates = module::gen_coordinates(width, height, minimum, maximum).unwrap();
    let sites = (0..n)
        .flat_map(|i| {
            [
                i as f64 * 0.618034 % 1.0 * 2.0 - 1.0,
                i as f64 * 0.414214 % 1.0 * 1.5 - 0.75,
            ]
        })
        .collect();
    (coordinates, ImpArray::new(vec![n, 2], sites))
}

#[library_benchmark]
#[bench::w64_h48(args = (64, 48), setup = area)]
fn gen_coordinates(
    (width, height, minimum, maximum): (usize, usize, ImpArray<f64>, ImpArray<f64>),
) -> ImpArray<f64> {
    module::gen_coordinates(width, height, minimum, maximum).unwrap()
}

#[library_benchmark]
#[bench::w64_h48_n12(args = (64, 48, 12), setup = coordinates_and_sites)]
fn voronoi_map((coordinates, sites): (ImpArray<f64>, ImpArray<f64>)) -> ImpArray<usize> {
    module::voronoi_map(coordinates, sites).unwrap()
}

library_benchmark_group!(name = benches, benchmarks = [gen_coordinates, voronoi_map]);

main!(library_benchmark_groups = benches);
