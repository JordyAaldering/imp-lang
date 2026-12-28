//! # Validate type patterns (`typepattern::validate`)
//!
//! Rejects signatures whose type patterns cannot be resolved, before `typepattern::analyse`
//! generates code for them.
//!
//! **Runs:** after `parse`, before `typepattern::analyse`. **Input:** `ast::ParseProgram`. Only
//! signatures are inspected. **Establishes:** every signature's parameter patterns derive (`derive`
//! returns `Ok`); no pattern variable is both a number and a shape, in the parameter and return
//! types together; a shape variable has one rank and a rank variable one bound everywhere, in the
//! parameter and return types together; a parameter in a pattern is not in its own pattern, and
//! is named only where its value fits: a rank-0 `usize` parameter as an extent or a segment's
//! rank, a rank-1 `usize` parameter as a segment's shape.
//!
//! ## Examples
//!
//! ```imp
//! fn foo(i32[d1:shp1,d2:shp2] a) -> i32   // rejected: ambiguous split of `a` (`d1`, `d2`)
//! fn bar(i32[n] a, i32[_:n] b) -> i32     // rejected: `n` is a number and a shape
//! fn qux(i32[d:s] a, i32[e:s] b) -> i32   // rejected: `s` has rank `d` and rank `e`
//! fn quy(i32[d>0:s] a, i32[d:t] b) -> i32 // rejected: `d` is written `d>0` and `d`
//! fn baz(i32[a, n] a) -> i32              // rejected: `a` is in its own pattern
//! fn h(i32[d1:s1, d2:s2] a, usize[d1] b)  // accepted: `b` defines `d1`, so `a` splits
//! fn r(usize n, i32[n] a) -> i32          // accepted: a value occurrence of `n`
//! fn cat(i32[n] a, i32[m] b) -> i32[o]    // accepted: `o` is a return-only variable
//! ```
//!
//! ## Edge cases
//!
//! - Every element type of a tuple return type is checked.
//! - An ambiguous split is reported once per parameter that keeps a segment of underived rank,
//!   at that parameter, naming the rank variables of its underived segments, or "a
//!   segment" when they are anonymous (`i32[_:_, _:_] a`).
//! - A position counts from the front until a segment is subtracted, so
//!   `fn f(i32[d:s, n:t, n] a)` is an ambiguous split naming `d, n`, although `n` is the last
//!   axis.
//! - A name used both as a number and as a shape is reported once, at the first parameter at
//!   which both uses have occurred, or at the return type when it takes the return type to
//!   clash: `fn f(i32[d:s] a) -> i32[d:d]` and `fn h(i32[n] a) -> i32[d:d]`. A
//!   parameter name in the return type is left to the parameter-name checks below. A parameter name with a
//!   misuse error gets no clash error: `fn f(usize n, i32[n] a, i32[_:n] b)` reports
//!   only that `n` is not a vector.
//! - A clash and an ambiguous split are both reported, whether the clash is among the
//!   parameters or completed by the return type: `fn f(i32[d1:s1, d2:s2] a, i32[n] b,
//!   i32[_:n] c)` reports the split of `a` and the clash of `n`.
//! - A shape variable has one rank everywhere: `i32[d:s]` with `i32[e:s]` or `i32[2:s]` is
//!   rejected, although a call could make the ranks equal. A bounded anonymous rank (`_>0:s`)
//!   goes only with itself. Only `_:s`, which says nothing about the rank, goes with any.
//! - A rank variable has one bound everywhere, whatever the shape variables: `i32[d>0:s]` with
//!   `i32[d:s]` or `i32[d:t]` is rejected. A use as an extent (`usize[d]`) has no bound to compare.
//! - Both are reported once per variable, at the first parameter that differs from the first
//!   occurrence, or at the return type. A misused parameter name gets no such error.
//! - The return type may use return-only variables and `_:_`: it is static information.
//! - A parameter in its own pattern is rejected: `fn f(usize[n] n)`. A parameter named
//!   in another parameter's pattern is checked like one in the return type (below), and
//!   reported at the parameter whose type names it, once per name there:
//!   `fn f(i32 n, i32[n] a)` ("is used as an extent but is not `usize`"). These are the
//!   signatures `derive` rejects with `DeriveError::Value`, with a message per misuse. Should
//!   the two rule sets drift apart, a `Value` error with no misuse reported gets a fallback
//!   error per parameter ("does not fit its use in a type pattern").
//! - The return type may name a parameter for its value: `fn f(usize n) -> usize[n]`, `fn
//!   f(usize n, i32[d:s] a) -> i32[n:t]` and `fn f(usize[o] sv, i32[o:s] a) -> i32[o:sv]` are
//!   accepted. A rank-1 parameter is one whose type is exactly one extent axis or exactly one
//!   segment of constant rank 1 (`usize[1:s] sv`). `lower` keeps such a name, so
//!   `typecheck::type_infer` compares it with the body's type. Other uses are rejected once per
//!   name at the return type, each with its own message: a non-scalar as an extent or a rank
//!   (`fn f(i32[n] x) -> i32[x]`: "is used as an extent but is not a scalar"), and a non-vector
//!   as a shape (`fn f(usize n, i32[d:s] a) -> i32[d:n]`: "is used as a shape but is not a
//!   vector").
//! - A parameter used as an extent, a rank or a segment's shape must have base type `usize`:
//!  `fn f(f32 n) -> i32[n]` ("is used as an extent but is not `usize`") and
//!   `fn f(i32[o] sv, i32[o:s] a) -> i32[o:sv]` ("is used as a shape but is not `usize`") are
//!   rejected. A parameter of the wrong rank gets only the rank message, not also this one.
//!
//! ## Implementation
//!
//! Calls `derive` on the parameter types and turns its errors into diagnostics: one per
//! underived parameter at that parameter, then one per clashing name that is not a misused
//! parameter at the parameter found by `clash_span`. `return_clashes` adds the names that clash
//! only with the return types counted, reported at the return type. After the misuse checks,
//! `rank_mismatches` walks the segments of all types once, in order, for both `RankMismatch`
//! and `BoundMismatch`; its set of reported names starts with the misused ones, so a name gets
//! one of these errors. The own-pattern and parameter-name checks walk the types by name, and
//! report a misused parameter name at the parameter whose type names it, or at the return type
//! (`ParseFundef::ret_span`). Every message is a `PatternError`.
//!
//! ## Limitations
//!
//! - A shape vector's length is not checked against the segment's rank:
//!   `fn f(usize[2] sv, i32[3:q] a) -> i32[3:sv]` is accepted. That belongs to type checking.
//! - The phase abbreviation `typepattern::validate` predates the rename from "check" to "validate".

