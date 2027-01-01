use super::*;
use imp::*;
use rstest::*;

#[test]
fn conversions_use_target_usize_width() {
    let source = include_str!(concat!(env!("OUT_DIR"), "/stdlib.imp"));
    let integer_cast = |from: u32, to: u32| match from.cmp(&to) {
        std::cmp::Ordering::Less => "zext",
        std::cmp::Ordering::Equal => "bitcast",
        std::cmp::Ordering::Greater => "trunc",
    };

    for (from, to, operation) in [
        ("usize", "u64", integer_cast(usize::BITS, 64)),
        ("u64", "usize", integer_cast(64, usize::BITS)),
        ("usize", "u32", integer_cast(usize::BITS, 32)),
        ("u32", "usize", integer_cast(32, usize::BITS)),
        ("usize", "u8", integer_cast(usize::BITS, 8)),
        ("u8", "usize", integer_cast(8, usize::BITS)),
    ] {
        let declaration = format!("intrinsic fn to{to}({from}) -> {to} = \"{operation}\";");
        assert!(source.contains(&declaration), "{declaration}");
    }
}

/// Conversions from and to the small integers agree with Rust's `as`.
#[test]
fn small_integer_conversions() {
    for x in [
        i32::MIN,
        -129,
        -128,
        -1,
        0,
        127,
        128,
        255,
        256,
        65535,
        65536,
    ] {
        assert_eq!(tou8_i32(x).unwrap(), x as u8, "{x}");
        assert_eq!(toi8_i32(x).unwrap(), x as i8, "{x}");
        assert_eq!(tou16_i32(x).unwrap(), x as u16, "{x}");
        assert_eq!(toi16_i32(x).unwrap(), x as i16, "{x}");
    }
    for x in [i8::MIN, -1, 0, i8::MAX] {
        assert_eq!(toi32_i8(x).unwrap(), i32::from(x));
        assert_eq!(tou16_i8(x).unwrap(), x as u16);
        assert_eq!(tou8_i8(x).unwrap(), x as u8);
        assert_eq!(tof64_i8(x).unwrap(), f64::from(x));
        assert_eq!(tobool_i8(x).unwrap(), x != 0);
    }
    assert_eq!(toi32_u8(255).unwrap(), 255);
    assert_eq!(tou8_bool(true).unwrap(), 1);
    for x in [f64::NAN, f64::NEG_INFINITY, -1.5, 2.9, 127.5, 300.0, 1e9] {
        assert_eq!(tou8_f64(x).unwrap(), x as u8, "{x}");
        assert_eq!(toi8_f64(x).unwrap(), x as i8, "{x}");
        assert_eq!(tou16_f64(x).unwrap(), x as u16, "{x}");
        assert_eq!(toi16_f64(x).unwrap(), x as i16, "{x}");
    }
}

/// Arithmetic wraps at the width of the type, and signedness picks the comparison and division.
#[test]
fn small_integer_operators() {
    let a = ImpArray::vec(vec![200u8, 7]);
    let b = ImpArray::vec(vec![100u8, 2]);
    assert_eq!(add_u8_u8(a.clone(), b.clone()).unwrap().data(), [44, 9]);
    assert_eq!(div_u8_u8(a.clone(), b.clone()).unwrap().data(), [2, 3]);
    assert_eq!(lt_u8_u8(b, a).unwrap().data(), [true, true]);

    let a = ImpArray::vec(vec![-7i16, i16::MAX]);
    let b = ImpArray::vec(vec![2i16, 1]);
    assert_eq!(
        add_i16_i16(a.clone(), b.clone()).unwrap().data(),
        [-5, i16::MIN]
    );
    assert_eq!(
        div_i16_i16(a.clone(), b.clone()).unwrap().data(),
        [-3, i16::MAX]
    );
    assert_eq!(mod_i16_i16(a.clone(), b.clone()).unwrap().data(), [-1, 0]);
    assert_eq!(lt_i16_i16(a, b).unwrap().data(), [true, false]);
}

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

