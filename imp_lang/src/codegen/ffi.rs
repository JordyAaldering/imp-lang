//! # Rust FFI generation (`codegen::ffi`)
//!
//! Emits the Rust side of the host interface: the tuple structs, `extern "C"` declarations of
//! every exported UDF, and one safe `pub fn` per exported family. That function evaluates the
//! family's `dispatch_plan` on the argument shapes and calls the thunk of the first UDF whose
//! tests pass; if none passes, it returns `Err(ImpError::NoMatchingUdf)`. The calls follow
//! `codegen::llvm`'s thunk ABI.
//!
//! **Runs:** last, after `codegen::object`. **Input:** `Program<Counted>`; names from `link_names`.
//! **Output:** a `.rs` file that the host `include!`s (see `examples/basics/src/main.rs`).
//!
//! ## Examples
//!
//! ```txt
//! // foo(i32[5] a), foo(i32[n] a)
//! pub fn foo(arg0: ImpArray<i32>) -> Result<usize, ImpError> {
//!     let shp0: &[usize] = arg0.shape();
//!     if shp0.len() == 1 && shp0[0] == 5 {
//!         let r = unsafe { IMP_foo__i32_5(arg0) };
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
//! - An operator is named by its word (`common::operator`): `+` is `add`, unary `-` is `neg`.
//!   `NoMatchingUdf` reports the symbol. A UDF `add` next to `+` counts as another family of
//!   the same name, and clashes with it only when their base signatures are equal.
//! - A family that the module does not export has no item here: no function, no declarations,
//!   no tuple struct. It does not count for the names of the others either.
//! - The function is named `<name>`, or `<name>_<base sig>` (`void` for no parameters) when
//!   the name has several exported families. A Rust keyword (`RUST_KEYWORDS`, such as `mod`) is
//!   a raw identifier (`r#mod`), except those Rust does not allow raw (`NOT_RAW`: `self`, `Self`,
//!   `super`, `crate`, `_`), which get a `_` suffix (`self_`); `NoMatchingUdf` still reports
//!   the IMP name.
//! - A function name that is already taken is an error, not renamed, so that the name the
//!   host calls does not depend on other functions: by an earlier family's function (`foo_i32`
//!   for `foo(i32)` next to `foo(u32)`, and a UDF named `foo_i32`; `self_` and `self`), by a
//!   exported UDF's link name (a UDF named `IMP_foo__i32`), or by a `RESERVED` name that the file
//!   defines or calls unqualified (`IMP_RT`, `Ok`, `Err`, `Some`).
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
//!   (fields `f0`, `f1`, ..., laid out as in `link_names`).
//! - The thunk ABI: a scalar by value; an array, as argument or as result (also one that may
//!   be a scalar, `T[_:_]`), as `ImpArray<T>`, which is one descriptor pointer; the callee
//!   takes over the argument's reference. A tuple result goes through an out-pointer `out` as
//!   the first parameter, filled into a `MaybeUninit`. The output also holds
//!   `#[used] static mut IMP_RT`, which references `imp_rt_fail`, `imp_rt_debug_print`,
//!   `imp_rt_free_vec` and, with `ctx.stats`, `imp_rt_count`, so that the linker keeps them (`mut`,
//!   because raw pointers are not `Sync`). `imp_rt_count` exists only if `imp` has
//!   `debug_assertions`, so a host that sets them differently for `imp` does not compile.
//!
//! ## Implementation
//!
//! Every item is built as a `quote!` token stream, which is parsed into a `syn::File` and
//! printed with `prettyplease`. Every emitted name is a valid identifier, and a keyword only
//! as a raw identifier, so the parse cannot fail.
//!
//! Families in family order. The `extern "C"` block declares the exported UDFs in `FundefId`
//! order; a family function tests them in `dispatch_plan` order. Each argument's shape that
//! some test of the plan reads is bound once as `shp<i>` (`&[]` for a scalar position), and
//! likewise its data as `data<i>`; an unread shape or data is not bound, so the generated Rust
//! has no unused variable.
//! Tests that always hold are dropped: `RankGe(_, 0)`, and `RankEq(i, 0)` for a scalar position
//! `i`, so a scalar position's shape is usually not bound at all. The tests become a short-circuit
//! `&&` chain on these slices, in a closure when some `Len` is a sum (`Cond::sums`); every branch
//! ends in `return`, so moving an argument there is fine.

