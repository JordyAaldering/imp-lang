//! Types and type patterns, shared by both forms of the AST.
//!
//! `Type<N>` is generic over how a pattern variable is named: `Symbol` in the parse form, `VarId`
//! in the flat form, and `Never` where no pattern variable may occur (body annotations, Q43).
//! `map_vars` and `try_map_vars` convert between them. `ValueType` adds flat tuples of arrays.

use std::fmt;

use super::symbol::Symbol;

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
    /// User-defined type (UDT)
    Udt(Symbol),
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
    /// `min` is the minimum number of axes: k+1 for `d>k`, 0 for an unbounded `d` (Q68).
    Var {
        name: Option<N>,
        min: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShapeKnowledge {
    #[allow(unused)]
    /// Known value
    AKV,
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
        match self.try_map_vars(|n| Ok::<M, Never>(f(n))) {
            Ok(ty) => ty,
            Err(never) => match never {},
        }
    }

    /// Renames every pattern variable with `f`, stopping at the first error.
    pub fn try_map_vars<M, E>(&self, mut f: impl FnMut(&N) -> Result<M, E>) -> Result<Type<M>, E> {
        let axes = self
            .shape
            .0
            .iter()
            .map(|axis| axis.try_map_vars(&mut f))
            .collect::<Result<_, E>>()?;
        Ok(Type::new(self.base.clone(), axes))
    }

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

    pub fn c_str(&self) -> String {
        if self.is_array().is_none_or(|x| x) {
            "ImpArrayRaw".to_string()
        } else {
            self.base.c_str()
        }
    }

    pub fn rs_str(&self) -> String {
        if self.is_array().is_none_or(|x| x) {
            "ImpArrayRaw".to_string()
        } else {
            self.base.rs_str()
        }
    }

    /// Check whether the type is scalar. Returns None if the rank is possibly zero, but variable.
    pub fn is_scalar(&self) -> Option<bool> {
        self.shape.is_scalar()
    }

    pub fn is_definitely_scalar(&self) -> bool {
        self.is_scalar().unwrap_or(false)
    }

    /// Check whether the type is an array. Returns None if the rank is possibly non-zero, but variable.
    pub fn is_array(&self) -> Option<bool> {
        self.shape.is_array()
    }

    /// The rank of this type, if it is fixed. Returns None if the rank is variable.
    pub fn rank(&self) -> Option<usize> {
        self.shape.rank()
    }
}

