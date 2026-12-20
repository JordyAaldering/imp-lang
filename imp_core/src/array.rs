use std::{
    ffi::c_void,
    fmt::{self, Debug, Write as _},
    mem, ptr, slice,
};

use crate::rt::print;

#[derive(Clone)]
pub struct ImpArray<T>
where
    T: Copy,
{
    shp: Vec<usize>,
    data: Vec<T>,
}

#[repr(C)]
#[derive(Clone, Debug)]
pub struct ImpArrayRaw {
    pub(crate) len: usize,
    pub(crate) dim: usize,
    pub(crate) shp_ptr: *mut usize,
    pub(crate) data_ptr: *mut c_void,
}

unsafe extern "C" {
    fn free(ptr: *mut c_void);
}

impl<T> ImpArray<T>
where
    T: Copy,
{
    /// Create a new array with the given shape and data.
    ///
    /// The length of the data must match the product of the shape dimensions.
    pub fn new(shp: Vec<usize>, data: Vec<T>) -> Self {
        debug_assert_eq!(
            shp.iter().product::<usize>(),
            data.len(),
            "Shape and data length mismatch"
        );
        Self { shp, data }
    }

    /// Create a new vector (1-dimensional array) with the given length and data.
    ///
    /// The length of the data must match the specified length.
    pub fn vec(data: Vec<T>) -> Self {
        Self {
            shp: vec![data.len()],
            data,
        }
    }

    /// Create a scalar (0-dimensional array) from the given value.
    pub fn scalar(value: T) -> Self {
        Self {
            shp: vec![],
            data: vec![value],
        }
    }

    /// Extract the scalar value from a zero-dimensional array.
    ///
    /// Panics if the array has more than zero dimensions.
    pub fn unwrap_scalar(&self) -> T {
        debug_assert!(self.is_scalar(), "Expected a 0-dimensional (scalar) array");
        self.data[0]
    }

    pub fn is_scalar(&self) -> bool {
        self.shp.is_empty()
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn dim(&self) -> usize {
        self.shp.len()
    }

    pub fn shape(&self) -> &[usize] {
        &self.shp
    }

    pub fn extent(&self, axis: usize) -> usize {
        debug_assert!(axis < self.shp.len(), "Axis out of bounds");
        self.shp[axis]
    }

    pub fn data(&self) -> &[T] {
        &self.data
    }

    /// Hands the shape and data buffers over to IMP. An empty one (a scalar's shape, an empty
    /// array's data) is passed as null, never as a dangling pointer that `from_raw` could
    /// `free`.
    pub fn into_raw(self) -> ImpArrayRaw {
        let len = self.data.len();
        let dim = self.shp.len();
        let shp_ptr = leak_or_null(self.shp);
        let data_ptr = leak_or_null(self.data) as *mut c_void;
        ImpArrayRaw {
            len,
            dim,
            shp_ptr,
            data_ptr,
        }
    }

    /// Takes the buffers of `raw` back and `free`s every one that is not null, also one of
    /// length 0 (`imp.alloc` gives `[]` a 1-byte buffer). A null buffer is neither read nor
    /// freed.
    pub unsafe fn from_raw(raw: ImpArrayRaw) -> Self {
        let shp = if raw.shp_ptr.is_null() {
            Vec::new()
        } else {
            let shp = unsafe { slice::from_raw_parts(raw.shp_ptr, raw.dim) }.to_vec();
            unsafe { free(raw.shp_ptr as *mut c_void) };
            shp
        };

        let data = if raw.data_ptr.is_null() {
            Vec::new()
        } else {
            let data = unsafe { slice::from_raw_parts(raw.data_ptr as *const T, raw.len) }.to_vec();
            unsafe { free(raw.data_ptr) };
            data
        };

        Self { shp, data }
    }
}

/// The buffer of `v`, which the caller now owns, or null when `v` is empty.
fn leak_or_null<U>(v: Vec<U>) -> *mut U {
    if v.is_empty() {
        ptr::null_mut()
    } else {
        mem::ManuallyDrop::new(v).as_mut_ptr()
    }
}

impl<T> Debug for ImpArray<T>
where
    T: Copy + Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        print::write_array(
            &self.shp,
            0,
            &|i, out| match f.precision() {
                Some(p) => write!(out, "{:.*?}", p, self.data[i]).unwrap(),
                None => write!(out, "{:?}", self.data[i]).unwrap(),
            },
            &mut out,
        );
        f.write_str(&out)
    }
}

impl<T> FromIterator<T> for ImpArray<T>
where
    T: Copy,
{
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let data: Vec<T> = iter.into_iter().collect();
        Self {
            shp: vec![data.len()],
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_buffers_round_trip_as_null() {
        let raw = ImpArray::<i32>::new(vec![2, 0], vec![]).into_raw();
        assert!(raw.data_ptr.is_null());
        let a = unsafe { ImpArray::<i32>::from_raw(raw) };
        assert_eq!((a.shape(), a.data()), (&[2, 0][..], &[][..]));

        let raw = ImpArray::scalar(7i32).into_raw();
        assert!(raw.shp_ptr.is_null());
        let a = unsafe { ImpArray::<i32>::from_raw(raw) };
        assert_eq!((a.shape(), a.data()), (&[][..], &[7][..]));
    }

    #[test]
    fn debug_uses_debug_print_layout() {
        assert_eq!(format!("{:?}", ImpArray::scalar(7i32)), "7");
        assert_eq!(
            format!("{:?}", ImpArray::vec(vec![0.5f64, 2.0])),
            "[0.5, 2.0]"
        );
        assert_eq!(
            format!("{:?}", ImpArray::new(vec![2, 2], vec![1, 2, 3, 4])),
            "[[1, 2],\n [3, 4]]"
        );
        assert_eq!(
            format!("{:?}", ImpArray::<i32>::new(vec![2, 0], vec![])),
            "[[], []]"
        );
        assert_eq!(
            format!(
                "{:.2?}",
                ImpArray::new(vec![2, 2], vec![1.0f64, 0.125, 2.5, 3.0])
            ),
            "[[1.00, 0.12],\n [2.50, 3.00]]"
        );
    }
}
