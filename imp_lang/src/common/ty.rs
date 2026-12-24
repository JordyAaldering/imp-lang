//! Types and type patterns, shared by both forms of the AST.
//!
//! `Type<N>` is generic over how a pattern variable is named: `Ustr` in the parse form, `VarId`
//! in the flat form, and `Never` where no pattern variable may occur (body annotations).
//! `map_vars`, `try_map_vars` and `filter_map_vars` convert between them. `ValueType` adds flat
//! tuples of arrays.

use std::fmt;

/// An uninhabited name type: a `Type<Never>` contains no pattern variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Never {}

/// The type of a variable: an array, or a flat tuple of arrays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueType<N = super::index_vec::VarId> {
    Array(Type<N>),
    Tuple(Vec<Type<N>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Type<N> {
    pub base: BaseType,
    pub shape: TypePattern<N>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BaseType {
    Bool,
    // TODO: think about renaming usize to idx
    // that more closely matches the intended use:
    // use explitly sized types for data, and idx just for indexing
    Usize,
    U32,
    U64,
    I32,
    I64,
    F32,
    F64,
}

/// The shape part of a type: a list of axis patterns. Empty means scalar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypePattern<N>(pub Vec<AxisPattern<N>>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AxisPattern<N> {
    /// Exactly one axis: `5`, `n`, `_`.
    Extent(Extent<N>),
    /// Zero or more axes: `5:shp`, `d>0:shp`, `_:_`.
    Segment { rank: Rank<N>, shp: Option<N> },
}

/// The extent of one axis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Extent<N> {
    Const(usize),
    Var(N),
    Any,
}

/// The rank of a segment pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rank<N> {
    Const(usize),
    /// `min` is the minimum number of axes: k+1 for `d>k`, 0 for an unbounded `d`.
    Var {
        name: Option<N>,
        min: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShapeKnowledge {
    /// Known shape
    AKS(Vec<usize>),
    /// Known rank
    AKD(usize),
    /// Unknown rank, at least N axes
    AUDGN(usize),
    /// Unknown rank
    AUD,
}

impl<N> Type<N> {
    pub fn new(base: BaseType, axes: Vec<AxisPattern<N>>) -> Self {
        Self {
            base,
            shape: TypePattern(axes),
        }
    }

    pub fn new_aud(base: BaseType) -> Self {
        Self {
            base,
            shape: TypePattern::aud(),
        }
    }

    pub const fn scalar(base: BaseType) -> Self {
        Self {
            base,
            shape: TypePattern::scalar(),
        }
    }

    /// Renames every pattern variable with `f`.
    pub fn map_vars<M>(&self, mut f: impl FnMut(&N) -> M) -> Type<M> {
        self.filter_map_vars(|n| Some(f(n)))
    }

    /// Renames every pattern variable with `f`, stopping at the first error.
    pub fn try_map_vars<M, E>(&self, mut f: impl FnMut(&N) -> Result<M, E>) -> Result<Type<M>, E> {
        self.rename(|n| f(n).map(Some))
    }

    /// Renames every pattern variable with `f`; one that `f` maps to `None` is erased: an
    /// extent becomes `_`, a rank or shape name is dropped, keeping the minimum rank.
    pub fn filter_map_vars<M>(&self, mut f: impl FnMut(&N) -> Option<M>) -> Type<M> {
        match self.rename(|n| Ok::<_, Never>(f(n))) {
            Ok(ty) => ty,
            Err(never) => match never {},
        }
    }

    /// The renaming behind `map_vars`, `try_map_vars` and `filter_map_vars`, in order.
    fn rename<M, E>(&self, mut f: impl FnMut(&N) -> Result<Option<M>, E>) -> Result<Type<M>, E> {
        let mut name = |n: Option<&N>| n.map(&mut f).transpose().map(Option::flatten);
        let axes = (self.shape.0.iter())
            .map(|axis| {
                Ok(match axis {
                    AxisPattern::Extent(Extent::Const(k)) => AxisPattern::Extent(Extent::Const(*k)),
                    AxisPattern::Extent(Extent::Var(n)) => {
                        AxisPattern::Extent(name(Some(n))?.map_or(Extent::Any, Extent::Var))
                    }
                    AxisPattern::Extent(Extent::Any) => AxisPattern::Extent(Extent::Any),
                    AxisPattern::Segment { rank, shp } => {
                        let rank = match rank {
                            Rank::Const(k) => Rank::Const(*k),
                            Rank::Var { name: n, min } => Rank::Var {
                                name: name(n.as_ref())?,
                                min: *min,
                            },
                        };
                        AxisPattern::Segment {
                            rank,
                            shp: name(shp.as_ref())?,
                        }
                    }
                })
            })
            .collect::<Result<_, E>>()?;
        Ok(Type::new(self.base.clone(), axes))
    }

    /// The extent of a vector type, one with a single extent axis.
    pub fn vector_extent(&self) -> Option<&Extent<N>> {
        match &self.shape.0[..] {
            [AxisPattern::Extent(e)] => Some(e),
            _ => None,
        }
    }

    /// The constant length of a vector type.
    pub fn vector_len(&self) -> Option<usize> {
        match self.vector_extent()? {
            Extent::Const(k) => Some(*k),
            _ => None,
        }
    }

    /// The axis of a type of rank 1: an extent, or a segment of constant rank 1.
    pub fn get_vector(&self) -> Option<&AxisPattern<N>> {
        match &self.shape.0[..] {
            [AxisPattern::Extent(_)]
            | [
                AxisPattern::Segment {
                    rank: Rank::Const(1),
                    ..
                },
            ] => Some(&self.shape.0[0]),
            _ => None,
        }
    }

    pub fn rs_str(&self) -> &'static str {
        if self.is_definitely_scalar() {
            self.base.rs_str()
        } else {
            "ImpArrayRaw"
        }
    }

    /// Check whether the type is scalar. Returns None if the rank is possibly zero, but variable.
    pub fn is_scalar(&self) -> Option<bool> {
        self.shape.is_scalar()
    }

    pub fn is_definitely_scalar(&self) -> bool {
        self.is_scalar().unwrap_or(false)
    }

    /// The rank of this type, if it is fixed. Returns None if the rank is variable.
    pub fn rank(&self) -> Option<usize> {
        self.shape.rank()
    }
}

