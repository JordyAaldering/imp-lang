include!(concat!(env!("OUT_DIR"), "/cells.rs"));

use imp_core::*;

fn main() {
    let w = wrap(0).unwrap();
    println!("wrap(0) = {w}");
    assert_eq!(w, 4294967295);

    let s = swap(ImpArray::vector(vec![1i32, 2])).unwrap();
    println!("swap([1, 2]) = {:?}", s.data());
    assert_eq!((s.shape(), s.data()), (&[2][..], &[2, 1][..]));

    let m = || ImpArray::new(vec![2, 2], vec![1i32, 2, 3, 4]);
    let r = sel(ImpArray::vector(vec![1usize]), m()).unwrap();
    println!("sel([1], [[1, 2], [3, 4]]) = {:?}", r.data());
    assert_eq!((r.shape(), r.data()), (&[2][..], &[3, 4][..]));

    let r = sel(ImpArray::scalar(0usize), m()).unwrap();
    println!("sel(0, [[1, 2], [3, 4]]) = {:?}", r.data());
    assert_eq!((r.shape(), r.data()), (&[2][..], &[1, 2][..]));

    let e = sel(ImpArray::vector(vec![0usize, 0, 0]), m()).unwrap_err();
    println!("sel([0, 0, 0], [[1, 2], [3, 4]]) = {e:?}");
    assert_eq!(e, ImpError::NoMatchingUdf { function: "sel" });
}
