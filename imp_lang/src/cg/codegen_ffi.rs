//! # Rust FFI generation (`CGRS`)
//!
//! Emits the Rust side of the host interface: the tuple structs, `extern "C"` declarations of
//! every UDF, and one safe `pub fn` per family. That function evaluates the family's
//! `dispatch_plan` on the argument shapes and calls the C symbol of the first UDF whose tests
//! pass; if none passes, it returns `Err(ImpError::NoMatchingUdf)`.
//!
//! **Runs:** last, after `CGC`. **Input:** `IR<Typed>`; names from `c_names`.
//! **Output:** a `.rs` file that the host `include!`s (see `example/src/main.rs`).
//!
//! ## Examples
//!
//! ```rust,ignore
//! // foo(i32[5] a), foo(i32[n] a)
//! pub fn foo(arg0: ImpArray<i32>) -> Result<usize, ImpError> {
//!     let shp0: &[usize] = arg0.shape();
//!     if shp0.len() == 1 && shp0[0] == 5 {
//!         let r = unsafe { IMP_foo__i32_5(arg0.into_raw()) };
//!         return Ok(r);
//!     }
//!     ...
//!     Err(ImpError::NoMatchingUdf { function: "foo" })
//! }
//! ```
//!
//! ## Edge cases
//!
//! - The function is named `<name>`, or `<name>_<base sig>` (`void` for no parameters) when
//!   the name has several families.
//! - A parameter position that is surely a scalar in every UDF of the family is exposed as
//!   `T`, any other as `ImpArray<T>`; a scalar UDF parameter receives `unwrap_scalar()`, which
//!   the plan's rank test has proven safe. The array result works the same way, and a scalar
//!   UDF result is wrapped with `ImpArray::scalar`.
//! - A tuple result is a Rust tuple. The C function returns the family's `#[repr(C)]` tuple
//!   struct (fields `f0`, `f1`, ..., laid out as in `c_names`), and each `ImpArrayRaw` field
//!   is converted with `ImpArray::from_raw`.
//!
//! ## Implementation
//!
//! Families in family order, UDFs in `FundefId` order. Each argument's shape is bound once as
//! `shp<i>` (`&[]` for a scalar position), and the tests become a short-circuit `&&` chain on
//! these slices; every branch ends in `return`, so moving an argument there is fine.
//!
//! ## Limitations
//!
//! - The C side of tuples is not generated yet (Q47), so a program with a tuple result does
//!   not link.
//! - A generated name may clash with another family's (`foo_i32` for `foo(i32)` next to
//!   `foo(u32)`, and a UDF named `foo_i32`) or be a Rust keyword; neither is checked.

use std::collections::{HashMap, HashSet};