impl<N> ValueType<N> {
    /// `f` applied to the array type, or to every element of a tuple.
    pub fn map<M>(&self, mut f: impl FnMut(&Type<N>) -> Type<M>) -> ValueType<M> {
        match self {
            ValueType::Array(ty) => ValueType::Array(f(ty)),
            ValueType::Tuple(types) => ValueType::Tuple(types.iter().map(f).collect()),
        }
    }

    /// Renames every pattern variable with `f`, in every element of a tuple.
    pub fn map_vars<M>(&self, mut f: impl FnMut(&N) -> M) -> ValueType<M> {
        self.map(|ty| ty.map_vars(&mut f))
    }
}

impl<N> TypePattern<N> {
    pub const fn scalar() -> Self {
        Self(Vec::new())
    }

    /// `_:_`: any rank, any shape.
    pub fn aud() -> Self {
        Self(vec![AxisPattern::Segment {
            rank: Rank::Var { name: None, min: 0 },
            shp: None,
        }])
    }

    /// Whether the type pattern is a scalar (rank 0); `None` if a segment of variable rank may
    /// be empty.
    pub fn is_scalar(&self) -> Option<bool> {
        match self.rank() {
            Some(rank) => Some(rank == 0),
            None if self.min_rank() > 0 => Some(false),
            None => None,
        }
    }

    /// The minimum rank of this type pattern. The actual rank may be higher if there is a variable-rank axis.
    pub fn min_rank(&self) -> usize {
        self.0
            .iter()
            .map(|axis| match axis {
                AxisPattern::Segment {
                    rank: Rank::Var { min, .. },
                    ..
                } => *min,
                _ => axis.rank().unwrap_or(0),
            })
            .sum()
    }

    /// The shape of this type pattern, if it is fixed. Returns None if any shape component is variable.
    pub fn shape(&self) -> Option<Vec<usize>> {
        self.0
            .iter()
            .map(|axis| match axis {
                AxisPattern::Extent(Extent::Const(len)) => Some(*len),
                _ => None,
            })
            .collect()
    }

    /// The rank of this type pattern, if it is fixed. Returns None if the rank is variable.
    pub fn rank(&self) -> Option<usize> {
        self.0
            .iter()
            .try_fold(0, |acc, axis| axis.rank().map(|dim| acc + dim))
    }

    pub fn shape_knowledge(&self) -> ShapeKnowledge {
        if let Some(shape) = self.shape() {
            ShapeKnowledge::AKS(shape)
        } else if let Some(rank) = self.rank() {
            ShapeKnowledge::AKD(rank)
        } else {
            let min_rank = self.min_rank();
            if min_rank > 0 {
                ShapeKnowledge::AUDGN(min_rank)
            } else {
                ShapeKnowledge::AUD
            }
        }
    }
}

