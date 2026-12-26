//! # Array descriptors
//!
//! A descriptor is the counted header of an array: its reference count, rank, shape and a
//! pointer to a separate data buffer. It is one `malloc`ed block with the shape at its end. The
//! last `release` frees the data buffer and then the descriptor.
//!
//! ## Edge cases
//!
//! - A data buffer is released by the allocator that made it. `vec_bytes == 0` means `malloc`
//!   or `calloc`, so it is `free`d. Otherwise it came from a `Vec`, and `vec_bytes` and
//!   `vec_align` are the layout that it was allocated with, spare capacity included.
//! - An empty `Vec` is dropped at once, and the data pointer is null.
//! - Counts are not atomic, so a descriptor must stay on one thread.
//! - Under `debug_assertions`, `imp::stats` counts every descriptor made and freed here, and every
//!   freed data buffer that came from IMP. A `Vec`'s buffer is not counted.

use std::{
    alloc::{Layout, handle_alloc_error},
    ffi::c_void,
    mem::ManuallyDrop,
    ptr::{self, NonNull},
};

use crate::rt::{Counter, imp_rt_free_vec};

/// Counts one event in `imp::stats`, if that exists.
fn count(counter: Counter) {
    #[cfg(debug_assertions)]
    crate::stats::count(counter);
    #[cfg(not(debug_assertions))]
    let _ = counter;
}

/// The header of a descriptor. The `dim` extents of the shape follow it in the same block, so
/// it is only used through a pointer to the whole block.
#[repr(C)]
pub struct Desc {
    pub count: usize,
    /// The number of elements.
    pub len: usize,
    /// The rank.
    pub dim: usize,
    pub data: *mut c_void,
    /// The size in bytes of the `Vec`'s allocation; 0 means that `data` is freed with `free`.
    pub vec_bytes: usize,
    /// The alignment of the `Vec`'s allocation; unused when `vec_bytes` is 0.
    pub vec_align: usize,
    pub shp: [usize; 0],
}

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

impl Desc {
    /// A new descriptor with count 1, which takes over the buffer of `data` without a copy.
    /// The product of `shp` must be `data.len()`.
    pub fn new<T: Copy>(shp: &[usize], data: Vec<T>) -> NonNull<Desc> {
        const { assert!(size_of::<T>() != 0, "elements must have a size") };
        debug_assert_eq!(
            shp.iter().product::<usize>(),
            data.len(),
            "Shape and data length mismatch"
        );

        let layout = Layout::new::<Desc>()
            .extend(Layout::for_value(shp))
            .expect("the shape is already in memory")
            .0;
        let Some(desc) = NonNull::new(unsafe { malloc(layout.size()) }.cast::<Desc>()) else {
            handle_alloc_error(layout)
        };

        let len = data.len();
        let (data, vec_bytes) = if data.is_empty() {
            (ptr::null_mut(), 0)
        } else {
            let mut data = ManuallyDrop::new(data);
            (data.as_mut_ptr().cast(), data.capacity() * size_of::<T>())
        };

        unsafe {
            desc.write(Desc {
                count: 1,
                len,
                dim: shp.len(),
                data,
                vec_bytes,
                vec_align: align_of::<T>(),
                shp: [],
            });
            let extents = (&raw mut (*desc.as_ptr()).shp).cast::<usize>();
            extents.copy_from_nonoverlapping(shp.as_ptr(), shp.len());
        }
        count(Counter::ArrayAllocated);
        desc
    }

    /// Takes one more reference.
    ///
    /// # Safety
    /// `desc` is a live descriptor.
    pub unsafe fn retain(desc: NonNull<Desc>) {
        unsafe { (*desc.as_ptr()).count += 1 };
    }

    /// Gives up one reference. The last one frees the data buffer and the descriptor.
    ///
    /// # Safety
    /// `desc` is a live descriptor, and the caller does not use the given up reference again.
    pub unsafe fn release(desc: NonNull<Desc>) {
        let d = desc.as_ptr();
        unsafe {
            (*d).count -= 1;
            if (*d).count > 0 {
                return;
            }
            count(Counter::ArrayFreed);
            if (*d).vec_bytes == 0 {
                // The data pointer of an empty host array is null.
                if !(*d).data.is_null() {
                    count(Counter::BufferFreed);
                }
                free((*d).data);
            } else {
                imp_rt_free_vec((*d).data, (*d).vec_bytes, (*d).vec_align);
            }
            free(d.cast());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::slice;

    use super::*;

    /// The header and the shape of a live descriptor.
    fn read<'a>(desc: NonNull<Desc>) -> (&'a Desc, &'a [usize]) {
        unsafe {
            let header = desc.as_ref();
            let extents = (&raw const (*desc.as_ptr()).shp).cast::<usize>();
            (header, slice::from_raw_parts(extents, header.dim))
        }
    }

    /// Asserts, under `debug_assertions`, that `run` leaves no array and no buffer behind.
    fn assert_balanced(run: impl FnOnce()) {
        #[cfg(debug_assertions)]
        let before = (crate::stats::live(), crate::stats::live_buffers());
        run();
        #[cfg(debug_assertions)]
        assert_eq!((crate::stats::live(), crate::stats::live_buffers()), before);
    }

    #[test]
    fn vec_with_spare_capacity() {
        assert_balanced(|| {
            let mut data = Vec::with_capacity(16);
            data.extend([1i32, 2, 3, 4, 5, 6]);
            let (ptr, capacity) = (data.as_ptr(), data.capacity());

            let desc = Desc::new(&[2, 3], data);
            let (d, shp) = read(desc);
            assert_eq!((d.count, d.len, d.dim, shp), (1, 6, 2, &[2, 3][..]));
            assert_eq!(d.data.cast_const(), ptr.cast());
            assert_eq!((d.vec_bytes, d.vec_align), (capacity * 4, 4));

            unsafe {
                Desc::retain(desc);
                assert_eq!(read(desc).0.count, 2);
                Desc::release(desc);
                assert_eq!(read(desc).0.count, 1);
                Desc::release(desc);
            }
        });
    }

    #[test]
    fn empty_vec_has_no_buffer() {
        assert_balanced(|| {
            let desc = Desc::new(&[2, 0], Vec::<i32>::with_capacity(8));
            let (d, shp) = read(desc);
            assert_eq!((d.len, shp), (0, &[2, 0][..]));
            assert!(d.data.is_null());
            assert_eq!(d.vec_bytes, 0);
            unsafe { Desc::release(desc) };
        });
    }

    #[test]
    fn malloced_buffer() {
        assert_balanced(|| {
            let desc = Desc::new(&[0], Vec::<i32>::new());
            unsafe { (*desc.as_ptr()).data = malloc(4) };
            count(Counter::BufferAllocated);
            let (d, shp) = read(desc);
            assert_eq!((d.vec_bytes, shp), (0, &[0][..]));
            unsafe { Desc::release(desc) };
        });
    }
}
