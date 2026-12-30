//! The derivation rules of type patterns: from a signature's parameter
//! types, which measure of the arguments defines each pattern variable, and the match
//! conditions a call must pass, as ordered `Test`s. Shared by `typepattern::validate` (errors),
//! `typepattern::analyse` (the `Let`s), `typecheck::type_infer` (static matching) and
//! `dispatch_plan` (run-time matching), so they cannot disagree. Also gives the names one type
//! uses (`pattern_uses`), and the ways a type misuses a name (`Misuse`).
//!
//! `derive` is generic over the name type `N` of the pattern variables: every pass calls it with
//! `VarId`, and only the unit tests here use `Ustr`. An argument is its parameter position.
//!
//! ## Examples
//!
//! ```text
//! foo(i32[5] a)      RankEq(a, 1), ExtentEq { a, Front(0), 5 }
//! foo(i32[n] a)      RankEq(a, 1)
//! foo(i32[d:s, 3] a) RankGe(a, 1), ExtentEq { a, Back(1), 3 }
//! foo(i32[n] a, i32[n] b)
//!                    RankEq(a, 1), RankEq(b, 1), EqualNum(Extent(a, Front(0)), Extent(b, Front(0)))
//! sel(usize[o] idx, i32[o:oshp, i:ishp] arr)
//!                    o = Extent(idx, Front(0)), oshp = Segment(arr, Front(0), Front(o)),
//!                    i = ishp = Segment(arr, Front(o), Back(0))
//!                    RankEq(idx, 1), RankGe(arr, o)
//! f(i32[5, n, n:shp] v)
//!                    n = Extent(v, Front(1)), shp = Segment(v, Front(2), Front(2 + n))
//!                    RankGe(v, 2), RankEq(v, 2 + n), ExtentEq { v, Front(0), 5 }
//! g(i32[n:shp, n] a) n = shp = Segment(a, Front(0), Back(1))
//!                    RankGe(a, 1), EqualNum(n, Extent(a, Back(1)))
//! h(i32[d1:s1, d2:s2] a, usize[d1] b)
//!                    d1 = Extent(b, Front(0)), s1 = Segment(a, Front(0), Front(d1)),
//!                    d2 = s2 = Segment(a, Front(d1), Back(0))
//!                    RankEq(b, 1), RankGe(a, d1)
//! r(usize n, i32[n] a)
//!                    n = Value(n)
//!                    RankEq(n, 0), RankEq(a, 1), EqualNum(Value(n), Extent(a, Front(0)))
//! t(usize[k] shp, i32[k:shp, _:_] a)
//!                    k = Extent(shp, Front(0)), shp = Elems(shp)
//!                    RankEq(shp, 1), RankGe(a, k), EqualVec(Elems(shp), Segment(a, Front(0), Front(k)))
//! k(i32[d1:s1, d2:s2] a)   Underived { args: [(a, [d1, d2])] }
//! c(i32[n] a, i32[_:n] b)  Clash { names: [n], underived: None }
//! v(usize[n] n)            Value([n])
//! ```
//!
//! ## Semantics
//!
//! - An `AxisRef` is a boundary between axes: `Front(k)` has `k` axes before it, `Back(k)` has
//!   `k` axes after it. An extent is read from the axis that starts at its boundary, so
//!   `Back(1)` is the last axis.
//! - A `Len` is a constant plus the values of measures. As a number, a
//!   `Rank` or `Extent` measure is its value and a `Segment` its length.
//! - A parameter used in a pattern is a value occurrence: `Value(p)` is the
//!   value of a rank-0 `usize` parameter, `Elems(p)` the elements of a rank-1 one, and its
//!   length as a number.
//! - `EqualNum` compares two measures as numbers. `EqualVec` compares two segments or `Elems` as
//!   shapes: their lengths first, and shapes of unequal lengths are unequal.
//! - `LenGe(len, k)`: the value of `len` is at least `k`.
//! - `Test::display` shows a test in source terms for `typecheck::type_infer`'s "no matching
//!   instance" message: a rank is `dim(a)`, an extent `shape(a)[i]`, a segment `shape(a)[i..j]`,
//!   and a `Back(l)` boundary `dim(a) - l`.
//! - The tests are evaluated in order, as a short-circuit `&&` chain. A read of an argument's
//!   extents or segments, also inside a `Len`, comes after its rank test or after a `RankGe`
//!   guard on the axes it reads. A `Value` or `Elems` read comes after its argument's rank
//!   test, because reading data of the wrong rank is UB.
//!
//! ## Implementation
//!
//! A fixpoint over the derivation rules: passes over the arguments, left to right, until a
//! pass changes nothing. A pass places an argument's items from the front while their ranks are
//! known: an extent has rank 1, `k:s` rank `k`, `r:s` the definition of `r`, or else of `s` read
//! as a number. When every item is placed, the argument gets `RankEq`. When exactly one item
//! with an unknown rank is left, it is the **subtracted** segment, at `Front(placed)` to
//! `Back(sum of the ranks right of it)`. That is `Rank(a)` as a number when it is the only
//! item. The items right of it are placed at `Back` boundaries, and the argument gets
//! `RankGe(a, other ranks + minimum)`.
//!
//! Rule 1: a parameter used in a pattern, as a number or as a shape, becomes an occurrence of
//! its own name, measured by `Value` or `Elems`, in the pass that emits its rank test. So its
//! data is read only after that test. When an earlier argument defined the name already
//! (`foo(i32[n] a, usize n)`), the value occurrence is checked against it.
//!
//! Before the fixpoint, a name used both as a number (an extent or a rank) and as a shape is a
//! `Clash`, so a number is never compared as a shape or the other way around. The fixpoint
//! still runs, with its tests discarded, only to report an ambiguous split along with the clash
//! (`f(i32[d1:s1, d2:s2] a, i32[n] b, i32[_:n] c)`). Without a clash, a
//! parameter used in a pattern whose type does not fit its use is a `Value` error: a
//! number must be a `usize` scalar, a shape a `usize` vector, and no parameter may be in its
//! own pattern. So a value is read only from data of the type its read assumes, without
//! relying on `typepattern::validate`.
//!
//! A pattern variable's first placed occurrence is its definition, and records its measure in
//! `defs`. A later extent occurrence adds `EqualNum`, a later shape occurrence `EqualVec`. A
//! later rank occurrence adds no test: the segment's rank was taken from the definition, so its
//! length is the variable's value by construction. If the segment's shape variable has another
//! length, `EqualVec` catches it by comparing the lengths first. A rank variable's minimum is
//! the largest bound on any of its occurrences (`typepattern::validate` rejects different
//! bounds on one rank variable, so there they are all equal): `LenGe` follows its definition,
//! except for a subtracted segment, whose `RankGe` includes it. A non-subtracted anonymous
//! segment with a bound gets `LenGe` on its rank (`foo(i32[_:v] b, i32[_>0:v] a)`).
//!
//! The tests of an argument are emitted at the end of its pass, its rank test first. Before a
//! test is emitted, every read of an argument without a rank test yet gets a `RankGe` guard on
//! the axes it reads (`i32[n, n:s]`). A test identical to an earlier one is dropped. A pass
//! that leaves arguments unplaced and changes nothing ends in `Underived`.
//!
//! ## Edge cases
//!
//! - A position is a `Back` boundary only right of a subtracted segment, so
//!   `i32[d:s, n:t, n]` is `Underived`: `n` is the last axis, but its position from the front
//!   needs `d` and `n`.
//! - `c(i32[n] a, i32[_:n] b)` is a `Clash`: `n` is a number in `a` and a shape in `b`.
//! - `foo(usize[3] v, i32[v] a)` and `foo(usize[_:_] v, i32[_:v] a)` are `Value` errors: `v` is
//!   not a scalar, or not surely a vector. A vector is one extent axis or one segment of
//!   constant rank 1, as in `typepattern::validate`'s return-type rules.

