include!(concat!(env!("OUT_DIR"), "/matmul.rs"));

use imp_core::*;

fn shapes_equal(shp: &ImpArray<usize>, arr: &ImpArray<f64>) -> bool {
    shp.data().iter().eq(arr.shape().iter())
}

fn main() -> Result<(), ImpError> {
    let p = 20;
    let q = 30;
    let r = 40;

    let shp_a = ImpArray::vector(vec![p, q]);
    let shp_b = ImpArray::vector(vec![q, r]);
    println!("Shapes {:?} and {:?}", shp_a.data(), shp_b.data());

    let a = reshape(shp_a.clone(), iota(p * q)?)?;
    debug_assert!(shapes_equal(&shp_a, &a), "Shape of a does not match shp_a");

    let b = reshape(shp_b.clone(), iota(q * r)?)?;
    debug_assert!(shapes_equal(&shp_b, &b), "Shape of b does not match shp_b");

    let res = matmul(a, b)?;
    debug_assert!(
        shapes_equal(&ImpArray::vector(vec![p, r]), &res),
        "Shape of result does not match expected shape"
    );

    println!("Result shape: {:?}", res.shape());
    println!("Result sum: {:?}", sum(res));

    Ok(())
}
