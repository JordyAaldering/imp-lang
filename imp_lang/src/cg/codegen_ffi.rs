//! # Rust FFI generation (`CGRS`)
//!
//! Emits the Rust side of the host interface: the tuple structs, `extern "C"` declarations of
//! every UDF, and one safe `pub fn` per family. That function evaluates the family's
//! `dispatch_plan` on the argument shapes and calls the exported symbol of the first UDF whose
//! tests pass; if none passes, it returns `Err(ImpError::NoMatchingUdf)`. The calls follow
//! `CGL`'s thunk ABI (D4).
//!
//! **Runs:** last, after `OBJ`. **Input:** `Program<Typed>`; names from `link_names`.
//! **Output:** a `.rs` file that the host `include!`s (see `examples/basics/src/main.rs`).
//!
//! ## Examples
//!
//! ```rust,ignore
//! // foo(i32[5] a), foo(i32[n] a)
//! pub fn foo(arg0: ImpArray<i32>) -> Result<usize, ImpError> {
//!     let shp0: &[usize] = arg0.shape();
//!     if shp0.len() == 1 && shp0[0] == 5 {
//!         let a0 = arg0.into_raw();
//!         let r = unsafe { IMP_foo__i32_5(&a0) };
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
//!   the name has several families. A name in `RUST_KEYWORDS` (such as `mod`) gets a `_`
//!   suffix (`mod_`); `NoMatchingUdf` still reports the IMP name.
//! - A parameter position that is surely a scalar in every UDF of the family
//!   (`scalar_positions`) is exposed as `T`, any other as `ImpArray<T>`; a scalar UDF
//!   parameter receives `unwrap_scalar()`, which the plan's rank test has proven safe. The
//!   array result works the same way, and a scalar UDF result is wrapped with
//!   `ImpArray::scalar`.
//! - Every family dispatches, also one with a single UDF: a shape its UDF does not accept
//!   gives `Err(ImpError::NoMatchingUdf)` rather than reaching the UDF unchecked (Q101).
//! - Parameters are named `arg0`, `arg1`, ..., since the UDFs of one family may name them
//!   differently.
//! - A UDF whose plan has no tests (such as `g(i32[_:_] a)`, or no parameters) is tested with
//!   `if true`.
//! - A value occurrence (`r(usize n, i32[n] a)`) reads the argument's data as `data<i>`, after
//!   its rank test: the scalar itself at a scalar position (`std::slice::from_ref(&arg0)`),
//!   else `arg0.data()`. `Value` is `data<i>[0]`, `Elems` the slice, and its number its length.
//!   A value can be any `usize`, so a sum is `checked_add(..)?`, and a condition with one runs
//!   in a closure, `(|| Some(..))() == Some(true)`: an overflow is no match, not a panic (Q9).
//! - A tuple result is a Rust tuple. The thunk fills the family's `#[repr(C)]` tuple struct
//!   (fields `f0`, `f1`, ..., laid out as in `link_names`), and each `ImpArrayRaw` field is
//!   converted with `ImpArray::from_raw`.
//! - The thunk ABI (Q24): a scalar by value; an array argument as `*const ImpArrayRaw` to a
//!   raw bound just before the call (`let a0 = arg0.into_raw()`; the callee owns its
//!   buffers); an array result (also one that may be a scalar, `T[_:_]`) or a tuple result
//!   through an out-pointer `out` as the first parameter, filled into a `MaybeUninit`. The
//!   output also holds `#[used] static mut IMP_RT`, which references `imp_rt_fail` and
//!   `imp_rt_debug_print` so that the linker keeps them (`mut`, because raw pointers are not
//!   `Sync`).
//!
//! ## Implementation
//!
//! Families in family order. The `extern "C"` block declares the UDFs in `FundefId` order; a
//! family function tests them in `dispatch_plan` order. Each argument's shape that some test of
//! the plan reads is bound once as `shp<i>` (`&[]` for a scalar position), and likewise its data
//! as `data<i>`; an unread shape or data is not bound, so the generated Rust has no unused
//! variable. The tests become a short-circuit `&&` chain on these slices, in a closure when
//! some `Len` is a sum (`Reads::sums`); every branch ends in `return`, so moving an argument
//! there is fine.
//!
//! ## Limitations
//!
//! - `CGL` does not generate tuples yet (S21), so a program with a tuple result does not
//!   compile.
//! - A generated name may clash with another family's (`foo_i32` for `foo(i32)` next to
//!   `foo(u32)`, and a UDF named `foo_i32`, or `mod_` next to `mod`); this is not checked.
//!   Only the Rust keywords in `RUST_KEYWORDS` are escaped.

