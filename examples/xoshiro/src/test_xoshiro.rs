use super::*;

// Only the benchmarks use gungraun, this silences the unused dependency warning.
use gungraun as _;

use rstest::*;

#[test]
fn test_output_path_is_required() {
    assert!(Args::try_parse_from(["xoshiro"]).is_err());
    let args = Args::try_parse_from(["xoshiro", "--output", "points.postcard"]).unwrap();
    assert_eq!(args.output, std::path::Path::new("points.postcard"));
    assert_eq!(args.samples, 100_000);
}

mod expected {
    use std::f64::consts::PI;

    pub type State = [u64; 4];

    /// The state transition shared by all generators.
    fn step(s: &mut State) {
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
    }

    pub fn xoshiro256pp(s: &mut State) -> u64 {
        let result = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        step(s);
        result
    }

    pub fn xoshiro256p(s: &mut State) -> u64 {
        let result = s[0].wrapping_add(s[3]);
        step(s);
        result
    }

    pub fn xoshiro256ss(s: &mut State) -> u64 {
        let result = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        step(s);
        result
    }

    pub fn splitmix64(x: u64) -> u64 {
        let x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn srand256(seed: u64) -> State {
        let s1 = splitmix64(seed);
        let s2 = splitmix64(s1);
        let s3 = splitmix64(s2);
        [seed, s1, s2, s3]
    }

    /// Row j advances by 2^j * 2^192 steps.
    const JUMP: [State; 32] = [
        [
            0x76e1_5d3e_fefd_cbbf,
            0xc500_4e44_1c52_2fb3,
            0x7771_0069_854e_e241,
            0x3910_9bb0_2acb_e635,
        ],
        [
            0x85d1_837e_6f0c_d3fe,
            0xa4b0_4885_71ed_cb9d,
            0xe9ed_b73c_b3e9_fb7c,
            0xba70_f1bd_97fc_40b0,
        ],
        [
            0xac54_fa50_4c60_e306,
            0x0b89_3c16_e4a7_f3b3,
            0xaff9_0eda_09ea_8b4c,
            0x3727_c275_5226_44a7,
        ],
        [
            0x302e_da30_8643_ab47,
            0xc9a2_02b2_322b_b7f6,
            0xd448_3ff9_a9ac_5a23,
            0x574e_4d00_93e3_a2e4,
        ],
        [
            0x2618_82d9_2ec8_429f,
            0xabff_fe7a_c9ea_1612,
            0x2364_17db_3b03_1424,
            0xec6a_a16a_8ffc_76fa,
        ],
        [
            0x52f6_a627_0000_9087,
            0xf7c3_9d8f_c769_06a3,
            0x2859_43d7_fb75_d765,
            0x88e5_349d_50f3_ddef,
        ],
        [
            0x3fac_c68e_d005_3ac4,
            0xfc0c_646f_b82a_fceb,
            0xf055_378c_576c_5c9a,
            0x2158_8c86_cc53_4c29,
        ],
        [
            0xfe59_6054_913e_d407,
            0x3d38_ff4f_c965_c1fa,
            0x7767_51b1_2665_5d13,
            0x443c_1363_fd5c_7d43,
        ],
        [
            0x1a67_2a03_c71a_dc2e,
            0x6217_b330_6e3e_9557,
            0x1631_60ef_cad9_c046,
            0x5243_e796_7233_4390,
        ],
        [
            0x58ce_1e7d_6ea9_281f,
            0x5348_b64c_1078_73b6,
            0xdabe_97e1_dd9a_59c1,
            0x2dce_c71c_419b_aa62,
        ],
        [
            0x9556_59c7_b879_3ecf,
            0x37fa_e573_70f8_bc19,
            0xfba1_683b_54b1_e0f6,
            0xe915_5347_5948_d23e,
        ],
        [
            0xbb5b_5c8a_a1ad_89e1,
            0x9d7c_00c8_471d_dc07,
            0xa910_bdef_f21c_e218,
            0x540f_ca05_7072_0eb7,
        ],
        [
            0x0612_914f_1b46_c912,
            0x6d8a_bce0_cf64_1cfc,
            0x32f2_2fb1_9ac4_550b,
            0xc4b6_5c35_51c8_3c69,
        ],
        [
            0x536e_6114_e418_9cfc,
            0xbe10_0596_c8da_9541,
            0xee7e_b44f_2fdb_d1b8,
            0xb117_0d07_54be_eaa4,
        ],
        [
            0xbeb7_89db_bc4e_a209,
            0x267d_7103_ef9f_83a3,
            0x93f5_48c2_cab0_a32c,
            0x45ca_c579_389a_f5ca,
        ],
        [
            0x65ce_b6cd_e220_e757,
            0xd6f9_074a_4c27_32f7,
            0xa8e0_425b_0d01_cd1e,
            0x2b75_c5d1_8546_1341,
        ],
        [
            0xafba_cb09_9d19_67bd,
            0x1af8_7374_102c_1031,
            0x4708_6818_4fcc_3f5f,
            0x114d_cbb4_3b15_5057,
        ],
        [
            0x5f98_e9b5_ad62_427d,
            0xf27e_722d_2774_3cd9,
            0x7ebe_95d4_7cd1_daf2,
            0x1b98_4943_73c2_0b8a,
        ],
        [
            0x8f1d_0f5e_c265_21a6,
            0x036e_9886_f63c_9933,
            0x4ac6_fab0_688e_4ccd,
            0x93d0_3eea_25d1_d816,
        ],
        [
            0xdd4e_745e_4412_a26a,
            0xbb62_b244_04a1_be96,
            0x9c22_7b5b_a376_faee,
            0x0861_5908_bcc4_c8f2,
        ],
        [
            0xebe0_d315_a9cb_279b,
            0xc7a9_67d4_5d82_bbca,
            0x64d8_5cc8_4495_7794,
            0xf6a1_ef6a_7d3b_2545,
        ],
        [
            0x29bf_b1bd_c678_fcbe,
            0x611e_5aed_d44a_4fd4,
            0xd188_547d_eb3f_0136,
            0x2b8d_d348_e0f7_67ae,
        ],
        [
            0xfad2_5fa8_7d09_1580,
            0x5154_a018_eba8_e309,
            0xbd9b_522f_b9f1_5d0b,
            0xfcd6_53bc_999d_276b,
        ],
        [
            0x29c7_9a4c_edb3_baf2,
            0x9465_9291_4b67_e34f,
            0x0492_1932_aaf8_2150,
            0xb363_9465_7868_f06e,
        ],
        [
            0x6cbf_cd64_bf69_402c,
            0xca9a_2b49_a6e6_b16d,
            0xba83_5279_ffb6_a358,
            0xfbdf_21da_0bb9_add0,
        ],
        [
            0x2343_6782_d086_ca23,
            0x0cf6_6f05_d413_a46d,
            0xbb90_914a_9c98_71a3,
            0xedcc_e16a_eb59_e5ad,
        ],
        [
            0x130e_23fa_5720_04a9,
            0xf9ce_20de_c18c_4b44,
            0x5cea_7b8a_1ac1_1de9,
            0x6608_d757_c7d3_6be3,
        ],
        [
            0x70c7_a48f_09b9_5bb9,
            0xd03a_1ed3_0966_8f2f,
            0xa955_e448_a108_73d4,
            0xd5d4_c669_9513_858f,
        ],
        [
            0x7201_5cf8_0ce3_36f4,
            0x619c_9d98_f6f3_3bcb,
            0x59f1_b7e5_d5fb_fdc3,
            0x16ca_c53f_c290_5146,
        ],
        [
            0x5f34_0fcb_5be1_9401,
            0xce21_29cd_34ae_493a,
            0x1469_0cfa_36c3_29ed,
            0xc6e9_6787_aedc_5c40,
        ],
        [
            0x7ad9_f632_881e_960f,
            0xb805_2dcc_a0e1_3395,
            0xd457_241f_6a98_63ac,
            0xf8d2_e75e_66d5_3d83,
        ],
        [
            0x2333_6699_f63c_8e45,
            0x33b2_e33e_1d4e_5bdb,
            0x37fd_eee5_85fd_cd8e,
            0x9a51_44da_7f76_5fd8,
        ],
    ];

    fn jump(s: &mut State, poly: &State) {
        let mut result = [0; 4];
        for word in poly {
            for b in 0..64 {
                if word & (1 << b) != 0 {
                    for (r, x) in result.iter_mut().zip(*s) {
                        *r ^= x;
                    }
                }
                step(s);
            }
        }
        *s = result;
    }

    /// Advance by k * 2^192 steps.
    pub fn advance(mut s: State, k: usize) -> State {
        for (j, poly) in JUMP.iter().enumerate() {
            if k & (1 << j) != 0 {
                jump(&mut s, poly);
            }
        }
        s
    }

    pub fn to_uniform(x: u64, a: f64, b: f64) -> f64 {
        a + (b - a) * ((x >> 11) as f64 / (1u64 << 53) as f64)
    }

    pub fn to_normal(x1: u64, x2: u64, mean: f64, stddev: f64) -> (f64, f64) {
        let u1 = to_uniform(x1, 0.0, 1.0);
        let u2 = to_uniform(x2, 0.0, 1.0);
        let r = (-2.0 * u1.ln()).sqrt();
        let theta = 2.0 * PI * u2;
        (
            mean + stddev * (r * theta.cos()),
            mean + stddev * (r * theta.sin()),
        )
    }
}

type Imp = fn(ImpArray<u64>) -> Result<(u64, ImpArray<u64>), ImpError>;
type Expected = fn(&mut expected::State) -> u64;

fn state(s: expected::State) -> ImpArray<u64> {
    ImpArray::vec(s.to_vec())
}

/// The first outputs from state [1, 2, 3, 4], independent of `expected`: the test vectors of the
/// `rand_xoshiro` crate, generated with the reference C implementation.
#[rstest]
#[case::pp(xoshiro256pp, [41943041, 58720359, 3588806011781223, 3591011842654386])]
#[case::p(xoshiro256p, [5, 211106232532999, 211106635186183, 9223759065350669058])]
#[case::ss(xoshiro256ss, [11520, 0, 1509978240, 1215971899390074240])]
fn test_reference_vectors(#[case] f: Imp, #[case] expected: [u64; 4]) {
    let mut s = state([1, 2, 3, 4]);
    for x in expected {
        let (actual, next) = f(s).unwrap();
        assert_eq!(x, actual);
        s = next;
    }
}

#[rstest]
fn test_generators(
    #[values(
        (xoshiro256pp as Imp, expected::xoshiro256pp as Expected),
        (xoshiro256p as Imp, expected::xoshiro256p as Expected),
        (xoshiro256ss as Imp, expected::xoshiro256ss as Expected)
    )]
    (f, g): (Imp, Expected),
    #[values([1, 2, 3, 4], [u64::MAX; 4], expected::srand256(42))] seed: expected::State,
) {
    let mut expected_state = seed;
    let mut s = state(seed);
    for _ in 0..1000 {
        let expected = g(&mut expected_state);
        let (actual, next) = f(s).unwrap();
        assert_eq!(expected, actual);
        assert_eq!(expected_state.as_slice(), next.data());
        s = next;
    }
}

