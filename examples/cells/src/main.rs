include!(concat!(env!("OUT_DIR"), "/cells.rs"));

use imp_core::*;

fn main() {
    let w = wrap(0).unwrap();
    println!("wrap(0) = {w}");
    assert_eq!(w, 4294967295);

    let s = swap(ImpArray::vector(vec![1i32, 2])).unwrap();
    println!("swap([1, 2]) = {:?}", s.data());
    assert_eq!((s.shape(), s.data()), (&[2][..], &[2, 1][..]));
}
