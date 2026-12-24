//! # Validate overloads (`typecheck::validate_overloads`)
//!
//! Checks that all UDFs in a family (same name and base signature) return the same number of
//! results, with the same base type per result. Their return shapes may differ. Also rejects two
//! UDFs of a family with the same signature: the same parameter types up to renaming of pattern
//! variables, ignoring the return type. Intrinsics are UDFs here, so this covers an intrinsic and
//! a UDF with the same signature too.
//!
//! **Runs:** after `typecheck::validate_intrinsics`, before `typecheck::sort_overloads`. **Input:**
//! `Program<I>`, any invariant, so it can run again on `Program<Typed>`.
//! **Establishes:** a family has one result arity and one base type per result, so
//! `typecheck::type_infer` can type a call from its family alone, and `join` of two UDFs' results
//! never fails. No two UDFs of a family have the same signature.
//!
//! ## Example
//!
//! ```imp
//! fn f(i32 x) -> i32 { ... }
//! fn f(i32[n] x) -> bool { ... }         // rejected: same family, different result base type
//! fn g(i32 x) -> (i32, i32) { ... }
//! fn g(i32[n] x) -> i32 { ... }          // rejected: a pair and a single result
//! fn h(i32[n] x) -> i32 { ... }
//! fn h(i32[m] y) -> i32 { ... }          // rejected: same signature as the `h` above
//! fn k(i32[n] x, i32[n] y) -> i32 { ... }
//! fn k(i32[n] x, i32[m] y) -> i32 { ... } // a different signature: `m` need not equal `n`
//! ```
//!
//! ## Implementation
//!
//! Compares every UDF of a family with the family's first one, and reports a mismatch at the
//! later UDF. For duplicates, compares every pair of UDFs of a family by their normalised
//! parameter types (`normalised_params`: a value occurrence by its parameter's index, other
//! pattern variables numbered by first occurrence), and
//! reports the later UDF of a pair, with a label at the earliest UDF it duplicates.

use crate::prelude::*;

pub fn validate_overloads<I: Inv>(p: &mut Program<I>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let mut diags = Vec::new();
    for ((name, signature), udfs) in &p.families {
        diags.extend(duplicate_signatures(p, *name, signature, udfs));
        let (first, rest) = udfs
            .split_first()
            .expect("lower: a family has at least one UDF");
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

/// A diagnostic for every UDF of `udfs` whose signature equals that of an earlier one, with a
/// label at the earliest such one.
fn duplicate_signatures<I: Inv>(
    p: &Program<I>,
    name: Ustr,
    signature: &BaseSignature,
    udfs: &[FundefId],
) -> Vec<Diagnostic> {
    let normalised: Vec<Vec<Type<Norm>>> = udfs
        .iter()
        .map(|udf| normalised_params(&p.fundefs[*udf]))
        .collect();
    let mut diags = Vec::new();
    for (j, udf) in udfs.iter().enumerate() {
        if let Some(i) = (0..j).find(|&i| normalised[i] == normalised[j]) {
            let first = &p.fundefs[udfs[i]];
            let signature: Vec<String> = signature.iter().map(|b| b.to_string()).collect();
            diags.push(
                Diagnostic::error(
                    p.fundefs[*udf].span,
                    format!(
                        "two members of the overload family `{name}({})` have the same parameter types",
                        signature.join(", "),
                    ),
                )
                .with_label(first.span, "same parameter types as this member"),
            );
        }
    }
    diags
}

/// A pattern variable of a normalised signature: a value occurrence by the index of the
/// parameter it refers to, any other variable by the number of its first occurrence.
#[derive(PartialEq)]
enum Norm {
    Param(usize),
    Var(usize),
}

/// The parameter types of `f`, with every pattern variable renamed to a `Norm`, so two
/// signatures that differ only in variable names compare equal. A value occurrence keeps its
/// parameter: `f(usize n, i32[n] a)` and `f(usize m, i32[k] a)` differ.
fn normalised_params<I: Inv>(f: &Fundef<I>) -> Vec<Type<Norm>> {
    let mut seen: Vec<VarId> = Vec::new();
    f.params
        .iter()
        .map(|param| {
            param.ty.map_vars(|v| {
                if let Some(i) = f.params.iter().position(|p| p.var == *v) {
                    return Norm::Param(i);
                }
                match seen.iter().position(|s| s == v) {
                    Some(n) => Norm::Var(n),
                    None => {
                        seen.push(*v);
                        Norm::Var(seen.len() - 1)
                    }
                }
            })
        })
        .collect()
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
