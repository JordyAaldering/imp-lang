//! # Constant folding (`CF`)
//!
//! Replaces arithmetic primitive functions whose arguments are both known constants with their
//! result.
//!
//! **Runs:** after `DR`, before `DCR`. **Input:** `TypedAst` (flat, SSA).
//!
//! ## Example
//!
//! ```imp
//! a = 1u32;  b = 2u32;  c = @addSxS(a, b);   // before
//! a = 1u32;  b = 2u32;  c = 3u32;            // after (DCR removes a and b if unused)
//! ```
//!
//! ## Implementation
//!
//! Single forward pass. `trav_assign` records variables bound to a constant in `known`, keyed
//! by the `VarInfo` address. `trav_prf_expr` replaces a foldable `Prf` with an `Expr::Const`.
//!
//! ## Limitations
//!
//! - Only `u32`, and only `add`, `sub`, `mul`, `div`. No other base types, comparisons,
//!   arrays, or calls.
//! - `add`, `sub` and `mul` can overflow (a panic in debug builds) instead of following the
//!   target's semantics.

use std::collections::HashMap;

use crate::legacy::{Phase, ast::*};

pub fn constant_fold<'ast>(program: &mut Program<'ast, TypedAst>) {
    ConstantFold::new().trav_program(program);
}

pub struct ConstantFold {
    known: HashMap<*const (), u32>,
}

impl ConstantFold {
    pub fn new() -> Self {
        Self { known: HashMap::new() }
    }

    fn ptr<'ast>(var: &VarInfo<'ast, TypedAst>) -> *const () {
        var as *const _ as *const ()
    }

    fn const_u32<'ast>(&self, id: &Id<'ast, TypedAst>) -> Option<u32> {
        match id {
            Id::Var(var) => self.known.get(&Self::ptr(var)).copied(),
            Id::Arg(_) => None,
        }
    }
}

impl<'ast> Traverse<'ast> for ConstantFold {
    const PHASE: Phase = Phase::CF;

    type Ast = TypedAst;

    type DeclOut = ();

    type ExprOut = ();

    fn trav_assign(&mut self, assign: &mut Assign<'ast, Self::Ast>) {
        self.trav_expr(assign.expr);

        match &*assign.expr.borrow() {
            Expr::Const(Const::U32(v)) => {
                self.known.insert(Self::ptr(assign.lhs), *v);
            }
            _ => {
                debug_assert!(!self.known.contains_key(&Self::ptr(assign.lhs)));
            }
        }
    }

    fn trav_prf_expr(&mut self, prf: Prf<'ast, Self::Ast>) -> (Expr<'ast, Self::Ast>, Self::ExprOut) {
        use Prf::*;
        match &prf {
            AddSxS(l, r) => {
                if let (Some(l), Some(r)) = (self.const_u32(l), self.const_u32(r)) {
                    return (Expr::Const(Const::U32(l + r)), ());
                }
            }
            SubSxS(l, r) => {
                if let (Some(l), Some(r)) = (self.const_u32(l), self.const_u32(r)) {
                    return (Expr::Const(Const::U32(l - r)), ());
                }
            }
            MulSxS(l, r) => {
                if let (Some(l), Some(r)) = (self.const_u32(l), self.const_u32(r)) {
                    return (Expr::Const(Const::U32(l * r)), ());
                }
            }
            DivSxS(l, r) => {
                if let (Some(l), Some(r)) = (self.const_u32(l), self.const_u32(r))
                    && r != 0
                {
                    return (Expr::Const(Const::U32(l / r)), ());
                }
            }
            _ => (),
        }

        (Expr::Prf(prf), ())
    }
}