/// A state has exactly four elements.
#[rstest]
#[case::short(3)]
#[case::long(5)]
fn test_invalid_state(#[case] n: usize) {
    assert!(xoshiro256pp(ImpArray::vec(vec![1; n])).is_err());
}

#[rstest]
#[case::zero(0)]
#[case::small(42)]
#[case::max(u64::MAX)]
fn test_srand(#[case] seed: u64) {
    assert_eq!(expected::splitmix64(seed), splitmix64(seed).unwrap());

    let actual = srand256(seed).unwrap();
    assert_eq!(vec![4], actual.shape());
    assert_eq!(expected::srand256(seed).as_slice(), actual.data());
}

#[rstest]
#[case::none(0)]
#[case::one(1)]
#[case::two(2)]
#[case::mixed(0b1011_0101)]
#[case::highest_bit(1 << 31)]
#[case::all_bits(u32::MAX as usize)]
fn test_advance(#[case] k: usize) {
    let s = expected::srand256(42);
    let actual = advance(state(s), k).unwrap();

    assert_eq!(vec![4], actual.shape());
    assert_eq!(expected::advance(s, k).as_slice(), actual.data());
}

/// Advancing by 2^j twice is advancing by 2^(j+1). This relates every row of the jump table to
/// the next, independent of `expected`.
#[test]
fn test_advance_doubling() {
    let s = expected::srand256(42);
    for j in 0..31 {
        let once = advance(state(s), 1 << j).unwrap();
        let twice = advance(once, 1 << j).unwrap();
        let actual = advance(state(s), 1 << (j + 1)).unwrap();
        assert_eq!(twice.data(), actual.data(), "row {j}");
    }
}

