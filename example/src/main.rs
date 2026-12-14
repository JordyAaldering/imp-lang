#![allow(dead_code)]
include!(concat!(env!("OUT_DIR"), "/IMPsimple.rs"));

use imp_core::*;

fn main() {
    let folded = shouldbefolded().unwrap();
    println!("shouldbefolded = {}", folded);
    assert_eq!(folded, 9);

    let cat = cat(iota(3).unwrap(), iota(4).unwrap()).unwrap();
    println!("cat = {:?}", cat.data());
    assert_eq!(cat.data(), vec![0, 1, 2, 0, 1, 2, 3]);

    let fold_input = ImpArray::vector(vec![1i32, 2, 3, 4]);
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

    // Disabled until the `ATP` segment-binding item in TODO.md is fixed.
    // let fold_last_input = ImpArray::new(vec![2, 3], vec![1i32, 2, 3, 4, 5, 6]);
    // let fold_last = sumlast(fold_last_input).unwrap();
    // assert_eq!(fold_last.extent(0), 3);
    // println!("sumlast = {:?}", fold_last.data());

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
}
