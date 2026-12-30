//! The typing and dispatch rules, independent of the invariant, so a later phase can apply
//! them again on `Program<Typed>`.
//!
//! - `type_of` types every expression except `Call`, `Fold` and `While`, from its operands' types.
//! - `bind` evaluates a UDF's `derive` tests on the argument types (static matching).
//!   `can_match` and `surely_matches` read the result, and `failure` names the first test
//!   proven false. `resolve` picks a `Callee` from a family with them, and
//!   `type_of_call` types the call by substituting the bindings into the UDF's return type.
//! - `join` is the least precise common type, used for conditionals, dispatch wrappers and a
//!   fold's accumulator; `meet_type` is the most precise one, used for comprehension cells
//!   and literal elements; `provably_differs` tells when two types cannot be one.
//! - `fold_cells` splits a folded array into cells of the neutral element's rank, typing a cell
//!   and telling whether the split is proven, for `typecheck::type_infer` and again for
//!   `codegen::llvm`'s cells.
//! - `satisfies` proves a body annotation, and, after `erase_pattern_vars`, a declared return
//!   type that is a scalar or whose body has a known rank. For any other body of unknown rank,
//!   `may_have_rank` only tells whether it can have the return type's rank. `contradicts` finds
//!   what both leave open: a pattern variable, constant or minimum rank of the return type that
//!   the body's type shows to be something else.
//!   `refines` proves a `while`'s `update` keeps its state type.
//!
//! ## Binding
//!
//! `bind` runs the callee's derivation (`common::derivation`), so static matching and the
//! run-time checks of `dispatch_plan` test the same conditions. A measure evaluates to a number
//! or a shape in the caller's space: a constant, a caller pattern variable, or `_`, with a lower
//! bound for an unknown rank. An argument's rank comes from its type (exact, or a minimum), its
//! extents from the axes before its first segment of unknown rank and after its last one. A
//! boundary is a constant count, from the front when the rank is known; a front boundary at the
//! argument's own `dim` is its end.
//!
//! A value occurrence reads what the caller knows of the argument (`Arg`, from `Defs`): `Value`
//! is a `usize` constant, a caller pattern variable, or `_`, and `Elems` the elements of an
//! array literal, each read the same way; as a number, `Elems` is the argument's length.
//!
//! Each test is true, false or unknown. Two numbers are equal when they are equal constants,
//! the same caller variable, or the same read (rank, extent or segment at the same boundaries)
//! of the same argument `VarId` (`foo(a, a)`). Two shapes are equal when they are the same read,
//! or have equal lengths and every axis is proven equal; unequal lengths or two different
//! constants on one axis are false. A sum that overflows `usize` (a large value) is false, as
//! in the back ends. `can_match` is "no test is false", `surely_matches`
//! "every test is true". Substitution gives each variable the most precise value among its
//! occurrences, which is sound because the UDF runs only when they are all equal. A parameter
//! named in the return type has its value among them: `iota(usize n) -> usize[n]` called
//! on `5` is `usize[5]`. Segments are not tracked symbolically: a caller's own segment
//! variables never reach a binding. In a substituted return type, a segment of known rank `k`
//! and unknown shape becomes `k` `_` axes, so a type has one normal form. `normal_form` puts the
//! declared parameter types and the annotations in that form too.
//!
//! `satisfies` does not derive, since an erased type (`i32[_:_,_:_]`) often has no derivation:
//! it checks the base type, a rank proven to fit, and each constant extent of the
//! annotation, read from the front of the type or, after a segment of variable rank, from its
//! back.
//!
//! ## Comprehensions
//!
//! The leading axes of a comprehension come from its partitions' upper bounds: one `_` per
//! element when some bound's type has a constant length. Given `Defs`, when every upper
//! bound is defined by an `Array`, axis `d` is the max of the `ub`s' elements `d` when all are
//! `usize` constants, that variable when all are the same pattern variable, else `_`. So
//! `[.. : iv < [n]]` is `[n]`. The cell is the meet of the partitions' bodies:
//! all cells have one shape, so each axis takes the most precise extent any body shows. The
//! elements of an array literal `[a, b]` meet the same way. Where the meet picked one extent
//! over another that is not proven equal, `codegen::llvm` checks the cells at run time.
//!
//! ## Limitations
//!
//! - Proofs are syntactic.
//! - `@shapeA` gives `usize[k]` only when the rank is known.
//! - `@modSxS` checks only the first operand's base type, like the other arithmetic
//!   primitives; it must be an integer type.
//! - The binary scalar primitives do not check that their operands share a base type,
//!   `@andSxS`, `@orSxS` and `@notS` do not check that theirs are `bool`, the arithmetic
//!   primitives (`@addSxS` .. `@modSxS`, `@negS`) do not reject `bool`s (a `bool` first
//!   operand of `@modSxS` is rejected, so only its second gets through), and no scalar
//!   primitive rejects an operand that may be an array. `codegen::llvm` asserts all four.
//! - `@reshapeVxA(shp, a)` gives `k` axes of `_` only when the length `k` of `shp` is a
//!   constant, and `_:_` otherwise; the extents are never known. The element counts are not
//!   checked here; `codegen::llvm` checks them at run time under `--checks`.
//! - `@takeSxV(n, v)` gives `T[n]` only when `Defs` shows `n` is a `usize` constant or a
//!   pattern variable, and `@dropSxV(n, v)` gives `T[m - n]` only when both `n` and `v`'s
//!   length `m` are constants; otherwise `T[_]`. A constant count above a constant length
//!   is an error; a count or length not known here is checked by `codegen::llvm` at run time
//!   under `--checks`. An operand of unknown rank is accepted, and `codegen::llvm` takes its length
//!   from its element count, so one that is not a vector at run time is not caught.

use indexmap::IndexMap;

use super::signatures::{Signature, Signatures};
use crate::common::{
    derivation::{AxisRef, Len, Measure, Misuse, Test, Use, derive},
    ty::{Never, TypePattern},
};
use crate::prelude::*;

/// Why an expression could not be typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeError {
    /// An operand's typing already failed and was reported: report nothing more.
    FromErrorOperand,
    Invalid(String),
    /// A fold's cells provably differ from its neutral element (`fold_cells`).
    CellsDiffer {
        cell: Type<VarId>,
        neutral: Type<VarId>,
    },
    /// Two bodies of a comprehension provably differ (`tensor_type`): `first` is the
    /// earlier one in source order.
    BodiesDiffer {
        first: Type<VarId>,
        other: Type<VarId>,
    },
    /// Element `index` of an array literal provably differs from the `meet_type` of the
    /// elements before it (`array_type`).
    ElementsDiffer {
        index: usize,
        earlier: Type<VarId>,
        other: Type<VarId>,
    },
}

impl TypeError {
    /// The message, with `show` naming the pattern variables of a type; `None` for
    /// `FromErrorOperand`, which was already reported.
    pub fn message(self, show: impl Fn(&Type<VarId>) -> String) -> Option<String> {
        Some(match self {
            TypeError::FromErrorOperand => return None,
            TypeError::Invalid(message) => message,
            TypeError::CellsDiffer { cell, neutral } => format!(
                "the folded array's cells ({}) differ from the neutral element ({})",
                show(&cell),
                show(&neutral)
            ),
            TypeError::BodiesDiffer { first, other } => format!(
                "the bodies of a comprehension differ in shape or base type: `{}` and `{}`",
                show(&first),
                show(&other)
            ),
            TypeError::ElementsDiffer {
                index,
                earlier,
                other,
            } => format!(
                "array element {index} differs from the earlier elements in shape or base type: `{}` and `{}`",
                show(&earlier),
                show(&other)
            ),
        })
    }
}

fn invalid(message: impl Into<String>) -> TypeError {
    TypeError::Invalid(message.into())
}

/// An operand that must be an array.
pub fn array(ty: Result<&ValueType, ()>) -> Result<&Type<VarId>, TypeError> {
    match ty {
        Err(()) => Err(TypeError::FromErrorOperand),
        Ok(ValueType::Array(ty)) => Ok(ty),
        Ok(ValueType::Tuple(_)) => Err(invalid(
            "a tuple cannot be an operand; take it apart first (`t.0`)",
        )),
    }
}

/// What `Defs` needs to know of one definition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Def {
    /// A `usize` constant.
    Usize(usize),
    /// An array literal of these elements.
    Array(Vec<VarId>),
    /// Any other expression, a parameter, an index vector, or not defined yet.
    #[default]
    Other,
}

impl Def {
    /// What `Defs` keeps of `e`.
    pub fn of<I: Inv>(e: &Expr<I>) -> Def {
        match e {
            Expr::Const(Const::Usize(k)) => Def::Usize(*k),
            Expr::Array(Array { elems }) => Def::Array(elems.clone()),
            _ => Def::Other,
        }
    }
}

/// What a fundef's variables are defined as, for the leading axes of a comprehension and
/// the values of call arguments. A mutating phase fills `defs` as it passes each `Let`, so
/// it never borrows the body.
pub struct Defs<'a> {
    pub defs: VarMap<Def>,
    /// The fundef's pattern variables: only these may appear in a type.
    pub pattern_vars: &'a IndexMap<Ustr, VarId>,
}

impl Defs<'_> {
    /// The value of `v` as an extent: a `usize` constant, a pattern variable, or `_`.
    fn extent(&self, v: VarId) -> Extent<VarId> {
        match self.defs[v] {
            Def::Usize(k) => Extent::Const(k),
            _ if self.pattern_vars.values().any(|&p| p == v) => Extent::Var(v),
            _ => Extent::Any,
        }
    }

    /// Argument `v` of type `ty`, with what its definition shows of its value.
    pub fn arg<'t>(&self, v: VarId, ty: &'t Type<VarId>) -> Arg<'t> {
        Arg {
            var: Some(v),
            ty,
            value: self.extent(v),
            elems: match &self.defs[v] {
                Def::Array(elems) => Some(elems.iter().map(|&e| self.extent(e)).collect()),
                _ => None,
            },
        }
    }
}

/// The type of `e`, given its operands' types. `ty` returns `Err(())` for an operand whose
/// typing already failed. `defs` refines a comprehension's leading axes (see `tensor_type`).
/// Panics on `Call`, `Fold` and `While`: a `Call`'s callee is opaque here, so it is typed by
/// `type_of_call` once resolved, and a `Fold` or `While` is typed by `typecheck::type_infer`
/// through its closures.
pub fn type_of<'a, I: Inv>(
    e: &Expr<I>,
    ty: impl Fn(VarId) -> Result<&'a ValueType, ()>,
    defs: Option<&Defs>,
) -> Result<ValueType, TypeError> {
    let arr = |v: VarId| array(ty(v));
    let ty = match e {
        Expr::Cond(Cond { cond, then, els }) => {
            let c = arr(*cond)?;
            if !(c.base == BaseType::Bool && c.is_definitely_scalar()) {
                return Err(invalid("a condition must be a `bool` scalar"));
            }
            let then = ty(then.ret).map_err(|()| TypeError::FromErrorOperand)?;
            let els = ty(els.ret).map_err(|()| TypeError::FromErrorOperand)?;
            return join(then, els).ok_or_else(|| {
                invalid("the branches of a conditional differ in base type or tuple arity")
            });
        }
        Expr::Call(_) | Expr::Fold(_) | Expr::While(_) => {
            panic!(
                "type_of: a Call is typed by type_of_call, a Fold or While by typecheck::type_infer"
            )
        }
        Expr::Prf(prf) => prf_type(prf, arr, defs)?,
        Expr::Intrinsic(i) => Type::scalar(i.ret.clone()),
        Expr::Tensor(t) => tensor_type(t, &ty, defs)?,
        Expr::Array(Array { elems }) => array_type(elems, arr)?,
        Expr::Const(c) => Type::scalar(c.base()),
        Expr::Tuple(Tuple { elems }) => {
            let types = elems
                .iter()
                .map(|v| match ty(*v) {
                    Err(()) => Err(TypeError::FromErrorOperand),
                    Ok(ValueType::Array(t)) => Ok(t.clone()),
                    Ok(ValueType::Tuple(_)) => Err(invalid("a tuple element cannot be a tuple")),
                })
                .collect::<Result<_, _>>()?;
            return Ok(ValueType::Tuple(types));
        }
        Expr::Proj(Proj { tuple, index }) => match ty(*tuple) {
            Err(()) => return Err(TypeError::FromErrorOperand),
            Ok(ValueType::Array(_)) => return Err(invalid("only a tuple can be projected")),
            Ok(ValueType::Tuple(types)) => match types.get(*index) {
                Some(t) => t.clone(),
                None => {
                    return Err(invalid(format!(
                        "tuple index {index} is out of range for a tuple of {} elements",
                        types.len()
                    )));
                }
            },
        },
    };
    Ok(ValueType::Array(ty))
}