use std::collections::{HashMap, HashSet};

use crate::{
    ast::{Program, Typed},
    cg::{LinkNames, ScalarPositions, TupleStruct, dispatch_plan, link_names, scalar_positions},
    common::{
        derivation::{AxisRef, Len, Measure, Test},
        index_vec::{FamilyId, Idx, VarId},
        symbol::Symbol,
        ty::{BaseType, Type, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
};

/// Names that are Rust keywords and so cannot name a wrapper; they get a `_` suffix.
const RUST_KEYWORDS: &[&str] = &["mod"];

/// Keeps the `imp_core::rt` symbols that `CGL`'s object calls in the link (D6). A `static mut`,
/// because a plain `static` of raw pointers is not `Sync`.
const RT_REFS: &str = "
#[used]
static mut IMP_RT: [*const (); 2] = [
    imp_core::rt::imp_rt_fail as _,
    imp_core::rt::imp_rt_debug_print as _,
];
";

pub fn codegen_ffi(p: &Program<Typed>, _ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    let names = link_names(p);
    let mut families_named: HashMap<Symbol, usize> = HashMap::new();
    for (name, _) in p.families.keys() {
        *families_named.entry(*name).or_default() += 1;
    }

    let mut out = String::from("#[allow(unused_imports)]\nuse imp_core::*;\n");
    out.push_str(RT_REFS);
    let mut seen = HashSet::new();
    for t in names.tuples.iter().flatten() {
        if seen.insert(&t.name) {
            out.push('\n');
            out.push_str(&tuple_struct(t));
        }
    }

    out.push_str("\nunsafe extern \"C\" {\n");
    for (id, f) in p.fundefs.iter_enumerated() {
        let mut params: Vec<String> = (f.params.iter().enumerate())
            .map(|(i, param)| {
                if !scalar(&param.ty) {
                    format!("arg{i}: *const ImpArrayRaw")
                } else {
                    format!("arg{i}: {}", param.ty.rs_str())
                }
            })
            .collect();
        let ret = match &f.ret {
            ValueType::Array(ty) => ty.rs_str(),
            ValueType::Tuple(_) => {
                let fam = (p
                    .families
                    .values()
                    .position(|members| members.contains(&id)))
                .expect("every UDF is in a family");
                tuple_of(&names, FamilyId::new(fam)).name.clone()
            }
        };
        // D4: an array or tuple result is written through an out-pointer, the first parameter.
        let ret = if !scalar_result(&f.ret) {
            params.insert(0, format!("out: *mut {ret}"));
            String::new()
        } else {
            format!(" -> {ret}")
        };
        out.push_str(&format!(
            "    fn {}({}){ret};\n",
            names.udfs[id],
            params.join(", ")
        ));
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
        } else if RUST_KEYWORDS.contains(&name.as_str()) {
            format!("{name}_")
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
    let mut out = format!(
        "#[repr(C)]\n#[allow(non_camel_case_types)]\nstruct {} {{\n",
        t.name
    );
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

fn tuple_of(names: &LinkNames, fam: FamilyId) -> &TupleStruct {
    names.tuples[fam]
        .as_ref()
        .expect("a family whose UDFs return tuples has a tuple struct")
}

/// Whether the thunk passes a value of type `ty` as a plain scalar (as in `Type::rs_str`).
fn scalar(ty: &Type<VarId>) -> bool {
    ty.is_array() == Some(false)
}

/// Whether a UDF result is a plain scalar, which `CGL`'s thunk returns by value (D4).
fn scalar_result(ret: &ValueType) -> bool {
    matches!(ret, ValueType::Array(ty) if scalar(ty))
}

/// `T`, or `ImpArray<T>` unless `scalar`.
fn rust_type(base: &BaseType, scalar: bool) -> String {
    if scalar {
        base.rs_str()
    } else {
        format!("ImpArray<{}>", base.rs_str())
    }
}

/// The safe Rust function of `fam`: one `if` per UDF of its plan, then `Err`. The calls follow
/// `CGL`'s thunk ABI (D4).
fn family_fn(p: &Program<Typed>, names: &LinkNames, fam: FamilyId, fn_name: &str) -> String {
    let ((name, sig), udfs) = p
        .families
        .get_index(fam.index())
        .expect("a FamilyId indexes Program::families");
    let ScalarPositions {
        params: scalar_args,
        ret: scalar_ret,
    } = scalar_positions(p, fam);

    // The Rust result type, and per UDF how to convert its thunk result `r` to it.
    let first = &p.fundefs[udfs[0]].ret;
    let ret_ty = match first {
        ValueType::Array(ty) => rust_type(&ty.base, scalar_ret),
        ValueType::Tuple(_) => {
            let fields: Vec<String> = (tuple_of(names, fam).fields.iter())
                .map(|field| rust_type(&field.base, !field.array))
                .collect();
            format!("({})", fields.join(", "))
        }
    };

    let params: Vec<String> = (sig.iter().enumerate())
        .map(|(i, base)| format!("arg{i}: {}", rust_type(base, scalar_args[i])))
        .collect();
    let mut out = format!(
        "pub fn {fn_name}({}) -> Result<{ret_ty}, ImpError> {{\n",
        params.join(", ")
    );
    // Bind only the shapes and data some test reads, so the generated Rust has no unused
    // variable: `read` is the union of the UDFs' reads.
    let mut read = Reads::default();
    // `RankGe(_, 0)` always holds, and rustc warns about the useless comparison.
    let plan: Vec<_> = (dispatch_plan(p, fam).into_iter())
        .map(|(udf, tests)| {
            let tests: Vec<Test> = (tests.into_iter())
                .filter(|t| !matches!(t, Test::RankGe(_, l) if l.axes == 0 && l.plus.is_empty()))
                .collect();
            let mut reads = Reads::default();
            for t in &tests {
                test_reads(t, &mut reads);
            }
            read.shapes.extend(&reads.shapes);
            read.data.extend(&reads.data);
            (udf, tests, reads.sums)
        })
        .collect();
    for (i, &s) in scalar_args.iter().enumerate() {
        if read.shapes.contains(&i) {
            let shp = if s {
                "&[]".to_string()
            } else {
                format!("arg{i}.shape()")
            };
            out.push_str(&format!("    let shp{i}: &[usize] = {shp};\n"));
        }
        if read.data.contains(&i) {
            let data = if s {
                format!("std::slice::from_ref(&arg{i})")
            } else {
                format!("arg{i}.data()")
            };
            out.push_str(&format!("    let data{i}: &[usize] = {data};\n"));
        }
    }
    for (udf, tests, sums) in plan {
        let cond: Vec<String> = tests.iter().map(test).collect();
        let cond = if cond.is_empty() {
            "true".to_string()
        } else {
            cond.join(" && ")
        };
        // A sum is checked with `?` (`len`), so its condition runs in a closure, where an
        // overflow gives `None`: no match (Q9).
        let cond = if sums {
            format!("(|| Some({cond}))() == Some(true)")
        } else {
            cond
        };
        let f = &p.fundefs[udf];
        // An array argument is passed by pointer to a raw bound before the call.
        let mut raws = Vec::new();
        let mut args: Vec<String> = (f.params.iter().enumerate())
            .map(|(i, param)| match (scalar_args[i], scalar(&param.ty)) {
                (true, _) => format!("arg{i}"),
                (false, true) => format!("arg{i}.unwrap_scalar()"),
                (false, false) => {
                    raws.push(format!("        let a{i} = arg{i}.into_raw();\n"));
                    format!("&a{i}")
                }
            })
            .collect();
        let out_ptr = !scalar_result(&f.ret);
        if out_ptr {
            args.insert(0, "out.as_mut_ptr()".to_string());
        }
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
                            format!(
                                "unsafe {{ ImpArray::<{}>::from_raw(r.f{i}) }}",
                                field.base.rs_str()
                            )
                        } else {
                            format!("r.f{i}")
                        }
                    })
                    .collect();
                format!("({})", fields.join(", "))
            }
        };
        out.push_str(&format!("    if {cond} {{\n"));
        out.extend(raws);
        let call = format!("{}({})", names.udfs[udf], args.join(", "));
        if out_ptr {
            out.push_str("        let mut out = std::mem::MaybeUninit::uninit();\n");
            out.push_str(&format!("        unsafe {{ {call} }};\n"));
            out.push_str("        let r = unsafe { out.assume_init() };\n");
        } else {
            out.push_str(&format!("        let r = unsafe {{ {call} }};\n"));
        }
        out.push_str(&format!("        return Ok({result});\n"));
        out.push_str("    }\n");
    }
    out.push_str(&format!(
        "    Err(ImpError::NoMatchingUdf {{ function: \"{name}\" }})\n}}\n"
    ));
    out
}

