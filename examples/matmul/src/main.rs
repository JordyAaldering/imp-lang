include!(concat!(env!("OUT_DIR"), "/IMPmatmul.rs"));

use imp_core::*;

fn main() {
    let xs = reshape(vec![20, 20], iota(20 * 20));
    let ys = reshape(vec![20, 20], iota(20 * 20));
    let res = matmul(xs, ys);
}