use std::{collections::HashMap, hash::Hash};

use indexmap::IndexMap;
use thiserror::Error;
use ustr::Ustr;

use super::ty::{AxisPattern, BaseType, Extent, Rank, Type};

/// A test on the arguments; an argument is its parameter position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Test {
    RankEq(usize, Len),
    RankGe(usize, Len),
    ExtentEq {
        arg: usize,
        axis: AxisRef,
        value: usize,
    },
    /// Two measures are equal as numbers.
    EqualNum(Measure, Measure),
    /// Two segments are equal as shapes.
    EqualVec(Measure, Measure),
    LenGe(Len, usize),
}

/// `axes` plus the values of `plus` (see the module doc).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Len {
    pub axes: usize,
    pub plus: Vec<Measure>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AxisRef {
    Front(Len),
    Back(Len),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Measure {
    Rank(usize),
    Extent(usize, AxisRef),
    Segment {
        arg: usize,
        start: AxisRef,
        end: AxisRef,
    },
    /// The value of a rank-0 `usize` parameter (a value occurrence).
    Value(usize),
    /// The elements of a rank-1 `usize` parameter (a value occurrence); as a number, its length.
    Elems(usize),
}

/// The result of `derive`.
#[derive(Debug)]
pub struct Derivation<N> {
    /// Each pattern variable's definition, in an order where each reads only earlier ones.
    pub defs: IndexMap<N, Measure>,
    /// Every occurrence in argument patterns, the definition first (for typecheck::type_infer's
    /// substitution).
    pub occurrences: IndexMap<N, Vec<Measure>>,
    /// The match conditions in evaluation order: a guard comes before every read.
    pub tests: Vec<Test>,
}

/// Why `derive` rejects a signature.
#[derive(Debug, PartialEq, Eq)]
pub enum DeriveError<N> {
    Underived(Underived<N>),
    /// The names used both as a number (an extent or a rank) and as a shape, in source order,
    /// and the ambiguous split of the signature, if it has one besides.
    Clash {
        names: Vec<N>,
        underived: Option<Underived<N>>,
    },
    /// The parameters used in a pattern whose type does not fit the use, or that occur in their
    /// own pattern, in parameter order.
    Value(Vec<N>),
}

/// A signature whose derivation leaves item ranks unknown: an ambiguous split.
#[derive(Debug, PartialEq, Eq)]
pub struct Underived<N> {
    /// Each argument that keeps a segment of unknown rank, named or anonymous, with the rank
    /// variables of its segments whose rank stays unknown, in source order.
    pub args: Vec<(usize, Vec<N>)>,
}

impl Test {
    /// The test in source terms, with `params` naming the arguments: `dim(arr) >= shape(idx)[0]`.
    pub fn display(&self, params: &[Ustr]) -> String {
        match self {
            Test::RankEq(a, l) => format!("dim({}) == {}", params[*a], l.display(params)),
            Test::RankGe(a, l) => format!("dim({}) >= {}", params[*a], l.display(params)),
            Test::ExtentEq { arg, axis, value } => {
                let extent = Measure::Extent(*arg, axis.clone());
                format!("{} == {value}", extent.number(params))
            }
            Test::EqualNum(x, y) => format!("{} == {}", x.number(params), y.number(params)),
            Test::EqualVec(x, y) => format!("{} == {}", x.shape(params), y.shape(params)),
            Test::LenGe(l, k) => format!("{} >= {k}", l.display(params)),
        }
    }
}

impl Measure {
    /// The measure read as a number, in source terms.
    fn number(&self, params: &[Ustr]) -> String {
        match self {
            Measure::Rank(a) => format!("dim({})", params[*a]),
            Measure::Extent(a, r) => format!("shape({})[{}]", params[*a], r.display(*a, params)),
            Measure::Segment { arg, start, end } if start.is_front_zero() => {
                end.display(*arg, params)
            }
            Measure::Segment { arg, start, end } => format!(
                "{} - {}",
                end.display(*arg, params),
                parenthesised(start.display(*arg, params))
            ),
            Measure::Value(a) => params[*a].to_string(),
            Measure::Elems(a) => format!("shape({})[0]", params[*a]),
        }
    }

    /// A segment read as a shape, in source terms: `shape(a)[1..dim(a) - 1]`.
    fn shape(&self, params: &[Ustr]) -> String {
        match self {
            Measure::Segment { arg, start, end } if start.is_front_zero() && end.is_back_zero() => {
                format!("shape({})", params[*arg])
            }
            Measure::Segment { arg, start, end } => format!(
                "shape({})[{}..{}]",
                params[*arg],
                start.display(*arg, params),
                end.display(*arg, params)
            ),
            Measure::Elems(a) => params[*a].to_string(),
            m => m.number(params),
        }
    }
}

/// `s` in parentheses when it is a sum or a difference.
fn parenthesised(s: String) -> String {
    if s.contains(' ') { format!("({s})") } else { s }
}

impl Len {
    /// The sum in source terms: `1 + shape(idx)[0]`.
    fn display(&self, params: &[Ustr]) -> String {
        let mut terms: Vec<String> = self.plus.iter().map(|m| m.number(params)).collect();
        if self.axes > 0 || terms.is_empty() {
            terms.insert(0, self.axes.to_string());
        }
        terms.join(" + ")
    }

    pub fn axes(axes: usize) -> Self {
        Len {
            axes,
            plus: Vec::new(),
        }
    }

    /// The value of `m`, read as a number.
    fn of(m: Measure) -> Self {
        Len {
            axes: 0,
            plus: vec![m],
        }
    }

    fn add(&self, other: &Len) -> Len {
        let mut plus = self.plus.clone();
        plus.extend(other.plus.iter().cloned());
        Len {
            axes: self.axes + other.axes,
            plus,
        }
    }
}

impl AxisRef {
    fn len(&self) -> &Len {
        match self {
            AxisRef::Front(l) | AxisRef::Back(l) => l,
        }
    }

    pub fn is_front_zero(&self) -> bool {
        *self == AxisRef::Front(Len::default())
    }

    pub fn is_back_zero(&self) -> bool {
        *self == AxisRef::Back(Len::default())
    }

    /// The boundary of argument `arg` as an index in source terms: `1`, `dim(a) - 1`.
    fn display(&self, arg: usize, params: &[Ustr]) -> String {
        match self {
            AxisRef::Front(l) => l.display(params),
            AxisRef::Back(_) if self.is_back_zero() => format!("dim({})", params[arg]),
            AxisRef::Back(l) => format!(
                "dim({}) - {}",
                params[arg],
                parenthesised(l.display(params))
            ),
        }
    }
}

/// How an occurrence uses its pattern variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Extent,
    /// A segment's rank.
    Rank,
    /// A segment's shape.
    Shape,
}