fn prf_type<'a>(
    prf: &Prf<VarId>,
    arr: impl Fn(VarId) -> Result<&'a Type<VarId>, TypeError>,
    defs: Option<&Defs>,
) -> Result<Type<VarId>, TypeError> {
    let ops = prf
        .operands()
        .map(|v| arr(*v))
        .collect::<Result<Vec<_>, _>>()?;
    let a = ops[0];
    use Prf::*;
    Ok(match prf {
        DimA(_) => {
            if a.is_definitely_scalar() {
                return Err(invalid("`@dimA` expects an array, not a scalar"));
            }
            Type::scalar(BaseType::Usize)
        }
        ShapeA(_) => {
            let extent = a.rank().map_or(Extent::Any, Extent::Const);
            Type::new(BaseType::Usize, vec![AxisPattern::Extent(extent)])
        }
        SelVxA(_, _) => Type::scalar(ops[1].base.clone()),
        SetVxAxS(_, _, _) => {
            let (arr, value) = (ops[1], ops[2]);
            if a.base != BaseType::Usize
                || a.rank().is_some_and(|r| r != 1)
                || a.shape.min_rank() > 1
            {
                return Err(invalid("`@setVxAxS` expects a `usize` vector as its index"));
            }
            if !(value.base == arr.base && value.is_definitely_scalar()) {
                return Err(invalid(format!(
                    "`@setVxAxS` expects a `{}` scalar as its value",
                    arr.base
                )));
            }
            arr.clone()
        }
        ReshapeVxA(_, _) => {
            if a.rank().is_some_and(|r| r != 1) {
                return Err(invalid("`@reshapeVxA` expects a vector as its shape"));
            }
            let base = ops[1].base.clone();
            match a.vector_len() {
                Some(k) => Type::new(base, vec![AxisPattern::Extent(Extent::Any); k]),
                None => Type::new_aud(base),
            }
        }
        TakeSxV(n, _) | DropSxV(n, _) => {
            let (count, v) = (a, ops[1]);
            let name = prf.nameof();
            if !(count.base == BaseType::Usize && count.is_definitely_scalar()) {
                return Err(invalid(format!(
                    "`{name}` expects a `usize` scalar as its count"
                )));
            }
            if v.rank().is_some_and(|r| r != 1) || v.shape.min_rank() > 1 {
                return Err(invalid(format!("`{name}` expects a vector")));
            }
            let n = defs.map_or(Extent::Any, |d| d.extent(*n));
            let m = v.vector_len();
            let extent = match (prf, &n, m) {
                (_, Extent::Const(n), Some(m)) if *n > m => {
                    return Err(invalid(format!(
                        "`{name}` count {n} is above the vector length {m}"
                    )));
                }
                (TakeSxV(..), _, _) => n,
                (_, Extent::Const(n), Some(m)) => Extent::Const(m - n),
                _ => Extent::Any,
            };
            Type::new(v.base.clone(), vec![AxisPattern::Extent(extent)])
        }
        AddSxS(_, _) | SubSxS(_, _) | MulSxS(_, _) | DivSxS(_, _) | NegS(_) => {
            Type::scalar(a.base.clone())
        }
        ModSxS(_, _) => {
            use BaseType::{I32, I64, U32, U64, Usize};
            if !matches!(a.base, Usize | U32 | U64 | I32 | I64) {
                return Err(invalid("`@modSxS` expects integers"));
            }
            Type::scalar(a.base.clone())
        }
        AndSxS(_, _)
        | OrSxS(_, _)
        | LtSxS(_, _)
        | LeSxS(_, _)
        | GtSxS(_, _)
        | GeSxS(_, _)
        | EqSxS(_, _)
        | NeSxS(_, _)
        | NotS(_) => Type::scalar(BaseType::Bool),
    })
}

/// `[x, y, ..]`: one more leading axis on the `meet_type` of the elements, which must not
/// provably differ (`ElementsDiffer`). `[]` is `usize[0]`.
fn array_type<'a>(
    elems: &[VarId],
    arr: impl Fn(VarId) -> Result<&'a Type<VarId>, TypeError>,
) -> Result<Type<VarId>, TypeError> {
    let Some((first, rest)) = elems.split_first() else {
        return Ok(Type::new(
            BaseType::Usize,
            vec![AxisPattern::Extent(Extent::Const(0))],
        ));
    };
    let mut elem = arr(*first)?.clone();
    for (i, v) in rest.iter().enumerate() {
        let t = arr(*v)?;
        match meet_type(&elem, t) {
            Some(met) => elem = met,
            None => {
                return Err(TypeError::ElementsDiffer {
                    index: i + 1,
                    earlier: elem,
                    other: t.clone(),
                });
            }
        }
    }
    let mut axes = vec![AxisPattern::Extent(Extent::Const(elems.len()))];
    axes.extend(elem.shape.0);
    Ok(Type::new(elem.base, axes))
}

/// The type of the index vector of a comprehension with upper bound `ub`: a `usize` vector with
/// `ub`'s extent, or `None` when `ub` cannot be a bound (`check_bound`), which `bounds` reports.
pub fn iv_type(ub: &Type<VarId>) -> Option<Type<VarId>> {
    check_bound("upper", ub).ok()?;
    let extent = ub.vector_extent().cloned().unwrap_or(Extent::Any);
    Some(Type::new(
        BaseType::Usize,
        vec![AxisPattern::Extent(extent)],
    ))
}

/// The rank of `ty`, as written in a message, when it provably differs from 1: a known rank
/// other than 1, or a minimum rank above 1.
fn non_vector_rank(ty: &Type<VarId>) -> Option<String> {
    match ty.rank() {
        Some(r) if r != 1 => Some(format!("{r}")),
        None if ty.shape.min_rank() > 1 => Some(format!("at least {}", ty.shape.min_rank())),
        _ => None,
    }
}

/// Why a body variable of type `ty` does not fit the use `used` in the return type. A tuple
/// never fits, and a rank that is not known does.
pub fn body_var_misuse(ty: &ValueType, used: Use) -> Option<Misuse> {
    let (wrong_rank, not_usize) = match used {
        Use::Extent => (Misuse::Extent, Misuse::ExtentNotUsize),
        Use::Rank => (Misuse::Rank, Misuse::RankNotUsize),
        Use::Shape => (Misuse::Shape, Misuse::ShapeNotUsize),
    };
    let ValueType::Array(ty) = ty else {
        return Some(wrong_rank);
    };
    let fits = match used {
        Use::Extent | Use::Rank => ty.is_scalar() != Some(false),
        Use::Shape => non_vector_rank(ty).is_none(),
    };
    if !fits {
        return Some(wrong_rank);
    }
    (ty.base != BaseType::Usize).then_some(not_usize)
}

/// Checks that the rank of a bound does not provably differ from 1 (`non_vector_rank`), and
/// that its base type is `usize`. `name` is `lower` or `upper`.
fn check_bound(name: &str, bound: &Type<VarId>) -> Result<(), TypeError> {
    if let Some(rank) = non_vector_rank(bound) {
        return Err(invalid(format!(
            "the {name} bound must be a vector, but its rank is {rank}"
        )));
    }
    if bound.base != BaseType::Usize {
        return Err(invalid(format!(
            "the {name} bound must be a `usize` vector, but its base type is `{}`",
            bound.base
        )));
    }
    Ok(())
}

/// The type of `p`'s upper bound, after checking that both bounds are arrays, that both can be
/// a bound (`check_bound`), and that their lengths do not provably differ (two different
/// constants).
pub fn bounds<'a, I: Inv>(
    p: &Partition<I>,
    ty: impl Fn(VarId) -> Result<&'a ValueType, ()>,
) -> Result<&'a Type<VarId>, TypeError> {
    let lb = p.lb.map(|lb| array(ty(lb))).transpose()?;
    let ub = array(ty(p.ub))?;
    if let Some(lb) = lb {
        check_bound("lower", lb)?;
    }
    check_bound("upper", ub)?;
    if let Some(m) = lb.and_then(Type::vector_len)
        && let Some(n) = ub.vector_len()
        && m != n
    {
        return Err(invalid(format!(
            "the lower bound has length {m}, but the upper bound has length {n}"
        )));
    }
    Ok(ub)
}

/// The type of a comprehension: one axis per element of the upper bounds (when some `ub`'s
/// length is a constant `k`), followed by the cell's axes; otherwise `_:_`. Each partition's
/// bounds are checked by `bounds`, and all bounds of all partitions must not have two
/// different constant lengths. The bodies must not provably differ (`BodiesDiffer`);
/// the cell is their `meet_type`. Leading axis `d` is `_`, unless `defs` shows every `ub` is
/// defined by an `Array`: then it is the max of their elements `d` when all are constants, the
/// pattern variable when all are the same one, else `_`. A tuple-valued body is not
/// supported yet.
pub fn tensor_type<'a, I: Inv>(
    t: &Tensor<I>,
    ty: impl Fn(VarId) -> Result<&'a ValueType, ()>,
    defs: Option<&Defs>,
) -> Result<Type<VarId>, TypeError> {
    let ubs = (t.parts.iter())
        .map(|p| bounds(p, &ty))
        .collect::<Result<Vec<_>, _>>()?;
    // The constant lengths of all bounds, `lb` before `ub`, in source order.
    let mut lengths = Vec::new();
    for (p, ub) in t.parts.iter().zip(&ubs) {
        let lb = p.lb.map(|lb| array(ty(lb))).transpose()?;
        lengths.extend(lb.into_iter().chain([*ub]).filter_map(Type::vector_len));
    }
    if let Some(&m) = lengths.first()
        && let Some(&n) = lengths.iter().find(|&&n| n != m)
    {
        return Err(invalid(format!(
            "the bounds of a comprehension must have equal lengths, but they have lengths {m} and {n}"
        )));
    }
    let mut bodies = Vec::with_capacity(t.parts.len());
    for p in &t.parts {
        match ty(p.body.ret) {
            Err(()) => return Err(TypeError::FromErrorOperand),
            Ok(ValueType::Tuple(_)) => {
                return Err(invalid(
                    "a tuple-valued comprehension body is not supported yet",
                ));
            }
            Ok(ValueType::Array(body)) => bodies.push(body),
        }
    }
    let mut cell = bodies[0].clone();
    for (i, body) in bodies.iter().enumerate().skip(1) {
        if let Some(first) = bodies[..i].iter().find(|b| provably_differs(b, body)) {
            return Err(TypeError::BodiesDiffer {
                first: (*first).clone(),
                other: (*body).clone(),
            });
        }
        cell = meet_type(&cell, body).expect("no two bodies provably differ");
    }
    let Some(k) = ubs.iter().find_map(|ub| ub.vector_len()) else {
        return Ok(Type::new_aud(cell.base));
    };
    let elems: Option<Vec<&Vec<VarId>>> = defs.and_then(|d| {
        (t.parts.iter())
            .map(|p| match &d.defs[p.ub] {
                Def::Array(elems) => Some(elems),
                _ => None,
            })
            .collect()
    });
    let mut axes: Vec<AxisPattern<VarId>> = (0..k)
        .map(|d| {
            let extent = match (defs, &elems) {
                (Some(defs), Some(elems)) => max_extent(
                    elems
                        .iter()
                        .map(|es| es.get(d).map_or(Extent::Any, |&v| defs.extent(v))),
                ),
                _ => Extent::Any,
            };
            AxisPattern::Extent(extent)
        })
        .collect();
    axes.extend(cell.shape.0);
    Ok(Type::new(cell.base, axes))
}

/// The max of `extents` (not empty): a constant when all are constants, the pattern variable
/// when all are the same one, else `_`.
fn max_extent(extents: impl Iterator<Item = Extent<VarId>>) -> Extent<VarId> {
    extents
        .reduce(|a, b| match (a, b) {
            (Extent::Const(i), Extent::Const(j)) => Extent::Const(i.max(j)),
            (Extent::Var(v), Extent::Var(w)) if v == w => Extent::Var(v),
            _ => Extent::Any,
        })
        .unwrap_or(Extent::Any)
}

/// How a fold splits its array into cells (`fold_cells`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cells {
    /// The type of one cell.
    pub ty: Type<VarId>,
    /// Whether every cell is proven to have the neutral element's shape, so `codegen::llvm`
    /// skips the run-time split check.
    pub proven: bool,
}

/// The cells of a fold of `arr` with the neutral element `neutral`: the trailing
/// `rank(neutral)` axes of `arr`, or `T[_:_]` when the neutral's rank is not known. Walking
/// `arr`'s pattern from the end, an extent gives itself, a constant-rank segment gives up to
/// its rank in `_` axes, and a variable-rank segment stops the walk, leaving the rest `_`.
///
/// An error when the base types differ, when the neutral's rank is above `arr`'s known rank,
/// or when the cells provably differ from the neutral (`CellsDiffer`). `proven` when
/// the walk reached every cell axis and each equals the neutral's as the same constant or the
/// same pattern variable.
pub fn fold_cells(neutral: &Type<VarId>, arr: &Type<VarId>) -> Result<Cells, TypeError> {
    if neutral.base != arr.base {
        return Err(invalid(format!(
            "the folded array has base type {}, but the neutral element {}",
            arr.base, neutral.base
        )));
    }
    let Some(dn) = neutral.rank() else {
        return Ok(Cells {
            ty: Type::new_aud(arr.base.clone()),
            proven: false,
        });
    };
    // The cell's axes, last first.
    let mut axes = Vec::with_capacity(dn);
    let mut stopped = false;
    for item in arr.shape.0.iter().rev() {
        if axes.len() == dn {
            break;
        }
        match item {
            AxisPattern::Extent(e) => axes.push(e.clone()),
            AxisPattern::Segment {
                rank: Rank::Const(k),
                ..
            } => axes.extend(std::iter::repeat_n(Extent::Any, (*k).min(dn - axes.len()))),
            AxisPattern::Segment {
                rank: Rank::Var { .. },
                ..
            } => {
                stopped = true;
                break;
            }
        }
    }
    if !stopped && axes.len() < dn {
        return Err(invalid(format!(
            "the neutral element has rank {dn}, but the folded array only {}",
            axes.len()
        )));
    }
    axes.resize(dn, Extent::Any);
    axes.reverse();
    let ty = Type::new(
        arr.base.clone(),
        axes.into_iter().map(AxisPattern::Extent).collect(),
    );
    if provably_differs(&ty, neutral) {
        return Err(TypeError::CellsDiffer {
            cell: ty,
            neutral: neutral.clone(),
        });
    }
    let neutral_axes = axes_of(neutral).expect("the neutral's rank is known");
    let proven = !stopped
        && (ty.shape.0.iter().zip(&neutral_axes))
            .all(|(cell, n)| matches!(cell, AxisPattern::Extent(e) if e == n && !matches!(e, Extent::Any)));
    Ok(Cells { ty, proven })
}

/// The least precise common type of `a` and `b`; `None` when their base types or tuple arity
/// differ.
pub fn join(a: &ValueType, b: &ValueType) -> Option<ValueType> {
    match (a, b) {
        (ValueType::Array(a), ValueType::Array(b)) => join_type(a, b).map(ValueType::Array),
        (ValueType::Tuple(a), ValueType::Tuple(b)) if a.len() == b.len() => a
            .iter()
            .zip(b)
            .map(|(a, b)| join_type(a, b))
            .collect::<Option<_>>()
            .map(ValueType::Tuple),
        _ => None,
    }
}

/// Identical patterns stay; equal known ranks keep the equal extents and make the others `_`;
/// anything else is `_:_`.
pub fn join_type(a: &Type<VarId>, b: &Type<VarId>) -> Option<Type<VarId>> {
    if a.base != b.base {
        return None;
    }
    if a == b {
        return Some(a.clone());
    }
    let axes = match (axes_of(a), axes_of(b)) {
        (Some(x), Some(y)) if x.len() == y.len() => x
            .into_iter()
            .zip(y)
            .map(|(x, y)| AxisPattern::Extent(if x == y { x } else { Extent::Any }))
            .collect(),
        _ => TypePattern::aud().0,
    };
    Some(Type::new(a.base.clone(), axes))
}

