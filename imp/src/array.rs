use std::{
    ffi::c_void,
    fmt::{self, Debug, Write as _},
    marker::PhantomData,
    ptr::NonNull,
    slice,
};

use crate::{desc::Desc, rt::print};

/// An array shared with IMP: a handle that holds one reference to a descriptor. It is neither
/// `Send` nor `Sync`, as counts are not atomic.
#[repr(transparent)]
pub struct ImpArray<T>
where
    T: Copy,
{
    desc: NonNull<Desc>,
    elem: PhantomData<T>,
}

/// The fields of an array as generated code holds them, the view inside `ImpRtVal`.
#[repr(C)]
#[derive(Clone, Debug)]
pub struct ImpArrayRaw {
    pub(crate) len: usize,
    pub(crate) dim: usize,
    pub(crate) shp_ptr: *mut usize,
    pub(crate) data_ptr: *mut c_void,
}

impl<T> ImpArray<T>
where
    T: Copy,
{
    /// Create a new array with the given shape and data.
    ///
    /// The length of the data must match the product of the shape dimensions.
    pub fn new(shp: Vec<usize>, data: Vec<T>) -> Self {
        Self {
            desc: Desc::new(&shp, data),
            elem: PhantomData,
        }
    }

    /// Create a vector (1-dimensional array) of `data`.
    pub fn vec(data: Vec<T>) -> Self {
        Self::new(vec![data.len()], data)
    }

    /// Create a scalar (0-dimensional array) from the given value.
    pub fn scalar(value: T) -> Self {
        Self::new(vec![], vec![value])
    }

    /// Extract the scalar value from a zero-dimensional array.
    ///
    /// Panics if the array has more than zero dimensions.
    pub fn unwrap_scalar(&self) -> T {
        debug_assert!(self.is_scalar(), "Expected a 0-dimensional (scalar) array");
        self.data()[0]
    }

    pub fn is_scalar(&self) -> bool {
        self.dim() == 0
    }

    pub fn len(&self) -> usize {
        self.header().len
    }

    pub fn dim(&self) -> usize {
        self.header().dim
    }

    pub fn shape(&self) -> &[usize] {
        // The extents follow the header in the descriptor's block.
        unsafe {
            let extents = (&raw const (*self.desc.as_ptr()).shp).cast::<usize>();
            slice::from_raw_parts(extents, self.dim())
        }
    }

    pub fn extent(&self, axis: usize) -> usize {
        debug_assert!(axis < self.dim(), "Axis out of bounds");
        self.shape()[axis]
    }

    pub fn data(&self) -> &[T] {
        // The data pointer of an empty array may be null.
        match self.len() {
            0 => &[],
            len => unsafe { slice::from_raw_parts(self.header().data.cast(), len) },
        }
    }

    fn header(&self) -> &Desc {
        unsafe { self.desc.as_ref() }
    }
}

/// Shares the array: takes one more reference to its descriptor, without copying.
impl<T> Clone for ImpArray<T>
where
    T: Copy,
{
    fn clone(&self) -> Self {
        unsafe { Desc::retain(self.desc) };
        Self {
            desc: self.desc,
            elem: PhantomData,
        }
    }
}

impl<T> Drop for ImpArray<T>
where
    T: Copy,
{
    fn drop(&mut self) {
        unsafe { Desc::release(self.desc) };
    }
}

impl<T> Debug for ImpArray<T>
where
    T: Copy + Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        print::write_array(
            self.shape(),
            0,
            &|i, out| match f.precision() {
                Some(p) => write!(out, "{:.*?}", p, self.data()[i]).unwrap(),
                None => write!(out, "{:?}", self.data()[i]).unwrap(),
            },
            &mut out,
        );
        f.write_str(&out)
    }
}

impl<T> From<Vec<T>> for ImpArray<T>
where
    T: Copy,
{
    fn from(value: Vec<T>) -> Self {
        Self::vec(value)
    }
}

impl<T> FromIterator<T> for ImpArray<T>
where
    T: Copy,
{
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::vec(iter.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_scalar_arrays() {
        let a = ImpArray::<i32>::new(vec![2, 0], vec![]);
        assert_eq!((a.shape(), a.data()), (&[2, 0][..], &[][..]));
        let a = ImpArray::scalar(7i32);
        assert_eq!((a.shape(), a.data()), (&[][..], &[7][..]));
    }

    #[test]
    fn clone_shares_the_data() {
        let a = ImpArray::vec(vec![1, 2]);
        let b = a.clone();
        assert_eq!(a.data().as_ptr(), b.data().as_ptr());
        drop(a);
        assert_eq!((b.shape(), b.data()), (&[2][..], &[1, 2][..]));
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