/// How a type misuses a name. The message completes a sentence such as "parameter `n` is used
/// as"; it derives `Error` only for its `Display`.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum Misuse {
    /// As an extent, but the variable is not a scalar.
    #[error("an extent but is not a scalar")]
    Extent,
    /// As a segment's shape, but the variable is not a vector.
    #[error("a shape but is not a vector")]
    Shape,
    /// As a segment's rank, but the variable is not a scalar.
    #[error("a rank but is not a scalar")]
    Rank,
    /// As an extent, but the variable's base type is not `usize`.
    #[error("an extent but is not `usize`")]
    ExtentNotUsize,
    /// As a segment's shape, but the variable's base type is not `usize`.
    #[error("a shape but is not `usize`")]
    ShapeNotUsize,
    /// As a segment's rank, but the variable's base type is not `usize`.
    #[error("a rank but is not `usize`")]
    RankNotUsize,
}

/// The pattern variables a type names, in order, with repeats, each with its use.
pub fn pattern_uses<N: Copy>(ty: &Type<N>) -> impl Iterator<Item = (N, Use)> + '_ {
    ty.shape.0.iter().flat_map(|axis| match axis {
        AxisPattern::Extent(Extent::Var(len)) => vec![(*len, Use::Extent)],
        AxisPattern::Extent(Extent::Const(_) | Extent::Any) => vec![],
        AxisPattern::Segment { rank, shp } => {
            let dim = match rank {
                Rank::Var { name, .. } => *name,
                Rank::Const(_) => None,
            };
            let dim = dim.map(|d| (d, Use::Rank));
            dim.into_iter()
                .chain(shp.map(|s| (s, Use::Shape)))
                .collect()
        }
    })
}

/// The derivation of a signature with parameters `params` (name and declared type), or why it
/// has none.
pub fn derive<N: Clone + Eq + Hash>(
    params: &[(N, &Type<N>)],
) -> Result<Derivation<N>, DeriveError<N>> {
    let items: Vec<_> = params.iter().map(|(_, ty)| &ty.shape.0[..]).collect();
    let uses = uses(&items);
    let clashes: Vec<N> = (uses.iter())
        .filter(|(_, (num, shape))| *num && *shape)
        .map(|(v, _)| v.clone())
        .collect();
    if clashes.is_empty() {
        let misfits = misfits(params, &uses);
        if !misfits.is_empty() {
            return Err(DeriveError::Value(misfits));
        }
    }
    let values = (params.iter())
        .map(|(name, _)| uses.get(name).map(|&(_, shape)| (name.clone(), shape)))
        .collect();
    let mut s = State::new(items, values);
    loop {
        let mut changed = false;
        for arg in 0..s.items.len() {
            changed |= s.step(arg);
        }
        if !changed {
            break;
        }
    }
    match (s.finish(), clashes.is_empty()) {
        (Ok(d), true) => Ok(d),
        (Err(u), true) => Err(DeriveError::Underived(u)),
        (d, false) => Err(DeriveError::Clash {
            names: clashes,
            underived: d.err(),
        }),
    }
}

/// Per name in `items`, in source order: whether it is used as a number, and as a shape.
fn uses<N: Clone + Eq + Hash>(items: &[&[AxisPattern<N>]]) -> IndexMap<N, (bool, bool)> {
    let mut uses: IndexMap<N, (bool, bool)> = IndexMap::new();
    for item in items.iter().flat_map(|items| items.iter()) {
        match item {
            AxisPattern::Extent(Extent::Var(v)) => uses.entry(v.clone()).or_default().0 = true,
            AxisPattern::Extent(_) => {}
            AxisPattern::Segment { rank, shp } => {
                if let Rank::Var { name: Some(r), .. } = rank {
                    uses.entry(r.clone()).or_default().0 = true;
                }
                if let Some(s) = shp {
                    uses.entry(s.clone()).or_default().1 = true;
                }
            }
        }
    }
    uses
}

/// The parameters used in a pattern (`used`, from `uses`) whose type does not fit the use:
/// a number must be a `usize` scalar, a shape a `usize` vector (one extent axis, or one segment
/// of rank 1), and no parameter may occur in its own pattern. Assumes no clash.
fn misfits<N: Clone + Eq + Hash>(
    params: &[(N, &Type<N>)],
    used: &IndexMap<N, (bool, bool)>,
) -> Vec<N> {
    let mut misfits = Vec::new();
    for (name, ty) in params {
        let Some(&(_, shape)) = used.get(name) else {
            continue;
        };
        let fits = match &ty.shape.0[..] {
            [] => !shape,
            _ => shape && ty.get_vector().is_some(),
        };
        let own = uses(&[&ty.shape.0[..]]).contains_key(name);
        if ty.base != BaseType::Usize || !fits || own {
            misfits.push(name.clone());
        }
    }
    misfits
}