#[rstest]
#[case::scalar(vec![])]
#[case::empty(vec![0])]
#[case::vector(vec![5])]
#[case::matrix(vec![2, 3])]
#[case::rank_3(vec![2, 3, 2])]
fn test_seed_arr(#[case] shp: Vec<usize>) {
    let s = expected::srand256(42);
    let n = shp.iter().product();
    let expected = (0..n)
        .flat_map(|k| expected::advance(s, k))
        .collect::<Vec<_>>();
    let actual = seed_arr(ImpArray::vec(shp.clone()), state(s)).unwrap();

    assert_eq!([shp.as_slice(), &[4]].concat(), actual.shape());
    assert_eq!(expected.as_slice(), actual.data());
}

#[rstest]
#[case::unit(0.0, 1.0)]
#[case::shifted(-3.0, 5.5)]
fn test_to_uniform(#[case] a: f64, #[case] b: f64) {
    let mut s = expected::srand256(42);
    let random = (0..1000).map(|_| expected::xoshiro256p(&mut s));
    for x in random.chain([0, u64::MAX]) {
        let actual = to_uniform(x, a, b).unwrap();
        assert_eq!(expected::to_uniform(x, a, b), actual);
        assert!(a <= actual && actual < b);
    }
}

#[test]
fn test_uniform_points_and_postcard_roundtrip() {
    for n in [0, 1, 100] {
        let mut s = expected::srand256(42);
        let expected = (0..2 * n)
            .map(|_| expected::to_uniform(expected::xoshiro256p(&mut s), 0.0, 1.0))
            .collect::<Vec<_>>();
        let points = uniform_points(n, state(expected::srand256(42))).unwrap();
        let bytes = postcard::to_stdvec(&points).unwrap();
        let decoded: ImpArray<f64> = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(decoded.shape(), &[n, 2]);
        assert_eq!(decoded.data(), expected);
    }
}

#[rstest]
#[case::standard(0.0, 1.0)]
#[case::shifted(-3.0, 2.5)]
fn test_to_normal(#[case] mean: f64, #[case] stddev: f64) {
    const N: usize = 10_000;

    let mut s = expected::srand256(42);
    let mut samples = Vec::with_capacity(2 * N);
    for _ in 0..N {
        let x1 = expected::xoshiro256p(&mut s);
        let x2 = expected::xoshiro256p(&mut s);
        let expected = expected::to_normal(x1, x2, mean, stddev);
        let actual = to_normal(x1, x2, mean, stddev).unwrap();
        assert!((expected.0 - actual.0).abs() < 1e-12);
        assert!((expected.1 - actual.1).abs() < 1e-12);
        samples.extend([actual.0, actual.1]);
    }

    // The sample moments, independent of `expected`
    let n = samples.len() as f64;
    let m = samples.iter().sum::<f64>() / n;
    let var = samples.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n;
    assert!((m - mean).abs() < 0.05 * stddev);
    assert!((var.sqrt() - stddev).abs() < 0.05 * stddev);
}