/// By an index vector, on a matrix.
#[test]
fn test_set_index_vector() {
    let arr = ImpArray::new(vec![2, 3], vec![0, 1, 2, 3, 4, 5]);
    let idx = ImpArray::vec(vec![1usize, 0]);
    let arr = set_usize_i32_i32(idx, arr, ImpArray::scalar(-1)).unwrap();
    assert_eq!(arr.shape(), [2, 3]);
    assert_eq!(arr.data(), [0, 1, 2, -1, 4, 5]);
}

/// By a scalar index, on a vector.
#[test]
fn test_set_scalar_index() {
    let arr = ImpArray::vec(vec![false; 3]);
    let idx = ImpArray::scalar(2usize);
    let arr = set_usize_bool_bool(idx, arr, ImpArray::scalar(true)).unwrap();
    assert_eq!(arr.data(), [false, false, true]);
}

/// No `set` replaces a row of a matrix by a scalar.
#[test]
fn test_set_scalar_index_on_a_matrix() {
    let arr = ImpArray::new(vec![2, 2], vec![0; 4]);
    let idx = ImpArray::scalar(0usize);
    assert!(set_usize_i32_i32(idx, arr, ImpArray::scalar(1)).is_err());
}

/// By a scalar index, a row of a matrix or a matrix of a rank-3 array. An index outside
/// the array replaces nothing.
#[rstest]
#[case(vec![3, 2], 0, vec![-1, -2, 2, 3, 4, 5])]
#[case(vec![3, 2], 2, vec![0, 1, 2, 3, -1, -2])]
#[case(vec![3, 2], 3, vec![0, 1, 2, 3, 4, 5])]
#[case(vec![2, 2, 2], 1, vec![0, 1, 2, 3, -1, -2, -3, -4])]
#[case(vec![0, 2], 0, vec![])]
fn test_set_row(#[case] shp: Vec<usize>, #[case] idx: usize, #[case] expect: Vec<i32>) {
    let arr = ImpArray::new(shp.clone(), (0..expect.len() as i32).collect());
    let row_len = shp[1..].iter().product::<usize>() as i32;
    let row = ImpArray::new(shp[1..].to_vec(), (1..=row_len).map(|x| -x).collect());
    let arr = set_usize_i32_i32(ImpArray::scalar(idx), arr, row).unwrap();
    assert_eq!(arr.shape(), shp);
    assert_eq!(arr.data(), expect);
}

/// The row must have the shape of the array's rows.
#[test]
fn test_set_row_of_another_length() {
    let arr = ImpArray::new(vec![2, 2], vec![0; 4]);
    let row = ImpArray::vec(vec![1, 2, 3]);
    assert!(set_usize_i32_i32(ImpArray::scalar(0), arr, row).is_err());
}

/// Without debug checks, an index past the end writes past the data, which ASan reports. This
/// fails if the object of the stdlib is not instrumented.
#[cfg(imp_asan)]
#[test]
fn asan_reports_an_invalid_write() {
    if std::env::var_os("IMP_ABORT_CHILD").is_some() {
        // Marks the child as non-dumpable, so that the system's crash reporter does not report
        // the expected abort.
        #[cfg(target_os = "linux")]
        {
            unsafe extern "C" {
                fn prctl(option: i32, ...) -> i32;
            }
            const PR_SET_DUMPABLE: i32 = 4;
            // Best effort: on failure the abort is merely reported.
            unsafe { prctl(PR_SET_DUMPABLE, 0usize, 0usize, 0usize, 0usize) };
        }
        let arr = ImpArray::vec(vec![0; 3]);
        let _ = set_usize_i32_i32(ImpArray::scalar(3usize), arr, ImpArray::scalar(1));
        return;
    }
    // The report ends the process, so the write happens in a child that runs only this test.
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "test_stdlib::asan_reports_an_invalid_write",
            "--exact",
            "--nocapture",
        ])
        .env("IMP_ABORT_CHILD", "1")
        .output()
        .expect("cannot re-run the test binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("heap-buffer-overflow"),
        "no ASan report, is the object instrumented? stderr:\n{stderr}"
    );
    assert!(stderr.contains("in IMP_set"), "{stderr}");
}
