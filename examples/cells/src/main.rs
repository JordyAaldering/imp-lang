include!(concat!(env!("OUT_DIR"), "/cells.rs"));

use imp_core::*;

fn main() {
    let w = wrap(0).unwrap();
    println!("wrap(0) = {w}");
    assert_eq!(w, 4294967295);

    let d = divmod(7, 2).unwrap();
    println!("divmod(7, 2) = {d:?}");
    assert_eq!(d, (3, 1));

    let s = swap(ImpArray::vector(vec![1i32, 2])).unwrap();
    println!("swap([1, 2]) = {:?}", s.data());
    assert_eq!((s.shape(), s.data()), (&[2][..], &[2, 1][..]));

    let p = pairs(5).unwrap();
    println!("pairs(5) = {:?}", p.data());
    assert_eq!((p.shape(), p.data()), (&[2, 2][..], &[5, 5, 5, 5][..]));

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

    let r = rows(m()).unwrap();
    println!("rows([[1, 2], [3, 4]]) = {:?}", r.data());
    assert_eq!((r.shape(), r.data()), (&[2, 2][..], &[1, 2, 3, 4][..]));

    let r = rows(ImpArray::new(vec![0, 3], Vec::<i32>::new())).unwrap();
    println!("rows(i32[0,3]) has shape {:?}", r.shape());
    assert_eq!((r.shape(), r.data()), (&[0, 3][..], &[][..]));

    let w = whole(ImpArray::vector(vec![1i32, 2, 3])).unwrap();
    println!("whole([1, 2, 3]) = {:?}", w.data());
    assert_eq!((w.shape(), w.data()), (&[3][..], &[1, 2, 3][..]));

    let c = colsum(ImpArray::new(vec![2, 3], vec![1i32, 2, 3, 4, 5, 6])).unwrap();
    println!("colsum([[1, 2, 3], [4, 5, 6]]) = {:?}", c.data());
    assert_eq!((c.shape(), c.data()), (&[3][..], &[5, 7, 9][..]));

    let c = colsum(ImpArray::new(vec![0, 3], Vec::<i32>::new())).unwrap();
    println!("colsum(i32[0,3]) = {:?}", c.data());
    assert_eq!((c.shape(), c.data()), (&[3][..], &[0, 0, 0][..]));

    let s = show(m()).unwrap();
    println!("show([[1, 2], [3, 4]]) = {:?}", s.data());
    assert_eq!((s.shape(), s.data()), (&[2, 2][..], &[1, 2, 3, 4][..]));
}