/// A dispatch test as a Rust condition on the `shp<i>` and `data<i>` slices.
fn test(t: &Test) -> String {
    match t {
        Test::RankEq(arg, l) => format!("shp{arg}.len() == {}", len(l)),
        Test::RankGe(arg, l) => format!("shp{arg}.len() >= {}", len(l)),
        Test::LenGe(l, k) => format!("{} >= {k}", len(l)),
        Test::ExtentEq { arg, axis, value } => format!("shp{arg}[{}] == {value}", pos(*arg, axis)),
        // Slices of different lengths are unequal, so this also compares the lengths.
        Test::EqualVec(x, y) => format!("{} == {}", vector(x), vector(y)),
        Test::EqualNum(x, y) => format!("{} == {}", num(x), num(y)),
    }
}

/// A vector measure as a Rust slice: a segment of `shp<i>`, or all of `data<i>`.
fn vector(m: &Measure) -> String {
    match m {
        Measure::Segment { arg, start, end } => {
            format!("shp{arg}[{}..{}]", pos(*arg, start), pos(*arg, end))
        }
        Measure::Elems(arg) => format!("data{arg}[..]"),
        _ => unreachable!("EqualVec compares two segments or parameters"),
    }
}

/// The arguments whose `shp<i>` and whose `data<i>` some Rust condition reads, and whether
/// it has a `checked_add` sum (`is_sum`).
#[derive(Default)]
struct Reads {
    shapes: HashSet<usize>,
    data: HashSet<usize>,
    sums: bool,
}

