//! # Runtime support (`imp_core::rt`)
//!
//! The functions that the IR emitted by `CGL` declares and calls: `imp_rt_fail` reports a
//! runtime error and aborts, `imp_rt_debug_print` writes one `debug_print` entry. Both write to
//! stderr. `imp_lang` uses `FailKind` and `BaseCode` to emit the matching codes, so the numbering
//! is shared by construction.
//!
//! ## Edge cases
//!
//! - `imp_rt_fail` prefixes the message with `<loc>: ` only when `loc` is non-empty. `name`
//!   is used only by `NoMatchingUdf` (the family's name); other kinds pass it empty.
//! - A number read from `a` or `b` that is missing (a slice shorter than the kind expects, a
//!   codegen bug) prints as `?`, so the line is still written.
//! - An unknown `kind` (a compiler bug) still prints a line and aborts.
//! - A pointer whose length is 0 may be null; it is never read.
//!
//! ## Limitations
//!
//! - `imp_rt_debug_print` prints only the header; the value formatter comes later (S19).

use crate::ImpArrayRaw;
use std::io::Write;
use std::{fmt::Write as _, slice};

/// The kind of a runtime error, passed to `imp_rt_fail` as `kind as u32`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailKind {
    /// No UDF of a family accepts the arguments; `name` is the family's name. No numbers.
    NoMatchingUdf = 0,
    /// A comprehension's `lb` and `ub` differ in length. a: `[lb length]`, b: `[ub length]`.
    BoundLength = 1,
    /// A comprehension bound is not a vector. a: `[rank]`.
    BoundRank = 2,
    /// Two partitions' bounds differ in length. a, b: `[length]` of each.
    PartitionLength = 3,
    /// A fold's array has no cells of the neutral's shape. a: array shape, b: neutral shape.
    FoldSplit = 4,
    /// `malloc`/`calloc` returned null. a: `[bytes]`.
    AllocFailed = 5,
    /// The element count or byte size of a shape overflows `usize`. a: the shape.
    ShapeOverflow = 6,
    /// A selection outside the array (checks only). a: the index, b: the shape.
    OutOfBounds = 7,
    /// A cell disagrees with the expected cell shape (checks only). a: expected, b: cell.
    CellShape = 8,
    /// `@reshapeVxA` changes the element count (checks only). a: new shape, b: old shape.
    ReshapeCount = 9,
    /// The byte size of an allocation overflows `usize`. a: `[count, element size]`.
    AllocOverflow = 10,
}

impl FailKind {
    const ALL: [FailKind; 11] = [
        FailKind::NoMatchingUdf,
        FailKind::BoundLength,
        FailKind::BoundRank,
        FailKind::PartitionLength,
        FailKind::FoldSplit,
        FailKind::AllocFailed,
        FailKind::ShapeOverflow,
        FailKind::OutOfBounds,
        FailKind::CellShape,
        FailKind::ReshapeCount,
        FailKind::AllocOverflow,
    ];

    /// The kind with code `code`, if any.
    pub fn from_u32(code: u32) -> Option<FailKind> {
        Self::ALL.into_iter().find(|k| *k as u32 == code)
    }
}

/// The base type of a value passed to `imp_rt_debug_print`, as `ImpRtVal::base`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseCode {
    Bool = 0,
    Usize = 1,
    U32 = 2,
    U64 = 3,
    I32 = 4,
    I64 = 5,
    F32 = 6,
    F64 = 7,
}

/// One value for `imp_rt_debug_print`: its base type and its data. A scalar is a rank-0
/// array whose `data` points at a stack slot.
#[repr(C)]
pub struct ImpRtVal {
    pub base: u32,
    pub raw: ImpArrayRaw,
}

