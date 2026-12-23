//! # Rust FFI generation (`CGRS`)
//!
//! Emits the Rust side of the host interface: the tuple structs, `extern "C"` declarations of
//! every UDF, and one safe `pub fn` per family. That function evaluates the family's
//! `dispatch_plan` on the argument shapes and calls the exported symbol of the first UDF whose
//! tests pass; if none passes, it returns `Err(ImpError::NoMatchingUdf)`. The calls follow
//! `CGL`'s thunk ABI.
//!
//! **Runs:** last, after `OBJ`. **Input:** `Program<Typed>`; names from `link_names`.
//! **Output:** a `.rs` file that the host `include!`s (see `examples/basics/src/main.rs`).
//!
//! ## Examples
//!
//! ```txt
//! // foo(i32[5] a), foo(i32[n] a)
//! pub fn foo(arg0: ImpArray<i32>) -> Result<usize, ImpError> {
//!     let shp0: &[usize] = arg0.shape();
//!     if shp0.len() == 1 && shp0[0] == 5 {
//!         let a0 = arg0.into_raw();
//!         let r = unsafe { IMP_foo__i32_5(&a0) };
//!         return Ok(r);
//!     }
//!     ...
//!     Err(ImpError::NoMatchingUdf {
//!         function: "foo",
//!     })
//! }
//! ```
//!
//! ## Edge cases
//!
//! - The function is named `<name>`, or `<name>_<base sig>` (`void` for no parameters) when
//!   the name has several families. A Rust keyword (`RUST_KEYWORDS`, such as `mod`) gets a `_`
//!   suffix (`mod_`); `NoMatchingUdf` still reports the IMP name.
//! - A parameter position that is surely a scalar in every UDF of the family
//!   (`scalar_positions`) is exposed as `T`, any other as `ImpArray<T>`; a scalar UDF
//!   parameter receives `unwrap_scalar()`, which the plan's rank test has proven safe. The
//!   array result works the same way, and a scalar UDF result is wrapped with
//!   `ImpArray::scalar`.
//! - Every family dispatches, also one with a single UDF: a shape its UDF does not accept
//!   gives `Err(ImpError::NoMatchingUdf)` rather than reaching the UDF unchecked.
//! - Parameters are named `arg0`, `arg1`, ..., since the UDFs of one family may name them
//!   differently.
//! - A UDF whose plan has no tests (such as `g(i32[_:_] a)`, or no parameters) is tested with
//!   `if true`.
//! - A value occurrence (`r(usize n, i32[n] a)`) reads the argument's data as `data<i>`, after
//!   its rank test: the scalar itself at a scalar position (`std::slice::from_ref(&arg0)`),
//!   else `arg0.data()`. `Value` is `data<i>[0]`, `Elems` the slice, and its number its length.
//!   A value can be any `usize`, so a sum is `checked_add(..)?`, and a condition with one runs
//!   in a closure, `(|| Some(..))() == Some(true)`: an overflow is no match, not a panic.
//! - A tuple result is a Rust tuple. The thunk fills the family's `#[repr(C)]` tuple struct
//!   (fields `f0`, `f1`, ..., laid out as in `link_names`), and each `ImpArrayRaw` field is
//!   converted with `ImpArray::from_raw`.
//! - The thunk ABI: a scalar by value; an array argument as `*const ImpArrayRaw` to a
//!   raw bound just before the call (`let a0 = arg0.into_raw()`; the callee owns its
//!   buffers); an array result (also one that may be a scalar, `T[_:_]`) or a tuple result
//!   through an out-pointer `out` as the first parameter, filled into a `MaybeUninit`. The
//!   output also holds `#[used] static mut IMP_RT`, which references `imp_rt_fail` and
//!   `imp_rt_debug_print` so that the linker keeps them (`mut`, because raw pointers are not
//!   `Sync`).
//!
//! ## Implementation
//!
//! Every item is built as a `quote!` token stream, which is parsed into a `syn::File` and
//! printed with `prettyplease`. Every emitted name is a valid identifier and, after the `_`
//! suffix, not a keyword, so the parse cannot fail.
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
//! - A generated name may clash with another family's (`foo_i32` for `foo(i32)` next to
//!   `foo(u32)`, and a UDF named `foo_i32`, or `mod_` next to `mod`); this is not checked.