use std::collections::{HashMap, HashSet};

use thiserror::Error;

use crate::common::derivation::{DeriveError, Underived, Use, derive};
use crate::prelude::*;

/// Not all patterns that can be constructed from the grammar are resolvable. This phase
/// rejects signatures whose pattern variables cannot be derived at compile time.
pub fn validate(program: &mut ParseProgram, _ctx: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let mut diags = Vec::new();
    for fundef in &program.fundefs {
        validate_fundef(fundef, &mut diags);
    }
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

/// Why a signature's type patterns are rejected.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
enum PatternError {
    #[error("parameter `{0}` occurs in its own pattern")]
    OwnPattern(Ustr),
    #[error("parameter `{var}` is used as {misuse}")]
    Misused { var: Ustr, misuse: Misuse },
    /// `vars` are the rank variables of the parameter's underived segments; empty when they
    /// are anonymous.
    #[error("ambiguous split of `{param}`: the rank of {} cannot be derived", underived(.vars))]
    AmbiguousSplit { param: Ustr, vars: Vec<Ustr> },
    #[error("pattern variable `{0}` is used both as a number (an extent or a rank) and as a shape")]
    Clash(Ustr),
    /// `first` and `other` are the ranks as written.
    #[error(
        "shape variable `{shp}` has rank `{first}` in one pattern and rank `{other}` in another"
    )]
    RankMismatch {
        shp: Ustr,
        first: String,
        other: String,
    },
    /// `first` and `other` are the rank variable and its bound as written.
    #[error("rank variable `{var}` is written `{first}` in one pattern and `{other}` in another")]
    BoundMismatch {
        var: Ustr,
        first: String,
        other: String,
    },
    /// A parameter `derive` rejects that no misuse check reported.
    #[error("parameter `{0}` does not fit its use in a type pattern")]
    Misfit(Ustr),
}

impl PatternError {
    fn at(self, span: Span) -> Diagnostic {
        Diagnostic::error(span, self.to_string())
    }
}

/// The underived segments of an ambiguous split: their rank variables, or "a segment".
fn underived(vars: &[Ustr]) -> String {
    if vars.is_empty() {
        "a segment".to_string()
    } else {
        let names: Vec<_> = vars.iter().map(|v| format!("`{v}`")).collect();
        names.join(", ")
    }
}