/// The stderr line of a runtime error, without the newline.
pub fn fail_message(kind: u32, loc: &str, name: &str, a: &[usize], b: &[usize]) -> String {
    let Some(kind) = FailKind::from_u32(kind) else {
        return prefixed(loc, format!("runtime error of unknown kind {kind}"));
    };
    let msg = match kind {
        FailKind::NoMatchingUdf => format!("no UDF of `{name}` accepts these arguments"),
        FailKind::BoundLength => format!(
            "bounds of different lengths: lower {}, upper {}",
            first(a),
            first(b)
        ),
        FailKind::BoundRank => format!("bound of rank {}, expected rank 1", first(a)),
        FailKind::PartitionLength => format!(
            "partition bounds of different lengths: {} and {}",
            first(a),
            first(b)
        ),
        FailKind::FoldSplit => format!(
            "fold: array of shape {} has no cells of the neutral element's shape {}",
            shape(a),
            shape(b)
        ),
        FailKind::AllocFailed => format!("allocation of {} bytes failed", first(a)),
        FailKind::ShapeOverflow => format!("the size of shape {} overflows usize", shape(a)),
        FailKind::OutOfBounds => format!("index {} out of bounds for shape {}", shape(a), shape(b)),
        FailKind::CellShape => format!(
            "cell of shape {} where shape {} was expected",
            shape(b),
            shape(a)
        ),
        FailKind::ReshapeCount => format!(
            "cannot reshape shape {} to shape {}: element counts differ",
            shape(b),
            shape(a)
        ),
        FailKind::AllocOverflow => format!(
            "allocation of {} elements of {} bytes overflows usize",
            first(a),
            a.get(1).map_or_else(|| "?".to_string(), |x| x.to_string())
        ),
    };
    prefixed(loc, msg)
}

/// `<loc>: <msg>`, or `msg` when `loc` is empty.
fn prefixed(loc: &str, msg: String) -> String {
    if loc.is_empty() {
        msg
    } else {
        format!("{loc}: {msg}")
    }
}

/// The first number of `s`, or `?` when `s` is empty.
fn first(s: &[usize]) -> String {
    s.first().map_or_else(|| "?".to_string(), |x| x.to_string())
}

/// A shape or index as an IMP literal: `[2, 3]`.
fn shape(s: &[usize]) -> String {
    let mut out = String::from("[");
    for (i, x) in s.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write!(out, "{x}").unwrap();
    }
    out.push(']');
    out
}

/// The slice at `ptr`, which may be null when `len` is 0.
///
/// # Safety
/// When `len > 0`, `ptr` points at `len` initialised values that outlive `'a`.
unsafe fn slice_or_empty<'a, T>(ptr: *const T, len: usize) -> &'a [T] {
    if len == 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(ptr, len) }
    }
}

/// Reports a runtime error of `kind` (a `FailKind` code) at `loc` on stderr and aborts. `name`
/// is the family's name for `NoMatchingUdf` and empty otherwise.
///
/// # Safety
/// Each pointer points at as many values as its length says (or is anything if that is 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn imp_rt_fail(
    kind: u32,
    loc: *const u8,
    loc_len: usize,
    name: *const u8,
    name_len: usize,
    a: *const usize,
    a_len: usize,
    b: *const usize,
    b_len: usize,
) -> ! {
    let loc = String::from_utf8_lossy(unsafe { slice_or_empty(loc, loc_len) });
    let name = String::from_utf8_lossy(unsafe { slice_or_empty(name, name_len) });
    let a = unsafe { slice_or_empty(a, a_len) };
    let b = unsafe { slice_or_empty(b, b_len) };
    let line = fail_message(kind, &loc, &name, a, b) + "\n";
    let _ = std::io::stderr().lock().write_all(line.as_bytes());
    std::process::abort()
}

