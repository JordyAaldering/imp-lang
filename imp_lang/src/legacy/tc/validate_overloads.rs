//! # Validate overloads (`VO`)
//!
//! Checks that all instances in a family (same name and base signature) have the same return
//! base type. Their return shapes may differ.
//!
//! **Runs:** after `SSA`, before `SO`. **Input:** `UntypedAst`.
//! **Establishes:** a family has one return base type, so `TI` can type a call from its family
//! alone.
//!
//! ## Example
//!
//! ```imp
//! fn f(i32 x) -> i32 { ... }
//! fn f(i32[n] x) -> bool { ... }   // rejected: same family, different return base type
//! ```
//!
//! ## Limitations
//!
//! - Does not reject ambiguous instances (see doc/overloading.md). `SO` panics on some of them.

use crate::legacy::{Phase, ast::*};

pub fn validate_overloads<'ast>(program: &mut Program<'ast, UntypedAst>) -> Result<(), String> {
    let mut trav = ValidateOverloads::default();
    trav.trav_program(program);
    if trav.errors.is_empty() {
        Ok(())
    } else {
        Err(trav.errors.join("\n"))
    }
}

#[derive(Default)]
struct ValidateOverloads {
    errors: Vec<String>,
}

impl<'ast> Traverse<'ast> for ValidateOverloads {
    const PHASE: Phase = Phase::VO;

    type Ast = UntypedAst;

    type DeclOut = ();

    type ExprOut = ();

    fn trav_program(&mut self, program: &mut Program<'ast, Self::Ast>) {
        for (name, signature, ids) in program.overloads.flatten() {
            let (id, rest) = ids.split_first().unwrap();
            let expected_ret_ty = &program.fundefs[*id].ret_type.basetype;

            for id in rest {
                let actual_ret_ty = &program.fundefs[*id].ret_type.basetype;
                if actual_ret_ty != expected_ret_ty {
                    self.errors.push(format!(
                        "Inconsistent return base type for overload family `{}{}`: found {} and {}",
                        name, signature, expected_ret_ty, actual_ret_ty,
                    ));
                }
            }
        }
    }
}