/// The most precise type that `a` and `b` may both have, for cells and literal elements, which
/// must all have one shape; `None` when they provably differ. Identical patterns stay.
/// When both ranks are known, each axis takes the more precise extent (a constant over a
/// pattern variable over `_`; two different pattern variables keep `a`'s). Otherwise the one
/// whose rank is known wins, else `a`.
pub fn meet_type(a: &Type<VarId>, b: &Type<VarId>) -> Option<Type<VarId>> {
    if a.base != b.base {
        return None;
    }
    if a == b {
        return Some(a.clone());
    }
    match (axes_of(a), axes_of(b)) {
        (Some(x), Some(y)) => {
            if x.len() != y.len() {
                return None;
            }
            let mut axes = Vec::with_capacity(x.len());
            for (x, y) in x.into_iter().zip(y) {
                let extent = match (&x, &y) {
                    (Extent::Const(i), Extent::Const(j)) if i != j => return None,
                    _ if more_precise(&y, &x) => y,
                    _ => x,
                };
                axes.push(AxisPattern::Extent(extent));
            }
            Some(Type::new(a.base.clone(), axes))
        }
        (None, Some(_)) => Some(b.clone()),
        _ => Some(a.clone()),
    }
}

/// Whether `a` and `b` provably differ: in base type, in rank where both are known, or in two
/// constant extents of one axis.
pub fn provably_differs(a: &Type<VarId>, b: &Type<VarId>) -> bool {
    if a.base != b.base {
        return true;
    }
    match (axes_of(a), axes_of(b)) {
        (Some(x), Some(y)) => {
            x.len() != y.len()
                || (x.iter().zip(&y))
                    .any(|axes| matches!(axes, (Extent::Const(i), Extent::Const(j)) if i != j))
        }
        _ => false,
    }
}

/// The extent of every axis of `ty`, a constant-rank segment giving `_` axes; `None` when the
/// rank is not known.
fn axes_of(ty: &Type<VarId>) -> Option<Vec<Extent<VarId>>> {
    known_axes(&arg_elems(ty))
}

/// `ty` in the normal form of a substituted type: a segment of constant rank `k` without a
/// shape variable becomes `k` `_` axes (`i32[2:_]` is `i32[_,_]`), so `join` and `satisfies`
/// never compare two spellings of one type.
pub fn normal_form<N: Clone>(ty: &Type<N>) -> Type<N> {
    let mut axes = Vec::new();
    for axis in &ty.shape.0 {
        match axis {
            AxisPattern::Segment {
                rank: Rank::Const(k),
                shp: None,
            } => axes.extend(std::iter::repeat_n(AxisPattern::Extent(Extent::Any), *k)),
            axis => axes.push(axis.clone()),
        }
    }
    Type::new(ty.base.clone(), axes)
}

/// A declared return type as an annotation, for checking a body's type: a pattern
/// variable extent becomes `_`, a segment of variable rank becomes `_:_` (its bound dropped),
/// and a segment of constant rank loses its shape variable. Only the base type, constant ranks
/// and constant extents are left to prove.
pub fn erase_pattern_vars(ty: &Type<VarId>) -> Type<Never> {
    let axes = (ty.shape.0.iter())
        .map(|axis| match axis {
            AxisPattern::Extent(Extent::Const(k)) => AxisPattern::Extent(Extent::Const(*k)),
            AxisPattern::Extent(Extent::Var(_) | Extent::Any) => AxisPattern::Extent(Extent::Any),
            AxisPattern::Segment {
                rank: Rank::Const(k),
                ..
            } => AxisPattern::Segment {
                rank: Rank::Const(*k),
                shp: None,
            },
            AxisPattern::Segment {
                rank: Rank::Var { .. },
                ..
            } => AxisPattern::Segment {
                rank: Rank::Var { name: None, min: 0 },
                shp: None,
            },
        })
        .collect();
    Type::new(ty.base.clone(), axes)
}

/// Whether `ty` is proven to be at least as precise as the annotation `ann`: same base
/// type, rank proven to fit, and every constant extent of `ann` a constant extent of `ty`. An
/// extent is read from the front while the ranks of `ann` before it are constant, else from
/// the back; one between two segments of variable rank is not proven.
pub fn satisfies(ty: &Type<VarId>, ann: &Type<Never>) -> bool {
    if ty.base != ann.base {
        return false;
    }
    let fits = match ann.rank() {
        Some(rank) => ty.rank() == Some(rank),
        None => ty.shape.min_rank() >= ann.shape.min_rank(),
    };
    let ty = ArgView::of(&Arg::unknown(ty));
    let items = &ann.shape.0;
    let ranks = item_ranks(items);
    fits && items.iter().enumerate().all(|(i, item)| {
        let AxisPattern::Extent(Extent::Const(k)) = item else {
            return true;
        };
        axis_pos(&ranks, i).is_some_and(|pos| ty.extent(pos) == Extent::Const(*k))
    })
}

/// Whether a body of type `ty`, whose rank is not known, can have the rank of the declared return
/// type `ret`. A segment of variable rank is named when its rank or shape has a name (`d:s`,
/// `d:_`, `_:s`), and anonymous otherwise (`_:_`, `_>0:_`).
///
/// - `ret` has a known rank: `ty` has no named segment, and its minimum rank is not above it;
/// - `ret` has an unknown rank: `ty` has an anonymous segment, or its minimum rank is at least
///   that of `ret` without its bounds.
///
/// Base types and extents are not compared.
pub fn may_have_rank(ty: &Type<VarId>, ret: &Type<VarId>) -> bool {
    let has_segment = |named: bool| {
        ty.shape.0.iter().any(|axis| {
            matches!(
                axis,
                AxisPattern::Segment { rank: Rank::Var { name, .. }, shp }
                    if (name.is_some() || shp.is_some()) == named
            )
        })
    };
    match ret.rank() {
        Some(rank) => !has_segment(true) && ty.shape.min_rank() <= rank,
        None => {
            has_segment(false) || ty.shape.min_rank() >= erase_pattern_vars(ret).shape.min_rank()
        }
    }
}

/// Whether a body of type `ty` shows something else where the declared return type `ret` has a
/// pattern variable, a constant or a minimum rank:
///
/// - an axis that `ret` names, as an extent `n` or as an axis of a segment `2:s`, against a
///   constant or another name. Segments of constant rank are compared per axis, so `i32[5:s]`
///   is contradicted by `i32[2:t,3:u]`, and `i32[n,m]` by `i32[2:s]`;
/// - a rank `d` or a shape `s` against another one, in order from the front and from the back, so
///   `i32[d:s,e:t]` is contradicted by `i32[e:t,d:s]`;
/// - a rank `d` against a known rank, and a shape `s` against several items of which one is an
///   axis that is not `_` or a segment with another shape variable;
/// - a known rank below the minimum rank of `ret`;
/// - a constant of `ret` against another constant, a named extent, an axis of a named segment
///   `2:s`, or a named segment of variable rank. A constant whose place is not known is
///   contradicted when the unmatched part of `ty` has no `_`, anonymous segment or equal constant.
///
/// What `ty` does not show (`_`, `_:_`, axes whose place is not known) is no contradiction.
/// Constant ranks are left to `satisfies` and `may_have_rank`.
pub fn contradicts(ty: &Type<VarId>, ret: &Type<VarId>) -> bool {
    if ty.rank().is_some_and(|rank| rank < ret.shape.min_rank()) {
        return true;
    }
    let (shown, want) = (ret_elems(ty), ret_elems(ret));
    let (mut shown, mut want) = (&shown[..], &want[..]);
    while let ([s, shown_rest @ ..], [w, want_rest @ ..]) = (shown, want) {
        match compare(s, w) {
            Place::Differs => return true,
            Place::Unknown => break,
            Place::Same => (shown, want) = (shown_rest, want_rest),
        }
    }
    while let ([shown_rest @ .., s], [want_rest @ .., w]) = (shown, want) {
        match compare(s, w) {
            Place::Differs => return true,
            Place::Unknown => break,
            Place::Same => (shown, want) = (shown_rest, want_rest),
        }
    }
    let may_be = |k: usize| {
        shown.iter().any(|e| match e {
            RetElem::Axis(e) => *e == Extent::Any || *e == Extent::Const(k),
            RetElem::Run { rank, shp } => rank.is_none() && shp.is_none(),
            RetElem::AxisOf(..) => false,
        })
    };
    if want
        .iter()
        .any(|w| matches!(w, RetElem::Axis(Extent::Const(k)) if !may_be(*k)))
    {
        return true;
    }
    // One segment is left in `ret`: it is all of `shown`. `compare` handled a single segment.
    let [RetElem::Run { rank, shp }] = want else {
        return false;
    };
    if matches!(shown, [RetElem::Run { .. }]) {
        return false;
    }
    let known_rank = !shown.iter().any(|e| matches!(e, RetElem::Run { .. }));
    let shows_other = shown.iter().any(|e| match e {
        RetElem::Axis(e) => *e != Extent::Any,
        RetElem::AxisOf(..) => true,
        RetElem::Run { shp: other, .. } => other.is_some() && other != shp,
    });
    (rank.is_some() && known_rank) || (shp.is_some() && shows_other)
}

/// One element of a type's shape for `contradicts`: a known axis, or a segment of variable rank.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RetElem {
    Axis(Extent<VarId>),
    /// Axis `.1` of a segment of constant rank with shape variable `.0`.
    AxisOf(VarId, usize),
    Run {
        rank: Option<VarId>,
        shp: Option<VarId>,
    },
}

fn ret_elems(ty: &Type<VarId>) -> Vec<RetElem> {
    let mut elems = Vec::new();
    for axis in &ty.shape.0 {
        match axis {
            AxisPattern::Extent(e) => elems.push(RetElem::Axis(e.clone())),
            AxisPattern::Segment {
                rank: Rank::Const(k),
                shp,
            } => elems.extend((0..*k).map(|i| match shp {
                Some(s) => RetElem::AxisOf(*s, i),
                None => RetElem::Axis(Extent::Any),
            })),
            AxisPattern::Segment {
                rank: Rank::Var { name, .. },
                shp,
            } => elems.push(RetElem::Run {
                rank: *name,
                shp: *shp,
            }),
        }
    }
    elems
}

/// What `contradicts` knows about two elements that start (or end) at the same place.
enum Place {
    /// They cover the same axes, with no difference shown.
    Same,
    /// The body's type shows something else than the return type names.
    Differs,
    /// They need not cover the same axes.
    Unknown,
}

/// Compares an element `shown` of the body's type with an element `want` of the return type.
fn compare(shown: &RetElem, want: &RetElem) -> Place {
    match (shown, want) {
        (
            RetElem::Run { rank: d, shp: s },
            RetElem::Run {
                rank: want_d,
                shp: want_s,
            },
        ) => {
            let differ =
                |x: &Option<VarId>, y: &Option<VarId>| x.is_some() && y.is_some() && x != y;
            if differ(d, want_d) || differ(s, want_s) {
                Place::Differs
            } else if (d.is_some() && d == want_d) || (s.is_some() && s == want_s) {
                Place::Same
            } else {
                Place::Unknown
            }
        }
        (_, RetElem::Axis(Extent::Const(k))) => match shown {
            RetElem::Axis(Extent::Any) => Place::Same,
            RetElem::Axis(Extent::Const(j)) if j == k => Place::Same,
            RetElem::Run {
                rank: None,
                shp: None,
            } => Place::Unknown,
            _ => Place::Differs,
        },
        (RetElem::Run { .. }, _) | (_, RetElem::Run { .. }) => Place::Unknown,
        (_, RetElem::Axis(Extent::Any)) | (RetElem::Axis(Extent::Any), _) => Place::Same,
        _ if shown == want => Place::Same,
        _ => Place::Differs,
    }
}

/// Each item's rank, `None` for a segment of variable rank.
fn item_ranks<N>(items: &[AxisPattern<N>]) -> Vec<Option<usize>> {
    items.iter().map(AxisPattern::rank).collect()
}

/// Where item `i` starts: from the front while the ranks before it are constant, else from the
/// back. `None` if both are unknown.
fn axis_pos(ranks: &[Option<usize>], i: usize) -> Option<Pos> {
    let front: Option<usize> = ranks[..i].iter().copied().sum();
    let back: Option<usize> = ranks[i + 1..].iter().copied().sum();
    match (front, back) {
        (Some(front), _) => Some(Pos::Front(front)),
        (None, Some(back)) => Some(Pos::Back(back + 1)),
        (None, None) => None,
    }
}

/// Whether a value of type `r` is proven to have the state type `s` of a `while`, after
/// `update`: tuples component-wise, arrays when `r` keeps every constant and pattern variable
/// that `s` shows, so only `_` is refined. A segment of `s` that names a rank or shape variable
/// is proven only by an identical type.
pub fn refines(r: &ValueType, s: &ValueType) -> bool {
    match (r, s) {
        (ValueType::Tuple(rs), ValueType::Tuple(ss)) => {
            rs.len() == ss.len() && rs.iter().zip(ss).all(|(r, s)| refines_array(r, s))
        }
        (ValueType::Array(r), ValueType::Array(s)) => refines_array(r, s),
        _ => false,
    }
}

fn refines_array(r: &Type<VarId>, s: &Type<VarId>) -> bool {
    let (r, s) = (normal_form(r), normal_form(s));
    if r == s {
        return true;
    }
    let named = s.shape.0.iter().any(|axis| {
        matches!(
            axis,
            AxisPattern::Segment {
                rank: Rank::Var { name: Some(_), .. },
                ..
            } | AxisPattern::Segment { shp: Some(_), .. }
        )
    });
    // `erase_pattern_vars` drops minimum ranks, so `s`'s is proven here.
    if named || !satisfies(&r, &erase_pattern_vars(&s)) || r.shape.min_rank() < s.shape.min_rank() {
        return false;
    }
    let ranks = item_ranks(&s.shape.0);
    let view = ArgView::of(&Arg::unknown(&r));
    s.shape.0.iter().enumerate().all(|(i, axis)| match axis {
        AxisPattern::Extent(Extent::Var(n)) => {
            axis_pos(&ranks, i).is_some_and(|pos| view.extent(pos) == Extent::Var(*n))
        }
        _ => true,
    })
}

/// Whether extent `a` is strictly more precise than `b`: a constant over a variable over `_`.
fn more_precise(a: &Extent<VarId>, b: &Extent<VarId>) -> bool {
    matches!(
        (a, b),
        (Extent::Const(_), Extent::Var(_) | Extent::Any) | (Extent::Var(_), Extent::Any)
    )
}

/// A boundary between the axes of an argument, as a count: `Front(k)` has `k` axes before it,
/// `Back(k)` has `k` axes after it (as `derivation::AxisRef`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pos {
    Front(usize),
    Back(usize),
}