impl<N> AxisPattern<N> {
    pub fn rank(&self) -> Option<usize> {
        match self {
            Self::Extent(_) => Some(1),
            Self::Segment {
                rank: Rank::Const(dim),
                ..
            } => Some(*dim),
            Self::Segment {
                rank: Rank::Var { .. },
                ..
            } => None,
        }
    }
}

impl BaseType {
    /// `bases` separated by `, `, as in a base signature `i32, bool`.
    pub fn join(bases: &[BaseType]) -> String {
        let bases: Vec<&str> = bases.iter().map(BaseType::rs_str).collect();
        bases.join(", ")
    }

    /// Rust type name for this base type.
    pub fn rs_str(&self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Usize => "usize",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::F32 => "f32",
            Self::F64 => "f64",
        }
    }
}

impl fmt::Display for Never {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

impl<N: fmt::Display> fmt::Display for Type<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.shape.0.is_empty() {
            write!(f, "{}", self.base)
        } else {
            write!(f, "{}[{}]", self.base, self.shape)
        }
    }
}

/// An array type, or a tuple as `(usize, f64[2])`.
impl<N: fmt::Display> fmt::Display for ValueType<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValueType::Array(ty) => ty.fmt(f),
            ValueType::Tuple(types) => {
                let types: Vec<String> = types.iter().map(Type::to_string).collect();
                write!(f, "({})", types.join(", "))
            }
        }
    }
}

impl fmt::Display for BaseType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.rs_str())
    }
}

impl<N: fmt::Display> fmt::Display for TypePattern<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .map(|axis| axis.to_string())
            .collect::<Vec<_>>()
            .join(",")
            .fmt(f)
    }
}

