//! # `debug_print` formatting
//!
//! Formats one `debug_print` entry, `<header> <type> = <value>`, from safe slices.
//! `imp_rt_debug_print` turns its raw arguments into `Value`s and calls `entry`. `write_array`
//! lays out just the value of any element type; `ImpArray`'s `Debug` uses it.
//!
//! ## Layout
//!
//! A value is nested like an array literal and laid out with numpy's rule: a scalar and a
//! vector on one line; for rank >= 2 each innermost row on its own line, indented by its
//! bracket depth so that it sits under the opening brackets, with one blank line between
//! blocks per axis beyond the last two. Columns count from where the value starts, not from
//! the header, so the header's length never changes the indent.
//!
//! ## Edge cases
//!
//! - A value of more than 1000 elements is truncated: each axis longer than 6 shows its first
//!   and last 3 entries around `...`. Only the shown elements are read.
//! - An array with no elements prints `[]` at its first zero axis, with every enclosing level
//!   on one line: `i32[2,0]` prints `[[], []]`. Each of its axes longer than 6 is truncated
//!   whatever the element count, so `i32[18446744073709551615,0]` prints
//!   `[[], [], [], ..., [], [], []]`. Its strides wrap; they are never used to read.
//! - Elements print with `{:?}`: floats as `1.0`, `0.1`, `NaN`, `inf`, `-inf`.
//! - A tuple prints `(<value>, <value>)` with type `(T1, T2)`. Columns are counted from where
//!   the whole value starts; a multi-line element is indented to the column where that element
//!   starts, so its rows still sit under its brackets.

use std::fmt::{Debug, Write as _};