/// The fixpoint's state (see the module doc).
struct State<'a, N> {
    items: Vec<&'a [AxisPattern<N>]>,
    /// Each rank variable's minimum: the largest bound on any of its occurrences.
    mins: HashMap<N, usize>,
    d: Derivation<N>,
    /// Per argument: whether its rank test is emitted.
    ranked: Vec<bool>,
    /// Per argument: the number of items placed from the front, and their total rank.
    front: Vec<(usize, Len)>,
    /// Per argument: if it is a parameter used in a pattern, its name and whether it is used as
    /// a shape (rule 1).
    values: Vec<Option<(N, bool)>>,
}

impl<'a, N: Clone + Eq + Hash> State<'a, N> {
    fn new(items: Vec<&'a [AxisPattern<N>]>, values: Vec<Option<(N, bool)>>) -> Self {
        let mut mins = HashMap::new();
        for item in items.iter().flat_map(|items| items.iter()) {
            if let AxisPattern::Segment {
                rank: Rank::Var { name: Some(r), min },
                ..
            } = item
            {
                let m = mins.entry(r.clone()).or_insert(0);
                *m = (*m).max(*min);
            }
        }
        State {
            ranked: vec![false; items.len()],
            front: vec![(0, Len::default()); items.len()],
            items,
            mins,
            values,
            d: Derivation {
                defs: IndexMap::new(),
                occurrences: IndexMap::new(),
                tests: Vec::new(),
            },
        }
    }

    /// The derivation, or `Underived` if an argument has no rank test.
    fn finish(self) -> Result<Derivation<N>, Underived<N>> {
        let mut args = Vec::new();
        for arg in (0..self.items.len()).filter(|&a| !self.ranked[a]) {
            let mut vars = Vec::new();
            for item in &self.items[arg][self.front[arg].0..] {
                if let AxisPattern::Segment {
                    rank: Rank::Var { name: Some(r), .. },
                    ..
                } = item
                    && self.rank(item).is_none()
                    && !vars.contains(r)
                {
                    vars.push(r.clone());
                }
            }
            args.push((arg, vars));
        }
        if args.is_empty() {
            return Ok(self.d);
        }
        Err(Underived { args })
    }

    /// The minimum of rank variable `v`.
    fn min(&self, v: &N) -> usize {
        self.mins.get(v).copied().unwrap_or(0)
    }

    /// The number of axes `item` covers, if derived yet.
    fn rank(&self, item: &AxisPattern<N>) -> Option<Len> {
        match item {
            AxisPattern::Segment {
                rank: Rank::Var { name, .. },
                shp,
            } => {
                let def = (name.as_ref().and_then(|r| self.d.defs.get(r)))
                    .or_else(|| shp.as_ref().and_then(|s| self.d.defs.get(s)))?;
                Some(Len::of(def.clone()))
            }
            _ => item.rank().map(Len::axes),
        }
    }

    /// One pass over argument `arg`: places its items from the front while their ranks are
    /// known, then all of them if one is left to subtract. Returns whether anything changed.
    fn step(&mut self, arg: usize) -> bool {
        if self.ranked[arg] {
            return false;
        }
        let items = self.items[arg];
        let (placed, mut front) = self.front[arg].clone();
        let mut i = placed;
        let mut pending = Vec::new();
        while let Some(len) = items.get(i).and_then(|item| self.rank(item)) {
            let end = front.add(&len);
            let (start, end_ref) = (AxisRef::Front(front), AxisRef::Front(end.clone()));
            self.place(arg, &items[i], start, end_ref, &len, &mut pending);
            front = end;
            i += 1;
        }
        let rank_test = if i == items.len() {
            Some(Test::RankEq(arg, front.clone()))
        } else {
            self.subtract(arg, i, &front, &mut pending)
        };
        let changed = i > placed || rank_test.is_some();
        self.front[arg] = (i, front);
        if let Some(t) = rank_test {
            self.emit(t);
            self.ranked[arg] = true;
            self.value(arg, &mut pending);
        }
        for t in pending {
            self.emit(t);
        }
        changed
    }

    /// If `items[i]` is the only item of `arg` from `i` on with an unknown rank, places it as
    /// the subtracted segment after `front` and the rest at `Back` boundaries, and returns the
    /// argument's `RankGe`.
    fn subtract(
        &mut self,
        arg: usize,
        i: usize,
        front: &Len,
        pending: &mut Vec<Test>,
    ) -> Option<Test> {
        let items = self.items[arg];
        // The ranks right of `items[i]`, taken before placing it can define more of them, and
        // `backs[k]`: the total rank of the last `k` items.
        let lens: Vec<Len> = (items[i + 1..].iter())
            .map(|item| self.rank(item))
            .collect::<Option<_>>()?;
        let mut backs = vec![Len::default()];
        for len in lens.iter().rev() {
            backs.push(backs.last().unwrap().add(len));
        }
        let right = backs.pop().unwrap();
        let AxisPattern::Segment {
            rank: Rank::Var { name, min },
            ..
        } = &items[i]
        else {
            unreachable!("only a segment of variable rank has an unknown rank");
        };
        let min = name.as_ref().map_or(*min, |r| self.min(r));
        let rank_test = Test::RankGe(arg, front.add(&right).add(&Len::axes(min)));
        let (start, end) = (AxisRef::Front(front.clone()), AxisRef::Back(right.clone()));
        self.place_subtracted(arg, &items[i], start, end, pending);
        let mut start = right;
        for (item, len) in items[i + 1..].iter().zip(&lens) {
            let end = backs.pop().unwrap();
            let (s, e) = (AxisRef::Back(start), AxisRef::Back(end.clone()));
            self.place(arg, item, s, e, len, pending);
            start = end;
        }
        Some(rank_test)
    }

    /// Places `item` of `arg` between `start` and `end`; `len` is its rank.
    fn place(
        &mut self,
        arg: usize,
        item: &AxisPattern<N>,
        start: AxisRef,
        end: AxisRef,
        len: &Len,
        pending: &mut Vec<Test>,
    ) {
        match item {
            AxisPattern::Extent(Extent::Const(value)) => pending.push(Test::ExtentEq {
                arg,
                axis: start,
                value: *value,
            }),
            AxisPattern::Extent(Extent::Var(v)) => {
                self.occurrence(v, Measure::Extent(arg, start), Use::Extent, pending)
            }
            AxisPattern::Extent(Extent::Any) => {}
            AxisPattern::Segment { rank, shp } => {
                let seg = Measure::Segment { arg, start, end };
                match rank {
                    Rank::Var { name: Some(r), .. } => {
                        self.occurrence(r, seg.clone(), Use::Rank, pending)
                    }
                    // A named rank's bound follows its definition; an anonymous one has none.
                    Rank::Var { name: None, min } if *min > 0 => {
                        pending.push(Test::LenGe(len.clone(), *min))
                    }
                    _ => {}
                }
                if let Some(s) = shp {
                    self.occurrence(s, seg, Use::Shape, pending);
                }
            }
        }
    }

