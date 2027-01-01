//! # Runtime support
//!
//! The functions that the IR emitted by `codegen::llvm` declares and calls: `imp_rt_fail` reports a
//! runtime error and aborts, `imp_rt_debug_print` writes one `debug_print` entry (formatted by
//! `rt::print`). Both write to stderr. `imp_lang` uses `FailKind` and `BaseCode` to emit the
//! matching codes, so the numbering is shared by construction. `imp_rt_free_vec` frees a data
//! buffer that came from a Rust `Vec`, on behalf of an array descriptor. `imp_rt_count` counts one
//! `Counter` event for `imp::stats`, and exists only under `debug_assertions`, as that module does.
//!
//! ## Edge cases
//!
//! - `imp_rt_fail` prefixes the message with `<loc>: ` only when `loc` is non-empty. `name`
//!   is used only by `NoMatchingUdf` (the family's name); other kinds pass it empty.
//! - A number read from `a` or `b` that is missing (a slice shorter than the kind expects, a
//!   codegen bug) prints as `?`, so the line is still written.
//! - An unknown `kind` (a compiler bug) still prints a line and aborts. So does an unknown
//!   `Counter` code.
//! - A pointer whose length is 0 may be null; it is never read.
//! - A `debug_print` value with an unknown `base` (a compiler bug) prints as type and value `?`.
//! - So does a value whose `len` is not the product of its extents (also a compiler bug); an
//!   overflowing product counts as a mismatch. No element is read then.

pub(crate) mod print;

use std::{
    alloc::{Layout, dealloc},
    ffi::c_void,
    io::Write,
    slice,
};

use crate::ImpArrayRaw;
use print::{Elems, Value};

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
        Self::NoMatchingUdf,
        Self::BoundLength,
        Self::BoundRank,
        Self::PartitionLength,
        Self::FoldSplit,
        Self::AllocFailed,
        Self::ShapeOverflow,
        Self::OutOfBounds,
        Self::CellShape,
        Self::ReshapeCount,
        Self::AllocOverflow,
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
    U8 = 2,
    U16 = 3,
    U32 = 4,
    U64 = 5,
    I8 = 6,
    I16 = 7,
    I32 = 8,
    I64 = 9,
    F32 = 10,
    F64 = 11,
}

impl BaseCode {
    const ALL: [BaseCode; 12] = [
        Self::Bool,
        Self::Usize,
        Self::U8,
        Self::U16,
        Self::U32,
        Self::U64,
        Self::I8,
        Self::I16,
        Self::I32,
        Self::I64,
        Self::F32,
        Self::F64,
    ];

    /// The base type with code `code`, if any.
    pub fn from_u32(code: u32) -> Option<BaseCode> {
        Self::ALL.into_iter().find(|b| *b as u32 == code)
    }
}

/// An event that `imp::stats` counts, passed to `imp_rt_count` as `counter as u32`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter {
    /// A descriptor was allocated.
    ArrayAllocated = 0,
    /// A descriptor's count reached 0.
    ArrayFreed = 1,
    /// IMP allocated a buffer other than a descriptor.
    BufferAllocated = 2,
    /// Such a buffer was freed, by IMP or by the host.
    BufferFreed = 3,
    /// `@setVxAxS` overwrote its array.
    UpdateInPlace = 4,
    /// `@setVxAxS` copied its array first.
    UpdateCopied = 5,
}

impl Counter {
    #[cfg(debug_assertions)]
    const ALL: [Counter; 6] = [
        Self::ArrayAllocated,
        Self::ArrayFreed,
        Self::BufferAllocated,
        Self::BufferFreed,
        Self::UpdateInPlace,
        Self::UpdateCopied,
    ];

    /// The counter with code `code`, if any.
    #[cfg(debug_assertions)]
    pub fn from_u32(code: u32) -> Option<Counter> {
        Self::ALL.into_iter().find(|c| *c as u32 == code)
    }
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
            nth(a, 0),
            nth(b, 0)
        ),
        FailKind::BoundRank => format!("bound of rank {}, expected rank 1", nth(a, 0)),
        FailKind::PartitionLength => format!(
            "partition bounds of different lengths: {} and {}",
            nth(a, 0),
            nth(b, 0)
        ),
        FailKind::FoldSplit => format!(
            "fold: array of shape {} has no cells of the neutral element's shape {}",
            shape(a),
            shape(b)
        ),
        FailKind::AllocFailed => format!("allocation of {} bytes failed", nth(a, 0)),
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
            nth(a, 0),
            nth(a, 1)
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

/// The number at index `i` of `s`, or `?` when `s` is shorter.
fn nth(s: &[usize], i: usize) -> String {
    s.get(i).map_or_else(|| "?".to_string(), |x| x.to_string())
}

/// A shape or index as an IMP literal: `[2, 3]`.
fn shape(s: &[usize]) -> String {
    format!("{s:?}")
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

/// Writes one `debug_print` entry, `<header> <type> = <value>`, to stderr with a single write.
///
/// # Safety
/// `header` points at `header_len` bytes; `vals` at `n` values (one per tuple element when
/// `tuple`). Each value's `shp` points at `dim` extents and its `data` at `len` elements of its
/// base type, where `len` is the product of the extents (1 for a scalar).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn imp_rt_debug_print(
    header: *const u8,
    header_len: usize,
    tuple: bool,
    n: usize,
    vals: *const ImpRtVal,
) {
    let header = String::from_utf8_lossy(unsafe { slice_or_empty(header, header_len) });
    let vals = unsafe { slice_or_empty(vals, n) };
    let line = match vals
        .iter()
        .map(|v| unsafe { value(v) })
        .collect::<Option<Vec<_>>>()
    {
        Some(vals) => print::entry(&header, tuple, &vals),
        None => format!("{header} ? = ?\n"),
    };
    let _ = std::io::stderr().lock().write_all(line.as_bytes());
}