/// The elements of one value, in row-major order, typed by its base type.
pub enum Elems<'a> {
    Bool(&'a [bool]),
    Usize(&'a [usize]),
    U32(&'a [u32]),
    U64(&'a [u64]),
    I32(&'a [i32]),
    I64(&'a [i64]),
    F32(&'a [f32]),
    F64(&'a [f64]),
}

impl Elems<'_> {
    /// The IMP name of the base type.
    fn base(&self) -> &'static str {
        match self {
            Self::Bool(_) => "bool",
            Self::Usize(_) => "usize",
            Self::U32(_) => "u32",
            Self::U64(_) => "u64",
            Self::I32(_) => "i32",
            Self::I64(_) => "i64",
            Self::F32(_) => "f32",
            Self::F64(_) => "f64",
        }
    }

    /// Writes element `i` with `{:?}`.
    fn write(&self, i: usize, out: &mut String) {
        fn w<T: Debug>(s: &[T], i: usize, out: &mut String) {
            write!(out, "{:?}", s[i]).unwrap();
        }

        match self {
            Self::Bool(s) => w(s, i, out),
            Self::Usize(s) => w(s, i, out),
            Self::U32(s) => w(s, i, out),
            Self::U64(s) => w(s, i, out),
            Self::I32(s) => w(s, i, out),
            Self::I64(s) => w(s, i, out),
            Self::F32(s) => w(s, i, out),
            Self::F64(s) => w(s, i, out),
        }
    }
}

/// One printed value: its shape (empty for a scalar) and its elements.
pub struct Value<'a> {
    pub shp: &'a [usize],
    pub elems: Elems<'a>,
}

/// Arrays with more elements than this are truncated.
const THRESHOLD: usize = 1000;
/// The entries shown at each end of a truncated axis.
const EDGE: usize = 3;

/// One whole entry, `<header> <type> = <value>` with a trailing newline. `vals` holds one
/// value, or one per element when `tuple`.
pub fn entry(header: &str, tuple: bool, vals: &[Value]) -> String {
    let mut ty = String::new();
    let mut val = String::new();
    if tuple {
        ty.push('(');
        val.push('(');
    }

    for (k, v) in vals.iter().enumerate() {
        if k > 0 {
            ty.push_str(", ");
            val.push_str(", ");
        }

        write_type(v, &mut ty);
        let col = val.len() - val.rfind('\n').map_or(0, |i| i + 1);
        write_value(v, col, &mut val);
    }

    if tuple {
        ty.push(')');
        val.push(')');
    }

    format!("{header} {ty} = {val}\n")
}

/// The dynamic type: `i32` for a scalar, `i32[2,3]` for an array.
fn write_type(v: &Value, out: &mut String) {
    out.push_str(v.elems.base());
    if !v.shp.is_empty() {
        out.push('[');
        for (k, x) in v.shp.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }

            write!(out, "{x}").unwrap();
        }

        out.push(']');
    }
}

/// The value starting at column `col` (relative to where the whole value starts).
fn write_value(v: &Value, col: usize, out: &mut String) {
    write_array(v.shp, col, &|i, out| v.elems.write(i, out), out);
}

/// An array of shape `shp` (empty for a scalar) starting at column `col`, laid out as
/// `debug_print` does. `elem` writes the element at a row-major index. Also used by
/// `ImpArray`'s `Debug`.
pub(crate) fn write_array(
    shp: &[usize],
    col: usize,
    elem: &dyn Fn(usize, &mut String),
    out: &mut String,
) {
    let mut strides = vec![1usize; shp.len()];
    for a in (0..shp.len().saturating_sub(1)).rev() {
        strides[a] = strides[a + 1].wrapping_mul(shp[a + 1]);
    }

    // Saturates, and is 0 as soon as any extent is 0.
    let count = shp.iter().fold(1usize, |n, &x| n.saturating_mul(x));
    let printer = Printer {
        shp,
        elem,
        strides,
        truncate: count > THRESHOLD,
    };
    printer.level(0, 0, col, out);
}

struct Printer<'a> {
    shp: &'a [usize],
    /// Writes the element at a row-major index.
    elem: &'a dyn Fn(usize, &mut String),
    /// Row-major strides, in elements.
    strides: Vec<usize>,
    truncate: bool,
}

impl Printer<'_> {
    /// Writes the sub-array at `axis` whose first element is `start`. `indent` is the column
    /// of its opening bracket.
    fn level(&self, axis: usize, start: usize, indent: usize, out: &mut String) {
        let shp = self.shp;
        if axis == shp.len() {
            (self.elem)(start, out);
            return;
        }

        let n = shp[axis];
        let stride = self.strides[axis];
        out.push('[');
        if shp[axis..].contains(&0) {
            // No elements: every level on one line, `[]` at the first zero axis, and every
            // axis longer than 6 truncated. No element is read, so `start` may wrap.
            for (k, i) in shown(true, n).into_iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }

                match i {
                    Some(i) => self.level(
                        axis + 1,
                        start.wrapping_add(i.wrapping_mul(stride)),
                        indent + 1,
                        out,
                    ),
                    None => out.push_str("..."),
                }
            }
        } else {
            let left = shp.len() - axis;
            let sep = if left == 1 {
                ", ".to_string()
            } else {
                format!(",{}{}", "\n".repeat(left - 1), " ".repeat(indent + 1))
            };

            for (k, i) in shown(self.truncate, n).into_iter().enumerate() {
                if k > 0 {
                    out.push_str(&sep);
                }

                match i {
                    Some(i) => self.level(axis + 1, start + i * stride, indent + 1, out),
                    None => out.push_str("..."),
                }
            }
        }

        out.push(']');
    }
}

