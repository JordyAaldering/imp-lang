//! # Validate overloads (`VO`)
//!
//! Checks that all UDFs in a family (same name and base signature) return the same number of
//! results, with the same base type per result. Their return shapes may differ.
//!
//! **Runs:** after `LOWER`, before `SO`. **Input:** `Program<I>`, any invariant, so it can run
//! again on `Program<Typed>`.
//! **Establishes:** a family has one result arity and one base type per result, so `TI` can
//! type a call from its family alone, and `join` of two UDFs' results never fails.
//!
//! ## Example
//!
//! ```imp
//! fn f(i32 x) -> i32 { ... }
//! fn f(i32[n] x) -> bool { ... }         // rejected: same family, different result base type
//! fn g(i32 x) -> (i32, i32) { ... }
//! fn g(i32[n] x) -> i32 { ... }          // rejected: a pair and a single result
//! ```
//!
//! ## Implementation
//!
//! Compares every UDF of a family with the family's first one, and reports a mismatch at the
//! later UDF.
//!
//! ## Limitations
//!
//! - Does not reject ambiguous UDFs (see doc/overloading.md). `SO` panics on some of them.

use crate::{
    ast::{Inv, Program},
    common::ty::{BaseType, ValueType},
    diag::Diagnostic,
    driver::Ctx,
};

pub fn validate_overloads<I: Inv>(p: &mut Program<I>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let mut diags = Vec::new();
    for ((name, signature), udfs) in &p.families {
        let (first, rest) = udfs
            .split_first()
            .expect("LOWER: a family has at least one UDF");
        let expected = result_bases(&p.fundefs[*first].ret);
        for udf in rest {
            let fundef = &p.fundefs[*udf];
            let found = result_bases(&fundef.ret);
            if found != expected {
                let signature: Vec<String> = signature.iter().map(|b| b.to_string()).collect();
                diags.push(Diagnostic::error(
                    fundef.span,
                    format!(
                        "inconsistent result base types in the overload family `{name}({})`: found {} and {}",
                        signature.join(", "),
                        show_bases(&expected),
                        show_bases(&found),
                    ),
                ));
            }
        }
    }
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

/// The base type of every result: one for an array, one per element for a tuple.
fn result_bases(ret: &ValueType) -> Vec<BaseType> {
    match ret {
        ValueType::Array(ty) => vec![ty.base.clone()],
        ValueType::Tuple(types) => types.iter().map(|ty| ty.base.clone()).collect(),
    }
}

/// `i32` for one result, `(i32, bool)` for several.
fn show_bases(bases: &[BaseType]) -> String {
    let bases: Vec<String> = bases.iter().map(|b| b.to_string()).collect();
    match bases.as_slice() {
        [one] => one.clone(),
        _ => format!("({})", bases.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Phase, test_util::errors};

    #[test]
    fn different_result_base_types_are_reported() {
        let errs = errors(
            "fn f(i32 x) -> i32 { x }\nfn f(i32[n] x) -> bool { true }",
            Phase::VO,
        );
        assert_eq!(
            errs,
            ["inconsistent result base types in the overload family `f(i32)`: found i32 and bool"]
        );
    }

    #[test]
    fn different_result_arities_are_reported() {
        let errs = errors(
            "fn g(i32 x) -> (i32, i32) { (x, x) }\nfn g(i32[n] x) -> i32 { 0i32 }",
            Phase::VO,
        );
        assert_eq!(
            errs,
            [
                "inconsistent result base types in the overload family `g(i32)`: found (i32, i32) and i32"
            ]
        );
    }

    #[test]
    fn different_shapes_are_accepted() {
        let src =
            "fn f(i32 x) -> (i32, i32) { (x, x) }\nfn f(i32[n] x) -> (i32[n], i32) { (x, 0i32) }";
        assert!(crate::test_util::run_to(src, Phase::VO).is_ok());
    }
}