/// Writes one `debug_print` entry to stderr: for now only the header.
///
/// # Safety
/// `header` points at `header_len` bytes; `vals` at `n` values (one per tuple element when
/// `tuple`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn imp_rt_debug_print(
    header: *const u8,
    header_len: usize,
    _tuple: bool,
    _n: usize,
    _vals: *const ImpRtVal,
) {
    let header = unsafe { slice_or_empty(header, header_len) };
    let mut err = std::io::stderr().lock();
    let _ = err.write_all(header);
    let _ = err.write_all(b"\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(kind: FailKind, loc: &str, a: &[usize], b: &[usize]) -> String {
        fail_message(kind as u32, loc, "", a, b)
    }

    #[test]
    fn every_kind_has_a_message() {
        let cases = [
            (
                fail_message(FailKind::NoMatchingUdf as u32, "a.imp:3", "foo", &[], &[]),
                "a.imp:3: no UDF of `foo` accepts these arguments",
            ),
            (
                msg(FailKind::BoundLength, "a.imp:3", &[2], &[1]),
                "a.imp:3: bounds of different lengths: lower 2, upper 1",
            ),
            (
                msg(FailKind::BoundRank, "a.imp:3", &[2], &[]),
                "a.imp:3: bound of rank 2, expected rank 1",
            ),
            (
                msg(FailKind::PartitionLength, "a.imp:3", &[2], &[3]),
                "a.imp:3: partition bounds of different lengths: 2 and 3",
            ),
            (
                msg(FailKind::FoldSplit, "a.imp:3", &[4], &[2, 2]),
                "a.imp:3: fold: array of shape [4] has no cells of the neutral element's shape [2, 2]",
            ),
            (
                msg(FailKind::AllocFailed, "a.imp:3", &[1 << 60], &[]),
                "a.imp:3: allocation of 1152921504606846976 bytes failed",
            ),
            (
                msg(FailKind::ShapeOverflow, "a.imp:3", &[usize::MAX, 2], &[]),
                &format!(
                    "a.imp:3: the size of shape [{}, 2] overflows usize",
                    usize::MAX
                ),
            ),
            (
                msg(FailKind::OutOfBounds, "a.imp:3", &[1, 5], &[2, 3]),
                "a.imp:3: index [1, 5] out of bounds for shape [2, 3]",
            ),
            (
                msg(FailKind::CellShape, "a.imp:3", &[2], &[3]),
                "a.imp:3: cell of shape [3] where shape [2] was expected",
            ),
            (
                msg(FailKind::ReshapeCount, "a.imp:3", &[5], &[2, 3]),
                "a.imp:3: cannot reshape shape [2, 3] to shape [5]: element counts differ",
            ),
            (
                msg(FailKind::AllocOverflow, "", &[1 << 62, 4], &[]),
                "allocation of 4611686018427387904 elements of 4 bytes overflows usize",
            ),
        ];
        assert_eq!(cases.len(), FailKind::ALL.len());
        for (got, want) in cases {
            assert_eq!(got, want);
        }
    }

    #[test]
    fn empty_loc_has_no_prefix() {
        assert_eq!(
            msg(FailKind::OutOfBounds, "", &[], &[]),
            "index [] out of bounds for shape []"
        );
    }

    #[test]
    fn short_slices_print_a_placeholder() {
        assert_eq!(
            msg(FailKind::BoundLength, "a.imp:3", &[], &[]),
            "a.imp:3: bounds of different lengths: lower ?, upper ?"
        );
        assert_eq!(
            msg(FailKind::AllocFailed, "", &[], &[]),
            "allocation of ? bytes failed"
        );
        assert_eq!(
            msg(FailKind::AllocOverflow, "", &[3], &[]),
            "allocation of 3 elements of ? bytes overflows usize"
        );
    }

    #[test]
    fn no_matching_udf_without_loc() {
        assert_eq!(
            fail_message(FailKind::NoMatchingUdf as u32, "", "foo", &[], &[]),
            "no UDF of `foo` accepts these arguments"
        );
    }

    #[test]
    fn unknown_kind() {
        assert_eq!(
            fail_message(99, "a.imp:1", "", &[], &[]),
            "a.imp:1: runtime error of unknown kind 99"
        );
    }

    #[test]
    fn codes_round_trip() {
        for k in FailKind::ALL {
            assert_eq!(FailKind::from_u32(k as u32), Some(k));
        }
        assert_eq!(FailKind::from_u32(FailKind::ALL.len() as u32), None);
    }
}