/// Adds every argument whose `shp<i>` or `data<i>` the Rust condition of `t` reads to `read`.
fn test_reads(t: &Test, read: &mut Reads) {
    match t {
        Test::RankEq(arg, l) | Test::RankGe(arg, l) => {
            read.shapes.insert(*arg);
            len_reads(l, read);
        }
        Test::LenGe(l, _) => len_reads(l, read),
        Test::ExtentEq { arg, axis, .. } => {
            read.shapes.insert(*arg);
            axis_reads(axis, read);
        }
        Test::EqualNum(x, y) | Test::EqualVec(x, y) => {
            measure_reads(x, read);
            measure_reads(y, read);
        }
    }
}

fn len_reads(l: &Len, read: &mut Reads) {
    read.sums |= is_sum(l);
    for m in &l.plus {
        measure_reads(m, read);
    }
}

fn axis_reads(r: &AxisRef, read: &mut Reads) {
    match r {
        AxisRef::Front(l) | AxisRef::Back(l) => len_reads(l, read),
    }
}

fn measure_reads(m: &Measure, read: &mut Reads) {
    match m {
        Measure::Rank(arg) => {
            read.shapes.insert(*arg);
        }
        Measure::Extent(arg, r) => {
            read.shapes.insert(*arg);
            axis_reads(r, read);
        }
        Measure::Segment { arg, start, end } => {
            read.shapes.insert(*arg);
            axis_reads(start, read);
            axis_reads(end, read);
        }
        Measure::Value(arg) | Measure::Elems(arg) => {
            read.data.insert(*arg);
        }
    }
}