/// Where a number or shape was read in the caller: two reads of the same axes of the same
/// variable have the same value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Rank(VarId),
    Extent(VarId, Pos),
    /// Read as a number, the segment's length; as a shape, its extents.
    Segment(VarId, Pos, Pos),
}

/// A number in the caller's space, as far as the argument types show it.
#[derive(Clone, Debug)]
struct Num {
    val: Extent<VarId>,
    /// A lower bound.
    min: usize,
    origin: Option<Origin>,
}

impl Num {
    fn new(val: Extent<VarId>, origin: Option<Origin>) -> Self {
        let min = match val {
            Extent::Const(k) => k,
            _ => 0,
        };
        Num { val, min, origin }
    }

    /// The value for a message: the constant, else its lower bound.
    fn show(&self) -> String {
        match self.val {
            Extent::Const(k) => k.to_string(),
            _ if self.min > 0 => format!("at least {}", self.min),
            _ => "_".to_owned(),
        }
    }
}

/// What the argument types show about one test.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Truth {
    True,
    Unknown,
    /// The values that differ, for the "no matching instance" message: `2 < 3`.
    False(String),
}

/// Whether `x == y`: equal constants, the same caller variable, or the same read.
fn equal(x: &Num, y: &Num) -> Truth {
    match (&x.val, &y.val) {
        (Extent::Const(p), Extent::Const(q)) if p != q => {
            return Truth::False(format!("{p} != {q}"));
        }
        (Extent::Const(_), Extent::Const(_)) => return Truth::True,
        (Extent::Var(p), Extent::Var(q)) if p == q => return Truth::True,
        _ => {}
    }
    if x.origin.is_some() && x.origin == y.origin {
        return Truth::True;
    }
    match (&x.val, &y.val) {
        (_, Extent::Const(q)) if x.min > *q => Truth::False(format!("{} != {q}", x.show())),
        (Extent::Const(p), _) if y.min > *p => Truth::False(format!("{p} != {}", y.show())),
        _ => Truth::Unknown,
    }
}

/// Whether `x >= y`, from the bounds, or because both are the same value.
fn at_least(x: &Num, y: &Num) -> Truth {
    if equal(x, y) == Truth::True {
        return Truth::True;
    }
    match (&x.val, &y.val) {
        (_, Extent::Const(q)) if x.min >= *q => Truth::True,
        (Extent::Const(p), _) if *p < y.min => Truth::False(format!("{p} < {}", y.show())),
        _ => Truth::Unknown,
    }
}

/// One element of an argument's shape: a known axis, or a run of axes of unknown length.
#[derive(Clone, Debug)]
enum ArgElem {
    Axis(Extent<VarId>),
    Run { min: usize },
}

fn arg_elems(ty: &Type<VarId>) -> Vec<ArgElem> {
    let mut elems = Vec::new();
    for axis in &ty.shape.0 {
        match axis {
            AxisPattern::Extent(e) => elems.push(ArgElem::Axis(e.clone())),
            AxisPattern::Segment {
                rank: Rank::Const(k),
                ..
            } => elems.extend((0..*k).map(|_| ArgElem::Axis(Extent::Any))),
            AxisPattern::Segment {
                rank: Rank::Var { min, .. },
                ..
            } => elems.push(ArgElem::Run { min: *min }),
        }
    }
    elems
}

/// The extents of `elems`, if every one is a known axis.
fn known_axes(elems: &[ArgElem]) -> Option<Vec<Extent<VarId>>> {
    elems
        .iter()
        .map(|e| match e {
            ArgElem::Axis(e) => Some(e.clone()),
            ArgElem::Run { .. } => None,
        })
        .collect()
}

/// A call argument, as the caller knows it.
#[derive(Clone, Debug)]
pub struct Arg<'a> {
    /// The caller's variable; `None` when the argument is not a variable of the caller.
    pub var: Option<VarId>,
    pub ty: &'a Type<VarId>,
    /// The value read as a `usize` scalar: a constant, a caller pattern variable, or `_`.
    pub value: Extent<VarId>,
    /// The elements, when the argument is an array literal, each read as `value` is.
    pub elems: Option<Vec<Extent<VarId>>>,
}

impl<'a> Arg<'a> {
    /// An argument of type `ty` whose value and variable are unknown.
    pub fn unknown(ty: &'a Type<VarId>) -> Self {
        Arg {
            var: None,
            ty,
            value: Extent::Any,
            elems: None,
        }
    }
}

/// An argument as static matching sees it: the caller's variable, if any, its type's axes, and
/// its value.
#[derive(Clone, Debug)]
struct ArgView {
    var: Option<VarId>,
    elems: Vec<ArgElem>,
    value: Extent<VarId>,
    values: Option<Vec<Extent<VarId>>>,
}

impl ArgView {
    fn of(a: &Arg) -> Self {
        ArgView {
            var: a.var,
            elems: arg_elems(a.ty),
            value: a.value.clone(),
            values: a.elems.clone(),
        }
    }

    /// The rank, if the type shows it.
    fn rank(&self) -> Option<usize> {
        known_axes(&self.elems).map(|axes| axes.len())
    }

    fn min_rank(&self) -> usize {
        (self.elems.iter())
            .map(|e| match e {
                ArgElem::Axis(_) => 1,
                ArgElem::Run { min } => *min,
            })
            .sum()
    }

    /// The index into `elems` of boundary `p`, if every element on its side is a known axis.
    fn index(&self, p: Pos) -> Option<usize> {
        let n = self.elems.len();
        let known = |elems: &[ArgElem]| elems.iter().all(|e| matches!(e, ArgElem::Axis(_)));
        match p {
            Pos::Front(k) => (k <= n && known(&self.elems[..k])).then_some(k),
            Pos::Back(k) => (k <= n && known(&self.elems[n - k..])).then_some(n - k),
        }
    }

    /// The extent of the axis that starts at `p`, `_` if the type does not show it.
    fn extent(&self, p: Pos) -> Extent<VarId> {
        match self.index(p).and_then(|i| self.elems.get(i)) {
            Some(ArgElem::Axis(e)) => e.clone(),
            _ => Extent::Any,
        }
    }

    /// The extents of the axes from `p` to `q`, if the type shows them all.
    fn axes(&self, p: Pos, q: Pos) -> Option<Vec<Extent<VarId>>> {
        let (i, j) = (self.index(p)?, self.index(q)?);
        known_axes(self.elems.get(i..j)?)
    }
}

/// A callee's derivation evaluated on the argument types.
#[derive(Clone, Debug)]
pub struct Match {
    args: Vec<ArgView>,
    /// The callee's parameter variables, which a return type may name.
    params: Vec<VarId>,
    /// Every occurrence of each callee pattern variable in the parameter patterns.
    occurrences: IndexMap<VarId, Vec<Measure>>,
    /// The derivation's tests in order, with what the argument types show about each.
    tests: Vec<(Test, Truth)>,
}

/// Evaluates the derivation of `sig` on the arguments. An argument's `VarId` only lets two
/// reads be proven equal because they read the same axes of the same variable; an argument
/// without one (`None`, such as a fold's accumulator) proves nothing equal that way. A value
/// occurrence reads the argument's `value` or `elems`. The arguments have the base types of the
/// parameters, as the family's base signature ensures.
pub fn bind(sig: &Signature, args: &[Arg]) -> Match {
    debug_assert!(
        sig.params.len() == args.len()
            && (sig.params.iter().zip(args)).all(|(p, a)| p.base == a.ty.base),
        "bind: the arguments have the parameters' base types"
    );
    let params: Vec<_> = sig.param_vars.iter().copied().zip(&sig.params).collect();
    let d = derive(&params).expect("typepattern::validate rejects underivable signatures");
    let mut m = Match {
        args: args.iter().map(ArgView::of).collect(),
        params: sig.param_vars.clone(),
        occurrences: d.occurrences,
        tests: Vec::new(),
    };
    m.tests = (d.tests.into_iter())
        .map(|t| {
            let truth = m.test(&t);
            (t, truth)
        })
        .collect();
    m
}

impl Match {
    /// No test is proven false.
    pub fn can_match(&self) -> bool {
        !(self.tests.iter()).any(|(_, truth)| matches!(truth, Truth::False(_)))
    }

    /// Every test is proven.
    pub fn surely_matches(&self) -> bool {
        (self.tests.iter()).all(|(_, truth)| *truth == Truth::True)
    }

    /// The first test proven false, with the values that differ.
    pub fn failure(&self) -> Option<(&Test, &str)> {
        self.tests.iter().find_map(|(t, truth)| match truth {
            Truth::False(values) => Some((t, values.as_str())),
            _ => None,
        })
    }

    /// `v` read as a number: the most precise value among its occurrences, `_` if it
    /// has none. A parameter's value is one of them.
    pub fn extent(&self, v: VarId) -> Extent<VarId> {
        let value = self.param(v).map(Measure::Value);
        let mut best = Extent::Any;
        for m in self.occurrences(v).chain(&value) {
            let e = self.number(m).val;
            if more_precise(&e, &best) {
                best = e;
            }
        }
        best
    }

    /// `v` read as a rank, if an occurrence shows it.
    pub fn rank(&self, v: VarId) -> Option<usize> {
        match self.extent(v) {
            Extent::Const(k) => Some(k),
            _ => None,
        }
    }

    /// `v` read as a segment's shape, if an occurrence shows all its extents. Each extent is the
    /// most precise among the occurrences of that length. A parameter's elements are one of
    /// them.
    pub fn shape(&self, v: VarId) -> Option<Vec<Extent<VarId>>> {
        let elems = self.param(v).map(Measure::Elems);
        let mut shapes = (self.occurrences(v).chain(&elems)).filter_map(|m| self.axes(m));
        let mut best = shapes.next()?;
        let len = best.len();
        for shape in shapes.filter(|s| s.len() == len) {
            for (b, e) in best.iter_mut().zip(shape) {
                if more_precise(&e, b) {
                    *b = e;
                }
            }
        }
        Some(best)
    }

    fn occurrences(&self, v: VarId) -> impl Iterator<Item = &Measure> {
        self.occurrences.get(&v).into_iter().flatten()
    }

    /// The position of `v` among the callee's parameters, if it is one.
    fn param(&self, v: VarId) -> Option<usize> {
        self.params.iter().position(|&p| p == v)
    }

    fn test(&self, t: &Test) -> Truth {
        let overflow = || Truth::False("the sum overflows".to_owned());
        let rank = |a: &usize| self.number(&Measure::Rank(*a));
        match t {
            Test::RankEq(a, l) => self.len(l).map_or_else(overflow, |n| equal(&rank(a), &n)),
            Test::RankGe(a, l) => self
                .len(l)
                .map_or_else(overflow, |n| at_least(&rank(a), &n)),
            Test::ExtentEq { arg, axis, value } => equal(
                &self.number(&Measure::Extent(*arg, axis.clone())),
                &Num::new(Extent::Const(*value), None),
            ),
            Test::EqualNum(x, y) => equal(&self.number(x), &self.number(y)),
            Test::EqualVec(x, y) => self.equal_vec(x, y),
            Test::LenGe(l, k) => self.len(l).map_or_else(overflow, |n| {
                at_least(&n, &Num::new(Extent::Const(*k), None))
            }),
        }
    }

    /// Whether segments or `Elems` `x` and `y` are equal as shapes: the same read, or equal
    /// lengths and every axis proven equal.
    fn equal_vec(&self, x: &Measure, y: &Measure) -> Truth {
        let (nx, ny) = (self.number(x), self.number(y));
        if nx.origin.is_some() && nx.origin == ny.origin {
            return Truth::True;
        }
        if let Truth::False(lengths) = equal(&nx, &ny) {
            return Truth::False(format!("lengths {lengths}"));
        }
        let (Some(a), Some(b)) = (self.axes(x), self.axes(y)) else {
            return Truth::Unknown;
        };
        let mut truth = Truth::True;
        for (i, (p, q)) in a.iter().zip(&b).enumerate() {
            match equal(&Num::new(p.clone(), None), &Num::new(q.clone(), None)) {
                Truth::False(values) => return Truth::False(format!("axis {i}: {values}")),
                Truth::Unknown => truth = Truth::Unknown,
                Truth::True => {}
            }
        }
        truth
    }

    /// The value of `l`, `None` when its lower bound overflows `usize` (a large `Value`). No
    /// real rank or length is that large, so a test that reads it is false, as in `codegen::llvm`
    /// and `codegen::ffi`.
    fn len(&self, l: &Len) -> Option<Num> {
        let nums: Vec<Num> = l.plus.iter().map(|m| self.number(m)).collect();
        let min = (nums.iter()).try_fold(l.axes, |sum, n| sum.checked_add(n.min))?;
        Some(match &nums[..] {
            [n] if l.axes == 0 => n.clone(),
            _ if (nums.iter()).all(|n| matches!(n.val, Extent::Const(_))) => {
                Num::new(Extent::Const(min), None)
            }
            _ => Num {
                val: Extent::Any,
                min,
                origin: None,
            },
        })
    }

    /// Boundary `r` of argument `arg` as a count, from the front when the rank is known. A front
    /// boundary at the argument's own rank is its end, `Back(0)`. `None` when `l` overflows; the
    /// argument's rank test sums at least the same, so it is already false.
    fn pos(&self, arg: usize, r: &AxisRef) -> Option<Pos> {
        let (AxisRef::Front(l) | AxisRef::Back(l)) = r;
        let len = self.len(l)?;
        let Extent::Const(k) = len.val else {
            let own_rank = self.args[arg].var.map(Origin::Rank);
            let at_end =
                matches!(r, AxisRef::Front(_)) && own_rank.is_some() && len.origin == own_rank;
            return at_end.then_some(Pos::Back(0));
        };
        match (r, self.args[arg].rank()) {
            (AxisRef::Front(_), _) => Some(Pos::Front(k)),
            (AxisRef::Back(_), Some(n)) => n.checked_sub(k).map(Pos::Front),
            (AxisRef::Back(_), None) => Some(Pos::Back(k)),
        }
    }

