#![allow(dead_code)]
include!(concat!(env!("OUT_DIR"), "/basics.rs"));

use imp_core::*;

fn main() {
    let folded = shouldbefolded().unwrap();
    println!("shouldbefolded = {}", folded);
    assert_eq!(folded, 9);

    let cat = cat(iota(3).unwrap(), iota(4).unwrap()).unwrap();
    println!("cat = {:?}", cat.data());
    assert_eq!(cat.data(), vec![0, 1, 2, 0, 1, 2, 3]);

    let fold_input = ImpArray::vec(vec![1i32, 2, 3, 4]);
    let fold_sum = sum(fold_input).unwrap();
    assert_eq!(fold_sum, 10);
    println!("sum = {}", fold_sum);

    let fold2d_input = ImpArray::new(vec![2, 3], vec![1i32, 2, 3, 4, 5, 6]);
    let fold2d_sum = sum(fold2d_input).unwrap();
    assert_eq!(fold2d_sum, 21);
    println!("sum2d = {}", fold2d_sum);

    let fold2d_input = ImpArray::new(vec![3, 2], vec![1i32, 2, 3, 4, 5, 6]);
    let fold2d_sum = sum(fold2d_input).unwrap();
    assert_eq!(fold2d_sum, 21);
    println!("sum2d = {}", fold2d_sum);

    let fold3d_input = ImpArray::new(vec![2, 3, 4], (1i32..=24).collect());
    let fold3d_sum = sum(fold3d_input).unwrap();
    assert_eq!(fold3d_sum, 300);
    println!("sum3d = {}", fold3d_sum);

    // While (doc/design/while.md, Examples).
    assert_eq!(gcd(12, 18).unwrap(), 6);
    assert_eq!(gcd(7, 0).unwrap(), 7);
    let doubled = double_until(ImpArray::vec(vec![1i32, 2, 3]), 100).unwrap();
    assert_eq!(doubled.data(), vec![32, 64, 96]);
    println!("while = {}, {:?}", gcd(12, 18).unwrap(), doubled.data());

    // Closures (doc/design/closures.md, Examples).
    let sm = sum_mod(ImpArray::vec(vec![5i32, 7, 9]), 10).unwrap();
    assert_eq!(sm, 1);
    let sm0 = sum_mod(ImpArray::vec(vec![]), 10).unwrap();
    assert_eq!(sm0, 0);
    println!("sum_mod = {}, {}", sm, sm0);
    let sh = shadow(ImpArray::vec(vec![3i32, 5]), 100).unwrap();
    assert_eq!(sh, 101);
    println!("shadow = {}", sh);
    let far = farthest(
        ImpArray::vec(vec![0f64, 0.]),
        ImpArray::vec(vec![1f64, 0.]),
        ImpArray::new(vec![3, 2], vec![0f64, 1., 2., 3., 5., -1.]),
    )
    .unwrap();
    assert_eq!(far.data(), vec![2., 3.]);
    println!("farthest = {:?}", far.data());
    let abc = || ImpArray::vec(vec![1i32, 2, 3]);
    assert_eq!(sum2(abc()).unwrap(), 6);
    assert_eq!(sum3(abc()).unwrap(), 6);
    println!("sum2 = sum3 = 6");

    let fold_last_input = ImpArray::new(vec![2, 3], vec![1i32, 2, 3, 4, 5, 6]);
    let fold_last = sumlast(fold_last_input).unwrap();
    assert_eq!(fold_last.data(), vec![5, 7, 9]);
    println!("sumlast = {:?}", fold_last.data());

    let sumlast3d = sumlast(ImpArray::new(vec![2, 2, 3], (1i32..=12).collect())).unwrap();
    assert_eq!(sumlast3d.data(), vec![22, 26, 30]);
    println!("sumlast3d = {:?}", sumlast3d.data());

    let m = || ImpArray::new(vec![2, 2], vec![1i32, 2, 3, 4]);
    let planar = sel_usize_i32(ImpArray::vec(vec![1usize]), m()).unwrap();
    assert_eq!((planar.shape(), planar.data()), (&[2][..], &[3, 4][..]));
    println!("sel([1], m) = {:?}", planar.data());
    let whole = sel_usize_i32(ImpArray::vec(vec![]), m()).unwrap();
    assert_eq!(
        (whole.shape(), whole.data()),
        (&[2, 2][..], &[1, 2, 3, 4][..])
    );
    println!("sel([], m) = {:?}", whole.data());

    // The rows of `f(i32[5, n, n:shp] v)` (atp-segments Design, Examples).
    for (shp, expected) in [
        (vec![5, 0], Some(vec![])),
        (vec![5, 1, 42], Some(vec![42])),
        (vec![5, 4, 1, 2, 3, 4], Some(vec![1, 2, 3, 4])),
        (vec![5, 2, 7], None),
        (vec![4, 1, 7], None),
    ] {
        let len = shp.iter().product();
        let res = f(ImpArray::new(shp.clone(), vec![0i32; len]));
        assert_eq!(res.as_ref().ok().map(|r| r.data().to_vec()), expected);
        println!("f({:?}) = {:?}", shp, res.map(|r| r.data().to_vec()));
    }

    let e7 = e(ImpArray::scalar(7i32));
    assert!(e7.is_ok());
    println!("e(7) = {:?}", e7);
    let p7 = p(ImpArray::scalar(7i32));
    assert!(p7.is_err());
    println!("p(7) = {:?}", p7);
    let same34 = same(
        ImpArray::vec(vec![1i32, 2, 3]),
        ImpArray::vec(vec![1i32, 2, 3, 4]),
    );
    assert!(same34.is_err());
    println!("same([3], [4]) = {:?}", same34);
    // `h(i32[d1:s1, d2:s2] a, usize[d1] b)`: `s2` is the rest of `a`'s shape.
    for (b, expected) in [
        (vec![7], Some(vec![3, 4])),
        (vec![1, 1], Some(vec![4])),
        (vec![1, 1, 1, 1], None),
    ] {
        let a = ImpArray::new(vec![2, 3, 4], vec![0i32; 24]);
        let res = h(a, ImpArray::vec(b.clone()));
        assert_eq!(res.as_ref().ok().map(|r| r.data().to_vec()), expected);
        println!("h([2,3,4], {:?}) = {:?}", b, res.map(|r| r.data().to_vec()));
    }
    // `r(usize n, i32[n] a)` and `t(usize[k] shp, i32[k:shp, _:_] a)`: value occurrences.
    for (n, ok) in [(3, true), (2, false)] {
        let res = r(n, ImpArray::vec(vec![1i32, 2, 3]));
        assert_eq!(res.is_ok(), ok);
        println!("r({}, [1,2,3]) = {:?}", n, res);
    }
    for (shp, ok) in [
        (vec![2, 3], true),
        (vec![2, 3, 7], true),
        (vec![3, 2], false),
    ] {
        let len = shp.iter().product();
        let res = t(
            ImpArray::vec(vec![2, 3]),
            ImpArray::new(shp.clone(), vec![0i32; len]),
        );
        assert_eq!(res.is_ok(), ok);
        println!("t([2,3], {:?}) = {:?}", shp, res);
    }
    // `w(usize n, i32[_:_, n:s, m] a)`: `1 + n` axes overflows for `usize::MAX`, so no match.
    for (n, shp) in [
        (1, vec![2, 3, 4]),
        (usize::MAX, vec![]),
        (usize::MAX, vec![5]),
    ] {
        let len = shp.iter().product();
        let res = w(n, ImpArray::new(shp.clone(), vec![0i32; len]));
        assert_eq!(res.is_ok(), n == 1);
        println!("w({}, {:?}) = {:?}", n, shp, res);
    }
    // `q(usize n, usize k, i32[n:s, k:t] a)`: `usize::MAX + 2` would wrap to rank 1.
    for (n, shp) in [(1, vec![2, 3, 4]), (usize::MAX, vec![5])] {
        let len = shp.iter().product();
        let res = q(n, 2, ImpArray::new(shp.clone(), vec![0i32; len]));
        assert_eq!(res.is_ok(), n == 1);
        println!("q({}, 2, {:?}) = {:?}", n, shp, res);
    }

    let ub: usize = 10;
    let arr: ImpArray<usize> = iota(ub).unwrap();
    assert_eq!(arr.extent(0), ub);
    assert_eq!(arr.data(), (0..ub).collect::<Vec<usize>>());
    println!("arr.data = {:?}", arr.data());

    let arr1: ImpArray<usize> = iota(15).unwrap();
    let arr2: ImpArray<usize> = iota(15).unwrap();
    let res: ImpArray<usize> = my_add_after_iota(arr1, arr2).unwrap();
    println!("iota + iota = {:?}", res.data());

    let overldemo_arr = overload_demo(ImpArray::scalar(4usize), ImpArray::scalar(5usize)).unwrap();
    let overldemo = overldemo_arr.unwrap_scalar();
    println!("overload_demo scalar = {:?}", overldemo);

    let overldemo: ImpArray<usize> = overload_demo(four().unwrap(), four().unwrap()).unwrap();
    println!("overload_demo vector = {:?}", overldemo.data());

    let shp: ImpArray<usize> = shape(arr).unwrap();
    println!("shape(arr) = {:?}", shp.data());

    let arr2: ImpArray<u32> = arrays().unwrap();
    assert_eq!(arr2.extent(0), 5);
    println!("arr2.data = {:?}", arr2.data());

    println!("sel = {}", sel_demo().unwrap());

    println!("scalar_add_demo = {}", scalar_add_demo().unwrap());

    let dyn_sum = add_dyn(iota(4).unwrap(), iota(4).unwrap()).unwrap();
    println!("add_dyn = {:?}", dyn_sum);

    // Intrinsics: `sqrt` on a rank-0 array, then on a vector, and a saturating conversion.
    let sq = sqrt_dyn(ImpArray::scalar(16f64)).unwrap();
    assert_eq!(sq.unwrap_scalar(), 4.0);
    let sqv = sqrt_dyn(ImpArray::vec(vec![4f64, 9.])).unwrap();
    assert_eq!(sqv.data(), vec![2., 3.]);
    println!("sqrt = {}, {:?}", sq.unwrap_scalar(), sqv.data());
    let sq = sqrt(ImpArray::scalar(16f64)).unwrap();
    assert_eq!(sq.unwrap_scalar(), 4.0);
    let sqv = sqrt(ImpArray::vec(vec![4f64, 9.])).unwrap();
    assert_eq!(sqv.data(), vec![2., 3.]);
    println!("sqrt (host) = {}, {:?}", sq.unwrap_scalar(), sqv.data());
    let big = tou32(1e20f64).unwrap();
    let nan = tou32(f64::NAN).unwrap();
    assert_eq!((big, nan), (u32::MAX, 0));
    println!("tou32(1e20) = {}, tou32(NaN) = {}", big, nan);
}
