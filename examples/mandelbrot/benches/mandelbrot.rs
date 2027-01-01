use gungraun::{library_benchmark, library_benchmark_group, main};
use imp::ImpArray;

#[allow(dead_code)]
mod module {
    include!(concat!(env!("OUT_DIR"), "/mandelbrot.rs"));
}

/// The size of the image, and two opposite corners of the part of the complex plane that it shows.
fn view(xres: usize, yres: usize) -> (usize, usize, ImpArray<f64>, ImpArray<f64>) {
    let cmin = ImpArray::vec(vec![-2.0, -1.0]);
    let cmax = ImpArray::vec(vec![1.0, 1.0]);
    (xres, yres, cmin, cmax)
}

fn points(xres: usize, yres: usize, depth: usize) -> (ImpArray<f64>, usize) {
    let (xres, yres, cmin, cmax) = view(xres, yres);
    let points = module::gen_complex_array(xres, yres, cmin, cmax).unwrap();
    (points, depth)
}

fn escape_times(xres: usize, yres: usize, depth: usize) -> (ImpArray<usize>, usize) {
    let (points, depth) = points(xres, yres, depth);
    let (ts, _) = module::escape_time_and_value(points, depth).unwrap();
    (ts, depth)
}

#[library_benchmark]
#[bench::x64_y48(args = (64, 48), setup = view)]
fn gen_complex_array(
    (xres, yres, cmin, cmax): (usize, usize, ImpArray<f64>, ImpArray<f64>),
) -> ImpArray<f64> {
    module::gen_complex_array(xres, yres, cmin, cmax).unwrap()
}

#[library_benchmark]
#[bench::x64_y48_d64(args = (64, 48, 64), setup = points)]
fn escape_time_and_value(
    (points, depth): (ImpArray<f64>, usize),
) -> (ImpArray<usize>, ImpArray<f64>) {
    module::escape_time_and_value(points, depth).unwrap()
}

#[library_benchmark]
#[bench::x64_y48_d64(args = (64, 48, 64), setup = escape_times)]
fn gradient((ts, depth): (ImpArray<usize>, usize)) -> ImpArray<usize> {
    module::gradient(ts, depth).unwrap()
}

library_benchmark_group!(
    name = benches,
    benchmarks = [gen_complex_array, escape_time_and_value, gradient]
);

main!(library_benchmark_groups = benches);
