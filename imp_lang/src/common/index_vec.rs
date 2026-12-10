//! Typed indices and the collections they index.
//!
//! `IndexVec<I, T>` is a `Vec<T>` indexed by `I`, so a `FundefId` cannot index a family table.
//! `VarMap<T>` is a side table keyed by `VarId` that grows on write and reads the default past
//! its end, so a phase that adds variables never makes its own tables too short.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};

/// A typed index into an `IndexVec`.
pub trait Idx: Copy {
    fn new(idx: usize) -> Self;
    fn index(self) -> usize;
}

/// Defines a `u32` newtype that implements `Idx`.
macro_rules! newtype_index {
    ($(#[$attr:meta])* $vis:vis struct $name:ident;) => {
        $(#[$attr])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
        $vis struct $name(u32);

        impl $crate::common::index_vec::Idx for $name {
            fn new(idx: usize) -> Self {
                $name(u32::try_from(idx).expect(concat!(stringify!($name), " overflows u32")))
            }

            fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}
pub(crate) use newtype_index;

newtype_index! {
    /// A function definition in `ir::Program::fundefs`.
    pub struct FundefId;
}

newtype_index! {
    /// An overload family: its index in `ir::Program::families`.
    pub struct FamilyId;
}

/// A variable of one fundef. In debug builds it also carries the fundef that owns it, so the
/// validator can catch an id used in another fundef. Equality and hashing use the index only.
#[derive(Clone, Copy, Debug)]
pub struct VarId {
    idx: u32,
    #[cfg(debug_assertions)]
    owner: FundefId,
}

impl VarId {
    pub fn new(idx: usize, owner: FundefId) -> Self {
        #[cfg(not(debug_assertions))]
        let _ = owner;
        VarId {
            idx: u32::try_from(idx).expect("VarId overflows u32"),
            #[cfg(debug_assertions)]
            owner,
        }
    }

    pub fn index(self) -> usize {
        self.idx as usize
    }

    #[cfg(debug_assertions)]
    pub fn owner(self) -> FundefId {
        self.owner
    }
}

impl PartialEq for VarId {
    fn eq(&self, other: &Self) -> bool {
        self.idx == other.idx
    }
}

impl Eq for VarId {}

impl Hash for VarId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.idx.hash(state);
    }
}

/// A `Vec<T>` indexed by `I`.
pub struct IndexVec<I: Idx, T> {
    raw: Vec<T>,
    _marker: PhantomData<fn(&I)>,
}

impl<I: Idx, T> IndexVec<I, T> {
    pub fn new() -> Self {
        IndexVec {
            raw: Vec::new(),
            _marker: PhantomData,
        }
    }

    /// Appends `value` and returns its index.
    pub fn push(&mut self, value: T) -> I {
        let idx = I::new(self.raw.len());
        self.raw.push(value);
        idx
    }

    pub fn len(&self) -> usize {
        self.raw.len()
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.raw.iter()
    }

    pub fn iter_enumerated(&self) -> impl Iterator<Item = (I, &T)> {
        self.raw.iter().enumerate().map(|(i, t)| (I::new(i), t))
    }
}

/// The values in index order.
impl<I: Idx, T> IntoIterator for IndexVec<I, T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.raw.into_iter()
    }
}

impl<I: Idx, T> Default for IndexVec<I, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<I: Idx, T: Clone> Clone for IndexVec<I, T> {
    fn clone(&self) -> Self {
        IndexVec {
            raw: self.raw.clone(),
            _marker: PhantomData,
        }
    }
}

impl<I: Idx, T: fmt::Debug> fmt::Debug for IndexVec<I, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.raw.fmt(f)
    }
}

impl<I: Idx, T> Index<I> for IndexVec<I, T> {
    type Output = T;

    fn index(&self, idx: I) -> &T {
        &self.raw[idx.index()]
    }
}

impl<I: Idx, T> IndexMut<I> for IndexVec<I, T> {
    fn index_mut(&mut self, idx: I) -> &mut T {
        &mut self.raw[idx.index()]
    }
}

/// A side table keyed by `VarId`. Reading past its end gives `T::default()`; writing past its
/// end grows it, filling the gap with defaults.
#[derive(Clone, Debug, Default)]
pub struct VarMap<T> {
    raw: Vec<T>,
    default: T,
}

impl<T: Default + Clone> Index<VarId> for VarMap<T> {
    type Output = T;

    fn index(&self, v: VarId) -> &T {
        self.raw.get(v.index()).unwrap_or(&self.default)
    }
}

impl<T: Default + Clone> IndexMut<VarId> for VarMap<T> {
    fn index_mut(&mut self, v: VarId) -> &mut T {
        if v.index() >= self.raw.len() {
            self.raw.resize(v.index() + 1, T::default());
        }
        &mut self.raw[v.index()]
    }
}

impl<T: Default + Clone> FromIterator<(VarId, T)> for VarMap<T> {
    fn from_iter<It: IntoIterator<Item = (VarId, T)>>(iter: It) -> Self {
        let mut map = VarMap::default();
        for (v, t) in iter {
            map[v] = t;
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(idx: usize) -> VarId {
        VarId::new(idx, FundefId::new(0))
    }

    #[test]
    fn push_returns_consecutive_ids() {
        let mut v: IndexVec<FundefId, &str> = IndexVec::new();
        let a = v.push("a");
        let b = v.push("b");
        assert_eq!((a.index(), b.index()), (0, 1));
        assert_eq!((v[a], v[b]), ("a", "b"));
        let all: Vec<_> = v.iter_enumerated().collect();
        assert_eq!(all, [(a, &"a"), (b, &"b")]);
    }

    #[test]
    fn var_map_reads_default_past_end() {
        let map: VarMap<u32> = VarMap::default();
        assert_eq!(map[var(7)], 0);
    }

    #[test]
    fn var_map_grows_on_write() {
        let mut map: VarMap<Option<u32>> = VarMap::default();
        map[var(3)] = Some(5);
        assert_eq!(map[var(3)], Some(5));
        assert_eq!(map[var(1)], None);
        assert_eq!(map[var(4)], None);
    }

    #[test]
    fn var_map_from_iter() {
        let map: VarMap<bool> = [(var(2), true)].into_iter().collect();
        assert!(map[var(2)]);
        assert!(!map[var(0)]);
    }

    #[test]
    fn var_id_eq_ignores_owner() {
        assert_eq!(var(1), VarId::new(1, FundefId::new(9)));
    }
}