    /// Places the subtracted segment `item` of `arg`. Its rank variable is not defined yet, so
    /// this defines it, as `Rank(arg)` when the segment is the whole argument.
    fn place_subtracted(
        &mut self,
        arg: usize,
        item: &AxisPattern<N>,
        start: AxisRef,
        end: AxisRef,
        pending: &mut Vec<Test>,
    ) {
        let AxisPattern::Segment { rank, shp } = item else {
            unreachable!("the subtracted item is a segment");
        };
        let whole = start.is_front_zero() && end.is_back_zero();
        let seg = Measure::Segment { arg, start, end };
        if let Rank::Var { name: Some(r), .. } = rank {
            let rank = if whole {
                Measure::Rank(arg)
            } else {
                seg.clone()
            };
            self.d.defs.insert(r.clone(), rank.clone());
            self.d.occurrences.entry(r.clone()).or_default().push(rank);
        }
        if let Some(s) = shp {
            self.occurrence(s, seg, Use::Shape, pending);
        }
    }

    /// An occurrence of `v` measuring `m`: its definition if it is the first, else a test
    /// chosen by `how` (none for a rank, see the module doc).
    fn occurrence(&mut self, v: &N, m: Measure, how: Use, pending: &mut Vec<Test>) {
        self.d
            .occurrences
            .entry(v.clone())
            .or_default()
            .push(m.clone());
        match (self.d.defs.get(v), how) {
            // The segment's length is the definition by construction (`State::rank`); a shape
            // of another length fails the `EqualVec` on its shape variable.
            (Some(_), Use::Rank) => {}
            (Some(def), Use::Extent) => pending.push(Test::EqualNum(def.clone(), m)),
            (Some(def), Use::Shape) => pending.push(Test::EqualVec(def.clone(), m)),
            (None, _) => {
                let min = self.min(v);
                if min > 0 && how != Use::Shape {
                    pending.push(Test::LenGe(Len::of(m.clone()), min));
                }
                self.d.defs.insert(v.clone(), m);
            }
        }
    }

    /// Rule 1, once the rank test of `arg` is emitted: a parameter used in a pattern is an
    /// occurrence of its own name, measured by its value, so its data is read only after the
    /// rank test.
    fn value(&mut self, arg: usize, pending: &mut Vec<Test>) {
        let Some((name, shape)) = self.values[arg].clone() else {
            return;
        };
        let (m, how) = if shape {
            (Measure::Elems(arg), Use::Shape)
        } else {
            (Measure::Value(arg), Use::Extent)
        };
        self.occurrence(&name, m, how, pending);
    }

    /// Emits `t` after the guards its reads need, unless an identical test is emitted already.
    fn emit(&mut self, t: Test) {
        if self.d.tests.contains(&t) {
            return;
        }
        let reads = match &t {
            Test::RankEq(_, l) | Test::RankGe(_, l) | Test::LenGe(l, _) => l.plus.clone(),
            Test::ExtentEq { arg, axis, .. } => vec![Measure::Extent(*arg, axis.clone())],
            Test::EqualNum(x, y) | Test::EqualVec(x, y) => vec![x.clone(), y.clone()],
        };
        for m in &reads {
            self.guard(m);
        }
        self.d.tests.push(t);
    }

    /// Emits a `RankGe` guard on the axes `m` reads, and on those its boundaries read, when
    /// their argument has no rank test yet.
    fn guard(&mut self, m: &Measure) {
        let bounds = match m {
            Measure::Rank(_) | Measure::Value(_) | Measure::Elems(_) => vec![],
            Measure::Extent(_, axis) => vec![axis],
            Measure::Segment { start, end, .. } => vec![start, end],
        };
        for b in bounds {
            for p in &b.len().plus {
                self.guard(p);
            }
        }
        // `Rank` is always readable, a `Back` boundary exists only after the rank test, and so
        // does a value (`State::value`).
        let need = match m {
            Measure::Extent(arg, AxisRef::Front(l)) => Some((*arg, l.add(&Len::axes(1)))),
            Measure::Segment {
                arg,
                end: AxisRef::Front(l),
                ..
            } => Some((*arg, l.clone())),
            _ => None,
        };
        if let Some((arg, l)) = need
            && !self.ranked[arg]
        {
            self.emit(Test::RankGe(arg, l));
        }
    }
}

/// Evaluates tests on concrete argument shapes, as the generated code does. For unit tests.
#[cfg(test)]
pub mod eval {
    use super::{AxisRef, Len, Measure, Test};

