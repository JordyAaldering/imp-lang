//! # Analyse type patterns (`ATP`)
//!
//! Makes pattern variables usable in function bodies. For each pattern variable in the
//! parameter types, generates an assignment in the fundef's shape prelude that computes its
//! value from the parameters.
//!
//! **Runs:** after `CTP`, before `LOWER`. **Input:** `ast::ParseProgram`.
//! **Requires:** no pattern variable is named like a parameter (`CTP`, Q79), because the
//! prelude refers to parameters by name.
//! **Establishes:** every pattern variable of the parameters is assigned, by name, in
//! `shape_prelude`, in parameter order.
//!
//! ## Example
//!
//! ```imp
//! fn f(i32[n] v, i32 x) -> i32[n] { ... }
//! // shape prelude after ATP:
//! let n = @selVxA([0], @shapeA(v));
//! ```
//!
//! ## Edge cases
//!
//! - A variable that occurs twice (`i32[n,n]`) is assigned once, at its first occurrence. The
//!   repetition is dropped: nothing checks it.
//! - Wildcards (`_`, `_:_`) and constant extents define nothing.
//! - The prelude's assignments carry no annotation and have the span of their parameter.
//!
//! ## Implementation
//!
//! Per fundef, `definitions` lists each parameter's variables with their defining expression
//! (`@dimA`, `@shapeA`, or one extent of `@shapeA`); `analyse_fundef` then assigns them in
//! parameter order, skipping names already assigned. Return types are not inspected. Never
//! reports an error.
//!
//! ## Limitations
//!
//! - Variables are defined at their *first* occurrence, not their defining occurrence (see
//!   the glossary).
//! - Repeated occurrences are not checked.
//! - A segment binds to the whole parameter: `d = @dimA(a)` and `shp = @shapeA(a)`, even for
//!   `[o:oshp,i:ishp]`. This is only correct when the segment is the whole pattern.
//! - An extent variable is read at index `axis_index`, which is wrong after a segment of
//!   variable rank (`[d:shp,n]`).

use std::collections::HashSet;

use crate::{
    ast::{
        Const, ParseArray, ParseExpr, ParseExprKind, ParseFundef, ParseLet, ParseParam,
        ParseProgram, Prf,
    },
    common::{
        symbol::Symbol,
        ty::{AxisPattern, Extent, Rank},
    },
    diag::Diagnostic,
    driver::Ctx,
    phase::phase_log,
};

pub fn analyse_tp(program: &mut ParseProgram, _ctx: &Ctx) -> Result<(), Vec<Diagnostic>> {
    for fundef in &mut program.fundefs {
        analyse_fundef(fundef);
    }
    Ok(())
}

/// Replaces `fundef.shape_prelude` with one assignment per pattern variable of the parameters.
fn analyse_fundef(fundef: &mut ParseFundef) {
    phase_log!("analysing type patterns of {}", fundef.name);

    let mut defined = HashSet::new();
    fundef.shape_prelude.clear();
    for param in &fundef.params {
        for (name, rhs) in definitions(param) {
            if defined.insert(name) {
                fundef.shape_prelude.push(ParseLet {
                    lhs: name,
                    ty: None,
                    rhs,
                    span: param.span,
                });
            }
        }
    }
}

/// The pattern variables of `param`'s type, each with the expression computing it from `param`.
fn definitions(param: &ParseParam) -> Vec<(Symbol, ParseExpr)> {
    let span = param.span;
    let e = |kind| ParseExpr { kind, span };
    let var = || Box::new(e(ParseExprKind::Var(param.name)));
    let shape = || e(ParseExprKind::Prf(Prf::ShapeA(var())));

    let mut defs = Vec::new();
    for (axis_index, axis) in param.ty.shape.0.iter().enumerate() {
        match axis {
            AxisPattern::Segment { rank, shp } => {
                if let Rank::Var {
                    name: Some(dim), ..
                } = rank
                {
                    defs.push((*dim, e(ParseExprKind::Prf(Prf::DimA(var())))));
                }
                if let Some(shp) = shp {
                    defs.push((*shp, shape()));
                }
            }
            AxisPattern::Extent(Extent::Var(len)) => {
                let idx = e(ParseExprKind::Array(ParseArray {
                    elems: vec![e(ParseExprKind::Const(Const::Usize(axis_index)))],
                }));
                defs.push((
                    *len,
                    e(ParseExprKind::Prf(Prf::SelVxA(
                        Box::new(idx),
                        Box::new(shape()),
                    ))),
                ));
            }
            AxisPattern::Extent(Extent::Const(_) | Extent::Any) => {}
        }
    }
    defs
}
