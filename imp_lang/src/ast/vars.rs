//! The variables of one fundef. `Vars` mints every `VarId`, stamping it with its owner in debug
//! builds (Q56). Variables are never removed, so side tables keyed by `VarId` stay valid.

use std::ops::{Index, IndexMut};

use super::inv::{Inv, TypeState, Typed, Untyped};
use crate::common::{
    index_vec::{FundefId, VarId},
    span::Span,
    symbol::Symbol,
    ty::ValueType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    /// The parameter at this position.
    Param(usize),
    Local,
    /// The index vector of a comprehension.
    IndexVar,
    /// A parameter of a closure.
    ClosureParam,
}

#[derive(Clone, Debug)]
pub struct VarInfo<I: Inv> {
    /// The source name; `None` for a temporary. A copy `let y = x` keeps `x`'s name.
    pub name: Option<Symbol>,
    pub ty: I::VarType,
    pub kind: VarKind,
    pub span: Span,
}

/// The variables of the fundef `owner`, indexed by `VarId`.
#[derive(Clone, Debug)]
pub struct Vars<I: Inv> {
    raw: Vec<VarInfo<I>>,
    owner: FundefId,
}

impl<I: Inv> Vars<I> {
    pub fn new(owner: FundefId) -> Self {
        Vars {
            raw: Vec::new(),
            owner,
        }
    }

    pub fn owner(&self) -> FundefId {
        self.owner
    }

    pub fn len(&self) -> usize {
        self.raw.len()
    }

    pub fn iter_enumerated(&self) -> impl Iterator<Item = (VarId, &VarInfo<I>)> {
        self.raw
            .iter()
            .enumerate()
            .map(|(i, info)| (VarId::new(i, self.owner), info))
    }

    /// `v`'s info, or `None` if `v` is out of range or (in debug builds) owned by another
    /// fundef. For code that must not panic on a malformed program, such as `show` (Q63).
    pub fn get(&self, v: VarId) -> Option<&VarInfo<I>> {
        // `VarId::owner()` exists only in debug builds.
        #[cfg(debug_assertions)]
        if v.owner() != self.owner {
            return None;
        }
        self.raw.get(v.index())
    }

    /// A new variable with `info`. Phases use `fresh` or `fresh_typed`; `clone_block_fresh`
    /// copies a `VarInfo` of either invariant.
    pub(super) fn push(&mut self, info: VarInfo<I>) -> VarId {
        let id = VarId::new(self.raw.len(), self.owner);
        self.raw.push(info);
        id
    }

    /// The same variables with their types converted by `f`, for `Rebuild`. Keeps every
    /// `VarId` and the owner.
    pub fn map_types<T: Inv>(self, mut f: impl FnMut(VarId, I::VarType) -> T::VarType) -> Vars<T> {
        let owner = self.owner;
        let raw = self
            .raw
            .into_iter()
            .enumerate()
            .map(
                |(
                    i,
                    VarInfo {
                        name,
                        ty,
                        kind,
                        span,
                    },
                )| VarInfo {
                    name,
                    ty: f(VarId::new(i, owner), ty),
                    kind,
                    span,
                },
            )
            .collect();
        Vars { raw, owner }
    }
}

impl Vars<Untyped> {
    /// A new variable whose type is still `Unknown`.
    pub fn fresh(&mut self, name: Option<Symbol>, kind: VarKind, span: Span) -> VarId {
        self.push(VarInfo {
            name,
            ty: TypeState::Unknown,
            kind,
            span,
        })
    }
}

impl Vars<Typed> {
    /// A new variable of type `ty`.
    #[allow(dead_code)] // no `Typed` phase creates variables yet; the flat-form tests do
    pub fn fresh_typed(
        &mut self,
        name: Option<Symbol>,
        kind: VarKind,
        span: Span,
        ty: ValueType,
    ) -> VarId {
        self.push(VarInfo {
            name,
            ty,
            kind,
            span,
        })
    }
}

/// Panics in debug builds if `v` belongs to another fundef.
impl<I: Inv> Index<VarId> for Vars<I> {
    type Output = VarInfo<I>;

    fn index(&self, v: VarId) -> &VarInfo<I> {
        // `VarId::owner()` exists only in debug builds.
        #[cfg(debug_assertions)]
        debug_assert_eq!(
            v.owner(),
            self.owner,
            "a VarId indexes only its owner's `Vars`"
        );
        &self.raw[v.index()]
    }
}

/// Panics in debug builds if `v` belongs to another fundef.
impl<I: Inv> IndexMut<VarId> for Vars<I> {
    fn index_mut(&mut self, v: VarId) -> &mut VarInfo<I> {
        // `VarId::owner()` exists only in debug builds.
        #[cfg(debug_assertions)]
        debug_assert_eq!(
            v.owner(),
            self.owner,
            "a VarId indexes only its owner's `Vars`"
        );
        &mut self.raw[v.index()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{
        index_vec::Idx,
        ty::{BaseType, Type},
    };

    #[test]
    fn fresh_ids_are_consecutive_and_unknown() {
        let mut vars = Vars::<Untyped>::new(FundefId::new(2));
        let a = vars.fresh(
            Some(Symbol::intern("a")),
            VarKind::Param(0),
            Span::default(),
        );
        let t = vars.fresh(None, VarKind::Local, Span::default());
        assert_eq!((a.index(), t.index()), (0, 1));
        assert!(matches!(vars[t].ty, TypeState::Unknown));
        assert_eq!(vars[a].kind, VarKind::Param(0));
        let ids: Vec<VarId> = vars.iter_enumerated().map(|(v, _)| v).collect();
        assert_eq!(ids, [a, t]);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn fresh_stamps_the_owner() {
        let mut vars = Vars::<Typed>::new(FundefId::new(3));
        let ty = ValueType::Array(Type::scalar(BaseType::I32));
        let v = vars.fresh_typed(None, VarKind::Local, Span::default(), ty.clone());
        assert_eq!(v.owner(), FundefId::new(3));
        assert_eq!(vars[v].ty, ty);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "a VarId indexes only its owner's `Vars`")]
    fn index_with_another_fundefs_var_panics() {
        let mut vars = Vars::<Untyped>::new(FundefId::new(0));
        vars.fresh(None, VarKind::Local, Span::default());
        let foreign = VarId::new(0, FundefId::new(1));
        let _ = &vars[foreign];
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "a VarId indexes only its owner's `Vars`")]
    fn index_mut_with_another_fundefs_var_panics() {
        let mut vars = Vars::<Untyped>::new(FundefId::new(0));
        vars.fresh(None, VarKind::Local, Span::default());
        let foreign = VarId::new(0, FundefId::new(1));
        vars[foreign].kind = VarKind::Local;
    }

    #[test]
    fn get_rejects_out_of_range_and_foreign_vars() {
        let mut vars = Vars::<Untyped>::new(FundefId::new(0));
        let v = vars.fresh(None, VarKind::Local, Span::default());
        assert!(vars.get(v).is_some());
        assert!(vars.get(VarId::new(1, FundefId::new(0))).is_none());
        #[cfg(debug_assertions)]
        assert!(vars.get(VarId::new(0, FundefId::new(1))).is_none());
    }
}