fn validate_fundef(fundef: &ParseFundef, diags: &mut Vec<Diagnostic>) {
    phase_log!("validating type patterns of {}", fundef.name);

    let param_names: HashSet<Ustr> = fundef.params.iter().map(|p| p.name).collect();
    // The parameter names with an own-pattern or misuse error, in any parameter's type.
    let mut misused = HashSet::new();
    for param in &fundef.params {
        let mut reported = HashSet::new();
        if pattern_uses(&param.ty).any(|(var, _)| var == param.name) {
            reported.insert(param.name);
            diags.push(PatternError::OwnPattern(param.name).at(param.span));
        }
        for (var, misuse) in misused_params(&param.ty, fundef) {
            if reported.insert(var) {
                diags.push(PatternError::Misused { var, misuse }.at(param.span));
            }
        }
        misused.extend(reported);
    }

    let params: Vec<_> = (fundef.params.iter())
        .map(|param| (param.name, &param.ty))
        .collect();
    match derive(&params) {
        Ok(_) => {}
        Err(DeriveError::Underived(underived)) => ambiguous_splits(fundef, underived, diags),
        // A misused parameter's clash follows from the misuse, so only the misuse is reported.
        // The split first, as with a clash completed by the return type.
        Err(DeriveError::Clash { names, underived }) => {
            if let Some(underived) = underived {
                ambiguous_splits(fundef, underived, diags);
            }
            for name in names.into_iter().filter(|name| !misused.contains(name)) {
                diags.push(PatternError::Clash(name).at(clash_span(fundef, name)));
            }
        }
        // Reported above, with a message per misuse. The fallback covers a misfit that those
        // checks miss, so that `typepattern::analyse` never sees a signature `derive` rejects.
        Err(DeriveError::Value(names)) => {
            if misused.is_empty() {
                for name in names {
                    let param = (fundef.params.iter())
                        .find(|p| p.name == name)
                        .expect("`derive` names misfit parameters");
                    diags.push(PatternError::Misfit(name).at(param.span));
                }
            }
        }
    }

    let ret_types = match &fundef.ret {
        ValueType::Array(ty) => std::slice::from_ref(ty),
        ValueType::Tuple(types) => types.as_slice(),
    };
    for name in return_clashes(fundef, ret_types, &param_names) {
        diags.push(PatternError::Clash(name).at(fundef.ret_span));
    }
    let mut reported = HashSet::new();
    for (var, misuse) in ret_types.iter().flat_map(|ty| misused_params(ty, fundef)) {
        if reported.insert(var) {
            diags.push(PatternError::Misused { var, misuse }.at(fundef.ret_span));
        }
    }
    misused.extend(reported);
    rank_mismatches(fundef, ret_types, misused, diags);
}

/// An `AmbiguousSplit` error per parameter that `underived` leaves with a segment of unknown
/// rank.
fn ambiguous_splits(fundef: &ParseFundef, underived: Underived<Ustr>, diags: &mut Vec<Diagnostic>) {
    for (arg, vars) in underived.args {
        let param = &fundef.params[arg];
        let error = PatternError::AmbiguousSplit {
            param: param.name,
            vars,
        };
        diags.push(error.at(param.span));
    }
}

/// A `RankMismatch` error per shape variable whose segments write different ranks, and a
/// `BoundMismatch` error per rank variable whose segments write different bounds, in the
/// parameter types and then `ret_types`. The names in `misused` are skipped.
fn rank_mismatches(
    fundef: &ParseFundef,
    ret_types: &[ParseType],
    misused: HashSet<Ustr>,
    diags: &mut Vec<Diagnostic>,
) {
    let types = (fundef.params.iter().map(|p| (&p.ty, p.span)))
        .chain(ret_types.iter().map(|ty| (ty, fundef.ret_span)));
    // The first rank of each shape variable, and the first occurrence of each rank variable.
    let mut ranks: HashMap<Ustr, &Rank<Ustr>> = HashMap::new();
    let mut bounds: HashMap<Ustr, &Rank<Ustr>> = HashMap::new();
    let mut reported = misused;
    for (ty, span) in types {
        for axis in &ty.shape.0 {
            let AxisPattern::Segment { rank, shp } = axis else {
                continue;
            };
            if let Rank::Var { name: Some(d), .. } = rank {
                let first = *bounds.entry(*d).or_insert(rank);
                if first != rank && reported.insert(*d) {
                    let (first, other) = (show_rank(first), show_rank(rank));
                    diags.push(
                        PatternError::BoundMismatch {
                            var: *d,
                            first,
                            other,
                        }
                        .at(span),
                    );
                }
            }
            let (Some(shp), false) = (*shp, matches!(rank, Rank::Var { name: None, min: 0 }))
            else {
                continue;
            };
            let first = *ranks.entry(shp).or_insert(rank);
            // Two bounds of one rank variable are a `BoundMismatch`.
            let same = match (first, rank) {
                (Rank::Var { name: Some(d), .. }, Rank::Var { name: Some(e), .. }) => d == e,
                _ => first == rank,
            };
            if !same && reported.insert(shp) {
                let (first, other) = (show_rank(first), show_rank(rank));
                diags.push(PatternError::RankMismatch { shp, first, other }.at(span));
            }
        }
    }
}