impl<N: fmt::Display> fmt::Display for AxisPattern<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |n: &Option<N>| n.as_ref().map_or("_".to_string(), |n| n.to_string());
        match self {
            Self::Extent(Extent::Const(len)) => write!(f, "{len}"),
            Self::Extent(Extent::Var(n)) => write!(f, "{n}"),
            Self::Extent(Extent::Any) => write!(f, "_"),
            Self::Segment {
                rank: Rank::Const(dim),
                shp,
            } => write!(f, "{dim}:{}", name(shp)),
            Self::Segment {
                rank: Rank::Var { name: dim, min: 0 },
                shp,
            } => write!(f, "{}:{}", name(dim), name(shp)),
            Self::Segment {
                rank: Rank::Var { name: dim, min },
                shp,
            } => write!(f, "{}>{}:{}", name(dim), min - 1, name(shp)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::*;
    use ustr::Ustr;

    #[rstest]
    #[case(ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AKS(vec![1, 2, 3]))]
    #[case(ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AKS(vec![1, 3]))]
    #[case(ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AKS(vec![3, 2]))]
    #[case(ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AKD(3))]
    #[case(ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AUDGN(2))]
    #[case(ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AUD)]
    #[case(ShapeKnowledge::AKD(3), ShapeKnowledge::AKD(4))]
    #[case(ShapeKnowledge::AKD(3), ShapeKnowledge::AUDGN(2))]
    #[case(ShapeKnowledge::AKD(3), ShapeKnowledge::AUD)]
    #[case(ShapeKnowledge::AUDGN(2), ShapeKnowledge::AUDGN(3))]
    #[case(ShapeKnowledge::AUDGN(2), ShapeKnowledge::AUD)]
    fn test_shape_knowledge_a_lt_b(#[case] l: ShapeKnowledge, #[case] r: ShapeKnowledge) {
        assert!(l < r);
        assert!(r > l);
        assert!(l != r);
    }

    /// `i32[5, n, d>1:shp, _, 2:_]`, with names given as strings.
    fn sample() -> Type<&'static str> {
        Type::new(
            BaseType::I32,
            vec![
                AxisPattern::Extent(Extent::Const(5)),
                AxisPattern::Extent(Extent::Var("n")),
                AxisPattern::Segment {
                    rank: Rank::Var {
                        name: Some("d"),
                        min: 2,
                    },
                    shp: Some("shp"),
                },
                AxisPattern::Extent(Extent::Any),
                AxisPattern::Segment {
                    rank: Rank::Const(2),
                    shp: None,
                },
            ],
        )
    }

    #[test]
    fn display_uses_imp_syntax() {
        assert_eq!(sample().to_string(), "i32[5,n,d>1:shp,_,2:_]");
        assert_eq!(
            Type::<Never>::new_aud(BaseType::F64).to_string(),
            "f64[_:_]"
        );
        assert_eq!(Type::<Never>::scalar(BaseType::Bool).to_string(), "bool");
    }

    #[test]
    fn map_vars_renames_every_variable_in_order() {
        let mut seen = Vec::new();
        let mapped = sample().map_vars(|n| {
            seen.push(*n);
            Ustr::from(&n.to_uppercase())
        });
        assert_eq!(seen, ["n", "d", "shp"]);
        assert_eq!(mapped.to_string(), "i32[5,N,D>1:SHP,_,2:_]");
        assert_eq!(mapped.base, BaseType::I32);
    }

    /// An unmapped extent becomes `_`; an unmapped rank name keeps its minimum.
    #[test]
    fn filter_map_vars_erases_unmapped_names() {
        let mapped = sample().filter_map_vars(|n| (*n == "n").then_some("m"));
        assert_eq!(mapped.to_string(), "i32[5,m,_>1:_,_,2:_]");
    }

    #[test]
    fn try_map_vars_to_never_succeeds_without_variables() {
        let ty: Type<&str> = Type::new(
            BaseType::Usize,
            vec![
                AxisPattern::Extent(Extent::Const(3)),
                AxisPattern::Extent(Extent::Any),
            ],
        );
        let never: Result<Type<Never>, &str> = ty.try_map_vars(|n| Err(*n));
        assert_eq!(never.unwrap().to_string(), "usize[3,_]");
    }

    #[test]
    fn try_map_vars_stops_at_the_first_error() {
        let mut calls = 0;
        let result: Result<Type<Never>, &str> = sample().try_map_vars(|n| {
            calls += 1;
            Err(*n)
        });
        assert_eq!(result.unwrap_err(), "n");
        assert_eq!(calls, 1);
    }

    #[test]
    fn rank_and_shape_queries() {
        let ty = sample();
        assert_eq!(ty.rank(), None);
        assert_eq!(ty.shape.min_rank(), 7);
        assert_eq!(ty.shape.shape_knowledge(), ShapeKnowledge::AUDGN(7));
        assert_eq!(ty.is_scalar(), Some(false));

        let aks: Type<Never> =
            Type::new(BaseType::I32, vec![AxisPattern::Extent(Extent::Const(4))]);
        assert_eq!(aks.shape.shape_knowledge(), ShapeKnowledge::AKS(vec![4]));
        assert!(aks.get_vector().is_some());

        let aud: Type<Never> = Type::new_aud(BaseType::I32);
        assert_eq!(aud.is_scalar(), None);
        assert_eq!(aud.shape.shape_knowledge(), ShapeKnowledge::AUD);
    }

    /// `i32[d>k:shp]` with the given name and `min`.
    fn segment(name: Option<&'static str>, min: usize) -> Type<&'static str> {
        Type::new(
            BaseType::I32,
            vec![AxisPattern::Segment {
                rank: Rank::Var { name, min },
                shp: name.map(|_| "shp"),
            }],
        )
    }

    #[test]
    fn bounded_segment_is_never_scalar() {
        // `d>0:shp`
        let ty = segment(Some("d"), 1);
        assert_eq!(ty.shape.min_rank(), 1);
        assert_eq!(ty.is_scalar(), Some(false));
        assert_eq!(ty.shape.shape_knowledge(), ShapeKnowledge::AUDGN(1));
    }

    #[test]
    fn unbounded_segment_has_min_rank_zero() {
        let ty = segment(Some("d"), 0);
        assert_eq!(ty.shape.min_rank(), 0);
        assert_eq!(ty.is_scalar(), None);
        assert_eq!(ty.to_string(), "i32[d:shp]");
    }

    #[test]
    fn display_shows_bound_as_min_minus_one() {
        assert_eq!(segment(None, 1).to_string(), "i32[_>0:_]");
        assert_eq!(segment(Some("d"), 3).to_string(), "i32[d>2:shp]");
    }

    #[test]
    fn constant_rank_segment_is_akd_not_aks() {
        let ty: Type<&str> = Type::new(
            BaseType::I32,
            vec![AxisPattern::Segment {
                rank: Rank::Const(5),
                shp: Some("shp"),
            }],
        );
        assert_eq!(ty.shape.shape_knowledge(), ShapeKnowledge::AKD(5));
    }
}