    /// The value of `m` read as a number; a segment's is its length.
    fn number(&self, m: &Measure) -> Num {
        match m {
            Measure::Rank(a) => {
                let arg = &self.args[*a];
                let origin = arg.var.map(Origin::Rank);
                match arg.rank() {
                    Some(n) => Num::new(Extent::Const(n), origin),
                    None => Num {
                        val: Extent::Any,
                        min: arg.min_rank(),
                        origin,
                    },
                }
            }
            Measure::Extent(a, r) => {
                let pos = self.pos(*a, r);
                let val = pos.map_or(Extent::Any, |p| self.args[*a].extent(p));
                let origin = (self.args[*a].var.zip(pos)).map(|(v, p)| Origin::Extent(v, p));
                Num::new(val, origin)
            }
            Measure::Segment { arg, start, end } => {
                let (p, q) = (self.pos(*arg, start), self.pos(*arg, end));
                let len = match (p, q) {
                    (Some(Pos::Front(i)), Some(Pos::Front(j))) if i <= j => Some(j - i),
                    (Some(Pos::Back(i)), Some(Pos::Back(j))) if i >= j => Some(i - j),
                    _ => self.axes(m).map(|axes| axes.len()),
                };
                let origin = match (self.args[*arg].var, p, q) {
                    (Some(v), Some(p), Some(q)) => Some(Origin::Segment(v, p, q)),
                    _ => None,
                };
                Num::new(len.map_or(Extent::Any, Extent::Const), origin)
            }
            Measure::Value(a) => Num::new(self.args[*a].value.clone(), None),
            // As a number, `Elems` is the vector's length.
            Measure::Elems(a) => self.number(&Measure::Extent(*a, AxisRef::Front(Len::default()))),
        }
    }

    /// The extents of segment `m` if the argument's type shows them all, or the elements of
    /// `Elems` if the argument is an array literal.
    fn axes(&self, m: &Measure) -> Option<Vec<Extent<VarId>>> {
        match m {
            Measure::Segment { arg, start, end } => {
                let (p, q) = (self.pos(*arg, start)?, self.pos(*arg, end)?);
                self.args[*arg].axes(p, q)
            }
            Measure::Elems(a) => self.args[*a].values.clone(),
            _ => None,
        }
    }
}

/// The family's UDFs that can match, in order, up to the first that surely matches (the
/// selectable set); and whether that one was found.
fn selectable(family: FamilyId, sigs: &Signatures, args: &[Arg]) -> (Vec<FundefId>, bool) {
    let mut udfs = Vec::new();
    for &udf in &sigs.families[family] {
        let m = bind(&sigs.fundefs[udf], args);
        if m.can_match() {
            udfs.push(udf);
            if m.surely_matches() {
                return (udfs, true);
            }
        }
    }
    (udfs, false)
}

/// The callee of a call to `family`: `None` when no UDF can match, `Udf` when exactly one is
/// selectable and it surely matches, otherwise the family's dispatch wrapper.
pub fn resolve(family: FamilyId, sigs: &Signatures, args: &[Arg]) -> Option<Callee> {
    match selectable(family, sigs, args) {
        (udfs, _) if udfs.is_empty() => None,
        (udfs, true) if udfs.len() == 1 => Some(Callee::Udf {
            family,
            udf: udfs[0],
        }),
        _ => Some(Callee::Wrapper(family)),
    }
}

/// The type of a call to `target`: the UDF's return type with its bindings substituted,
/// or for a dispatch wrapper the join of the selectable UDFs'. Panics on a wrapper with
/// no selectable UDF, which `resolve` never returns.
pub fn type_of_call(target: &Callee, sigs: &Signatures, args: &[Arg]) -> ValueType {
    let ret = |udf: FundefId| {
        let sig = &sigs.fundefs[udf];
        substitute(&sig.ret, &bind(sig, args))
    };
    match *target {
        Callee::Udf { udf, .. } => ret(udf),
        Callee::Wrapper(family) => selectable(family, sigs, args)
            .0
            .into_iter()
            .map(ret)
            .reduce(|a, b| {
                join(&a, &b).expect("typecheck::validate_overloads: a family's UDFs have the same result base types and arity")
            })
            .expect("type_of_call: a dispatch wrapper call has a selectable UDF"),
    }
}

/// `ret` in the caller's space: each pattern variable becomes its binding, or unknown.
fn substitute(ret: &ValueType, m: &Match) -> ValueType {
    ret.map(|ty| substitute_type(ty, m))
}