/// Frees the buffer of a `Vec` whose allocation is `bytes` bytes, aligned to `align`.
///
/// # Safety
/// `data` is the buffer of a `Vec` of that layout, `bytes` is not 0, and the buffer is not used
/// afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn imp_rt_free_vec(data: *mut c_void, bytes: usize, align: usize) {
    unsafe { dealloc(data.cast(), Layout::from_size_align_unchecked(bytes, align)) };
}

/// Counts one event, a `Counter` code, in this thread's `imp::stats`.
#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
pub extern "C" fn imp_rt_count(counter: u32) {
    match Counter::from_u32(counter) {
        Some(counter) => crate::stats::count(counter),
        // Unwinding out of an `extern "C"` function aborts.
        None => panic!("runtime counter of unknown code {counter}"),
    }
}

/// The safe view of `v`, or `None` when its base code is unknown or its `len` is not the
/// product of its extents.
///
/// # Safety
/// As for `imp_rt_debug_print`.
unsafe fn value(v: &ImpRtVal) -> Option<Value<'_>> {
    let raw = &v.raw;
    let shp = unsafe { slice_or_empty(raw.shp_ptr as *const usize, raw.dim) };
    let count = shp.iter().try_fold(1usize, |n, &x| n.checked_mul(x));
    if count != Some(raw.len) {
        return None;
    }

    let data = raw.data_ptr as *const ();
    let elems = unsafe {
        match BaseCode::from_u32(v.base)? {
            BaseCode::Bool => Elems::Bool(slice_or_empty(data.cast(), raw.len)),
            BaseCode::Usize => Elems::Usize(slice_or_empty(data.cast(), raw.len)),
            BaseCode::U8 => Elems::U8(slice_or_empty(data.cast(), raw.len)),
            BaseCode::U16 => Elems::U16(slice_or_empty(data.cast(), raw.len)),
            BaseCode::U32 => Elems::U32(slice_or_empty(data.cast(), raw.len)),
            BaseCode::U64 => Elems::U64(slice_or_empty(data.cast(), raw.len)),
            BaseCode::I8 => Elems::I8(slice_or_empty(data.cast(), raw.len)),
            BaseCode::I16 => Elems::I16(slice_or_empty(data.cast(), raw.len)),
            BaseCode::I32 => Elems::I32(slice_or_empty(data.cast(), raw.len)),
            BaseCode::I64 => Elems::I64(slice_or_empty(data.cast(), raw.len)),
            BaseCode::F32 => Elems::F32(slice_or_empty(data.cast(), raw.len)),
            BaseCode::F64 => Elems::F64(slice_or_empty(data.cast(), raw.len)),
        }
    };
    Some(Value { shp, elems })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ImpArray;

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
    fn unknown_kind() {
        assert_eq!(
            fail_message(99, "a.imp:1", "", &[], &[]),
            "a.imp:1: runtime error of unknown kind 99"
        );
    }

    /// The view of `a`, which must outlive it.
    fn view<T: Copy>(a: &ImpArray<T>) -> ImpArrayRaw {
        ImpArrayRaw {
            len: a.len(),
            dim: a.dim(),
            shp_ptr: a.shape().as_ptr().cast_mut(),
            data_ptr: a.data().as_ptr().cast_mut().cast(),
        }
    }

    #[test]
    fn debug_print_reads_raw_values() {
        let m = ImpArray::new(vec![2, 2], vec![1i32, 2, 3, 4]);
        let b = ImpArray::scalar(true);
        let vals = [
            ImpRtVal {
                base: BaseCode::I32 as u32,
                raw: view(&m),
            },
            ImpRtVal {
                base: BaseCode::Bool as u32,
                raw: view(&b),
            },
        ];
        let vals: Vec<_> = vals.iter().map(|v| unsafe { value(v) }.unwrap()).collect();
        assert_eq!(
            print::entry("a.imp:1", true, &vals),
            "a.imp:1 (i32[2,2], bool) = ([[1, 2],\n  [3, 4]], true)\n"
        );
    }

    #[test]
    fn debug_print_unknown_base() {
        let a = ImpArray::scalar(1i32);
        let v = ImpRtVal {
            base: 99,
            raw: view(&a),
        };
        assert!(unsafe { value(&v) }.is_none());
    }

    #[test]
    fn debug_print_len_mismatch() {
        let a = ImpArray::new(vec![2, 2], vec![1i32, 2, 3, 4]);
        let mut raw = view(&a);
        raw.len = 3;
        let v = ImpRtVal {
            base: BaseCode::I32 as u32,
            raw,
        };
        assert!(unsafe { value(&v) }.is_none());
    }

    #[test]
    fn codes_round_trip() {
        for k in FailKind::ALL {
            assert_eq!(FailKind::from_u32(k as u32), Some(k));
        }
        assert_eq!(FailKind::from_u32(FailKind::ALL.len() as u32), None);
        for b in BaseCode::ALL {
            assert_eq!(BaseCode::from_u32(b as u32), Some(b));
        }
        assert_eq!(BaseCode::from_u32(BaseCode::ALL.len() as u32), None);
    }
}
