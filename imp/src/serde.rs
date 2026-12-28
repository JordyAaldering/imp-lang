//! # Reading and writing arrays with serde
//!
//! An `ImpArray` is written as a struct of its `shape` and its `data` in row-major order, so an
//! array of any rank, scalars and empty arrays included, reads back with the same shape.
//!
//! ## Edge cases
//!
//! - Reading fails if the product of the shape overflows or is not the length of the data.
//! - Sharing is not kept: handles to one array are written separately and read back as
//!   separate arrays.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

use crate::ImpArray;

#[derive(Serialize)]
#[serde(rename = "ImpArray")]
struct Borrowed<'a, T> {
    shape: &'a [usize],
    data: &'a [T],
}

#[derive(Deserialize)]
#[serde(rename = "ImpArray")]
struct Owned<T> {
    shape: Vec<usize>,
    data: Vec<T>,
}

impl<T> Serialize for ImpArray<T>
where
    T: Copy + Serialize,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Borrowed {
            shape: self.shape(),
            data: self.data(),
        }
        .serialize(serializer)
    }
}

impl<'de, T> Deserialize<'de> for ImpArray<T>
where
    T: Copy + Deserialize<'de>,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Owned { shape, data } = Owned::deserialize(deserializer)?;
        // `ImpArray::new` checks this only in debug builds, and the input is not trusted.
        let len = shape.iter().try_fold(1usize, |len, &n| len.checked_mul(n));
        if len != Some(data.len()) {
            return Err(D::Error::custom(format_args!(
                "shape {shape:?} does not match {} elements",
                data.len()
            )));
        }
        Ok(ImpArray::new(shape, data))
    }
}
