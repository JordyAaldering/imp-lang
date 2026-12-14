//! # Validate type patterns (`CTP`)
//!
//! Rejects signatures whose type patterns cannot be resolved, before `ATP` generates code for
//! them.
//!
//! **Runs:** after `SCP`, before `ATP`. **Input:** `ast::ParseProgram`. Only signatures are
//! inspected. **Establishes:** each function has at most one unconstrained rank capture in its
//! parameters, each parameter pattern leaves at most one item between its front and back
//! parts (Q97), every rank variable in the return type is defined by a parameter, no pattern
//! variable in a parameter type has the same name as a parameter, and the return type names a
//! parameter only where its value fits: a rank-0 `usize` parameter as an extent, a rank-1
//! `usize` parameter as a segment's shape (Q81, Q82).
//!
//! ## Examples
//!
//! ```imp
//! fn foo(i32[d1:shp1,d2:shp2] a) -> i32   // rejected: ambiguous split of `a`
//! fn bar(i32[n] a) -> i32[d:shp]          // rejected: `d` is not defined by any parameter
//! fn baz(i32[a, n] a) -> i32               // rejected: pattern variable `a` is a parameter
//! ```
//!
//! ## Edge cases
//!
//! - A nameless rank (`_:_`) always counts as an unconstrained capture, so `-> i32[_:_]` is
//!   rejected.
//! - Every element type of a tuple return type is checked.
//! - A pattern variable named like any parameter is rejected (Q79): `a` is an array but would
//!   be a scalar in its pattern, and `ATP`'s prelude, which names parameters by name, would
//!   read the pattern variable instead (`let d = @dimA(d); let s = @shapeA(d);`). It is
//!   reported once per name at each parameter whose type names it. Parameter names therefore
//!   never count as bound pattern variables.
//! - A parameter pattern must split as `bind` splits it (Q97): items are placed from the front
//!   while their length is known, then from the back, and at most one item may be left in the
//!   middle. `fn f(i32[d:s, n] a)` is accepted (`n` is the last axis), `fn f(i32[d:s, n, n:t] a)`
//!   is rejected at the parameter: `n:t` cannot be placed from the back before `n` is bound.
//!   So is `fn f(i32[d:s, d:t] a)` (also with `d>0:s`): `d` is bound only after `d:s` is
//!   placed, so neither segment can be placed. When the function already has the "unconstrained
//!   rank captures" error, this error is suppressed for the whole function, at every parameter.
//! - The return type may name a parameter for its value (Q81): `fn f(usize n) -> usize[n]`
//!   and `fn f(usize[o] sv, i32[o:s] a) -> i32[o:sv]` are accepted. A rank-1 parameter is one
//!   whose type is exactly one extent axis or exactly one segment of constant rank 1
//!   (`usize[1:s] sv`). `LOWER` turns such an extent into `_` (Q28), so the dependency is lost.
//!   Other uses are rejected once per name at the return type, each with its own message: a
//!   non-scalar as an extent (`fn f(i32[n] x) -> i32[x]`: "is used as an extent but is not a
//!   scalar"), a non-vector as a shape (`fn f(usize n, i32[d:s] a) -> i32[d:n]`: "is used as a
//!   shape but is not a vector"), and any parameter as a segment's rank ("cannot be a
//!   segment's rank"). A parameter as a return rank gets only that error, not also the
//!   unconstrained-return-rank error.
//! - A parameter used as an extent or a segment's shape must have base type `usize` (Q82):
//!   `fn f(f32 n) -> i32[n]` ("is used as an extent but is not `usize`") and
//!   `fn f(i32[o] sv, i32[o:s] a) -> i32[o:sv]` ("is used as a shape but is not `usize`") are
//!   rejected. A parameter of the wrong rank gets only the rank message, not also this one.
//!
//! ## Implementation
//!
//! Walks the parameters left to right, collecting the pattern variables seen so far. A segment
//! pattern (`d:shp`) whose rank variable has not been seen yet, or that has no name, counts as
//! an unconstrained rank capture. Before each parameter, `has_unplaceable_middle` replays the
//! front-then-back placement with the variables bound so far. Errors are diagnostics: a second
//! capture at the parameter that holds it, a parameter whose middle cannot be placed, an
//! unconstrained return rank at the return type (`ParseFundef::ret_span`), a pattern variable named
//! like a parameter at the parameter whose type names it, a misused parameter name at the
//! return type.
//!
//! ## Limitations
//!
//! - Order-dependent: `foo(i32[d1:shp1,d2:shp2] a, i32[d1] b)` is rejected, because `d1` is
//!   only seen after `a`. The intended semantics (defining occurrences, see the glossary)
//!   accept it.
//! - The count is per function, not per parameter, so `foo(i32[d:s] a, i32[e:t] b)` is
//!   rejected even though each parameter splits unambiguously.
//! - The count also runs left to right within a parameter, so `fn f(i32[d:s, n:t, n] a)` is
//!   rejected (`n:t` counts as a second capture), although placing from the back would bind
//!   `n` first and leave only `d:s` in the middle.
//! - A shape vector's length is not checked against the segment's rank:
//!   `fn f(usize[2] sv, i32[3:q] a) -> i32[3:sv]` is accepted. That belongs to type checking.
//! - The phase abbreviation `CTP` predates the rename from "check" to "validate".