/// The entries of an axis of length `n` to show; `None` stands for `...`.
fn shown(truncate: bool, n: usize) -> Vec<Option<usize>> {
    if truncate && n > 2 * EDGE {
        (0..EDGE)
            .map(Some)
            .chain([None])
            .chain((n - EDGE..n).map(Some))
            .collect()
    } else {
        (0..n).map(Some).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(shp: &[usize], elems: Elems) -> String {
        entry("a.imp:3", false, &[Value { shp, elems }])
    }

    #[test]
    fn scalar() {
        assert_eq!(one(&[], Elems::I32(&[7])), "a.imp:3 i32 = 7\n");
    }

    #[test]
    fn vector() {
        assert_eq!(
            one(&[3], Elems::I32(&[1, 2, 3])),
            "a.imp:3 i32[3] = [1, 2, 3]\n"
        );
    }

    #[test]
    fn rank_2() {
        assert_eq!(
            one(&[2, 2], Elems::I32(&[1, 2, 3, 4])),
            "a.imp:3 i32[2,2] = [[1, 2],\n [3, 4]]\n"
        );
    }

    #[test]
    fn rank_3() {
        assert_eq!(
            one(&[2, 2, 2], Elems::I32(&[1, 2, 3, 4, 5, 6, 7, 8])),
            "a.imp:3 i32[2,2,2] = [[[1, 2],\n  [3, 4]],\n\n [[5, 6],\n  [7, 8]]]\n"
        );
    }

    #[test]
    fn rank_4_has_two_blank_lines_between_outer_blocks() {
        let data: Vec<i32> = (0..4).collect();
        assert_eq!(
            one(&[2, 1, 1, 2], Elems::I32(&data)),
            "a.imp:3 i32[2,1,1,2] = [[[[0, 1]]],\n\n\n [[[2, 3]]]]\n"
        );
    }

    #[test]
    fn empty() {
        assert_eq!(
            one(&[2, 0], Elems::I32(&[])),
            "a.imp:3 i32[2,0] = [[], []]\n"
        );
        assert_eq!(one(&[0], Elems::I32(&[])), "a.imp:3 i32[0] = []\n");
        assert_eq!(one(&[0, 3], Elems::I32(&[])), "a.imp:3 i32[0,3] = []\n");
        assert_eq!(
            one(&[2, 1, 0], Elems::I32(&[])),
            "a.imp:3 i32[2,1,0] = [[[]], [[]]]\n"
        );
    }

    #[test]
    fn empty_with_huge_extents() {
        assert_eq!(
            one(&[usize::MAX, 0], Elems::I32(&[])),
            "a.imp:3 i32[18446744073709551615,0] = [[], [], [], ..., [], [], []]\n"
        );
        assert_eq!(
            one(&[0, 1 << 33, 1 << 33], Elems::I32(&[])),
            "a.imp:3 i32[0,8589934592,8589934592] = []\n"
        );
        // An empty axis of 7 is truncated although the value has no elements.
        assert_eq!(
            one(&[7, 1, 0], Elems::I32(&[])),
            "a.imp:3 i32[7,1,0] = [[[]], [[]], [[]], ..., [[]], [[]], [[]]]\n"
        );
    }

    #[test]
    fn truncated_rank_3() {
        let data: Vec<i32> = (0..1008).collect();
        let want = "a.imp:3 i32[7,2,72] = [[[0, 1, 2, ..., 69, 70, 71],
  [72, 73, 74, ..., 141, 142, 143]],

 [[144, 145, 146, ..., 213, 214, 215],
  [216, 217, 218, ..., 285, 286, 287]],

 [[288, 289, 290, ..., 357, 358, 359],
  [360, 361, 362, ..., 429, 430, 431]],

 ...,

 [[576, 577, 578, ..., 645, 646, 647],
  [648, 649, 650, ..., 717, 718, 719]],

 [[720, 721, 722, ..., 789, 790, 791],
  [792, 793, 794, ..., 861, 862, 863]],

 [[864, 865, 866, ..., 933, 934, 935],
  [936, 937, 938, ..., 1005, 1006, 1007]]]
";
        assert_eq!(one(&[7, 2, 72], Elems::I32(&data)), want);
    }

    #[test]
    fn truncated_1000_by_1000() {
        let data: Vec<i32> = (0..1_000_000).collect();
        let want = "a.imp:4 i32[1000,1000] = [[0, 1, 2, ..., 997, 998, 999],
 [1000, 1001, 1002, ..., 1997, 1998, 1999],
 [2000, 2001, 2002, ..., 2997, 2998, 2999],
 ...,
 [997000, 997001, 997002, ..., 997997, 997998, 997999],
 [998000, 998001, 998002, ..., 998997, 998998, 998999],
 [999000, 999001, 999002, ..., 999997, 999998, 999999]]