/// A `Len` as a Rust expression: its constant plus its measures. A sum uses `checked_add` and
/// `?`, since a value occurrence can be any `usize` (Q9).
fn len(l: &Len) -> String {
    let mut parts = l.plus.iter().map(num);
    let first = match parts.next() {
        Some(first) if l.axes == 0 => first,
        Some(first) => format!("{}usize.checked_add({first})?", l.axes),
        None => return l.axes.to_string(),
    };
    parts.fold(first, |sum, part| format!("{sum}.checked_add({part})?"))
}

/// Whether `len` renders `l` as a `checked_add` sum: two or more terms.
fn is_sum(l: &Len) -> bool {
    l.plus.len() + usize::from(l.axes != 0) > 1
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
        Measure::Segment { arg, start, end } => {
            format!("({} - {})", pos(*arg, end), pos(*arg, start))
        }
        Measure::Value(arg) => format!("data{arg}[0]"),
        Measure::Elems(arg) => format!("data{arg}.len()"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Phase, cg::test_util::typed, test_util::run_to};

    fn rs(src: &str) -> String {
        run_to(src, Phase::CGRS).unwrap()
    }

    #[test]
    fn one_udf_family() {
        let out = rs("fn inc(i32[n] a) -> i32[n] { a }");
        assert!(
            out.contains(
                "    fn IMP_inc__i32_n(out: *mut ImpArrayRaw, arg0: *const ImpArrayRaw);\n"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                "pub fn inc(arg0: ImpArray<i32>) -> Result<ImpArray<i32>, ImpError> {
    let shp0: &[usize] = arg0.shape();
    if shp0.len() == 1 {
        let a0 = arg0.into_raw();
        let mut out = std::mem::MaybeUninit::uninit();
        unsafe { IMP_inc__i32_n(out.as_mut_ptr(), &a0) };
        let r = unsafe { out.assume_init() };
        return Ok(unsafe { ImpArray::<i32>::from_raw(r) });
    }
    Err(ImpError::NoMatchingUdf { function: \"inc\" })
}
"
            ),
            "{out}"
        );
    }

    /// The UDFs are tested in plan order, and a shape no UDF accepts gives `Err`.
    #[test]
    fn multi_udf_family() {
        let out = rs("
fn foo(i32[5] a) -> usize { 1 }
fn foo(i32[n] a) -> usize { 2 }
fn foo(i32[n] a, i32[n] b) -> usize { 3 }
fn foo(i32[d:s] a, i32[d:s] b) -> usize { 4 }
");
        let i5 = out
            .find("if shp0.len() == 1 && shp0[0] == 5 {")
            .expect(&out);
        let n = out.find("IMP_foo__i32_n(&a0)").expect(&out);
        assert!(i5 < n, "{out}");
        assert!(
            out.contains("shp0.len() == 1 && shp1.len() == 1 && shp0[0] == shp1[0]"),
            "{out}"
        );
        assert!(
            out.contains("shp0[0..(shp0.len() - 0)] == shp1[0..shp0.len()]"),
            "{out}"
        );
        // A rank test that always holds is left out.
        assert!(!out.contains(">= 0"), "{out}");
        assert!(out.contains("pub fn foo_i32("), "{out}");
        assert!(out.contains("pub fn foo_i32_i32("), "{out}");
        assert!(
            out.contains("    Err(ImpError::NoMatchingUdf { function: \"foo\" })\n}\n"),
            "{out}"
        );
    }

    /// A Rust keyword cannot name the wrapper, so it gets a `_` suffix.
    #[test]
    fn rust_keyword_gets_a_suffix() {
        let out = rs("fn mod(i32 a, i32 b) -> i32 { a }");
        assert!(out.contains("pub fn mod_(arg0: i32, arg1: i32)"), "{out}");
        assert!(out.contains("function: \"mod\""), "{out}");
    }

    #[test]
    fn scalar_and_array_positions() {
        let out = rs("
fn bar(i32 a, i32[n] b) -> i32[n] { b }
fn bar(i32 a, i32 b) -> i32 { b }
");
        assert!(
            out.contains(
                "pub fn bar(arg0: i32, arg1: ImpArray<i32>) -> Result<ImpArray<i32>, ImpError> {"
            ),
            "{out}"
        );
        assert!(out.contains("    let shp0: &[usize] = &[];\n"), "{out}");
        assert!(
            out.contains("IMP_bar__i32_0__i32_0(arg0, arg1.unwrap_scalar())"),
            "{out}"
        );
        assert!(out.contains("return Ok(ImpArray::scalar(r));"), "{out}");
        assert!(
            out.contains("IMP_bar__i32_0__i32_n(out.as_mut_ptr(), arg0, &a1)"),
            "{out}"
        );
        assert!(
            out.contains("    fn IMP_bar__i32_0__i32_0(arg0: i32, arg1: i32) -> i32;\n"),
            "{out}"
        );
    }

    /// A value occurrence reads `data<i>`, bound from the scalar or the array's data, after
    /// the rank test.
    #[test]
    fn value_occurrences_read_data() {
        let out = rs("fn r(usize n, i32[n] a) -> usize { n }");
        assert!(
            out.contains("    let data0: &[usize] = std::slice::from_ref(&arg0);\n"),
            "{out}"
        );
        assert!(
            out.contains("if shp0.len() == 0 && shp1.len() == 1 && data0[0] == shp1[0] {"),
            "{out}"
        );
        let out = rs("fn t(usize[k] shp, i32[k:shp, _:_] a) -> usize { k }");
        assert!(
            out.contains("    let data0: &[usize] = arg0.data();\n"),
            "{out}"
        );
        assert!(
            out.contains(
                "if shp0.len() == 1 && shp1.len() >= shp0[0] && data0[..] == shp1[0..shp0[0]] {"
            ),
            "{out}"
        );
    }

    /// A sum that holds a value is checked; the condition runs in a closure, so an overflow is
    /// no match (Q9). `examples/basics` calls it with `usize::MAX`.
    #[test]
    fn value_sum_is_checked() {
        let out = rs("fn w(usize n, i32[_:_, n:s, m] a) -> usize { m }");
        assert!(
            out.contains(
                "if (|| Some(shp0.len() == 0 && shp1.len() >= 1usize.checked_add(data0[0])?))() == Some(true) {"
            ),
            "{out}"
        );
    }

    /// A plan whose only test is the dropped `RankGe(0, 0)` binds no shape.
    #[test]
    fn any_rank_binds_no_shape() {
        let out = rs("fn g(i32[_:_] a) -> usize { 1 }");
        assert!(
            out.contains(
                "pub fn g(arg0: ImpArray<i32>) -> Result<usize, ImpError> {
    if true {
        let a0 = arg0.into_raw();
        let r = unsafe { IMP_g__i32_X0_X(&a0) };"
            ),
            "{out}"
        );
        assert!(!out.contains("shp"), "{out}");
    }

    #[test]
    fn zero_parameters() {
        let out = rs("fn z() -> i32 { 1i32 }");
        assert!(
            out.contains(
                "pub fn z() -> Result<i32, ImpError> {
    if true {
        let r = unsafe { IMP_z__void() };
        return Ok(r);
    }
"
            ),
            "{out}"
        );
        assert!(!out.contains("shp"), "{out}");
    }

    /// `CGRS` run on the flat form directly: `CGL` does not emit tuple results yet (S21).
    fn llvm_rs(src: &str) -> String {
        codegen_ffi(&typed(src), &Ctx::new("IMPtest")).unwrap()
    }

    /// The output references the runtime.
    #[test]
    fn llvm_keeps_the_runtime_in_the_link() {
        let src = "fn z() -> i32 { 1i32 }";
        assert!(
            llvm_rs(src).contains(
                "#[used]
static mut IMP_RT: [*const (); 2] = [
    imp_core::rt::imp_rt_fail as _,
    imp_core::rt::imp_rt_debug_print as _,
];
"
            ),
            "{}",
            llvm_rs(src)
        );
    }

    /// Scalars by value both ways; `bool` is Rust's `bool`, which is `i1 zeroext`.
    #[test]
    fn llvm_scalar_result() {
        let out = llvm_rs("fn f(i32 a, bool b) -> bool { b }");
        assert!(
            out.contains("    fn IMP_f__i32_0__bool_0(arg0: i32, arg1: bool) -> bool;\n"),
            "{out}"
        );
        assert!(
            out.contains(
                "    if shp0.len() == 0 && shp1.len() == 0 {
        let r = unsafe { IMP_f__i32_0__bool_0(arg0, arg1) };
        return Ok(r);
    }
"
            ),
            "{out}"
        );
    }

    /// An array argument is passed by pointer; an array result comes through `out`.
    #[test]
    fn llvm_array_result() {
        let out = llvm_rs("fn inc(i32[n] a, i32 b) -> i32[n] { a }");
        assert!(
            out.contains(
                "    fn IMP_inc__i32_n__i32_0(out: *mut ImpArrayRaw, arg0: *const ImpArrayRaw, arg1: i32);\n"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                "    if shp0.len() == 1 && shp1.len() == 0 {
        let a0 = arg0.into_raw();
        let mut out = std::mem::MaybeUninit::uninit();
        unsafe { IMP_inc__i32_n__i32_0(out.as_mut_ptr(), &a0, arg1) };
        let r = unsafe { out.assume_init() };
        return Ok(unsafe { ImpArray::<i32>::from_raw(r) });
    }
"
            ),
            "{out}"
        );
    }

    /// A result that may be a scalar is an array (rank 0 then), so it also uses `out`; a scalar
    /// parameter of the UDF is still unwrapped and passed by value.
    #[test]
    fn llvm_aud_result() {
        let out = llvm_rs(
            "
fn g(i32[d:s] a) -> i32[d:s] { a }
fn g(i32 a) -> i32 { a }
",
        );
        assert!(
            out.contains(
                "    fn IMP_g__i32_d0_s(out: *mut ImpArrayRaw, arg0: *const ImpArrayRaw);\n"
            ),
            "{out}"
        );
        assert!(
            out.contains("    fn IMP_g__i32_0(arg0: i32) -> i32;\n"),
            "{out}"
        );
        assert!(
            out.contains("IMP_g__i32_d0_s(out.as_mut_ptr(), &a0)"),
            "{out}"
        );
        assert!(
            out.contains(
                "        let r = unsafe { IMP_g__i32_0(arg0.unwrap_scalar()) };
        return Ok(ImpArray::scalar(r));
"
            ),
            "{out}"
        );
    }

    /// A tuple result is written through a pointer to the family's tuple struct.
    #[test]
    fn llvm_tuple_result() {
        let out = llvm_rs("fn f(i32[n] x, i32 y) -> (i32[n], i32) { (x, y) }");
        assert!(
            out.contains(
                "#[repr(C)]
#[allow(non_camel_case_types)]
struct IMP_tuple__i32_arr__i32 {
    f0: ImpArrayRaw,
    f1: i32,
}
"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                "pub fn f(arg0: ImpArray<i32>, arg1: i32) -> Result<(ImpArray<i32>, i32), ImpError> {"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                "    fn IMP_f__i32_n__i32_0(out: *mut IMP_tuple__i32_arr__i32, arg0: *const ImpArrayRaw, arg1: i32);\n"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                "        unsafe { IMP_f__i32_n__i32_0(out.as_mut_ptr(), &a0, arg1) };
        let r = unsafe { out.assume_init() };
        return Ok((unsafe { ImpArray::<i32>::from_raw(r.f0) }, r.f1));
"
            ),
            "{out}"
        );
    }
}
