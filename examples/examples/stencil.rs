include!(concat!(env!("OUT_DIR"), "/IMPstencil.rs"));

use imp_core::*;

fn stencil() {
    let arr = reshape(vec![20, 20], iota(20 * 20));

    let weights = normalize(vec![vec![1.0, 2.0, 1.0],
        vec![2.0, 4.0, 2.0],
        vec![1.0, 2.0, 1.0]]
    );

    let res = stencil(arr, weights);
}