    /// Concrete arguments: each one's shape, and the data of those a value occurrence reads.
    #[derive(Clone, Copy)]
    pub struct Args<'a> {
        pub shapes: &'a [&'a [usize]],
        pub data: &'a [&'a [usize]],
    }

    /// A measure's value on concrete arguments.
    enum Val {
        N(usize),
        Shape(Vec<usize>),
    }

    impl Val {
        /// The value as a number: a segment's number is its length.
        fn num(&self) -> usize {
            match self {
                Val::N(n) => *n,
                Val::Shape(s) => s.len(),
            }
        }
    }

    fn num(l: &Len, x: Args) -> usize {
        l.axes + l.plus.iter().map(|m| measure(m, x).num()).sum::<usize>()
    }

    fn pos(a: &AxisRef, arg: usize, x: Args) -> usize {
        match a {
            AxisRef::Front(l) => num(l, x),
            AxisRef::Back(l) => x.shapes[arg].len() - num(l, x),
        }
    }

    fn measure(m: &Measure, x: Args) -> Val {
        match m {
            Measure::Rank(a) => Val::N(x.shapes[*a].len()),
            Measure::Extent(a, r) => Val::N(x.shapes[*a][pos(r, *a, x)]),
            Measure::Segment { arg, start, end } => {
                Val::Shape(x.shapes[*arg][pos(start, *arg, x)..pos(end, *arg, x)].to_vec())
            }
            Measure::Value(a) => Val::N(x.data[*a][0]),
            Measure::Elems(a) => Val::Shape(x.data[*a].to_vec()),
        }
    }

    fn shapes_only<'a>(shapes: &'a [&'a [usize]]) -> Args<'a> {
        Args { shapes, data: &[] }
    }

    /// The value of `m` read as a number.
    pub fn number(m: &Measure, shapes: &[&[usize]]) -> usize {
        measure(m, shapes_only(shapes)).num()
    }

    /// The value of segment `m` as a shape.
    pub fn shape(m: &Measure, shapes: &[&[usize]]) -> Vec<usize> {
        match measure(m, shapes_only(shapes)) {
            Val::Shape(s) => s,
            Val::N(_) => unreachable!("a shape variable is defined by a segment"),
        }
    }

    /// Evaluates `tests` on argument shapes in order, as the generated code does.
    pub fn eval(tests: &[Test], shapes: &[&[usize]]) -> bool {
        eval_args(tests, shapes_only(shapes))
    }

    /// `eval` on arguments with data, for value occurrences.
    pub fn eval_args(tests: &[Test], x: Args) -> bool {
        tests.iter().all(|t| match t {
            Test::RankEq(a, l) => x.shapes[*a].len() == num(l, x),
            Test::RankGe(a, l) => x.shapes[*a].len() >= num(l, x),
            Test::ExtentEq { arg, axis, value } => x.shapes[*arg][pos(axis, *arg, x)] == *value,
            Test::EqualNum(p, q) => measure(p, x).num() == measure(q, x).num(),
            Test::EqualVec(p, q) => match (measure(p, x), measure(q, x)) {
                (Val::Shape(a), Val::Shape(b)) => a == b,
                _ => unreachable!("EqualVec compares two segments or parameters"),
            },
            Test::LenGe(l, k) => num(l, x) >= *k,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        eval::{Args, eval, eval_args, number, shape},
        *,
    };
    use crate::prelude::*;

    /// The number of parameters of `fn <sig> -> usize { 1 }`, and its derivation.
    fn derived(sig: &str) -> (usize, Result<Derivation<Ustr>, DeriveError<Ustr>>) {
        let src = format!("fn {sig} -> usize {{ 1 }}");
        let p = crate::parse::scanparse(&src, &Ctx::new("test")).expect("the signature parses");
        let params: Vec<_> = (p.fundefs[0].params.iter())
            .map(|param| (param.name, &param.ty))
            .collect();
        (params.len(), derive(&params))
    }

    /// The derivation of `sig`, after checking that no read in its tests is unguarded.
    fn ok(sig: &str) -> Derivation<Ustr> {
        let (args, d) = derived(sig);
        let d = d.expect("the signature derives");
        guarded(&d.tests, args);
        d
    }

    /// Evaluates `tests` on every tuple of `args` shapes of rank at most 3 with extents below 3,
    /// so an unguarded read panics (an index out of bounds or a subtraction overflow).
    fn guarded(tests: &[Test], args: usize) {
        let mut all: Vec<Vec<usize>> = vec![vec![]];
        for rank in 1..=3 {
            let start = all.len() - 3usize.pow(rank - 1);
            for s in all[start..].to_vec() {
                all.extend((0..3).map(|e| [s.clone(), vec![e]].concat()));
            }
        }
        let mut tuple = vec![0; args];
        loop {
            let shapes: Vec<&[usize]> = tuple.iter().map(|&i| &all[i][..]).collect();
            eval(tests, &shapes);
            let Some(k) = tuple.iter().position(|&i| i + 1 < all.len()) else {
                return;
            };
            tuple[k] += 1;
            tuple[..k].fill(0);
        }
    }

    fn def<'d>(d: &'d Derivation<Ustr>, v: &str) -> &'d Measure {
        let (_, m) = (d.defs.iter())
            .find(|(n, _)| n.as_str() == v)
            .unwrap_or_else(|| panic!("`{v}` is defined"));
        m
    }

    /// Each underived argument of `sig` with its underived rank variables.
    fn underived(sig: &str) -> Vec<(usize, Vec<&'static str>)> {
        match derived(sig).1 {
            Err(DeriveError::Underived(u)) => (u.args.into_iter())
                .map(|(arg, vars)| (arg, vars.iter().map(|v| v.as_str()).collect()))
                .collect(),
            other => panic!("`{sig}` is an ambiguous split, not {other:?}"),
        }
    }

    fn misfit(sig: &str) -> Vec<&'static str> {
        match derived(sig).1 {
            Err(DeriveError::Value(vars)) => vars.iter().map(|v| v.as_str()).collect(),
            other => panic!("`{sig}` misuses a parameter, not {other:?}"),
        }
    }

    fn clash(sig: &str) -> Vec<&'static str> {
        match derived(sig).1 {
            Err(DeriveError::Clash {
                names,
                underived: None,
            }) => names.iter().map(|v| v.as_str()).collect(),
            other => panic!("`{sig}` is a clash, not {other:?}"),
        }
    }

    #[test]
    fn sel_rows() {
        let d = ok("sel(usize[o] idx, i32[o:oshp, i:ishp] arr)");
        let rows: [(
            &[usize],
            &[usize],
            Option<(usize, &[usize], usize, &[usize])>,
        ); 4] = [
            (&[1], &[2, 2], Some((1, &[2], 1, &[2]))),
            (&[0], &[2, 3], Some((0, &[], 2, &[2, 3]))),
            (&[2], &[2, 2], Some((2, &[2, 2], 0, &[]))),
            (&[3], &[2, 2], None),
        ];
        for (idx, arr, want) in rows {
            let shapes = [idx, arr];
            assert_eq!(eval(&d.tests, &shapes), want.is_some(), "{idx:?} {arr:?}");
            if let Some((o, oshp, i, ishp)) = want {
                assert_eq!(number(def(&d, "o"), &shapes), o);
                assert_eq!(shape(def(&d, "oshp"), &shapes), oshp);
                assert_eq!(number(def(&d, "i"), &shapes), i);
                assert_eq!(shape(def(&d, "ishp"), &shapes), ishp);
            }
        }
    }

    /// `n` is an extent and a rank.
    #[test]
    fn f_rows() {
        let d = ok("f(i32[5, n, n:shp] v)");
        let rows: [(&[usize], Option<(usize, &[usize])>); 5] = [
            (&[5, 0], Some((0, &[]))),
            (&[5, 1, 42], Some((1, &[42]))),
            (&[5, 4, 1, 2, 3, 4], Some((4, &[1, 2, 3, 4]))),
            (&[5, 2, 7], None),
            (&[4, 1, 7], None),
        ];
        for (v, want) in rows {
            assert_eq!(eval(&d.tests, &[v]), want.is_some(), "{v:?}");
            if let Some((n, shp)) = want {
                assert_eq!(number(def(&d, "n"), &[v]), n);
                assert_eq!(shape(def(&d, "shp"), &[v]), shp);
            }
        }
    }

    /// `n` comes from the subtraction and is checked against the last extent.
    #[test]
    fn g_subtracts_then_checks() {
        let d = ok("g(i32[n:shp, n] a)");
        assert!(matches!(def(&d, "n"), Measure::Segment { .. }));
        assert!(eval(&d.tests, &[&[7, 1]]));
        assert!(eval(&d.tests, &[&[2, 3, 2]]));
        assert!(eval(&d.tests, &[&[0]]));
        assert!(!eval(&d.tests, &[&[2, 3, 3]]));
        assert!(!eval(&d.tests, &[&[]]));
        assert_eq!(shape(def(&d, "shp"), &[&[2, 3, 2]]), [2, 3]);
    }

    /// `d1` comes from the later argument `b`, in a second pass.
    #[test]
    fn h_derives_from_a_later_argument() {
        let d = ok("h(i32[d1:s1, d2:s2] a, usize[d1] b)");
        let shapes: [&[usize]; 2] = [&[2, 3, 4], &[1]];
        assert!(eval(&d.tests, &shapes));
        assert_eq!(shape(def(&d, "s1"), &shapes), [2]);
        assert_eq!(number(def(&d, "d2"), &shapes), 2);
        assert_eq!(shape(def(&d, "s2"), &shapes), [3, 4]);
        assert!(!eval(&d.tests, &[&[2, 3, 4], &[4]]));
    }

    #[test]
    fn anonymous_segments() {
        let e = ok("e(i32[_:_] a)");
        assert!(eval(&e.tests, &[&[]]));
        assert!(eval(&e.tests, &[&[2, 3]]));
        let p = ok("p(i32[_>0:_] a)");
        assert!(!eval(&p.tests, &[&[]]));
        assert!(eval(&p.tests, &[&[3]]));
    }

    /// The bound on one occurrence applies to `d`, also when written on the second one. `derive`
    /// accepts such a signature on its own, although `typepattern::validate` rejects it.
    #[test]
    fn bound_applies_to_the_variable() {
        for sig in [
            "bnd(i32[d>0:s] a, i32[d:t] b)",
            "bnd(i32[d:t] a, i32[d>0:s] b)",
        ] {
            let d = ok(sig);
            assert!(!eval(&d.tests, &[&[], &[]]), "{sig}");
            assert!(eval(&d.tests, &[&[2], &[5]]), "{sig}");
            assert!(!eval(&d.tests, &[&[2], &[]]), "{sig}");
        }
    }

    /// A non-subtracted anonymous segment with a bound gets `LenGe` on its rank, here
    /// `len(v)` with `v` of length 0.
    #[test]
    fn bound_on_a_placed_anonymous_segment() {
        let d = ok("foo(i32[_:v] b, i32[_>0:v] a)");
        assert!(d.tests.iter().any(|t| matches!(t, Test::LenGe(..))));
        assert!(!eval(&d.tests, &[&[], &[]]));
        assert!(eval(&d.tests, &[&[2], &[2]]));
    }

    #[test]
    fn same_lengths() {
        let d = ok("same(i32[n] a, i32[n] b)");
        assert!(!eval(&d.tests, &[&[3], &[4]]));
        assert!(eval(&d.tests, &[&[3], &[3]]));
    }

    /// `q` is the length of `s`; `EqualVec` compares shapes of possibly unequal lengths.
    #[test]
    fn equal_vec_of_unequal_lengths() {
        let d = ok("foo(i32[r:s] a, i32[q:s] b, usize[q] c)");
        assert!(eval(&d.tests, &[&[2, 3], &[2, 3], &[2]]));
        assert!(!eval(&d.tests, &[&[2, 3], &[2, 3, 1], &[3]]));
        assert!(!eval(&d.tests, &[&[2, 3], &[2, 3], &[3]]));
        let seg = |arg, end| Measure::Segment {
            arg,
            start: AxisRef::Front(Len::default()),
            end: AxisRef::Back(Len::axes(end)),
        };
        assert!(!eval(
            &[Test::EqualVec(seg(0, 0), seg(1, 0))],
            &[&[2], &[2, 3]]
        ));
    }

    #[test]
    fn ambiguous_splits_are_underived() {
        assert_eq!(underived("k(i32[d1:s1, d2:s2] a)"), [(0, vec!["d1", "d2"])]);
        assert_eq!(underived("m(i32[d:s, d:t] a)"), [(0, vec!["d"])]);
        assert_eq!(underived("foo(i32[_:_, _:_] a)"), [(0, vec![])]);
        // Positions count from the front until a segment is subtracted.
        assert_eq!(underived("foo(i32[d:s, n:t, n] a)"), [(0, vec!["d", "n"])]);
        // Each argument names only its own variables.
        assert_eq!(
            underived("foo(i32[d1:s1, d2:s2] a, usize b, i32[e1:t1, e2:t2] c)"),
            [(0, vec!["d1", "d2"]), (2, vec!["e1", "e2"])]
        );
    }

    /// A shape variable repeated as a whole argument gives `EqualVec`, which is false for
    /// shapes of unequal lengths.
    #[test]
    fn repeated_shape_is_equal_vec() {
        let t = ok("foo(i32[d:s] a, i32[e:s] b)").tests;
        assert!(matches!(t.last(), Some(Test::EqualVec(..))));
        assert!(eval(&t, &[&[2, 3], &[2, 3]]));
        assert!(!eval(&t, &[&[2, 3], &[2, 3, 1]]));
        assert!(!eval(&t, &[&[2, 3], &[2]]));
    }

    /// A rank variable repeated as an extent is compared as a number.
    #[test]
    fn rank_repeated_as_extent_is_equal_num() {
        let t = ok("foo(i32[d:s] a, i32[d] b)").tests;
        assert!(matches!(t.last(), Some(Test::EqualNum(..))));
        assert!(eval(&t, &[&[4, 5], &[2]]));
        assert!(!eval(&t, &[&[4, 5], &[3]]));
    }

    /// A name used as a number and as a shape is a `Clash`, in either order and also within
    /// one segment.
    #[test]
    fn number_and_shape_clash() {
        assert_eq!(clash("c(i32[n] a, i32[_:n] b)"), ["n"]);
        assert_eq!(clash("c(i32[_:n] a, i32[n] b)"), ["n"]);
        assert_eq!(clash("c(i32[d:s] a, i32[s:t] b)"), ["s"]);
        assert_eq!(clash("c(i32[n:n] a)"), ["n"]);
    }

    /// A clash is reported together with an ambiguous split elsewhere in the signature.
    #[test]
    fn clash_with_underived() {
        let sig = "f(i32[d1:s1, d2:s2] a, i32[n] b, i32[_:n] c)";
        match derived(sig).1 {
            Err(DeriveError::Clash {
                names,
                underived: Some(u),
            }) => {
                assert_eq!(names, [Ustr::from("n")]);
                assert_eq!(u.args, [(0, vec![Ustr::from("d1"), Ustr::from("d2")])]);
            }
            other => panic!("`{sig}` is a clash and an ambiguous split, not {other:?}"),
        }
    }

    /// A named rank's bound is tested once, after its definition.
    #[test]
    fn named_bound_is_tested_once() {
        let d = ok("bnd(i32[d>0:s] a, i32[d>0:t] b)");
        let bounds = d
            .tests
            .iter()
            .filter(|t| matches!(t, Test::LenGe(..)))
            .count();
        assert_eq!(bounds, 0, "the subtracted segment's RankGe holds the bound");
        let d = ok("bnd(usize[d] v, i32[d>0:s] a)");
        let bounds = d
            .tests
            .iter()
            .filter(|t| matches!(t, Test::LenGe(..)))
            .count();
        assert_eq!(bounds, 1);
        assert!(!eval(&d.tests, &[&[0], &[]]));
        assert!(eval(&d.tests, &[&[1], &[4]]));
    }

    /// Every `Value` or `Elems` read in `tests` comes after the rank test of its argument.
    fn values_after_rank_tests(tests: &[Test]) {
        fn values(m: &Measure, out: &mut Vec<usize>) {
            let lens = match m {
                Measure::Value(a) | Measure::Elems(a) => return out.push(*a),
                Measure::Rank(_) => vec![],
                Measure::Extent(_, r) => vec![r.len()],
                Measure::Segment { start, end, .. } => vec![start.len(), end.len()],
            };
            for m in lens.into_iter().flat_map(|l| &l.plus) {
                values(m, out);
            }
        }
        for (i, t) in tests.iter().enumerate() {
            let mut read = Vec::new();
            match t {
                Test::RankEq(_, l) | Test::RankGe(_, l) | Test::LenGe(l, _) => {
                    l.plus.iter().for_each(|m| values(m, &mut read))
                }
                Test::ExtentEq { axis, .. } => {
                    axis.len().plus.iter().for_each(|m| values(m, &mut read))
                }
                Test::EqualNum(x, y) | Test::EqualVec(x, y) => {
                    values(x, &mut read);
                    values(y, &mut read);
                }
            }
            for a in read {
                assert!(
                    tests[..i]
                        .iter()
                        .any(|t| matches!(t, Test::RankEq(b, _) if *b == a)),
                    "{t:?} reads argument {a} before its rank test in {tests:?}"
                );
            }
        }
    }

    /// `eval` on arguments with shapes `shapes` and data `data`.
    fn eval_data(tests: &[Test], shapes: &[&[usize]], data: &[&[usize]]) -> bool {
        eval_args(tests, Args { shapes, data })
    }

    /// `ok` for a signature with value occurrences: `guarded` needs no data.
    fn ok_values(sig: &str) -> Derivation<Ustr> {
        let d = derived(sig).1.expect("the signature derives");
        values_after_rank_tests(&d.tests);
        d
    }

    /// Rule 1: `n` is the value of the parameter `n`.
    #[test]
    fn r_value_occurrence() {
        let d = ok_values("r(usize n, i32[n] a)");
        assert_eq!(*def(&d, "n"), Measure::Value(0));
        let shapes: [&[usize]; 2] = [&[], &[3]];
        let run = |n: usize| eval_data(&d.tests, &shapes, &[&[n], &[]]);
        assert!(run(3));
        assert!(!run(2));
    }

    /// Rule 1: `shp` is the elements of the parameter `shp`, and its length `k` is an extent.
    #[test]
    fn t_value_occurrence() {
        let d = ok_values("t(usize[k] shp, i32[k:shp, _:_] a)");
        assert_eq!(*def(&d, "shp"), Measure::Elems(0));
        assert_eq!(
            *def(&d, "k"),
            Measure::Extent(0, AxisRef::Front(Len::default()))
        );
        let run = |a: &[usize]| eval_data(&d.tests, &[&[2], a], &[&[2, 3], &[]]);
        assert!(run(&[2, 3]));
        assert!(run(&[2, 3, 7]));
        assert!(!run(&[3, 2]));
        assert!(!run(&[2]));
    }

    /// A value occurrence after the name's definition is checked against it, and is read only
    /// after its argument's rank test, also when that argument comes last.
    #[test]
    fn value_occurrence_after_the_definition() {
        let d = ok_values("foo(i32[n:s] a, usize n)");
        assert_eq!(*def(&d, "n"), Measure::Rank(0));
        assert!(matches!(
            d.tests.last(),
            Some(Test::EqualNum(_, Measure::Value(1)))
        ));
        let shapes: [&[usize]; 2] = [&[4, 5], &[]];
        assert!(eval_data(&d.tests, &shapes, &[&[], &[2]]));
        assert!(!eval_data(&d.tests, &shapes, &[&[], &[1]]));
        ok_values("foo(i32[d:s, n:t] a, usize n)");
        ok_values("foo(i32[_:v] a, usize[k] v)");
    }

    /// A parameter in its own pattern, or whose type does not fit its use, is a `Value`
    /// error, so no value is read from data of another type.
    #[test]
    fn misfit_value_parameters() {
        assert_eq!(misfit("foo(usize[n] n)"), ["n"]);
        assert_eq!(misfit("foo(usize[3] v, i32[v] a)"), ["v"]);
        assert_eq!(misfit("foo(usize[_:_] v, i32[_:v] a)"), ["v"]);
        assert_eq!(misfit("foo(f32 n, i32[n] a)"), ["n"]);
        assert_eq!(
            misfit("foo(usize[n] a, i32[a, n] b, i32 c, i32[c] d)"),
            ["a", "c"]
        );
        ok_values("foo(usize[1:s] v, i32[_:v] a)");
    }

    /// A bound on a parameter used as a rank is tested on its value.
    #[test]
    fn bound_on_a_value_occurrence() {
        let d = ok_values("foo(usize n, i32[n>0:s] a)");
        let shapes: [&[usize]; 2] = [&[], &[]];
        assert!(!eval_data(&d.tests, &shapes, &[&[0], &[]]));
    }
}
