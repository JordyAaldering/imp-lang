include!(concat!(env!("OUT_DIR"), "/mandelbrot.rs"));

use imp_core::*;

fn main() {
    let xres = 1280;
    let yres = 720;
    let depth = 1024;

    let cmin = ImpArray::vector([-2.2, 1.0]);
    let cmax = ImpArray::vector([0.8, -1.0]);

    let arr = gen_complex_array(xres, yres, cmin, cmax);
    let (ts, vs) = escape_time_and_value(arr, depth);
    let vs = normalize_values(ts, vs);

    println!("Normalized values: {:?}", vs);
}