use std::collections::{HashMap, HashSet};

use proc_macro2::{Ident, Literal, Span, TokenStream};
use quote::{format_ident, quote};

use crate::prelude::*;
use crate::{
    codegen::{
        LinkNames, ScalarPositions, TupleStruct, dispatch_plan, join_or_void, link_names,
        scalar_positions,
    },
    common::{
        derivation::{AxisRef, Len, Measure, Test},
        operator::identifier,
    },
};

/// The strict and reserved Rust keywords (edition 2024), which cannot name a family function
/// as they are; they become raw identifiers (`r#mod`). Weak keywords such as `union` are valid
/// function names.
const RUST_KEYWORDS: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// The names that Rust does not allow as raw identifiers; they get a `_` suffix (`self_`).
const NOT_RAW: &[&str] = &["Self", "crate", "self", "super", "_"];

/// The value-namespace names, besides the UDFs' link names, that the generated file defines or
/// that its family functions call unqualified, so no family function may take them.
const RESERVED: &[&str] = &["IMP_RT", "Ok", "Err", "Some"];

pub fn codegen(p: &Program<Counted>, ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    let names = link_names(p);
    let fn_names = rust_names(p, &names)?;

    let mut seen = HashSet::new();
    let tuples: Vec<TokenStream> = (fn_names.iter())
        .filter_map(|&(fam, _)| names.tuples[fam].as_ref())
        .filter(|t| seen.insert(&t.name))
        .map(tuple_struct)
        .collect();

    let exported = (p.fundefs.iter_enumerated()).filter(|(_, f)| p.exports.contains(&f.name));
    let decls = exported.map(|(id, f)| {
        let mut params: Vec<TokenStream> = (f.params.iter().enumerate())
            .map(|(i, param)| {
                let arg = format_ident!("arg{i}");
                let ty = ident(param.ty.base.rs_str());
                if param.ty.is_definitely_scalar() {
                    quote! { #arg: #ty }
                } else {
                    quote! { #arg: ImpArray<#ty> }
                }
            })
            .collect();
        let udf = ident(&names.udfs[id]);
        match &f.ret {
            ValueType::Array(ty) => {
                let ret = rust_type(&ty.base, ty.is_definitely_scalar());
                quote! { fn #udf(#(#params),*) -> #ret; }
            }
            // A tuple result is written through an out-pointer, the first parameter.
            ValueType::Tuple(_) => {
                let fam = (p
                    .families
                    .values()
                    .position(|members| members.contains(&id)))
                .expect("every UDF is in a family");
                let ret = ident(&tuple_of(&names, FamilyId::new(fam)).name);
                params.insert(0, quote! { out: *mut #ret });
                quote! { fn #udf(#(#params),*); }
            }
        }
    });

    let fns = (fn_names.iter()).map(|(fam, fn_name)| family_fn(p, &names, *fam, fn_name));

    // `IMP_RT` keeps the `imp::rt` symbols that `codegen::llvm`'s object calls in the link. A
    // `static mut`, because a plain `static` of raw pointers is not `Sync`.
    let mut runtime = vec!["imp_rt_fail", "imp_rt_debug_print", "imp_rt_free_vec"];
    if ctx.stats {
        runtime.push("imp_rt_count");
    }
    let n = Literal::usize_unsuffixed(runtime.len());
    let runtime = runtime.into_iter().map(ident);
    let file = quote! {
        #[allow(unused_imports)]
        use imp::*;

        #[used]
        static mut IMP_RT: [*const (); #n] = [
            #(imp::rt::#runtime as _,)*
        ];

        #(#tuples)*

        unsafe extern "C" {
            #(#decls)*
        }

        #(#fns)*
    };
    let file = syn::parse2(file).expect("codegen::ffi emits a valid Rust file");
    Ok(prettyplease::unparse(&file))
}

/// `s` as a Rust identifier. `Ident::new` panics if `s` is not one, but accepts a keyword,
/// which only fails when the file is parsed; family functions are named by `rust_names`.
fn ident(s: &str) -> Ident {
    Ident::new(s, Span::call_site())
}

/// The Rust function of every exported family, in family order: `<name>`, or `<name>_<base sig>`
/// (`void` for no parameters) when the name has several exported families. A keyword becomes a raw
/// identifier (`r#mod`), or gets a `_` suffix if Rust does not allow that (`self_`).
///
/// A name that an earlier family's function, an exported UDF's link name or a `RESERVED` name
/// already takes is an error rather than renamed, so that the name the host calls never depends on
/// other functions.
fn rust_names(
    p: &Program<Counted>,
    names: &LinkNames,
) -> Result<Vec<(FamilyId, Ident)>, Vec<Diagnostic>> {
    let exported: Vec<(usize, &(Ustr, BaseSignature))> = (p.families.keys().enumerate())
        .filter(|(_, (name, _))| p.exports.contains(name))
        .collect();
    let mut families_named: HashMap<&str, usize> = HashMap::new();
    for (_, (name, sig)) in &exported {
        *families_named
            .entry(identifier(name, sig.len()))
            .or_default() += 1;
    }
    // Every taken name, with the family whose function took it (`None`: not a family's).
    let mut taken: HashMap<String, Option<usize>> = (RESERVED.iter().map(|s| s.to_string()))
        .chain(
            (p.fundefs.iter_enumerated())
                .filter(|(_, f)| p.exports.contains(&f.name))
                .map(|(id, _)| names.udfs[id].clone()),
        )
        .map(|s| (s, None))
        .collect();
    let show = |fam: usize| {
        let ((name, sig), udfs) = p.families.get_index(fam).expect("a family index");
        (
            format!("`{name}({})`", BaseType::join(sig)),
            p.fundefs[udfs[0]].span,
        )
    };

    let mut diags = Vec::new();
    let mut idents = Vec::new();
    for (fam, (name, sig)) in exported {
        let name = identifier(name, sig.len());
        let name = if families_named[name] > 1 {
            let bases: Vec<&str> = sig.iter().map(BaseType::rs_str).collect();
            format!("{name}_{}", join_or_void(bases, "_"))
        } else {
            name.to_string()
        };
        let name = match NOT_RAW.contains(&name.as_str()) {
            true => format!("{name}_"),
            false => name,
        };
        let id = match RUST_KEYWORDS.contains(&name.as_str()) {
            true => Ident::new_raw(&name, Span::call_site()),
            false => ident(&name),
        };
        match taken.get(&name) {
            None => {
                taken.insert(name, Some(fam));
            }
            Some(other) => {
                let (this, span) = show(fam);
                let d = match other {
                    Some(other) => {
                        let (other, other_span) = show(*other);
                        Diagnostic::error(
                            span,
                            format!(
                                "the Rust function `{name}` of {this} clashes with that of {other}"
                            ),
                        )
                        .with_label(other_span, format!("also `{name}` in Rust"))
                    }
                    None => Diagnostic::error(
                        span,
                        format!(
                            "the Rust function `{name}` of {this} clashes with a name that the \
                             generated Rust uses"
                        ),
                    ),
                };
                diags.push(d);
            }
        }
        idents.push((FamilyId::new(fam), id));
    }
    if diags.is_empty() {
        Ok(idents)
    } else {
        Err(diags)
    }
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
        let ty = rust_type(&field.base, !field.array);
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

/// `T`, or `ImpArray<T>` unless `scalar`.
fn rust_type(base: &BaseType, scalar: bool) -> TokenStream {
    let base = ident(base.rs_str());
    if scalar {
        quote! { #base }
    } else {
        quote! { ImpArray<#base> }
    }
}

/// The safe Rust function of `fam`: one `if` per UDF of its plan, then `Err`. The calls follow
/// `codegen::llvm`'s thunk ABI.
fn family_fn(
    p: &Program<Counted>,
    names: &LinkNames,
    fam: FamilyId,
    fn_name: &Ident,
) -> TokenStream {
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
    let mut read = Cond::default();
    // Drop the tests that always hold: `RankGe(_, 0)`, about which rustc warns as a useless
    // comparison, and `RankEq(i, 0)` for a position `i` that is a scalar in every UDF, whose
    // shape is `&[]` (so `shp<i>` is not bound unless another test reads it).
    let always = |t: &&Test| match t {
        Test::RankGe(_, l) => l.axes == 0 && l.plus.is_empty(),
        Test::RankEq(i, l) => scalar_args[*i] && l.axes == 0 && l.plus.is_empty(),
        _ => false,
    };
    let plan: Vec<_> = (dispatch_plan(p, fam).into_iter())
        .map(|(udf, tests)| {
            let mut c = Cond::default();
            let cond: Vec<TokenStream> = (tests.iter())
                .filter(|t| !always(t))
                .map(|t| c.test(t))
                .collect();
            read.shapes.extend(&c.shapes);
            read.data.extend(&c.data);
            (udf, cond, c.sums)
        })
        .collect();
    let mut binds = Vec::new();
    for (i, &s) in scalar_args.iter().enumerate() {
        let arg = format_ident!("arg{i}");
        if read.shapes.contains(&i) {
            let shp = format_ident!("shp{i}");
            let val = if s {
                quote! { &[] }
            } else {
                quote! { #arg.shape() }
            };
            binds.push(quote! { let #shp: &[usize] = #val; });
        }
        if read.data.contains(&i) {
            let data = format_ident!("data{i}");
            let val = if s {
                quote! { std::slice::from_ref(&#arg) }
            } else {
                quote! { #arg.data() }
            };
            binds.push(quote! { let #data: &[usize] = #val; });
        }
    }
    let branches = plan.into_iter().map(|(udf, cond, sums)| {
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
        let mut args: Vec<TokenStream> = (f.params.iter().enumerate())
            .map(|(i, param)| {
                let arg = format_ident!("arg{i}");
                match (scalar_args[i], param.ty.is_definitely_scalar()) {
                    (true, _) => quote! { #arg },
                    (false, true) => quote! { #arg.unwrap_scalar() },
                    (false, false) => quote! { #arg },
                }
            })
            .collect();
        let out_ptr = matches!(f.ret, ValueType::Tuple(_));
        if out_ptr {
            args.insert(0, quote! { out.as_mut_ptr() });
        }
        let result = match &f.ret {
            ValueType::Array(ty) => match (ty.is_definitely_scalar(), scalar_ret) {
                (true, false) => quote! { ImpArray::scalar(r) },
                _ => quote! { r },
            },
            ValueType::Tuple(_) => {
                let fields = (0..tuple_of(names, fam).fields.len()).map(|i| {
                    let f = format_ident!("f{i}");
                    quote! { r.#f }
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

/// Renders dispatch tests as Rust conditions on the `shp<i>` and `data<i>` slices, and records
/// which arguments' `shp<i>` and `data<i>` the conditions read, and whether one has a
/// `checked_add` sum.
#[derive(Default)]
struct Cond {
    shapes: HashSet<usize>,
    data: HashSet<usize>,
    sums: bool,
}

impl Cond {
    /// `shp<arg>`.
    fn shp(&mut self, arg: usize) -> Ident {
        self.shapes.insert(arg);
        format_ident!("shp{arg}")
    }

    /// `data<arg>`.
    fn data(&mut self, arg: usize) -> Ident {
        self.data.insert(arg);
        format_ident!("data{arg}")
    }

    fn test(&mut self, t: &Test) -> TokenStream {
        match t {
            Test::RankEq(arg, l) => {
                let (shp, l) = (self.shp(*arg), self.len(l));
                quote! { #shp.len() == #l }
            }
            Test::RankGe(arg, l) => {
                let (shp, l) = (self.shp(*arg), self.len(l));
                quote! { #shp.len() >= #l }
            }
            Test::LenGe(l, k) => {
                let (l, k) = (self.len(l), lit(*k));
                quote! { #l >= #k }
            }
            Test::ExtentEq { arg, axis, value } => {
                let (shp, pos, value) = (self.shp(*arg), self.pos(*arg, axis), lit(*value));
                quote! { #shp[#pos] == #value }
            }
            // Slices of different lengths are unequal, so this also compares the lengths.
            Test::EqualVec(x, y) => {
                let (x, y) = (self.vector(x), self.vector(y));
                quote! { #x == #y }
            }
            Test::EqualNum(x, y) => {
                let (x, y) = (self.num(x), self.num(y));
                quote! { #x == #y }
            }
        }
    }

    /// A vector measure as a Rust slice: a segment of `shp<i>`, or all of `data<i>`.
    fn vector(&mut self, m: &Measure) -> TokenStream {
        match m {
            Measure::Segment { arg, start, end } => {
                let shp = self.shp(*arg);
                let (start, end) = (self.pos(*arg, start), self.pos(*arg, end));
                quote! { #shp[#start..#end] }
            }
            Measure::Elems(arg) => {
                let data = self.data(*arg);
                quote! { #data[..] }
            }
            _ => unreachable!("EqualVec compares two segments or parameters"),
        }
    }

    /// A `Len` as a Rust expression: its constant plus its measures. A sum of two or more
    /// terms uses `checked_add` and `?`, since a value occurrence can be any `usize`.
    fn len(&mut self, l: &Len) -> TokenStream {
        let mut parts = l
            .plus
            .iter()
            .map(|m| self.num(m))
            .collect::<Vec<_>>()
            .into_iter();
        let first = match parts.next() {
            Some(first) if l.axes == 0 => first,
            Some(first) => {
                let axes = Literal::usize_suffixed(l.axes);
                self.sums = true;
                quote! { #axes.checked_add(#first)? }
            }
            None => {
                let axes = lit(l.axes);
                return quote! { #axes };
            }
        };
        self.sums |= parts.len() > 0;
        parts.fold(first, |sum, part| quote! { #sum.checked_add(#part)? })
    }

    /// The axis index of a boundary of `arg`.
    fn pos(&mut self, arg: usize, r: &AxisRef) -> TokenStream {
        match r {
            AxisRef::Front(l) => self.len(l),
            AxisRef::Back(l) => {
                let (shp, l) = (self.shp(arg), self.len(l));
                quote! { (#shp.len() - #l) }
            }
        }
    }

    /// A measure as a number; a segment's number is its length.
    fn num(&mut self, m: &Measure) -> TokenStream {
        match m {
            Measure::Rank(arg) => {
                let shp = self.shp(*arg);
                quote! { #shp.len() }
            }
            Measure::Extent(arg, r) => {
                let (shp, pos) = (self.shp(*arg), self.pos(*arg, r));
                quote! { #shp[#pos] }
            }
            Measure::Segment { arg, start, end } => {
                let (start, end) = (self.pos(*arg, start), self.pos(*arg, end));
                quote! { (#end - #start) }
            }
            Measure::Value(arg) => {
                let data = self.data(*arg);
                quote! { #data[0] }
            }
            Measure::Elems(arg) => {
                let data = self.data(*arg);
                quote! { #data.len() }
            }
        }
    }
}