";
        let got = entry(
            "a.imp:4",
            false,
            &[Value {
                shp: &[1000, 1000],
                elems: Elems::I32(&data),
            }],
        );
        assert_eq!(got, want);
    }

    #[test]
    fn truncated_axis_of_7() {
        // 1001 elements, so truncated; both axes are longer than 6.
        let data: Vec<i32> = (0..1001).collect();
        assert_eq!(
            one(&[7, 143], Elems::I32(&data)),
            "a.imp:3 i32[7,143] = [[0, 1, 2, ..., 140, 141, 142],\n \
             [143, 144, 145, ..., 283, 284, 285],\n \
             [286, 287, 288, ..., 426, 427, 428],\n \
             ...,\n \
             [572, 573, 574, ..., 712, 713, 714],\n \
             [715, 716, 717, ..., 855, 856, 857],\n \
             [858, 859, 860, ..., 998, 999, 1000]]\n"
        );
    }

    #[test]
    fn short_axes_are_whole_in_a_truncated_value() {
        // 6 * 6 * 30 = 1080 elements: the axes of 6 are shown whole, the axis of 30 is cut.
        let data: Vec<i32> = (0..1080).collect();
        let got = one(&[6, 6, 30], Elems::I32(&data));
        assert!(got.starts_with("a.imp:3 i32[6,6,30] = [[[0, 1, 2, ..., 27, 28, 29],\n  [30,"));
        assert_eq!(got.matches("...").count(), 36);
        assert_eq!(got.matches("\n\n").count(), 5);
    }

    #[test]
    fn not_truncated_at_1000() {
        let data: Vec<i32> = (0..1000).collect();
        let got = one(&[1000], Elems::I32(&data));
        assert!(!got.contains("..."));
        assert!(got.ends_with("998, 999]\n"));
    }

    #[test]
    fn floats_print_like_debug() {
        assert_eq!(
            one(
                &[5],
                Elems::F64(&[1.0, 0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY])
            ),
            "a.imp:3 f64[5] = [1.0, 0.1, NaN, inf, -inf]\n"
        );
        assert_eq!(one(&[], Elems::F32(&[0.1])), "a.imp:3 f32 = 0.1\n");
    }

    #[test]
    fn bools() {
        assert_eq!(
            one(&[2], Elems::Bool(&[true, false])),
            "a.imp:3 bool[2] = [true, false]\n"
        );
    }

    #[test]
    fn every_base_type_name() {
        let cases = [
            (one(&[], Elems::Usize(&[1])), "a.imp:3 usize = 1\n"),
            (one(&[], Elems::U32(&[1])), "a.imp:3 u32 = 1\n"),
            (one(&[], Elems::U64(&[1])), "a.imp:3 u64 = 1\n"),
            (one(&[], Elems::I64(&[-1])), "a.imp:3 i64 = -1\n"),
        ];
        for (got, want) in cases {
            assert_eq!(got, want);
        }
    }

    #[test]
    fn tuple() {
        let got = entry(
            "a.imp:3",
            true,
            &[
                Value {
                    shp: &[],
                    elems: Elems::I32(&[1]),
                },
                Value {
                    shp: &[2],
                    elems: Elems::F64(&[0.5, 2.0]),
                },
            ],
        );
        assert_eq!(got, "a.imp:3 (i32, f64[2]) = (1, [0.5, 2.0])\n");
    }

    #[test]
    fn tuple_of_matrices_indents_from_each_start() {
        let m = || Value {
            shp: &[2, 2],
            elems: Elems::I32(&[1, 2, 3, 4]),
        };
        let got = entry("a.imp:3", true, &[m(), m()]);
        assert_eq!(
            got,
            "a.imp:3 (i32[2,2], i32[2,2]) = ([[1, 2],\n  [3, 4]], [[1, 2],\n            [3, 4]])\n"
        );
    }
}