use std::collections::HashSet;

use crate::{
    ast::{ParseFundef, ParseProgram, ParseType},
    common::{
        symbol::Symbol,
        ty::{AxisPattern, BaseType, Extent, Rank, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
    phase::phase_log,
};

/// Not all patterns that can be constructed from the grammar are resolvable. This phase
/// rejects unresolved variable-rank patterns (`d:shp`) at compile time.
pub fn validate_tp(program: &mut ParseProgram, _ctx: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let mut diags = Vec::new();
    for fundef in &program.fundefs {
        validate_fundef(fundef, &mut diags);
    }
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

fn validate_fundef(fundef: &ParseFundef, diags: &mut Vec<Diagnostic>) {
    phase_log!("validating type patterns of {}", fundef.name);

    let param_names: HashSet<Symbol> = fundef.params.iter().map(|p| p.name).collect();
    for param in &fundef.params {
        let mut reported = HashSet::new();
        for var in pattern_vars(&param.ty) {
            if param_names.contains(&var) && reported.insert(var) {
                diags.push(Diagnostic::error(
                    param.span,
                    format!("pattern variable `{var}` has the same name as a parameter"),
                ));
            }
        }
    }

    let mut defined: HashSet<Symbol> = HashSet::new();
    let mut captures = 0usize;
    let mut second_capture = None;
    let mut unplaceable = Vec::new();

    for param in &fundef.params {
        if has_unplaceable_middle(&param.ty.shape.0, &defined) {
            unplaceable.push(param.span);
        }
        for axis in &param.ty.shape.0 {
            match axis {
                AxisPattern::Extent(Extent::Var(len)) => {
                    defined.insert(*len);
                }
                AxisPattern::Extent(Extent::Const(_) | Extent::Any) => {}
                AxisPattern::Segment { rank, shp } => {
                    if let Rank::Var { name, .. } = rank {
                        if name.is_none_or(|dim| !defined.contains(&dim)) {
                            captures += 1;
                            if captures == 2 {
                                second_capture = Some(param.span);
                            }
                        }
                        if let Some(dim) = name {
                            defined.insert(*dim);
                        }
                    }
                    if let Some(shp) = shp {
                        defined.insert(*shp);
                    }
                }
            }
        }
    }

    if let Some(span) = second_capture {
        diags.push(Diagnostic::error(
            span,
            format!(
                "function `{}` has {captures} unconstrained rank captures in parameter type patterns; at most one is allowed",
                fundef.name
            ),
        ));
    } else {
        // With two captures, the second-capture error already explains the failed split.
        for span in unplaceable {
            diags.push(Diagnostic::error(
                span,
                "type pattern has items after an unconstrained rank capture that can be placed neither from the front nor from the back",
            ));
        }
    }

    let ret_types = match &fundef.ret {
        ValueType::Array(ty) => std::slice::from_ref(ty),
        ValueType::Tuple(types) => types.as_slice(),
    };
    let mut reported = HashSet::new();
    for (var, misuse) in ret_types.iter().flat_map(|ty| misused_params(ty, fundef)) {
        if reported.insert(var) {
            diags.push(Diagnostic::error(fundef.ret_span, misuse.message(var)));
        }
    }
    for ty in ret_types {
        for axis in &ty.shape.0 {
            // A parameter as a rank is already reported as a misuse.
            if let AxisPattern::Segment {
                rank: Rank::Var { name, .. },
                ..
            } = axis
                && name.is_none_or(|dim| !defined.contains(&dim) && !param_names.contains(&dim))
            {
                diags.push(Diagnostic::error(
                    fundef.ret_span,
                    format!(
                        "function `{}` return type contains unconstrained rank capture `{}`; return rank captures must be constrained by parameter symbols",
                        fundef.name,
                        name.map_or("_", Symbol::as_str)
                    ),
                ));
            }
        }
    }
}

/// Whether more than one item of `items` is left in the middle when items are placed from the
/// front while their length is known, then from the back, as `bind` and `dispatch_plan` do
/// (Q97). `bound` holds the pattern variables bound by earlier parameters.
fn has_unplaceable_middle(items: &[AxisPattern<Symbol>], bound: &HashSet<Symbol>) -> bool {
    let mut bound = bound.clone();
    let mut middle = items;
    while let [first, rest @ ..] = middle
        && place(first, &mut bound)
    {
        middle = rest;
    }
    while let [rest @ .., last] = middle
        && place(last, &mut bound)
    {
        middle = rest;
    }
    middle.len() > 1
}

/// Whether `item`'s length is known from `bound`; if so, adds the variables it binds.
fn place(item: &AxisPattern<Symbol>, bound: &mut HashSet<Symbol>) -> bool {
    match item {
        AxisPattern::Extent(Extent::Var(len)) => {
            bound.insert(*len);
            true
        }
        AxisPattern::Extent(Extent::Const(_) | Extent::Any) => true,
        AxisPattern::Segment { rank, shp } => {
            let known = match rank {
                Rank::Const(_) => true,
                Rank::Var { name, .. } => name.is_some_and(|dim| bound.contains(&dim)),
            };
            if known && let Some(shp) = shp {
                bound.insert(*shp);
            }
            known
        }
    }
}

/// How a return type misuses a parameter name (Q81).
#[derive(Clone, Copy)]
enum Misuse {
    /// As an extent, but the parameter is not a scalar.
    Extent,
    /// As a segment's shape, but the parameter is not a vector.
    Shape,
    /// As a segment's rank, which a parameter never is.
    Rank,
    /// As an extent, but the parameter's base type is not `usize` (Q82).
    ExtentNotUsize,
    /// As a segment's shape, but the parameter's base type is not `usize` (Q82).
    ShapeNotUsize,
}

impl Misuse {
    fn message(self, var: Symbol) -> String {
        match self {
            Misuse::Extent => format!("parameter `{var}` is used as an extent but is not a scalar"),
            Misuse::Shape => format!("parameter `{var}` is used as a shape but is not a vector"),
            Misuse::Rank => format!("parameter `{var}` cannot be a segment's rank"),
            Misuse::ExtentNotUsize => {
                format!("parameter `{var}` is used as an extent but is not `usize`")
            }
            Misuse::ShapeNotUsize => {
                format!("parameter `{var}` is used as a shape but is not `usize`")
            }
        }
    }
}

/// The parameter names that return type `ty` uses where their value does not fit (Q81, Q82),
/// in order, with repeats. Allowed: a rank-0 `usize` parameter as an extent, a rank-1 `usize`
/// parameter (exactly one extent axis, or exactly one segment of constant rank 1) as a
/// segment's shape. A parameter as a segment's rank is never allowed. A wrong rank is reported
/// instead of a wrong base type.
fn misused_params(ty: &ParseType, fundef: &ParseFundef) -> Vec<(Symbol, Misuse)> {
    let param_ty = |name: Symbol| fundef.params.iter().find(|p| p.name == name).map(|p| &p.ty);
    let is_vector = |shape: &[AxisPattern<Symbol>]| {
        matches!(
            shape,
            [AxisPattern::Extent(_)]
                | [AxisPattern::Segment {
                    rank: Rank::Const(1),
                    ..
                }]
        )
    };
    let mut misused = Vec::new();
    for axis in &ty.shape.0 {
        match axis {
            AxisPattern::Extent(Extent::Var(len)) => {
                if let Some(pty) = param_ty(*len) {
                    if !pty.shape.0.is_empty() {
                        misused.push((*len, Misuse::Extent));
                    } else if pty.base != BaseType::Usize {
                        misused.push((*len, Misuse::ExtentNotUsize));
                    }
                }
            }
            AxisPattern::Extent(Extent::Const(_) | Extent::Any) => {}
            AxisPattern::Segment { rank, shp } => {
                if let Rank::Var {
                    name: Some(dim), ..
                } = rank
                    && param_ty(*dim).is_some()
                {
                    misused.push((*dim, Misuse::Rank));
                }
                if let Some(shp) = shp
                    && let Some(pty) = param_ty(*shp)
                {
                    if !is_vector(&pty.shape.0) {
                        misused.push((*shp, Misuse::Shape));
                    } else if pty.base != BaseType::Usize {
                        misused.push((*shp, Misuse::ShapeNotUsize));
                    }
                }
            }
        }
    }
    misused
}

/// The pattern variables a type names, in order, with repeats.
fn pattern_vars(ty: &ParseType) -> impl Iterator<Item = Symbol> + '_ {
    ty.shape.0.iter().flat_map(|axis| match axis {
        AxisPattern::Extent(Extent::Var(len)) => vec![*len],
        AxisPattern::Extent(Extent::Const(_) | Extent::Any) => vec![],
        AxisPattern::Segment { rank, shp } => {
            let dim = match rank {
                Rank::Var { name, .. } => *name,
                Rank::Const(_) => None,
            };
            dim.into_iter().chain(*shp).collect()
        }
    })
}