impl<N> ValueType<N> {
    /// Renames every pattern variable with `f`, in every element of a tuple.
    pub fn map_vars<M>(&self, mut f: impl FnMut(&N) -> M) -> ValueType<M> {
        match self {
            ValueType::Array(ty) => ValueType::Array(ty.map_vars(&mut f)),
            ValueType::Tuple(types) => {
                ValueType::Tuple(types.iter().map(|ty| ty.map_vars(&mut f)).collect())
            }
        }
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

    /// Check whether the type pattern is scalar. Returns None if the rank is possibly zero, but variable.
    pub fn is_scalar(&self) -> Option<bool> {
        if self.0.is_empty() {
            Some(true)
        } else if self.min_rank() > 0 {
            // Definitely not a scalar
            Some(false)
        } else if self.rank().is_none() {
            // Minimum rank is zero, but there might be a variable-rank axis, so this could be a scalar or an array
            None
        } else {
            // Minimum rank is zero, and there are no variable-rank axes, so this is definitely a scalar
            Some(true)
        }
    }

    /// Check whether the type pattern is an array. Returns None if the rank is possibly non-zero, but variable.
    pub fn is_array(&self) -> Option<bool> {
        if self.0.is_empty() {
            Some(false)
        } else if self.min_rank() > 0 {
            // Definitely an array
            Some(true)
        } else if self.rank().is_none() {
            // Minimum rank is zero, but there might be a variable-rank axis, so this could be a scalar or an array
            None
        } else {
            // Minimum rank is zero, and there are no variable-rank axes, so this is definitely a scalar
            Some(false)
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

    fn try_map_vars<M, E>(
        &self,
        f: &mut impl FnMut(&N) -> Result<M, E>,
    ) -> Result<AxisPattern<M>, E> {
        Ok(match self {
            Self::Extent(Extent::Const(len)) => AxisPattern::Extent(Extent::Const(*len)),
            Self::Extent(Extent::Var(n)) => AxisPattern::Extent(Extent::Var(f(n)?)),
            Self::Extent(Extent::Any) => AxisPattern::Extent(Extent::Any),
            Self::Segment { rank, shp } => {
                let rank = match rank {
                    Rank::Const(dim) => Rank::Const(*dim),
                    Rank::Var { name, min } => Rank::Var {
                        name: name.as_ref().map(&mut *f).transpose()?,
                        min: *min,
                    },
                };
                let shp = shp.as_ref().map(&mut *f).transpose()?;
                AxisPattern::Segment { rank, shp }
            }
        })
    }
}

impl BaseType {
    /// Rust type name for this base type.
    pub fn rs_str(&self) -> String {
        match self {
            Self::Bool => "bool".to_string(),
            Self::Usize => "usize".to_string(),
            Self::U32 => "u32".to_string(),
            Self::U64 => "u64".to_string(),
            Self::I32 => "i32".to_string(),
            Self::I64 => "i64".to_string(),
            Self::F32 => "f32".to_string(),
            Self::F64 => "f64".to_string(),
            Self::Udt(udt) => udt.to_string(),
        }
    }

    /// C type name for this base type.
    pub fn c_str(&self) -> String {
        match self {
            Self::Bool => "bool".to_string(),
            Self::Usize => "size_t".to_string(),
            Self::U32 => "uint32_t".to_string(),
            Self::U64 => "uint64_t".to_string(),
            Self::I32 => "int32_t".to_string(),
            Self::I64 => "int64_t".to_string(),
            Self::F32 => "float".to_string(),
            Self::F64 => "double".to_string(),
            Self::Udt(udt) => udt.to_string(),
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

impl fmt::Display for BaseType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rs_str())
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
    use parameterized::parameterized;

    #[parameterized(
        pair = {
            (ShapeKnowledge::AKV, ShapeKnowledge::AKS(vec![1, 2])),
            (ShapeKnowledge::AKV, ShapeKnowledge::AKD(3)),
            (ShapeKnowledge::AKV, ShapeKnowledge::AUDGN(2)),
            (ShapeKnowledge::AKV, ShapeKnowledge::AUD),
            (ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AKS(vec![1, 2, 3])),
            (ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AKS(vec![1, 3])),
            (ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AKS(vec![3, 2])),
            (ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AKD(3)),
            (ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AUDGN(2)),
            (ShapeKnowledge::AKS(vec![1, 2]), ShapeKnowledge::AUD),
            (ShapeKnowledge::AKD(3), ShapeKnowledge::AKD(4)),
            (ShapeKnowledge::AKD(3), ShapeKnowledge::AUDGN(2)),
            (ShapeKnowledge::AKD(3), ShapeKnowledge::AUD),
            (ShapeKnowledge::AUDGN(2), ShapeKnowledge::AUDGN(3)),
            (ShapeKnowledge::AUDGN(2), ShapeKnowledge::AUD),
        }
    )]
    fn test_shape_knowledge_a_lt_b(pair: (ShapeKnowledge, ShapeKnowledge)) {
        let (l, r) = pair;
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
            Symbol::intern(&n.to_uppercase())
        });
        assert_eq!(seen, ["n", "d", "shp"]);
        assert_eq!(mapped.to_string(), "i32[5,N,D>1:SHP,_,2:_]");
        assert_eq!(mapped.base, BaseType::I32);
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
        assert_eq!(ty.is_array(), Some(true));

        let aks: Type<Never> =
            Type::new(BaseType::I32, vec![AxisPattern::Extent(Extent::Const(4))]);
        assert_eq!(aks.shape.shape_knowledge(), ShapeKnowledge::AKS(vec![4]));
        assert!(aks.get_vector().is_some());

        let aud: Type<Never> = Type::new_aud(BaseType::I32);
        assert_eq!(aud.is_scalar(), None);
        assert_eq!(aud.shape.shape_knowledge(), ShapeKnowledge::AUD);
        assert_eq!(aud.is_array(), None);
    }

    #[test]
    fn display_unnamed_bounded_segment() {
        let ty: Type<Never> = Type::new(
            BaseType::I32,
            vec![AxisPattern::Segment {
                rank: Rank::Var { name: None, min: 3 },
                shp: None,
            }],
        );
        assert_eq!(ty.to_string(), "i32[_>2:_]");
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

    #[test]
    fn udt_displays_its_name() {
        let ty: Type<Never> = Type::scalar(BaseType::Udt(Symbol::intern("complex")));
        assert_eq!(ty.to_string(), "complex");
    }
}