/// `rank` as written: `2`, `d`, `d>0`, `_>0`.
fn show_rank(rank: &Rank<Ustr>) -> String {
    match rank {
        Rank::Const(k) => k.to_string(),
        Rank::Var { name, min } => {
            let name = name.as_ref().map_or("_", |d| d.as_str());
            match min {
                0 => name.to_owned(),
                min => format!("{name}>{}", min - 1),
            }
        }
    }
}

/// The pattern variables that the return types `ret_types` make a clash: used both as
/// a number and as a shape once the return types are counted, but not in the parameter types
/// alone (`derive` reports those). In order of first use. Parameter names are skipped: their
/// use in the return type is checked by `misused_params`.
fn return_clashes(
    fundef: &ParseFundef,
    ret_types: &[ParseType],
    param_names: &HashSet<Ustr>,
) -> Vec<Ustr> {
    let (mut number, mut shape) = (HashSet::new(), HashSet::new());
    for (var, used) in fundef.params.iter().flat_map(|p| pattern_uses(&p.ty)) {
        (if used == Use::Shape {
            &mut shape
        } else {
            &mut number
        })
        .insert(var);
    }
    let param_clashes: HashSet<Ustr> = number.intersection(&shape).copied().collect();
    let mut clashes = Vec::new();
    for (var, used) in ret_types.iter().flat_map(pattern_uses) {
        if param_names.contains(&var) {
            continue;
        }
        (if used == Use::Shape {
            &mut shape
        } else {
            &mut number
        })
        .insert(var);
        if number.contains(&var)
            && shape.contains(&var)
            && !param_clashes.contains(&var)
            && !clashes.contains(&var)
        {
            clashes.push(var);
        }
    }
    clashes
}

/// The span of the first parameter at which `name` has been used both as a number and as a
/// shape, counting the parameters before it.
fn clash_span(fundef: &ParseFundef, name: Ustr) -> Span {
    let (mut number, mut shape) = (false, false);
    for param in &fundef.params {
        for (var, used) in pattern_uses(&param.ty) {
            if var == name {
                *(if used == Use::Shape {
                    &mut shape
                } else {
                    &mut number
                }) = true;
            }
        }
        if number && shape {
            return param.span;
        }
    }
    unreachable!("`derive` reports a clash only for a name used both ways")
}

/// How a type misuses a parameter name. The message completes "parameter `n` is used as";
/// it derives `Error` only for its `Display`, and is reported as `PatternError::Misused`.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
enum Misuse {
    /// As an extent, but the parameter is not a scalar.
    #[error("an extent but is not a scalar")]
    Extent,
    /// As a segment's shape, but the parameter is not a vector.
    #[error("a shape but is not a vector")]
    Shape,
    /// As a segment's rank, but the parameter is not a scalar.
    #[error("a rank but is not a scalar")]
    Rank,
    /// As an extent, but the parameter's base type is not `usize`.
    #[error("an extent but is not `usize`")]
    ExtentNotUsize,
    /// As a segment's shape, but the parameter's base type is not `usize`.
    #[error("a shape but is not `usize`")]
    ShapeNotUsize,
    /// As a segment's rank, but the parameter's base type is not `usize`.
    #[error("a rank but is not `usize`")]
    RankNotUsize,
}

/// The parameter names that type `ty` uses where their value does not fit,
/// in order, with repeats. Allowed: a rank-0 `usize` parameter as an extent or a segment's
/// rank, a rank-1 `usize` parameter (exactly one extent axis, or exactly one segment of
/// constant rank 1) as a segment's shape. A wrong rank is reported instead of a wrong base
/// type.
fn misused_params(ty: &ParseType, fundef: &ParseFundef) -> Vec<(Ustr, Misuse)> {
    let misuse = |(var, used): (Ustr, Use)| {
        let pty = &fundef.params.iter().find(|p| p.name == var)?.ty;
        let (fits, wrong_rank, wrong_base) = match used {
            Use::Extent => (
                pty.shape.0.is_empty(),
                Misuse::Extent,
                Misuse::ExtentNotUsize,
            ),
            Use::Rank => (pty.shape.0.is_empty(), Misuse::Rank, Misuse::RankNotUsize),
            Use::Shape => (
                pty.get_vector().is_some(),
                Misuse::Shape,
                Misuse::ShapeNotUsize,
            ),
        };
        if !fits {
            Some((var, wrong_rank))
        } else if pty.base != BaseType::Usize {
            Some((var, wrong_base))
        } else {
            None
        }
    };
    pattern_uses(ty).filter_map(misuse).collect()
}

/// The pattern variables a type names, in order, with repeats, each with its use.
fn pattern_uses(ty: &ParseType) -> impl Iterator<Item = (Ustr, Use)> + '_ {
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
