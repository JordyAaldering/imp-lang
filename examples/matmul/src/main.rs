include!(concat!(env!("OUT_DIR"), "/IMPmatmul.rs"));

use imp_core::*;

fn main() {
    let p = 20;
    let q = 30;
    let r = 40;

    let shp_a = ImpArray::vector(vec![p, q]);
    let shp_b = ImpArray::vector(vec![q, r]);

    let a = reshape(shp_a, iota(p * q).unwrap()).unwrap();
    let b = reshape(shp_b, iota(q * r).unwrap()).unwrap();

    let res = matmul(a, b).unwrap();

    println!("Result shape: {:?}", res.shape());
    println!("Result sum: {:?}", sum(res));
}
