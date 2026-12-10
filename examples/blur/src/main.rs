//! Reads the image from assets/blug.png, blurs it using a stencil,
//! and writes the result to assets/blurred.png.

include!(concat!(env!("OUT_DIR"), "/IMPblur.rs"));

use imp_core::*;

fn main() {
    let arr = reshape(vec![20, 20], iota(20 * 20));

    let weights = ImpArray::new(
        vec![3, 3],
        vec![1.0, 2.0, 1.0,
             2.0, 4.0, 2.0,
             1.0, 2.0, 1.0,
        ]);
    let weights = normalize(weights);

    let res = stencil(arr, weights);
}