use std::collections::{HashMap, HashSet};

use proc_macro2::{Ident, Literal, Span, TokenStream};
use quote::{format_ident, quote};
use ustr::Ustr;

use crate::{
    ast::{Program, Typed},
    cg::{LinkNames, ScalarPositions, TupleStruct, dispatch_plan, link_names, scalar_positions},
    common::{
        derivation::{AxisRef, Len, Measure, Test},
        index_vec::{FamilyId, Idx, VarId},
        ty::{BaseType, Type, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
};

/// The strict and reserved Rust keywords (edition 2024), which cannot name a wrapper; they get
/// a `_` suffix. Weak keywords such as `union` are valid function names.
const RUST_KEYWORDS: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

pub fn codegen_ffi(p: &Program<Typed>, _ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    let names = link_names(p);
    let mut families_named: HashMap<Ustr, usize> = HashMap::new();
    for (name, _) in p.families.keys() {
        *families_named.entry(*name).or_default() += 1;
    }

    let mut seen = HashSet::new();
    let tuples: Vec<TokenStream> = (names.tuples.iter().flatten())
        .filter(|t| seen.insert(&t.name))
        .map(tuple_struct)
        .collect();

    let decls = p.fundefs.iter_enumerated().map(|(id, f)| {
        let mut params: Vec<TokenStream> = (f.params.iter().enumerate())
            .map(|(i, param)| {
                let arg = format_ident!("arg{i}");
                if !scalar(&param.ty) {
                    quote! { #arg: *const ImpArrayRaw }
                } else {
                    let ty = ident(&param.ty.rs_str());
                    quote! { #arg: #ty }
                }
            })
            .collect();
        let ret = match &f.ret {
            ValueType::Array(ty) => ident(&ty.rs_str()),
            ValueType::Tuple(_) => {
                let fam = (p
                    .families
                    .values()
                    .position(|members| members.contains(&id)))
                .expect("every UDF is in a family");
                ident(&tuple_of(&names, FamilyId::new(fam)).name)
            }
        };
        let udf = ident(&names.udfs[id]);
        // An array or tuple result is written through an out-pointer, the first parameter.
        if !scalar_result(&f.ret) {
            params.insert(0, quote! { out: *mut #ret });
            quote! { fn #udf(#(#params),*); }
        } else {
            quote! { fn #udf(#(#params),*) -> #ret; }
        }
    });

    let fns = p
        .families
        .iter()
        .enumerate()
        .map(|(fam, ((name, sig), _))| {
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
            family_fn(p, &names, FamilyId::new(fam), &ident(&fn_name))
        });

    // `IMP_RT` keeps the `imp::rt` symbols that `CGL`'s object calls in the link. A
    // `static mut`, because a plain `static` of raw pointers is not `Sync`.
    let file = quote! {
        #[allow(unused_imports)]
        use imp::*;

        #[used]
        static mut IMP_RT: [*const (); 2] = [
            imp::rt::imp_rt_fail as _,
            imp::rt::imp_rt_debug_print as _,
        ];

        #(#tuples)*

        unsafe extern "C" {
            #(#decls)*
        }

        #(#fns)*
    };
    let file = syn::parse2(file).expect("codegen_ffi emits a valid Rust file");
    Ok(prettyplease::unparse(&file))
}

/// `s` as a Rust identifier. `Ident::new` panics if `s` is not one, but accepts a keyword,
/// which only fails when the file is parsed; see `RUST_KEYWORDS`.
fn ident(s: &str) -> Ident {
    Ident::new(s, Span::call_site())
}

/// `n` as an unsuffixed integer literal.
fn lit(n: usize) -> Literal {
    Literal::usize_unsuffixed(n)
}

/// The `#[repr(C)]` struct a tuple result is returned in.
fn tuple_struct(t: &TupleStruct) -> TokenStream {
    let name = ident(&t.name);
    let fields = t.fields.iter().enumerate().map(|(i, field)| {
        let f = format_ident!("f{i}");
        let ty = if field.array {
            ident("ImpArrayRaw")
        } else {
            ident(&field.base.rs_str())
        };
        quote! { #f: #ty }
    });
    quote! {
        #[repr(C)]
        #[allow(non_camel_case_types)]
        struct #name {
            #(#fields),*
        }
    }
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

/// Whether a UDF result is a plain scalar, which `CGL`'s thunk returns by value.
fn scalar_result(ret: &ValueType) -> bool {
    matches!(ret, ValueType::Array(ty) if scalar(ty))
}

/// `T`, or `ImpArray<T>` unless `scalar`.
fn rust_type(base: &BaseType, scalar: bool) -> TokenStream {
    let base = ident(&base.rs_str());
    if scalar {
        quote! { #base }
    } else {
        quote! { ImpArray<#base> }
    }
}

/// The safe Rust function of `fam`: one `if` per UDF of its plan, then `Err`. The calls follow
/// `CGL`'s thunk ABI.
fn family_fn(p: &Program<Typed>, names: &LinkNames, fam: FamilyId, fn_name: &Ident) -> TokenStream {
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
            let fields = (tuple_of(names, fam).fields.iter())
                .map(|field| rust_type(&field.base, !field.array));
            quote! { (#(#fields),*) }
        }
    };

    let params = sig.iter().enumerate().map(|(i, base)| {
        let arg = format_ident!("arg{i}");
        let ty = rust_type(base, scalar_args[i]);
        quote! { #arg: #ty }
    });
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
    let mut binds = Vec::new();
    for (i, &s) in scalar_args.iter().enumerate() {
        let arg = format_ident!("arg{i}");
        if read.shapes.contains(&i) {
            let shp = shp(i);
            let val = if s {
                quote! { &[] }
            } else {
                quote! { #arg.shape() }
            };
            binds.push(quote! { let #shp: &[usize] = #val; });
        }
        if read.data.contains(&i) {
            let data = data(i);
            let val = if s {
                quote! { std::slice::from_ref(&#arg) }
            } else {
                quote! { #arg.data() }
            };
            binds.push(quote! { let #data: &[usize] = #val; });
        }
    }
    let branches = plan.into_iter().map(|(udf, tests, sums)| {
        let cond: Vec<TokenStream> = tests.iter().map(test).collect();
        let cond = if cond.is_empty() {
            quote! { true }
        } else {
            quote! { #(#cond)&&* }
        };
        // A sum is checked with `?` (`len`), so its condition runs in a closure, where an
        // overflow gives `None`: no match.
        let cond = if sums {
            quote! { (|| Some(#cond))() == Some(true) }
        } else {
            cond
        };
        let f = &p.fundefs[udf];
        // An array argument is passed by pointer to a raw bound before the call.
        let mut raws = Vec::new();
        let mut args: Vec<TokenStream> = (f.params.iter().enumerate())
            .map(|(i, param)| {
                let arg = format_ident!("arg{i}");
                match (scalar_args[i], scalar(&param.ty)) {
                    (true, _) => quote! { #arg },
                    (false, true) => quote! { #arg.unwrap_scalar() },
                    (false, false) => {
                        let raw = format_ident!("a{i}");
                        raws.push(quote! { let #raw = #arg.into_raw(); });
                        quote! { &#raw }
                    }
                }
            })
            .collect();
        let out_ptr = !scalar_result(&f.ret);
        if out_ptr {
            args.insert(0, quote! { out.as_mut_ptr() });
        }
        let result = match &f.ret {
            ValueType::Array(ty) => match (scalar(ty), scalar_ret) {
                (true, true) => quote! { r },
                (true, false) => quote! { ImpArray::scalar(r) },
                (false, _) => {
                    let base = ident(&ty.base.rs_str());
                    quote! { unsafe { ImpArray::<#base>::from_raw(r) } }
                }
            },
            ValueType::Tuple(_) => {
                let fields = (tuple_of(names, fam).fields.iter().enumerate()).map(|(i, field)| {
                    let f = format_ident!("f{i}");
                    if field.array {
                        let base = ident(&field.base.rs_str());
                        quote! { unsafe { ImpArray::<#base>::from_raw(r.#f) } }
                    } else {
                        quote! { r.#f }
                    }
                });
                quote! { (#(#fields),*) }
            }
        };
        let udf = ident(&names.udfs[udf]);
        let call = quote! { #udf(#(#args),*) };
        let call = if out_ptr {
            quote! {
                let mut out = std::mem::MaybeUninit::uninit();
                unsafe { #call };
                let r = unsafe { out.assume_init() };
            }
        } else {
            quote! { let r = unsafe { #call }; }
        };
        quote! {
            if #cond {
                #(#raws)*
                #call
                return Ok(#result);
            }
        }
    });
    let name = name.as_str();
    quote! {
        pub fn #fn_name(#(#params),*) -> Result<#ret_ty, ImpError> {
            #(#binds)*
            #(#branches)*
            Err(ImpError::NoMatchingUdf { function: #name })
        }
    }
}

/// `shp<arg>`.
fn shp(arg: usize) -> Ident {
    format_ident!("shp{arg}")
}

/// `data<arg>`.
fn data(arg: usize) -> Ident {
    format_ident!("data{arg}")
}

/// A dispatch test as a Rust condition on the `shp<i>` and `data<i>` slices.
fn test(t: &Test) -> TokenStream {
    match t {
        Test::RankEq(arg, l) => {
            let (shp, l) = (shp(*arg), len(l));
            quote! { #shp.len() == #l }
        }
        Test::RankGe(arg, l) => {
            let (shp, l) = (shp(*arg), len(l));
            quote! { #shp.len() >= #l }
        }
        Test::LenGe(l, k) => {
            let (l, k) = (len(l), lit(*k));
            quote! { #l >= #k }
        }
        Test::ExtentEq { arg, axis, value } => {
            let (shp, pos, value) = (shp(*arg), pos(*arg, axis), lit(*value));
            quote! { #shp[#pos] == #value }
        }
        // Slices of different lengths are unequal, so this also compares the lengths.
        Test::EqualVec(x, y) => {
            let (x, y) = (vector(x), vector(y));
            quote! { #x == #y }
        }
        Test::EqualNum(x, y) => {
            let (x, y) = (num(x), num(y));
            quote! { #x == #y }
        }
    }
}

/// A vector measure as a Rust slice: a segment of `shp<i>`, or all of `data<i>`.
fn vector(m: &Measure) -> TokenStream {
    match m {
        Measure::Segment { arg, start, end } => {
            let (shp, start, end) = (shp(*arg), pos(*arg, start), pos(*arg, end));
            quote! { #shp[#start..#end] }
        }
        Measure::Elems(arg) => {
            let data = data(*arg);
            quote! { #data[..] }
        }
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
/// `?`, since a value occurrence can be any `usize`.
fn len(l: &Len) -> TokenStream {
    let mut parts = l.plus.iter().map(num);
    let first = match parts.next() {
        Some(first) if l.axes == 0 => first,
        Some(first) => {
            let axes = Literal::usize_suffixed(l.axes);
            quote! { #axes.checked_add(#first)? }
        }
        None => {
            let axes = lit(l.axes);
            return quote! { #axes };
        }
    };
    parts.fold(first, |sum, part| quote! { #sum.checked_add(#part)? })
}

/// Whether `len` renders `l` as a `checked_add` sum: two or more terms.
fn is_sum(l: &Len) -> bool {
    l.plus.len() + usize::from(l.axes != 0) > 1
}

/// The axis index of a boundary of `arg`.
fn pos(arg: usize, r: &AxisRef) -> TokenStream {
    match r {
        AxisRef::Front(l) => len(l),
        AxisRef::Back(l) => {
            let (shp, l) = (shp(arg), len(l));
            quote! { (#shp.len() - #l) }
        }
    }
}

/// A measure as a number; a segment's number is its length.
fn num(m: &Measure) -> TokenStream {
    match m {
        Measure::Rank(arg) => {
            let shp = shp(*arg);
            quote! { #shp.len() }
        }
        Measure::Extent(arg, r) => {
            let (shp, pos) = (shp(*arg), pos(*arg, r));
            quote! { #shp[#pos] }
        }
        Measure::Segment { arg, start, end } => {
            let (start, end) = (pos(*arg, start), pos(*arg, end));
            quote! { (#end - #start) }
        }
        Measure::Value(arg) => {
            let data = data(*arg);
            quote! { #data[0] }
        }
        Measure::Elems(arg) => {
            let data = data(*arg);
            quote! { #data.len() }
        }
    }
}
