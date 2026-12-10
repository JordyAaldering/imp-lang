include!(concat!(env!("OUT_DIR"), "/IMPmandelbrot.rs"));

use imp_core::*;

fn mandelbrot() {
    let xres = 1280;
    let yres = 720;
    let arr = gen_complex_array(xres, yres, [-2.2, 1.0], [0.8, -1.0]);
    let (ts, vs) = escape_time_and_value(arr, 2048);
    let vs = normalize_values(ts, vs);
}