use crate::{
    cg::{AxisRef, CNames, Len, Measure, Test, TupleStruct, c_names, dispatch_plan},
    common::{
        index_vec::{FamilyId, Idx, VarId},
        symbol::Symbol,
        ty::{BaseType, Type, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
    ir::{Program, Typed},
};

pub fn codegen_ffi(p: &Program<Typed>, _ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    let names = c_names(p);
    let mut families_named: HashMap<Symbol, usize> = HashMap::new();
    for (name, _) in p.families.keys() {
        *families_named.entry(*name).or_default() += 1;
    }

    let mut out = String::from("#[allow(unused_imports)]\nuse imp_core::*;\n");
    let mut seen = HashSet::new();
    for t in names.tuples.iter().flatten() {
        if seen.insert(&t.name) {
            out.push('\n');
            out.push_str(&tuple_struct(t));
        }
    }

    out.push_str("\nunsafe extern \"C\" {\n");
    for (id, f) in p.fundefs.iter_enumerated() {
        let params: Vec<String> = (f.params.iter().enumerate())
            .map(|(i, param)| format!("arg{i}: {}", param.ty.rs_str()))
            .collect();
        let ret = match &f.ret {
            ValueType::Array(ty) => ty.rs_str(),
            ValueType::Tuple(_) => {
                let fam =
                    (p.families.values().position(|members| members.contains(&id))).expect("every UDF is in a family");
                tuple_of(&names, FamilyId::new(fam)).name.clone()
            }
        };
        out.push_str(&format!("    fn {}({}) -> {ret};\n", names.udfs[id], params.join(", ")));
    }
    out.push_str("}\n");

    for (fam, ((name, sig), _)) in p.families.iter().enumerate() {
        let fn_name = if families_named[name] > 1 {
            let bases: Vec<String> = sig.iter().map(BaseType::rs_str).collect();
            let bases = if bases.is_empty() {
                "void".to_string()
            } else {
                bases.join("_")
            };
            format!("{name}_{bases}")
        } else {
            name.to_string()
        };
        out.push('\n');
        out.push_str(&family_fn(p, &names, FamilyId::new(fam), &fn_name));
    }
    Ok(out)
}

/// The `#[repr(C)]` struct a tuple result is returned in.
fn tuple_struct(t: &TupleStruct) -> String {
    let mut out = format!("#[repr(C)]\n#[allow(non_camel_case_types)]\nstruct {} {{\n", t.name);
    for (i, field) in t.fields.iter().enumerate() {
        let ty = if field.array {
            "ImpArrayRaw".to_string()
        } else {
            field.base.rs_str()
        };
        out.push_str(&format!("    f{i}: {ty},\n"));
    }
    out.push_str("}\n");
    out
}

fn tuple_of(names: &CNames, fam: FamilyId) -> &TupleStruct {
    names.tuples[fam]
        .as_ref()
        .expect("a family whose UDFs return tuples has a tuple struct")
}

/// Whether C holds a value of type `ty` as a plain scalar (as in `Type::rs_str`).
fn scalar(ty: &Type<VarId>) -> bool {
    ty.is_array() == Some(false)
}

/// `T`, or `ImpArray<T>` unless `scalar`.
fn rust_type(base: &BaseType, scalar: bool) -> String {
    if scalar {
        base.rs_str()
    } else {
        format!("ImpArray<{}>", base.rs_str())
    }
}

/// The safe Rust function of `fam`: one `if` per UDF of its plan, then `Err`.
fn family_fn(p: &Program<Typed>, names: &CNames, fam: FamilyId, fn_name: &str) -> String {
    let ((name, sig), udfs) = p
        .families
        .get_index(fam.index())
        .expect("a FamilyId indexes Program::families");
    let scalar_args: Vec<bool> = (0..sig.len())
        .map(|i| udfs.iter().all(|&f| scalar(&p.fundefs[f].params[i].ty)))
        .collect();

    // The Rust result type, and per UDF how to convert its C result `r` to it.
    let first = &p.fundefs[udfs[0]].ret;
    let (ret_ty, scalar_ret) = match first {
        ValueType::Array(ty) => {
            let all = udfs.iter().all(|&f| scalar(array_ret(&p.fundefs[f].ret)));
            (rust_type(&ty.base, all), all)
        }
        ValueType::Tuple(_) => {
            let fields: Vec<String> = (tuple_of(names, fam).fields.iter())
                .map(|field| rust_type(&field.base, !field.array))
                .collect();
            (format!("({})", fields.join(", ")), false)
        }
    };

    let params: Vec<String> = (sig.iter().enumerate())
        .map(|(i, base)| format!("arg{i}: {}", rust_type(base, scalar_args[i])))
        .collect();
    let mut out = format!(
        "pub fn {fn_name}({}) -> Result<{ret_ty}, ImpError> {{\n",
        params.join(", ")
    );
    for (i, &s) in scalar_args.iter().enumerate() {
        let shp = if s {
            "&[]".to_string()
        } else {
            format!("arg{i}.shape()")
        };
        out.push_str(&format!("    let shp{i}: &[usize] = {shp};\n"));
    }
    for (udf, tests) in dispatch_plan(p, fam) {
        // `RankGe(_, 0)` always holds, and rustc warns about the useless comparison.
        let cond: Vec<String> = (tests.iter())
            .filter(|t| !matches!(t, Test::RankGe(_, l) if l.axes == 0 && l.plus.is_empty()))
            .map(test)
            .collect();
        let cond = if cond.is_empty() {
            "true".to_string()
        } else {
            cond.join(" && ")
        };
        let f = &p.fundefs[udf];
        let args: Vec<String> = (f.params.iter().enumerate())
            .map(|(i, param)| match (scalar_args[i], scalar(&param.ty)) {
                (true, _) => format!("arg{i}"),
                (false, true) => format!("arg{i}.unwrap_scalar()"),
                (false, false) => format!("arg{i}.into_raw()"),
            })
            .collect();
        let result = match &f.ret {
            ValueType::Array(ty) => match (scalar(ty), scalar_ret) {
                (true, true) => "r".to_string(),
                (true, false) => "ImpArray::scalar(r)".to_string(),
                (false, _) => format!("unsafe {{ ImpArray::<{}>::from_raw(r) }}", ty.base.rs_str()),
            },
            ValueType::Tuple(_) => {
                let fields: Vec<String> = (tuple_of(names, fam).fields.iter().enumerate())
                    .map(|(i, field)| {
                        if field.array {
                            format!("unsafe {{ ImpArray::<{}>::from_raw(r.f{i}) }}", field.base.rs_str())
                        } else {
                            format!("r.f{i}")
                        }
                    })
                    .collect();
                format!("({})", fields.join(", "))
            }
        };
        out.push_str(&format!("    if {cond} {{\n"));
        out.push_str(&format!(
            "        let r = unsafe {{ {}({}) }};\n",
            names.udfs[udf],
            args.join(", ")
        ));
        out.push_str(&format!("        return Ok({result});\n"));
        out.push_str("    }\n");
    }
    out.push_str(&format!(
        "    Err(ImpError::NoMatchingUdf {{ function: \"{name}\" }})\n}}\n"
    ));
    out
}

fn array_ret(ret: &ValueType) -> &Type<VarId> {
    match ret {
        ValueType::Array(ty) => ty,
        ValueType::Tuple(_) => unreachable!("VO: a family returns all arrays or all tuples"),
    }
}

/// A dispatch test as a Rust condition on the `shp<i>` slices.
fn test(t: &Test) -> String {
    match t {
        Test::RankEq(arg, l) => format!("shp{arg}.len() == {}", len(l)),
        Test::RankGe(arg, l) => format!("shp{arg}.len() >= {}", len(l)),
        Test::LenGe(l, k) => format!("{} >= {k}", len(l)),
        Test::ExtentEq { arg, axis, value } => format!("shp{arg}[{}] == {value}", pos(*arg, axis)),
        // Slices of different lengths are unequal, so this also compares the lengths.
        Test::Equal(
            Measure::Segment {
                arg: a,
                start: sa,
                end: ea,
            },
            Measure::Segment {
                arg: b,
                start: sb,
                end: eb,
            },
        ) => format!(
            "shp{a}[{}..{}] == shp{b}[{}..{}]",
            pos(*a, sa),
            pos(*a, ea),
            pos(*b, sb),
            pos(*b, eb)
        ),
        Test::Equal(x, y) => format!("{} == {}", num(x), num(y)),
    }
}

/// A `Len` as a Rust expression: its constant plus its measures, parenthesised if a sum.
fn len(l: &Len) -> String {
    let mut parts = Vec::new();
    if l.axes > 0 || l.plus.is_empty() {
        parts.push(l.axes.to_string());
    }
    parts.extend(l.plus.iter().map(num));
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        format!("({})", parts.join(" + "))
    }
}

/// The axis index of a boundary of `arg`.
fn pos(arg: usize, r: &AxisRef) -> String {
    match r {
        AxisRef::Front(l) => len(l),
        AxisRef::Back(l) => format!("(shp{arg}.len() - {})", len(l)),
    }
}

/// A measure as a number; a segment's number is its length.
fn num(m: &Measure) -> String {
    match m {
        Measure::Rank(arg) => format!("shp{arg}.len()"),
        Measure::Extent(arg, r) => format!("shp{arg}[{}]", pos(*arg, r)),
        Measure::Segment { arg, start, end } => format!("({} - {})", pos(*arg, end), pos(*arg, start)),
    }
}
