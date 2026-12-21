#![allow(dead_code)]
include!(concat!(env!("OUT_DIR"), "/stdlib.rs"));

#[cfg(test)]
mod tests {
    use super::*;
    use imp_core::*;
    use rstest::*;

    #[rstest]
    #[case(vec![0], -37)]
    #[case(vec![1], 0)]
    #[case(vec![10], 42)]
    fn test_genarray_i32(#[case] shp: Vec<usize>, #[case] val: i32) {
        let imp_shp = ImpArray::vec(shp.clone());
        let arr = genarray_usize_i32(imp_shp, val).unwrap();
        assert_eq!(arr.shape(), shp);
        assert_eq!(arr.data(), vec![val; arr.len()]);
    }

    #[rstest]
    #[case(vec![0], 37)]
    #[case(vec![1], 0)]
    #[case(vec![10], 42)]
    fn test_genarray_usize(#[case] shp: Vec<usize>, #[case] val: usize) {
        let imp_shp = ImpArray::vec(shp.clone());
        let arr = genarray_usize_usize(imp_shp, val).unwrap();
        assert_eq!(arr.shape(), shp);
        assert_eq!(arr.data(), vec![val; arr.len()]);
    }

    #[rstest]
    #[case(0)]
    #[case(1)]
    #[case(10)]
    fn test_iota(#[case] n: usize) {
        let arr = iota(n).unwrap();
        assert_eq!(arr.extent(0), n);
        assert_eq!(arr.data(), (0..n).collect::<Vec<_>>());
    }

    #[rstest]
    #[case(0)]
    #[case(1)]
    #[case(10)]
    fn test_scalar_add(#[case] n: usize) {
        let arr = iota(n).unwrap();
        let one = ImpArray::scalar(1usize);
        let arr = add_usize_usize(arr, one).unwrap();
        assert_eq!(arr.extent(0), n);
        assert_eq!(arr.data(), (1..=n).collect::<Vec<_>>());
    }

    #[rstest]
    #[case(0)]
    #[case(1)]
    #[case(10)]
    fn test_sum(#[case] n: usize) {
        let arr = iota(n).unwrap();
        let v = sum_usize(arr).unwrap();
        assert_eq!(v, (0..n).sum());
    }

    #[rstest]
    #[case(0)]
    #[case(1)]
    #[case(10)]
    fn test_prod(#[case] n: usize) {
        let arr = iota(n).unwrap();
        let one = ImpArray::scalar(1usize);
        let arr = add_usize_usize(arr, one).unwrap();
        let v = sum_usize(arr).unwrap();
        assert_eq!(v, (1..=n).sum());
    }
}