fn substitute_type(ty: &Type<VarId>, m: &Match) -> Type<VarId> {
    let mut axes = Vec::new();
    for axis in &ty.shape.0 {
        match axis {
            AxisPattern::Extent(Extent::Var(v)) => axes.push(AxisPattern::Extent(m.extent(*v))),
            AxisPattern::Extent(e) => axes.push(AxisPattern::Extent(e.clone())),
            AxisPattern::Segment { rank, shp } => {
                if let Some(shape) = shp.and_then(|s| m.shape(s)) {
                    axes.extend(shape.into_iter().map(AxisPattern::Extent));
                    continue;
                }
                // A known rank with an unknown shape is that many `_` axes: one normal form.
                let any_axes = |k| std::iter::repeat_n(AxisPattern::Extent(Extent::Any), k);
                match rank {
                    Rank::Const(k) => axes.extend(any_axes(*k)),
                    Rank::Var { name, min } => match name.and_then(|r| m.rank(r)) {
                        Some(k) => axes.extend(any_axes(k)),
                        None => axes.push(AxisPattern::Segment {
                            rank: Rank::Var {
                                name: None,
                                min: *min,
                            },
                            shp: None,
                        }),
                    },
                }
            }
        }
    }
    Type::new(ty.base.clone(), axes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{common::llvm_op::LlvmOp, lower, typecheck::signatures::signatures, typepattern};
    use rstest::rstest;

    // Hand-built expressions for `type_of`, `join` and `satisfies`.

    fn var(i: usize) -> VarId {
        VarId::new(i, FundefId::new(0))
    }

    /// A type with one axis per extent: `Some(k)` is `k`, `None` is `_`.
    fn ty(base: BaseType, extents: &[Option<usize>]) -> Type<VarId> {
        let axes = extents
            .iter()
            .map(|e| AxisPattern::Extent(e.map_or(Extent::Any, Extent::Const)))
            .collect();
        Type::new(base, axes)
    }

    fn arr(base: BaseType, extents: &[Option<usize>]) -> Option<ValueType> {
        Some(ValueType::Array(ty(base, extents)))
    }

    fn aud(base: BaseType) -> Option<ValueType> {
        Some(ValueType::Array(Type::new_aud(base)))
    }

    /// `i32[d:s]`, with `d` and `s` the variables 8 and 9.
    fn segment() -> Type<VarId> {
        Type::new(
            BaseType::I32,
            vec![AxisPattern::Segment {
                rank: Rank::Var {
                    name: Some(var(8)),
                    min: 0,
                },
                shp: Some(var(9)),
            }],
        )
    }

    fn show_with(ty: &ValueType, name: impl Fn(&VarId) -> String) -> String {
        ty.map_vars(name).to_string()
    }

    /// Types `e` where `var(i)` has type `env[i]`; `None` is a variable whose typing failed.
    /// The result is shown with variables as `v<i>`.
    fn type_in(e: Expr<Untyped>, env: &[Option<ValueType>]) -> Result<String, TypeError> {
        let ty = type_of(&e, |v| env[v.index()].as_ref().ok_or(()), None)?;
        Ok(show_with(&ty, |v| format!("v{}", v.index())))
    }

    fn message(r: Result<String, TypeError>) -> String {
        match r {
            Err(TypeError::Invalid(m)) => m,
            other => panic!("expected an error, got {other:?}"),
        }
    }

    use BaseType::{Bool, F64, I32, Usize};

    #[test]
    fn type_of_const() {
        assert_eq!(type_in(Expr::Const(Const::I32(1)), &[]).unwrap(), "i32");
        assert_eq!(
            type_in(Expr::Const(Const::Bool(true)), &[]).unwrap(),
            "bool"
        );
    }

    #[test]
    fn type_of_array() {
        let env = [
            arr(I32, &[]),
            arr(I32, &[]),
            arr(I32, &[Some(3)]),
            arr(I32, &[None]),
            arr(F64, &[]),
        ];
        assert_eq!(
            type_in(Expr::Array(Array { elems: vec![] }), &env).unwrap(),
            "usize[0]"
        );
        assert_eq!(
            type_in(
                Expr::Array(Array {
                    elems: vec![var(0), var(1)]
                }),
                &env
            )
            .unwrap(),
            "i32[2]"
        );
        assert_eq!(
            type_in(
                Expr::Array(Array {
                    elems: vec![var(2), var(3)]
                }),
                &env
            )
            .unwrap(),
            "i32[2,3]"
        );
        assert_eq!(
            type_in(
                Expr::Array(Array {
                    elems: vec![var(0), var(4)]
                }),
                &env
            ),
            Err(TypeError::ElementsDiffer {
                index: 1,
                earlier: ty(I32, &[]),
                other: ty(F64, &[]),
            })
        );
        assert!(
            type_in(
                Expr::Array(Array {
                    elems: vec![var(0), var(2)]
                }),
                &env
            )
            .is_err()
        );
    }

    #[test]
    fn type_of_prf() {
        let env = [
            arr(I32, &[]),
            arr(I32, &[Some(3), None]),
            aud(I32),
            arr(Usize, &[Some(2)]),
            arr(F64, &[None, None]),
            arr(Bool, &[]),
        ];
        let prf = |p: Prf<usize>| type_in(Expr::Prf(p.map(var)), &env);
        assert_eq!(prf(Prf::DimA(1)).unwrap(), "usize");
        assert_eq!(
            message(prf(Prf::DimA(0))),
            "`@dimA` expects an array, not a scalar"
        );
        assert_eq!(prf(Prf::ShapeA(1)).unwrap(), "usize[2]");
        assert_eq!(prf(Prf::ShapeA(2)).unwrap(), "usize[_]");
        assert_eq!(prf(Prf::SelVxA(3, 4)).unwrap(), "f64");
        // The array's type, also when its rank is unknown.
        assert_eq!(prf(Prf::SetVxAxS(3, 1, 0)).unwrap(), "i32[3,_]");
        assert_eq!(prf(Prf::SetVxAxS(3, 2, 0)).unwrap(), "i32[_:_]");
        for idx in [0, 1, 2] {
            assert_eq!(
                message(prf(Prf::SetVxAxS(idx, 1, 0))),
                "`@setVxAxS` expects a `usize` vector as its index"
            );
        }
        for (arr, value) in [(4, 0), (4, 4)] {
            assert_eq!(
                message(prf(Prf::SetVxAxS(3, arr, value))),
                "`@setVxAxS` expects a `f64` scalar as its value"
            );
        }
        assert_eq!(prf(Prf::ReshapeVxA(3, 4)).unwrap(), "f64[_,_]");
        assert_eq!(prf(Prf::ReshapeVxA(2, 1)).unwrap(), "i32[_:_]");
        assert_eq!(
            message(prf(Prf::ReshapeVxA(1, 4))),
            "`@reshapeVxA` expects a vector as its shape"
        );
        assert_eq!(prf(Prf::AddSxS(0, 0)).unwrap(), "i32");
        assert_eq!(prf(Prf::ModSxS(0, 0)).unwrap(), "i32");
        assert_eq!(
            message(prf(Prf::ModSxS(4, 4))),
            "`@modSxS` expects integers"
        );
        assert_eq!(
            message(prf(Prf::ModSxS(5, 5))),
            "`@modSxS` expects integers"
        );
        assert_eq!(prf(Prf::LtSxS(0, 0)).unwrap(), "bool");
        assert_eq!(prf(Prf::NegS(0)).unwrap(), "i32");
        assert_eq!(prf(Prf::NotS(5)).unwrap(), "bool");
    }

    fn cond(c: usize, then: usize, els: usize) -> Expr<Untyped> {
        Expr::Cond(Cond {
            cond: var(c),
            then: Block {
                stmts: vec![],
                ret: var(then),
            },
            els: Block {
                stmts: vec![],
                ret: var(els),
            },
        })
    }

    #[test]
    fn type_of_cond_joins_its_branches() {
        let tuple = |n| Some(ValueType::Tuple(vec![ty(I32, &[Some(n)]), ty(I32, &[])]));
        let env = [
            arr(Bool, &[]),
            arr(I32, &[Some(5)]),
            arr(I32, &[None]),
            arr(F64, &[Some(5)]),
            tuple(5),
            tuple(3),
            arr(I32, &[]),
            None,
        ];
        assert_eq!(type_in(cond(0, 1, 2), &env).unwrap(), "i32[_]");
        assert_eq!(type_in(cond(0, 4, 5), &env).unwrap(), "(i32[_], i32)");
        assert_eq!(
            message(type_in(cond(6, 1, 2), &env)),
            "a condition must be a `bool` scalar"
        );
        // The condition is checked before a branch whose typing failed.
        assert_eq!(
            message(type_in(cond(6, 1, 7), &env)),
            "a condition must be a `bool` scalar"
        );
        assert_eq!(
            message(type_in(cond(0, 1, 3), &env)),
            "the branches of a conditional differ in base type or tuple arity"
        );
        assert!(type_in(cond(0, 1, 4), &env).is_err());
    }

    fn tensor(ub: usize, body: usize) -> Expr<Untyped> {
        Expr::Tensor(Tensor {
            parts: vec![Partition {
                iv: var(9),
                lb: None,
                ub: var(ub),
                body: Block {
                    stmts: vec![],
                    ret: var(body),
                },
            }],
        })
    }

    #[test]
    fn type_of_tensor_from_its_upper_bound() {
        let pair = Some(ValueType::Tuple(vec![ty(I32, &[]), ty(I32, &[])]));
        let env = [
            arr(Usize, &[Some(2)]),
            arr(Usize, &[None]),
            arr(I32, &[Some(4)]),
            pair,
        ];
        assert_eq!(type_in(tensor(0, 2), &env).unwrap(), "i32[_,_,4]");
        assert_eq!(type_in(tensor(1, 2), &env).unwrap(), "i32[_:_]");
        assert_eq!(
            message(type_in(tensor(0, 3), &env)),
            "a tuple-valued comprehension body is not supported yet"
        );
        assert_eq!(iv_type(&ty(Usize, &[Some(2)])), Some(ty(Usize, &[Some(2)])));
        assert_eq!(iv_type(&Type::new_aud(Usize)), Some(ty(Usize, &[None])));
    }

    #[test]
    fn type_of_tensor_reads_an_array_upper_bound() {
        // `ub = [n, 3, m]`, with `n` (v5) a pattern variable, v6 the constant 3 and `m` (v7) a
        // local; the body is `i32[4]` (v2).
        let elems = Expr::<Untyped>::Array(Array {
            elems: vec![var(5), var(6), var(7)],
        });
        let three = Expr::<Untyped>::Const(Const::Usize(3));
        let m = Expr::<Untyped>::Const(Const::I32(3));
        let mut map = VarMap::default();
        map[var(0)] = Def::of(&elems);
        map[var(6)] = Def::of(&three);
        map[var(7)] = Def::of(&m);
        let pattern_vars = IndexMap::from([(Ustr::from("n"), var(5))]);
        let defs = Defs {
            defs: map,
            pattern_vars: &pattern_vars,
        };
        let env = [
            arr(Usize, &[Some(3)]),
            arr(Usize, &[Some(1)]),
            arr(I32, &[Some(4)]),
        ];
        let typed = |defs| type_of(&tensor(0, 2), |v| env[v.index()].as_ref().ok_or(()), defs);
        let shown = |t: ValueType| show_with(&t, |v| format!("v{}", v.index()));
        assert_eq!(shown(typed(Some(&defs)).unwrap()), "i32[v5,3,_,4]");
        assert_eq!(shown(typed(None).unwrap()), "i32[_,_,_,4]");
        // A bound not defined by an `Array` keeps `_` axes.
        assert_eq!(
            shown(
                type_of(
                    &tensor(1, 2),
                    |v| env[v.index()].as_ref().ok_or(()),
                    Some(&defs)
                )
                .unwrap()
            ),
            "i32[_,4]"
        );
    }

    /// `@takeSxV(n, v)` is `T[n]` when `Defs` shows `n` is a constant or a pattern variable,
    /// `@dropSxV(n, v)` is `T[m - n]` when both lengths are constants; else `T[_]`.
    #[test]
    fn type_of_take_and_drop() {
        // v0 = 3, v1 = `n` (a pattern variable), v2 a local, v9 = 7: all `usize` scalars.
        let mut map = VarMap::default();
        map[var(0)] = Def::Usize(3);
        map[var(9)] = Def::Usize(7);
        let pattern_vars = IndexMap::from([(Ustr::from("n"), var(1))]);
        let defs = Defs {
            defs: map,
            pattern_vars: &pattern_vars,
        };
        let env = [
            arr(Usize, &[]),
            arr(Usize, &[]),
            arr(Usize, &[]),
            arr(F64, &[Some(5)]),
            arr(F64, &[None]),
            arr(I32, &[Some(2), Some(2)]),
            arr(I32, &[]),
            aud(I32),
            arr(Usize, &[None]),
            arr(Usize, &[]),
        ];
        let prf = |p: Prf<usize>, defs| {
            let ty = type_of(
                &Expr::<Untyped>::Prf(p.map(var)),
                |v| env[v.index()].as_ref().ok_or(()),
                defs,
            )?;
            Ok(show_with(&ty, |v| format!("v{}", v.index())))
        };
        let typed = |p| prf(p, Some(&defs));
        assert_eq!(typed(Prf::TakeSxV(0, 3)).unwrap(), "f64[3]");
        assert_eq!(typed(Prf::TakeSxV(1, 4)).unwrap(), "f64[v1]");
        assert_eq!(typed(Prf::TakeSxV(2, 3)).unwrap(), "f64[_]");
        assert_eq!(prf(Prf::TakeSxV(0, 3), None).unwrap(), "f64[_]");
        assert_eq!(typed(Prf::DropSxV(0, 3)).unwrap(), "f64[2]");
        assert_eq!(typed(Prf::DropSxV(0, 4)).unwrap(), "f64[_]");
        assert_eq!(typed(Prf::DropSxV(1, 3)).unwrap(), "f64[_]");
        // A constant count above a constant length is an error, equal is not.
        assert_eq!(
            message(typed(Prf::TakeSxV(9, 3))),
            "`@takeSxV` count 7 is above the vector length 5"
        );
        assert_eq!(
            message(typed(Prf::DropSxV(9, 3))),
            "`@dropSxV` count 7 is above the vector length 5"
        );
        assert_eq!(typed(Prf::TakeSxV(9, 4)).unwrap(), "f64[7]");
        assert_eq!(typed(Prf::DropSxV(9, 4)).unwrap(), "f64[_]");
        // An operand of unknown rank may be a vector.
        assert_eq!(typed(Prf::TakeSxV(0, 7)).unwrap(), "i32[3]");
        assert_eq!(
            message(typed(Prf::TakeSxV(0, 5))),
            "`@takeSxV` expects a vector"
        );
        assert_eq!(
            message(typed(Prf::DropSxV(0, 6))),
            "`@dropSxV` expects a vector"
        );
        for count in [6, 7, 8] {
            assert_eq!(
                message(typed(Prf::TakeSxV(count, 3))),
                "`@takeSxV` expects a `usize` scalar as its count"
            );
        }
    }

    /// A comprehension of one partition per `(ub, body)`, without `lb`.
    fn tensor_of(parts: &[(usize, usize)]) -> Expr<Untyped> {
        Expr::Tensor(Tensor {
            parts: (parts.iter())
                .map(|&(ub, body)| Partition {
                    iv: var(20),
                    lb: None,
                    ub: var(ub),
                    body: Block {
                        stmts: vec![],
                        ret: var(body),
                    },
                })
                .collect(),
        })
    }

    #[test]
    fn type_of_tensor_with_several_partitions() {
        // Upper bounds: v0 = [3, 3], v1 = [2, 2], v2 = [n] (`n` is v5), v3 = [4], v4 not an
        // `Array`. Bodies: v6 `i32`, v7 `i32[2]`, v8 `i32[n]`, v9 `i32[_]`.
        let mut map = VarMap::default();
        map[var(0)] = Def::Array(vec![var(10), var(10)]);
        map[var(1)] = Def::Array(vec![var(11), var(11)]);
        map[var(2)] = Def::Array(vec![var(5)]);
        map[var(3)] = Def::Array(vec![var(12)]);
        map[var(10)] = Def::Usize(3);
        map[var(11)] = Def::Usize(2);
        map[var(12)] = Def::Usize(4);
        let pattern_vars = IndexMap::from([(Ustr::from("n"), var(5))]);
        let defs = Defs {
            defs: map,
            pattern_vars: &pattern_vars,
        };
        let n = Type::new(
            BaseType::I32,
            vec![AxisPattern::Extent(Extent::Var(var(5)))],
        );
        let env = [
            arr(Usize, &[Some(2)]),
            arr(Usize, &[Some(2)]),
            arr(Usize, &[Some(1)]),
            arr(Usize, &[Some(1)]),
            arr(Usize, &[Some(1)]),
            None,
            arr(I32, &[]),
            arr(I32, &[Some(2)]),
            Some(ValueType::Array(n.clone())),
            arr(I32, &[None]),
            // v10..v12 are the constants above. Bodies: v13 `i32[d:s]`, v14 `i32[5]`,
            // v15 `i32[6]`.
            None,
            None,
            None,
            Some(ValueType::Array(segment())),
            arr(I32, &[Some(5)]),
            arr(I32, &[Some(6)]),
        ];
        let typed = |parts: &[(usize, usize)]| {
            type_of(
                &tensor_of(parts),
                |v| env[v.index()].as_ref().ok_or(()),
                Some(&defs),
            )
            .map(|t| show_with(&t, |v| format!("v{}", v.index())))
        };
        // Per axis, the max of constants, one pattern variable, or `_`.
        assert_eq!(typed(&[(0, 6), (1, 6)]).unwrap(), "i32[3,3]");
        assert_eq!(typed(&[(2, 6), (2, 6)]).unwrap(), "i32[v5]");
        assert_eq!(typed(&[(2, 6), (3, 6)]).unwrap(), "i32[_]");
        assert_eq!(typed(&[(3, 6), (4, 6)]).unwrap(), "i32[_]");
        // Bounds of different constant lengths.
        assert_eq!(
            message(typed(&[(2, 6), (0, 6)])),
            "the bounds of a comprehension must have equal lengths, but they have lengths 1 and 2"
        );
        // Bodies that provably differ; the cell is the meet of the bodies.
        assert_eq!(
            typed(&[(2, 6), (2, 7)]),
            Err(TypeError::BodiesDiffer {
                first: ty(I32, &[]),
                other: ty(I32, &[Some(2)]),
            })
        );
        // Every pair of bodies is compared, not only the first with the rest.
        assert_eq!(
            typed(&[(2, 13), (2, 14), (2, 15)]),
            Err(TypeError::BodiesDiffer {
                first: ty(I32, &[Some(5)]),
                other: ty(I32, &[Some(6)]),
            })
        );
        // The cell is the meet of the bodies.
        assert_eq!(typed(&[(2, 8), (2, 9)]).unwrap(), "i32[v5,v5]");
        assert_eq!(typed(&[(2, 9), (2, 14)]).unwrap(), "i32[v5,5]");
        assert_eq!(typed(&[(2, 13), (2, 14)]).unwrap(), "i32[v5,5]");
        assert_eq!(typed(&[(2, 8), (2, 8)]).unwrap(), "i32[v5,v5]");
    }

    #[test]
    fn type_of_tuple_and_proj() {
        let pair = Some(ValueType::Tuple(vec![ty(I32, &[]), ty(F64, &[Some(3)])]));
        let env = [arr(I32, &[]), arr(F64, &[Some(3)]), pair];
        let proj = |tuple, index| {
            Expr::Proj(Proj {
                tuple: var(tuple),
                index,
            })
        };
        assert_eq!(
            type_in(
                Expr::Tuple(Tuple {
                    elems: vec![var(0), var(1)]
                }),
                &env
            )
            .unwrap(),
            "(i32, f64[3])"
        );
        assert_eq!(
            message(type_in(
                Expr::Tuple(Tuple {
                    elems: vec![var(0), var(2)]
                }),
                &env
            )),
            "a tuple element cannot be a tuple"
        );
        assert_eq!(type_in(proj(2, 1), &env).unwrap(), "f64[3]");
        assert_eq!(
            message(type_in(proj(2, 2), &env)),
            "tuple index 2 is out of range for a tuple of 2 elements"
        );
        assert_eq!(
            message(type_in(proj(0, 0), &env)),
            "only a tuple can be projected"
        );
        assert_eq!(
            message(type_in(Expr::Prf(Prf::AddSxS(var(2), var(0))), &env)),
            "a tuple cannot be an operand; take it apart first (`t.0`)"
        );
    }

    /// An `Intrinsic` has the scalar type of its `ret`, whatever its arguments are.
    #[test]
    fn type_of_intrinsic() {
        let env = [arr(F64, &[])];
        let intrinsic = |ret| {
            Expr::Intrinsic(Intrinsic {
                op: LlvmOp::parse("llvm.sqrt").unwrap(),
                args: vec![var(0)],
                ret,
            })
        };
        assert_eq!(type_in(intrinsic(F64), &env).unwrap(), "f64");
        assert_eq!(type_in(intrinsic(I32), &env).unwrap(), "i32");
    }

    #[test]
    fn a_failed_operand_reports_nothing_more() {
        let env = [None, arr(Bool, &[])];
        let failed = |e| type_in(e, &env).unwrap_err();
        assert_eq!(
            failed(Expr::Prf(Prf::NegS(var(0)))),
            TypeError::FromErrorOperand
        );
        assert_eq!(
            failed(Expr::Array(Array {
                elems: vec![var(1), var(0)]
            })),
            TypeError::FromErrorOperand
        );
        assert_eq!(
            failed(Expr::Tuple(Tuple {
                elems: vec![var(1), var(0)]
            })),
            TypeError::FromErrorOperand
        );
        assert_eq!(
            failed(Expr::Proj(Proj {
                tuple: var(0),
                index: 0
            })),
            TypeError::FromErrorOperand
        );
        assert_eq!(failed(cond(1, 0, 1)), TypeError::FromErrorOperand);
    }

    #[test]
    #[should_panic(expected = "typed by type_of_call")]
    fn type_of_a_call_panics() {
        let call = Expr::<Untyped>::Call(Call {
            callee: crate::ast::CallTarget {
                name: Ustr::from("f"),
                resolved: None,
            },
            args: vec![],
        });
        let _ = type_in(call, &[]);
    }

    #[test]
    fn join_types() {
        let v = |t: Option<Type<VarId>>| {
            t.map(|t| t.map_vars(|v| format!("v{}", v.index())).to_string())
        };
        let n = Type::new(I32, vec![AxisPattern::Extent(Extent::Var(var(7)))]);
        assert_eq!(v(join_type(&ty(I32, &[Some(5)]), &n)).unwrap(), "i32[_]");
        assert_eq!(v(join_type(&segment(), &segment())).unwrap(), "i32[v8:v9]");
        assert_eq!(
            v(join_type(&segment(), &ty(I32, &[Some(3)]))).unwrap(),
            "i32[_:_]"
        );
        assert_eq!(
            v(join_type(&ty(I32, &[Some(3)]), &ty(I32, &[Some(3), None]))).unwrap(),
            "i32[_:_]"
        );
        let two = Type::new(
            I32,
            vec![AxisPattern::Segment {
                rank: Rank::Const(2),
                shp: None,
            }],
        );
        assert_eq!(
            v(join_type(&two, &ty(I32, &[Some(2), Some(3)]))).unwrap(),
            "i32[_,_]"
        );
        assert_eq!(join_type(&ty(I32, &[]), &ty(F64, &[])), None);
        let pair = ValueType::Tuple(vec![ty(I32, &[]), ty(I32, &[])]);
        let triple = ValueType::Tuple(vec![ty(I32, &[]), ty(I32, &[]), ty(I32, &[])]);
        assert_eq!(join(&pair, &triple), None);
        assert_eq!(join(&pair, &ValueType::Array(ty(I32, &[]))), None);
    }

    #[test]
    fn meet_types() {
        let v = |t: Option<Type<VarId>>| {
            t.map(|t| t.map_vars(|v| format!("v{}", v.index())).to_string())
        };
        let n = Type::new(I32, vec![AxisPattern::Extent(Extent::Var(var(7)))]);
        let m = Type::new(I32, vec![AxisPattern::Extent(Extent::Var(var(6)))]);
        // A constant over a pattern variable over `_`, per axis and in either order.
        assert_eq!(v(meet_type(&ty(I32, &[Some(5)]), &n)).unwrap(), "i32[5]");
        assert_eq!(v(meet_type(&n, &ty(I32, &[Some(5)]))).unwrap(), "i32[5]");
        assert_eq!(v(meet_type(&ty(I32, &[None]), &n)).unwrap(), "i32[v7]");
        assert_eq!(
            v(meet_type(
                &ty(I32, &[Some(2), None]),
                &ty(I32, &[None, Some(3)])
            ))
            .unwrap(),
            "i32[2,3]"
        );
        // Two different pattern variables keep the first.
        assert_eq!(v(meet_type(&m, &n)).unwrap(), "i32[v6]");
        // Identical patterns stay, segments included.
        assert_eq!(v(meet_type(&segment(), &segment())).unwrap(), "i32[v8:v9]");
        // Only one rank known: that one wins; neither: the first.
        assert_eq!(
            v(meet_type(&segment(), &ty(I32, &[Some(3)]))).unwrap(),
            "i32[3]"
        );
        assert_eq!(
            v(meet_type(&ty(I32, &[Some(3)]), &segment())).unwrap(),
            "i32[3]"
        );
        assert_eq!(
            v(meet_type(&Type::new_aud(I32), &segment())).unwrap(),
            "i32[_:_]"
        );
        // Provably different: base type, rank, two constants.
        assert_eq!(meet_type(&ty(I32, &[]), &ty(F64, &[])), None);
        assert_eq!(meet_type(&ty(I32, &[None]), &ty(I32, &[None, None])), None);
        assert_eq!(meet_type(&ty(I32, &[Some(2)]), &ty(I32, &[Some(3)])), None);
    }

    #[test]
    fn type_of_array_meets_its_elements() {
        let n = Type::new(I32, vec![AxisPattern::Extent(Extent::Var(var(4)))]);
        let env = [
            arr(I32, &[Some(2)]),
            Some(ValueType::Array(n)),
            arr(I32, &[Some(2), None]),
            arr(I32, &[None, Some(3)]),
            None,
            arr(I32, &[Some(3)]),
            arr(I32, &[None]),
        ];
        let lit = |elems: &[usize]| {
            type_in(
                Expr::Array(Array {
                    elems: elems.iter().map(|&i| var(i)).collect(),
                }),
                &env,
            )
        };
        assert_eq!(lit(&[0, 1]).unwrap(), "i32[2,2]");
        assert_eq!(lit(&[1, 0]).unwrap(), "i32[2,2]");
        assert_eq!(lit(&[6, 1]).unwrap(), "i32[2,v4]");
        assert_eq!(lit(&[2, 3]).unwrap(), "i32[2,2,3]");
        assert_eq!(
            lit(&[0, 5]),
            Err(TypeError::ElementsDiffer {
                index: 1,
                earlier: ty(I32, &[Some(2)]),
                other: ty(I32, &[Some(3)]),
            })
        );
        // Element 2 differs from the meet of elements 0 and 1 (`i32[2]`), not from element 0.
        assert_eq!(
            lit(&[6, 0, 5]),
            Err(TypeError::ElementsDiffer {
                index: 2,
                earlier: ty(I32, &[Some(2)]),
                other: ty(I32, &[Some(3)]),
            })
        );
    }

    #[test]
    fn provably_differs_on_base_rank_or_constant_extent() {
        let n = Type::new(I32, vec![AxisPattern::Extent(Extent::Var(var(3)))]);
        assert!(provably_differs(&ty(I32, &[Some(5)]), &ty(I32, &[Some(6)])));
        assert!(provably_differs(
            &ty(I32, &[Some(5)]),
            &ty(Usize, &[Some(5)])
        ));
        assert!(provably_differs(&ty(I32, &[None]), &ty(I32, &[None, None])));
        assert!(!provably_differs(&ty(I32, &[Some(5)]), &ty(I32, &[None])));
        assert!(!provably_differs(&ty(I32, &[Some(5)]), &n));
        assert!(!provably_differs(&ty(I32, &[Some(5)]), &segment()));
        assert!(!provably_differs(&Type::new_aud(I32), &ty(I32, &[])));
    }

    #[test]
    fn fold_cells_splits_by_the_neutral_rank() {
        let n = || AxisPattern::Extent(Extent::Var(var(3)));
        let m = || AxisPattern::Extent(Extent::Var(var(4)));
        let k = |k| AxisPattern::Extent(Extent::Const(k));
        let any = || AxisPattern::Extent(Extent::Any);
        // `k:s` and `d:shp`.
        let seg = |k| AxisPattern::Segment {
            rank: Rank::Const(k),
            shp: Some(var(9)),
        };
        let dseg = || segment().shape.0.remove(0);
        let t = |axes: Vec<AxisPattern<VarId>>| Type::new(I32, axes);
        let show = |t: &Type<VarId>| t.map_vars(|v| format!("v{}", v.index())).to_string();
        let cells = |neutral: Type<VarId>, arr: Type<VarId>| {
            fold_cells(&neutral, &arr).map(|c| (show(&c.ty), c.proven))
        };
        let ok = |ty: &str, proven| Ok((ty.to_owned(), proven));
        let error = |m: &str| Err(TypeError::Invalid(m.to_owned()));

        assert_eq!(cells(t(vec![]), segment()), ok("i32", true));
        assert_eq!(cells(t(vec![]), Type::new_aud(I32)), ok("i32", true));
        assert_eq!(cells(t(vec![n()]), t(vec![m(), n()])), ok("i32[v3]", true));
        assert_eq!(
            cells(t(vec![n()]), t(vec![dseg(), n()])),
            ok("i32[v3]", true)
        );
        assert_eq!(
            cells(t(vec![k(5)]), t(vec![any(), k(3)])),
            Err(TypeError::CellsDiffer {
                cell: t(vec![k(3)]),
                neutral: t(vec![k(5)]),
            })
        );
        assert_eq!(
            cells(t(vec![k(2), k(2)]), t(vec![n()])),
            error("the neutral element has rank 2, but the folded array only 1")
        );
        assert_eq!(
            cells(t(vec![any(), any(), any()]), t(vec![seg(2)])),
            error("the neutral element has rank 3, but the folded array only 2")
        );
        assert_eq!(
            cells(Type::scalar(F64), t(vec![])),
            error("the folded array has base type i32, but the neutral element f64")
        );
        assert_eq!(cells(segment(), t(vec![k(3), k(4)])), ok("i32[_:_]", false));
        assert_eq!(cells(t(vec![n()]), Type::new_aud(I32)), ok("i32[_]", false));
        assert_eq!(cells(t(vec![k(5)]), t(vec![seg(2)])), ok("i32[_]", false));
        assert_eq!(
            cells(t(vec![k(5)]), t(vec![m(), n()])),
            ok("i32[v3]", false)
        );
        // A segment taken in part.
        assert_eq!(
            cells(t(vec![n(), n()]), t(vec![seg(2), n()])),
            ok("i32[_,v3]", false)
        );
    }

    #[test]
    fn erase_pattern_vars_keeps_only_constants() {
        let ty = Type::new(
            I32,
            vec![
                AxisPattern::Extent(Extent::Var(var(3))),
                AxisPattern::Extent(Extent::Const(7)),
                AxisPattern::Segment {
                    rank: Rank::Const(2),
                    shp: Some(var(4)),
                },
                AxisPattern::Segment {
                    rank: Rank::Var {
                        name: Some(var(5)),
                        min: 1,
                    },
                    shp: Some(var(6)),
                },
            ],
        );
        assert_eq!(erase_pattern_vars(&ty).to_string(), "i32[_,7,2:_,_:_]");
    }

    #[test]
    fn satisfies_annotations() {
        let ann =
            |extents: &[Option<usize>]| ty(I32, extents).map_vars(|_| -> Never { unreachable!() });
        let x = ty(I32, &[None]);
        let v = Type::new_aud(I32);
        assert!(satisfies(&x, &ann(&[None])));
        assert!(satisfies(&v, &Type::new_aud(I32)));
        assert!(!satisfies(&x, &ann(&[Some(5)])));
        assert!(!satisfies(&v, &ann(&[None])));
        assert!(satisfies(&ty(I32, &[Some(5)]), &ann(&[Some(5)])));
        assert!(!satisfies(&ty(F64, &[None]), &ann(&[None])));
    }

    /// `sel`'s body `i32[o:oshp, i:ishp]` against its erased return type `i32[_:_,_:_]`,
    /// which does not derive; a constant extent is read from the front or the back.
    #[test]
    fn satisfies_two_segments_and_back_extents() {
        let seg = |d, s| AxisPattern::Segment {
            rank: Rank::Var {
                name: Some(var(d)),
                min: 0,
            },
            shp: Some(var(s)),
        };
        let body = Type::new(I32, vec![seg(0, 1), seg(2, 3)]);
        let erased = erase_pattern_vars(&body);
        assert_eq!(erased.to_string(), "i32[_:_,_:_]");
        assert!(satisfies(&body, &erased));

        let ty = Type::new(I32, vec![seg(0, 1), AxisPattern::Extent(Extent::Const(5))]);
        let five = AxisPattern::<Never>::Extent(Extent::Const(5));
        // `_>min:_`
        let any = |min| AxisPattern::Segment {
            rank: Rank::Var { name: None, min },
            shp: None,
        };
        assert!(satisfies(&ty, &Type::new(I32, vec![any(0), five.clone()])));
        assert!(!satisfies(&ty, &Type::new(I32, vec![any(1), five.clone()])));
        // An extent between two segments of variable rank is not proven.
        let between = Type::new(I32, vec![any(0), five, any(0)]);
        assert!(!satisfies(&ty, &between));
    }

    #[test]
    fn contradicts_only_what_the_type_shows() {
        let seg = |d, s| AxisPattern::Segment {
            rank: Rank::Var {
                name: Some(var(d)),
                min: 0,
            },
            shp: Some(var(s)),
        };
        let ext = |e| AxisPattern::Extent(e);
        let of = |axes: Vec<AxisPattern<VarId>>| Type::new(I32, axes);
        let n = || ext(Extent::Var(var(4)));
        let m = || ext(Extent::Var(var(5)));

        let ret = of(vec![seg(0, 1), n()]);
        assert!(!contradicts(&ret, &ret));
        assert!(!contradicts(&Type::new_aud(I32), &ret));
        assert!(!contradicts(&of(vec![seg(0, 1), ext(Extent::Any)]), &ret));
        assert!(contradicts(&of(vec![seg(0, 1), m()]), &ret));
        assert!(contradicts(&of(vec![seg(2, 3), n()]), &ret));
        // The rank `d` is not known to be 1.
        assert!(contradicts(&of(vec![ext(Extent::Any), n()]), &ret));
        // A scalar is below the minimum rank.
        assert!(contradicts(&of(vec![]), &ret));
        // Segments of variable rank are compared in order, from both ends.
        let two = of(vec![seg(0, 1), seg(2, 3)]);
        assert!(!contradicts(&two, &two));
        assert!(contradicts(&of(vec![seg(2, 3), seg(0, 1)]), &two));
        assert!(!contradicts(&Type::new_aud(I32), &two));
        // An extent between two segments, behind a segment that is the same.
        let mid = |e| of(vec![seg(0, 1), e, seg(2, 3)]);
        assert!(!contradicts(&mid(n()), &mid(n())));
        assert!(!contradicts(&mid(ext(Extent::Any)), &mid(n())));
        assert!(contradicts(&mid(m()), &mid(n())));
        // Two segments for one, and one for two.
        let one = of(vec![seg(6, 7)]);
        assert!(contradicts(&two, &one));
        assert!(contradicts(&one, &two));
    }

    /// A body's type against a declared return type of another rank or with constants.
    #[rstest]
    #[case("i32[_:_]", "i32[d:shp,4]", true, false)]
    #[case("i32[_:_]", "i32[5]", true, false)]
    #[case("i32[_:_]", "i32[n]", true, false)]
    #[case("i32[_:_]", "i32[2:s]", true, false)]
    #[case("i32[_>1:_]", "i32[5]", false, false)]
    #[case("i32[2,d:shp]", "i32[3,d:shp]", true, true)]
    #[case("i32[n,d:shp]", "i32[5,d:shp]", true, true)]
    #[case("i32[d:shp]", "i32[5]", false, true)]
    #[case("i32[d:shp]", "i32[n]", false, false)]
    #[case("i32[d:_]", "i32[5]", false, true)]
    #[case("i32[d:shp,_]", "i32[d:shp,4]", true, false)]
    #[case("i32[2:s,_:_]", "i32[3,_,_:_]", true, true)]
    fn return_type_of_a_body_of_unknown_rank(
        #[case] body: &str,
        #[case] ret: &str,
        #[case] rank: bool,
        #[case] differs: bool,
    ) {
        let p = program(&format!("fn f({body} a, {ret} b) -> i32 {{ 0i32 }}"));
        let params = &fundef(&p, "f").params;
        let (body, ret) = (&params[0].ty, &params[1].ty);
        assert_eq!(may_have_rank(body, ret), rank, "may_have_rank");
        assert_eq!(contradicts(body, ret), differs, "contradicts");
    }

    /// A constant between two segments of variable rank has no known place. The return type's
    /// names are body variables, which are erased before the comparison.
    #[rstest]
    #[case("i32[d:s,n,e:t]", true)]
    #[case("i32[d:s,_,e:t]", false)]
    #[case("i32[d:s,4,e:t]", false)]
    fn return_constant_without_a_place(#[case] body: &str, #[case] differs: bool) {
        let lets = "let p = 1; let q = 1; let r = 1; let u = 1;";
        let src = format!("fn f(usize d, usize e, {body} a) -> i32[p:q,4,r:u] {{ {lets} a }}");
        let p = program(&src);
        let f = fundef(&p, "f");
        let ValueType::Array(ret) = &f.ret else {
            panic!("an array return type");
        };
        let ret = ret.filter_map_vars(|v| f.pattern_vars.values().any(|p| p == v).then_some(*v));
        assert!(may_have_rank(&f.params[2].ty, &ret));
        assert_eq!(contradicts(&f.params[2].ty, &ret), differs);
    }

    #[test]
    fn refines_keeps_what_the_state_shows() {
        let arr = |ty: Type<VarId>| ValueType::Array(ty);
        let (n, m) = (var(1), var(2));
        let vec = |axis: AxisPattern<VarId>| arr(Type::new(I32, vec![axis]));
        let ext = |e: Extent<VarId>| vec(AxisPattern::Extent(e));
        // Only `_` is refined.
        assert!(refines(&ext(Extent::Const(2)), &ext(Extent::Any)));
        assert!(refines(&ext(Extent::Var(n)), &ext(Extent::Any)));
        assert!(refines(&ext(Extent::Var(n)), &ext(Extent::Var(n))));
        assert!(!refines(&ext(Extent::Var(m)), &ext(Extent::Var(n))));
        assert!(!refines(&ext(Extent::Const(2)), &ext(Extent::Var(n))));
        assert!(!refines(&ext(Extent::Any), &ext(Extent::Var(n))));
        assert!(!refines(&ext(Extent::Any), &ext(Extent::Const(2))));
        assert!(!refines(&arr(ty(F64, &[None])), &ext(Extent::Any)));
        // `i32[*]` accepts anything of the base type, a named segment only itself.
        let any = Type::new_aud(I32);
        assert!(refines(&ext(Extent::Const(2)), &arr(any.clone())));
        assert!(refines(&arr(ty(I32, &[])), &arr(any.clone())));
        assert!(!refines(&arr(any.clone()), &ext(Extent::Any)));
        let named = Type::new(
            I32,
            vec![AxisPattern::Segment {
                rank: Rank::Var {
                    name: Some(var(3)),
                    min: 0,
                },
                shp: Some(var(4)),
            }],
        );
        assert!(refines(&arr(named.clone()), &arr(named.clone())));
        assert!(!refines(&ext(Extent::Const(2)), &arr(named)));
        // A minimum rank is kept: a scalar is not `i32[_>0:_]`.
        let at_least_one = Type::new(
            I32,
            vec![AxisPattern::Segment {
                rank: Rank::Var { name: None, min: 1 },
                shp: None,
            }],
        );
        assert!(!refines(&arr(ty(I32, &[])), &arr(at_least_one.clone())));
        assert!(refines(&ext(Extent::Const(2)), &arr(at_least_one)));
    }

    #[test]
    fn refines_tuples_component_wise() {
        let a = |k| ty(I32, &[k]);
        let tuple = ValueType::Tuple;
        assert!(refines(
            &tuple(vec![a(Some(2)), a(None)]),
            &tuple(vec![a(None), a(None)])
        ));
        assert!(!refines(
            &tuple(vec![a(None), a(None)]),
            &tuple(vec![a(Some(2)), a(None)])
        ));
        assert!(!refines(
            &tuple(vec![a(None)]),
            &tuple(vec![a(None), a(None)])
        ));
        assert!(!refines(&ValueType::Array(a(None)), &tuple(vec![a(None)])));
    }

    // Signatures from source, called with a caller's parameters as arguments.

    fn program(src: &str) -> Program<Untyped> {
        let ctx = Ctx::new("IMPtest");
        let ast = crate::parse::scanparse(src, &ctx).unwrap();
        let mut p = lower::lower(ast, &ctx).unwrap();
        typepattern::validate(&mut p, &ctx).unwrap();
        typepattern::analyse(&mut p, &ctx).unwrap();
        p
    }

    fn fundef<'p>(p: &'p Program<Untyped>, name: &str) -> &'p Fundef<Untyped> {
        p.fundefs.iter().find(|f| f.name.as_str() == name).unwrap()
    }

    fn family(p: &Program<Untyped>, name: &str) -> FamilyId {
        FamilyId::new(
            p.families
                .keys()
                .position(|(n, _)| n.as_str() == name)
                .unwrap(),
        )
    }

    /// The `i`th UDF of `name`'s family.
    fn udf(p: &Program<Untyped>, name: &str, i: usize) -> Callee {
        let family = family(p, name);
        Callee::Udf {
            family,
            udf: p.families[family.index()][i],
        }
    }

    /// The parameters of `caller` at `positions`, as call arguments of unknown value.
    fn args<'f>(caller: &'f Fundef<Untyped>, positions: &[usize]) -> Vec<Arg<'f>> {
        positions
            .iter()
            .map(|&i| Arg {
                var: Some(caller.params[i].var),
                ..Arg::unknown(&caller.params[i].ty)
            })
            .collect()
    }

    /// `ty` with the caller's variable names.
    fn shown(caller: &Fundef<Untyped>, ty: &ValueType) -> String {
        show_with(ty, |v| {
            caller.vars[*v]
                .name
                .map_or("?".to_owned(), |s| s.to_string())
        })
    }

    fn pattern_var(f: &Fundef<Untyped>, name: &str) -> VarId {
        f.pattern_vars[&Ustr::from(name)]
    }

    #[test]
    fn resolve_selects_the_reachable_udfs() {
        let p = program(
            "\
fn foo(i32[5] a) -> i32[5] { a }
fn foo(i32[n] a) -> i32[n] { a }
fn foo(i32[d:s] a) -> i32[d:s] { a }
fn g(i32[_] x, i32[_,_] y, i32[5] z) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let (foo, g) = (family(&p, "foo"), fundef(&p, "g"));
        let call = |pos| {
            let a = args(g, &[pos]);
            let callee = resolve(foo, &sigs, &a).unwrap();
            (callee, shown(g, &type_of_call(&callee, &sigs, &a)))
        };
        // `foo(i32[5])` may match, `foo(i32[n])` surely does and shadows `foo(i32[d:s])`
        // (not `foo(i32[_:_])`: `typepattern::validate` rejects `_:_` in a return type).
        assert_eq!(call(0), (Callee::Wrapper(foo), "i32[_]".to_owned()));
        assert_eq!(call(1), (udf(&p, "foo", 2), "i32[_,_]".to_owned()));
        assert_eq!(call(2), (udf(&p, "foo", 0), "i32[5]".to_owned()));
    }

    #[test]
    fn rank_mismatch_matches_no_udf() {
        let p = program(
            "\
fn foo(i32[n] a) -> i32[n] { a }
fn g(i32[_,_] y) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        assert_eq!(
            resolve(family(&p, "foo"), &sigs, &args(fundef(&p, "g"), &[0])),
            None
        );
    }

    #[test]
    fn repeated_pattern_variable_needs_a_proof() {
        let p = program(
            "\
fn foo(i32[n] a, i32[n] b) -> i32[n] { a }
fn g(i32[_] a, i32[_] b, i32[k] c, i32[5] d, i32[3] e) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let (foo, g) = (family(&p, "foo"), fundef(&p, "g"));
        let call = |pos: &[usize]| resolve(foo, &sigs, &args(g, pos));
        assert_eq!(call(&[0, 0]), Some(udf(&p, "foo", 0)));
        assert_eq!(call(&[0, 1]), Some(Callee::Wrapper(foo)));
        assert_eq!(call(&[3, 3]), Some(udf(&p, "foo", 0)));
        assert_eq!(call(&[3, 4]), None);
        // `n` becomes the caller's `k`.
        let a = args(g, &[2, 2]);
        let callee = resolve(foo, &sigs, &a).unwrap();
        assert_eq!(callee, udf(&p, "foo", 0));
        assert_eq!(shown(g, &type_of_call(&callee, &sigs, &a)), "i32[k]");
    }

    #[test]
    fn arguments_without_a_var_prove_nothing_equal() {
        let p = program(
            "\
fn foo(i32[n] a, i32[n] b) -> i32[n] { a }
fn g(i32[_] a) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let sig = &sigs.fundefs[FundefId::new(0)];
        let a = args(fundef(&p, "g"), &[0, 0]);
        assert!(bind(sig, &a).surely_matches());
        let anonymous: Vec<_> = a.iter().map(|a| Arg::unknown(a.ty)).collect();
        let m = bind(sig, &anonymous);
        assert!(m.can_match());
        assert!(!m.surely_matches());
    }

    #[test]
    fn repeated_variable_on_different_axes_of_one_argument_is_not_proven() {
        let p = program(
            "\
fn foo(i32[n,n] a) -> i32 { 0i32 }
fn g(i32[_,_] x) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let m = bind(
            &sigs.fundefs[FundefId::new(0)],
            &args(fundef(&p, "g"), &[0]),
        );
        assert!(m.can_match());
        assert!(!m.surely_matches());
    }

    #[test]
    fn repeated_variable_as_extent_and_rank_of_one_axis_is_not_proven() {
        // `n` is bound as `x`'s extent and as the rank of `x`'s one axis: equal only if it is 1.
        let p = program(
            "\
fn foo(i32[n] a, i32[n:s] b) -> i32 { 0i32 }
fn g(i32[_] x) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let (foo, g) = (family(&p, "foo"), fundef(&p, "g"));
        let a = args(g, &[0, 0]);
        let m = bind(&sigs.fundefs[FundefId::new(0)], &a);
        assert!(m.can_match());
        assert!(!m.surely_matches());
        assert_eq!(resolve(foo, &sigs, &a), Some(Callee::Wrapper(foo)));
    }

    #[test]
    fn bind_splits_segments_once_the_rank_is_bound() {
        let p = program(
            "\
fn take(usize[o] sv, i32[o:oshp,i:ishp] arr) -> i32[o:sv,i:ishp] { arr }
fn sel(usize[o] idx, i32[o:oshp,i:ishp] arr) -> i32[i:ishp] { arr }
fn g(usize[2] idx, i32[5,6,7] arr, i32[_:_] any) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let g = fundef(&p, "g");
        let take = fundef(&p, "take");
        let var = |name| pattern_var(take, name);
        let c = |k| Extent::Const(k);

        let a = args(g, &[0, 1]);
        let m = bind(&sigs.fundefs[FundefId::new(0)], &a);
        assert!(m.surely_matches());
        assert_eq!(m.extent(var("o")), c(2));
        assert_eq!(m.rank(var("o")), Some(2));
        assert_eq!(m.shape(var("oshp")), Some(vec![c(5), c(6)]));
        assert_eq!(m.rank(var("i")), Some(1));
        assert_eq!(m.shape(var("ishp")), Some(vec![c(7)]));
        let ty = |name, i| shown(g, &type_of_call(&udf(&p, name, i), &sigs, &a));
        assert_eq!(ty("take", 0), "i32[_,_,7]");
        assert_eq!(ty("sel", 0), "i32[7]");

        // An argument of unknown rank cannot be split.
        let m = bind(&sigs.fundefs[FundefId::new(1)], &args(g, &[0, 2]));
        assert!(m.can_match());
        assert!(!m.surely_matches());
        assert_eq!(m.shape(var("oshp")), None);
        assert_eq!(m.rank(var("i")), None);
    }

    #[test]
    fn rank_variable_used_as_an_extent() {
        let p = program(
            "\
fn sel(usize[n] idx, usize[n:shp] arr) -> usize { @selVxA(idx, arr) }
fn g(usize[d] iv, usize[r:s] a, usize[2] two, usize[4,5] b, usize[4,5,6] c) -> usize { 0 }",
        );
        let sigs = signatures(&p);
        let (sel, g) = (fundef(&p, "sel"), fundef(&p, "g"));
        let n = pattern_var(sel, "n");
        let shp = pattern_var(sel, "shp");
        let sig = &sigs.fundefs[FundefId::new(0)];

        let m = bind(sig, &args(g, &[0, 1]));
        assert_eq!(m.extent(n), Extent::Var(pattern_var(g, "d")));
        assert_eq!(m.rank(n), None);
        assert!(m.can_match());
        assert!(!m.surely_matches());

        let m = bind(sig, &args(g, &[2, 3]));
        assert!(m.surely_matches());
        let shape = Some(vec![Extent::Const(4), Extent::Const(5)]);
        assert_eq!(m.shape(shp), shape);

        assert!(!bind(sig, &args(g, &[2, 4])).can_match());
    }

    #[test]
    fn segment_variables_of_the_caller_are_not_carried() {
        let p = program(
            "\
fn + (usize a, usize b) -> usize { @addSxS(a, b) }
fn + (usize a, usize[d>0:shp] b) -> usize[d>0:shp] { b }
fn + (usize[d>0:shp] a, usize b) -> usize[d>0:shp] { a }
fn + (usize[d>0:shp] a, usize[d>0:shp] b) -> usize[d>0:shp] { a }
fn g(usize[d:shp] a, usize[d:shp] b) -> usize { 0 }",
        );
        let sigs = signatures(&p);
        let (add, g) = (family(&p, "+"), fundef(&p, "g"));
        let a = args(g, &[0, 1]);
        let callee = resolve(add, &sigs, &a).unwrap();
        assert_eq!(callee, Callee::Wrapper(add));
        assert_eq!(shown(g, &type_of_call(&callee, &sigs, &a)), "usize[_:_]");
    }

    #[test]
    fn type_of_call_substitutes_tuple_results() {
        let p = program(
            "\
fn pair(i32[n] a) -> (i32[n], i32) { (a, 0i32) }
fn g(i32[k] c) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let g = fundef(&p, "g");
        let a = args(g, &[0]);
        let callee = resolve(family(&p, "pair"), &sigs, &a).unwrap();
        assert_eq!(callee, udf(&p, "pair", 0));
        assert_eq!(shown(g, &type_of_call(&callee, &sigs, &a)), "(i32[k], i32)");
    }

    /// `h`'s `d1` comes from the later argument `b`, so `a` splits once `b`'s length is known.
    #[test]
    fn bind_derives_from_a_later_argument() {
        let p = program(
            "\
fn h(i32[d1:s1, d2:s2] a, usize[d1] b) -> i32[d2:s2] { a }
fn g(i32[2,3,4] a, usize[1] one, usize[4] four, i32[_:_] any) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let (h, g) = (family(&p, "h"), fundef(&p, "g"));
        let a = args(g, &[0, 1]);
        let callee = resolve(h, &sigs, &a).unwrap();
        assert_eq!(callee, udf(&p, "h", 0));
        assert_eq!(shown(g, &type_of_call(&callee, &sigs, &a)), "i32[3,4]");
        assert_eq!(resolve(h, &sigs, &args(g, &[0, 2])), None);
        let a = args(g, &[3, 1]);
        assert_eq!(resolve(h, &sigs, &a), Some(Callee::Wrapper(h)));
        assert_eq!(
            shown(g, &type_of_call(&Callee::Wrapper(h), &sigs, &a)),
            "i32[_:_]"
        );
    }

    /// The same caller variable read the same way proves a shared rank and shape equal, also
    /// when its rank is not known.
    #[test]
    fn same_argument_proves_shared_segments() {
        let p = program(
            "\
fn foo(i32[d:s] a, i32[d:s] b) -> i32 { 0i32 }
fn g(i32[_:_] x, i32[_:_] y) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let (foo, g) = (family(&p, "foo"), fundef(&p, "g"));
        assert_eq!(
            resolve(foo, &sigs, &args(g, &[0, 0])),
            Some(udf(&p, "foo", 0))
        );
        assert_eq!(
            resolve(foo, &sigs, &args(g, &[0, 1])),
            Some(Callee::Wrapper(foo))
        );
    }

    /// A rank bound is proven only by the argument's lower bound (`Num::min`) when its rank
    /// is unknown.
    #[test]
    fn rank_bound_is_proven_by_a_lower_bound() {
        let p = program(
            "\
fn p(i32[_>0:_] a) -> i32 { 0i32 }
fn g(i32[_>1:_] x, i32[_:_] y, i32 z) -> i32 { 0i32 }",
        );
        let sigs = signatures(&p);
        let (pf, g) = (family(&p, "p"), fundef(&p, "g"));
        let call = |pos| resolve(pf, &sigs, &args(g, &[pos]));
        assert_eq!(call(0), Some(udf(&p, "p", 0)));
        assert_eq!(call(1), Some(Callee::Wrapper(pf)));
        assert_eq!(call(2), None);
    }
}
