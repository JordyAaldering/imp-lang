//! # C header generation (`CGH`)
//!
//! Emits the C header: the `ImpArrayRaw` struct and a prototype for every UDF.
//! `ImpArrayRaw` is the representation shared by C and the host: element count, rank, shape
//! pointer, and data pointer. A value whose type is surely a scalar is a plain C value; any
//! other value is an `ImpArrayRaw`.
//!
//! **Runs:** after `DCR`, before `CGC`. **Input:** `Program<Typed>`. **Output:** the header as a
//! `String`.
//!
//! ## Examples
//!
//! ```c
//! // fn add(i32 a, i32[d>0:shp] b) -> i32[d>0:shp]
//! ImpArrayRaw IMP_add__i32_0__i32_d1_shp(int32_t a_0, ImpArrayRaw b_1);
//! ```
//!
//! ## Implementation
//!
//! UDF names come from `link_names`, in `FundefId` order. A variable's C name is its source name
//! (if any) followed by `_<index>`, so names are unique within a fundef. A variable named `_`
//! is treated as unnamed (`_<index>`), since `__` starts a reserved C identifier. A UDF without
//! parameters is declared `(void)`. `CGC` uses the same helpers (`prototype`, `c_var`, `c_type`).
//!
//! ## Limitations
//!
//! - A tuple result is `todo!("tuples in C (Q47)")`.
//! - Dispatch wrappers are declared only in the `.c` file, as before.

use crate::{
    ast::{Fundef, Program, Typed},
    cg::{LinkNames, link_names},
    common::{
        index_vec::{FundefId, VarId},
        ty::{Type, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
};

const HEADER: &str = r#"#pragma once
#include <stdlib.h>
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    size_t len;
    size_t dim;
    size_t *shp;
    void *data;
} ImpArrayRaw;
"#;

pub fn codegen_h(p: &Program<Typed>, _ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    let names = link_names(p);
    let mut out = String::from(HEADER);
    out.push('\n');
    for (id, _) in p.fundefs.iter_enumerated() {
        out.push_str(&prototype(p, &names, id));
        out.push_str(";\n");
    }
    Ok(out)
}

/// `RET NAME(T a_0, ...)`, or `RET NAME(void)`, without the `;`.
pub(super) fn prototype(p: &Program<Typed>, names: &LinkNames, id: FundefId) -> String {
    let f = &p.fundefs[id];
    let params: Vec<String> = (f.params.iter())
        .map(|param| format!("{} {}", param.ty.c_str(), c_var(f, param.var)))
        .collect();
    let params = if params.is_empty() {
        "void".to_string()
    } else {
        params.join(", ")
    };
    format!("{} {}({params})", c_type(&f.ret), names.udfs[id])
}

/// The C name of `v`: its source name, if any and not `_`, followed by `_<index>`.
pub(super) fn c_var(f: &Fundef<Typed>, v: VarId) -> String {
    match f.vars[v].name {
        Some(name) if name.as_str() != "_" => format!("{name}_{}", v.index()),
        _ => format!("_{}", v.index()),
    }
}

/// The C type of a value: `ImpArrayRaw` unless it is surely a scalar.
pub(super) fn c_type(ty: &ValueType) -> String {
    array_type(ty).c_str()
}

/// The array type of a value; tuples are not generated yet.
pub(super) fn array_type(ty: &ValueType) -> &Type<VarId> {
    match ty {
        ValueType::Array(ty) => ty,
        ValueType::Tuple(_) => todo!("tuples in C (Q47)"),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Phase, test_util::run_to};

    #[test]
    fn prototypes_use_c_names_and_types() {
        let h = run_to(
            "fn add(i32 a, i32[d>0:shp] b) -> i32[d>0:shp] { b }\nfn one() -> usize { 1 }",
            Phase::CGH,
        )
        .unwrap();
        assert!(h.starts_with("#pragma once\n"), "{h}");
        assert!(
            h.contains("ImpArrayRaw IMP_add__i32_0__i32_d1_shp(int32_t a_0, ImpArrayRaw b_1);\n"),
            "{h}"
        );
        assert!(h.contains("size_t IMP_one__void(void);\n"), "{h}");
    }

    #[test]
    fn wildcard_variable_is_not_a_reserved_c_name() {
        let h = run_to("fn f(i32 _) -> i32 { 1i32 }", Phase::CGH).unwrap();
        assert!(h.contains("int32_t IMP_f__i32_0(int32_t _0);\n"), "{h}");
    }

    #[test]
    #[should_panic(expected = "tuples in C (Q47)")]
    fn tuple_results_are_not_generated_yet() {
        let _ = run_to("fn f(i32 x) -> (i32, i32) { (x, x) }", Phase::CGH);
    }
}
