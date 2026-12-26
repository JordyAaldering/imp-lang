//! Link names, shared by `codegen::llvm` and `codegen::ffi`.
//!
//! Linker symbols cannot be overloaded, so a UDF's name gets its mangled parameter types
//! appended: `foo(u32[n] x)` is `IMP_foo__u32_n`, `foo(u32 x, u32[5] y)` is
//! `IMP_foo__u32_0__u32_5`, `foo()` is `IMP_foo__void`. An axis mangles as its constant or
//! variable name, `X` for a wildcard; a segment as `<rank><min>_<shape>` (`d>0:shp` is
//! `d1_shp`, `_:_` is `X0_X`) or `<k>_<shape>` for a constant rank. A family's dispatch
//! wrapper is `IMP_<name>__<base sig>` (`IMP_foo__i32_i32`). An operator is named by its word,
//! which depends on its operand count: `+` is `IMP_add__..`, unary `-` is `IMP_neg__..`.
//!
//! A family returning a tuple returns a `#[repr(C)]` struct named after its layout: one field
//! per element, a scalar where every UDF returns a scalar there, otherwise an `ImpArray<T>`
//! (`IMP_tuple__i32_arr__i32`). Families with the same layout share the struct.
//!
//! Every name is unique across UDFs, wrappers and tuple structs. The mangling alone can
//! clash (`n_5` and `n, 5`, `d1` and `d>9`, a UDF named `tuple`, a zero-parameter family's UDF
//! and wrapper), so on a clash the later name gets the first free suffix `_2`, `_3`, ...:
//! UDFs come first in `FundefId` order, then wrappers, then tuple structs, in family order.
//!
//! Every name depends only on the program, so two runs give the same names.

use std::collections::{HashMap, HashSet};

use crate::common::operator::identifier;
use crate::prelude::*;

#[derive(Clone, Debug)]
pub struct LinkNames {
    pub udfs: IndexVec<FundefId, String>,
    pub wrappers: IndexVec<FamilyId, String>,
    /// The struct a family's tuple result is returned in; `None` for an array result.
    pub tuples: IndexVec<FamilyId, Option<TupleStruct>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TupleStruct {
    pub name: String,
    pub fields: Vec<TupleField>,
}

/// A field of a tuple struct: `ImpArray<T>` if `array`, otherwise the scalar `base`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TupleField {
    pub base: BaseType,
    pub array: bool,
}

pub fn link_names(p: &Program<Counted>) -> LinkNames {
    let mut used = HashSet::new();
    let mut udfs = IndexVec::new();
    for f in p.fundefs.iter() {
        let args: Vec<String> = f
            .params
            .iter()
            .map(|param| mangle_type(f, &param.ty))
            .collect();
        udfs.push(unique(
            &mut used,
            format!(
                "IMP_{}__{}",
                identifier(&f.name, f.params.len()),
                join_or_void(args, "__")
            ),
        ));
    }
    let mut wrappers = IndexVec::new();
    for (name, sig) in p.families.keys() {
        let bases: Vec<&str> = sig.iter().map(BaseType::rs_str).collect();
        wrappers.push(unique(
            &mut used,
            format!(
                "IMP_{}__{}",
                identifier(name, sig.len()),
                join_or_void(bases, "_")
            ),
        ));
    }
    // Families with one layout share a struct, so each layout is renamed once.
    let mut renamed: HashMap<String, String> = HashMap::new();
    let mut tuples = IndexVec::new();
    for members in p.families.values() {
        tuples.push(tuple_struct(p, members).map(|mut t| {
            let name = std::mem::take(&mut t.name);
            t.name = (renamed.entry(name.clone()))
                .or_insert_with(|| unique(&mut used, name))
                .clone();
            t
        }));
    }
    LinkNames {
        udfs,
        wrappers,
        tuples,
    }
}

/// `name`, or on a clash with a name in `used` the first free `name_2`, `name_3`, ....
fn unique(used: &mut HashSet<String>, name: String) -> String {
    let name = if used.contains(&name) {
        (2..)
            .map(|k| format!("{name}_{k}"))
            .find(|n| !used.contains(n))
            .expect("some suffix is free")
    } else {
        name
    };
    used.insert(name.clone());
    name
}

pub(super) fn join_or_void<S: std::borrow::Borrow<str>>(parts: Vec<S>, sep: &str) -> String {
    if parts.is_empty() {
        "void".to_string()
    } else {
        parts.join(sep)
    }
}

/// The struct for a family's results, if they are tuples. `typecheck::validate_overloads`
/// guarantees one arity and one base type per element across the family.
fn tuple_struct(p: &Program<Counted>, members: &[FundefId]) -> Option<TupleStruct> {
    let rets: Vec<&Vec<Type<VarId>>> = members
        .iter()
        .map(|&f| match &p.fundefs[f].ret {
            ValueType::Tuple(elems) => Some(elems),
            ValueType::Array(_) => None,
        })
        .collect::<Option<_>>()?;
    let first = rets.first()?;
    let fields: Vec<TupleField> = (0..first.len())
        .map(|i| TupleField {
            base: first[i].base.clone(),
            array: !rets.iter().all(|elems| elems[i].is_definitely_scalar()),
        })
        .collect();
    let mangled: Vec<String> = fields
        .iter()
        .map(|field| {
            let base = field.base.rs_str();
            if field.array {
                format!("{base}_arr")
            } else {
                base.to_owned()
            }
        })
        .collect();
    Some(TupleStruct {
        name: format!("IMP_tuple__{}", mangled.join("__")),
        fields,
    })
}

fn mangle_type(f: &Fundef<Counted>, ty: &Type<VarId>) -> String {
    let shape = if ty.shape.0.is_empty() {
        "0".to_string()
    } else {
        let axes: Vec<String> = ty.shape.0.iter().map(|axis| mangle_axis(f, axis)).collect();
        axes.join("_")
    };
    format!("{}_{shape}", ty.base.rs_str())
}

fn mangle_axis(f: &Fundef<Counted>, axis: &AxisPattern<VarId>) -> String {
    let name = |v: &Option<VarId>| v.map_or("X".to_string(), |v| var_name(f, v));
    match axis {
        AxisPattern::Extent(Extent::Const(k)) => k.to_string(),
        AxisPattern::Extent(Extent::Var(v)) => var_name(f, *v),
        AxisPattern::Extent(Extent::Any) => "X".to_string(),
        AxisPattern::Segment {
            rank: Rank::Const(k),
            shp,
        } => format!("{k}_{}", name(shp)),
        AxisPattern::Segment {
            rank: Rank::Var { name: rank, min },
            shp,
        } => format!("{}{min}_{}", name(rank), name(shp)),
    }
}

/// The source name of the pattern variable `v`.
fn var_name(f: &Fundef<Counted>, v: VarId) -> String {
    let (name, _) = (f.pattern_vars.iter())
        .find(|&(_, &var)| var == v)
        .expect("a parameter type names only the fundef's pattern variables");
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{counted, family};

    const FOO: &str = "
fn foo(i32[5] a) -> usize { 1 }
fn foo(i32[n] a) -> usize { 2 }
fn foo(i32[d:s] a) -> usize { 3 }
fn foo(i32 a, u32[n, m] b) -> usize { 4 }
fn bar(usize[d>0:shp] a, usize[_] b, usize[3:t, _] c) -> usize { 5 }
fn qux(usize[_:_] a) -> usize { 7 }
fn baz() -> usize { 6 }
";

    fn udf_names(p: &Program<Counted>) -> Vec<String> {
        let n = link_names(p);
        (p.fundefs.iter_enumerated())
            .map(|(id, f)| format!("{}: {}", f.name, n.udfs[id]))
            .collect()
    }

    #[test]
    fn udfs_are_mangled_by_their_parameter_types() {
        let p = counted(FOO);
        let mut names = udf_names(&p);
        names.sort();
        assert_eq!(
            names,
            [
                "bar: IMP_bar__usize_d1_shp__usize_X__usize_3_t_X",
                "baz: IMP_baz__void",
                "foo: IMP_foo__i32_0__u32_n_m",
                "foo: IMP_foo__i32_5",
                "foo: IMP_foo__i32_d0_s",
                "foo: IMP_foo__i32_n",
                "qux: IMP_qux__usize_X0_X",
            ]
        );
    }

    /// Two runs in one process: this catches `HashMap` order, but not an order that depends on
    /// the interner's state, which two processes could differ in.
    #[test]
    fn names_are_deterministic() {
        let (a, b) = (counted(FOO), counted(FOO));
        assert_eq!(udf_names(&a), udf_names(&b));
        let (na, nb) = (link_names(&a), link_names(&b));
        assert_eq!(
            na.wrappers.iter().collect::<Vec<_>>(),
            nb.wrappers.iter().collect::<Vec<_>>()
        );
    }

    #[test]
    fn wrappers_are_named_by_name_and_base_signature() {
        let p = counted(FOO);
        let n = link_names(&p);
        let mut names: Vec<&String> = n.wrappers.iter().collect();
        names.sort();
        assert_eq!(
            names,
            [
                "IMP_bar__usize_usize_usize",
                "IMP_baz__void_2",
                "IMP_foo__i32",
                "IMP_foo__i32_u32",
                "IMP_qux__usize"
            ]
        );
    }

    #[test]
    fn tuple_structs_follow_the_c_layout() {
        let p = counted(
            "
fn f(i32 x, i32 y) -> (i32, i32) { (x, y) }
fn f(i32[n] x, i32 y) -> (i32[n], i32) { (x, y) }
fn g(i32 x, i32[2] y) -> (i32, i32[2]) { (x, y) }
fn h(i32 x) -> i32 { x }
",
        );
        let n = link_names(&p);
        let field = |base, array| TupleField { base, array };
        let f = n.tuples[family(&p, "f")]
            .clone()
            .expect("f returns a tuple");
        assert_eq!(f.name, "IMP_tuple__i32_arr__i32");
        assert_eq!(
            f.fields,
            [field(BaseType::I32, true), field(BaseType::I32, false)]
        );
        let g = n.tuples[family(&p, "g")]
            .clone()
            .expect("g returns a tuple");
        assert_eq!(g.name, "IMP_tuple__i32__i32_arr");
        assert_eq!(n.tuples[family(&p, "h")], None);
    }

    /// Each clash of the mangling gets a suffix on the later name.
    #[test]
    fn clashing_names_get_a_suffix() {
        let p = counted(
            "
fn foo(i32[n_5] a) -> usize { 1 }
fn foo(i32[n, 5] a) -> usize { 2 }
fn g(i32[d1:s] a) -> usize { 3 }
fn g(i32[d>9:s] a) -> usize { 4 }
fn tuple(i32[arr] a, i32[arr] b) -> usize { 5 }
fn h(i32[n] x, i32[n] y) -> (i32[n], i32[n]) { (x, y) }
fn z() -> usize { 6 }
",
        );
        let n = link_names(&p);
        assert_eq!(
            n.udfs.iter().collect::<Vec<_>>(),
            [
                "IMP_foo__i32_n_5",
                "IMP_foo__i32_n_5_2",
                "IMP_g__i32_d10_s",
                "IMP_g__i32_d10_s_2",
                "IMP_tuple__i32_arr__i32_arr",
                "IMP_h__i32_n__i32_n",
                "IMP_z__void",
            ]
        );
        assert_eq!(n.wrappers[family(&p, "z")], "IMP_z__void_2");
        let h = n.tuples[family(&p, "h")]
            .clone()
            .expect("h returns a tuple");
        assert_eq!(h.name, "IMP_tuple__i32_arr__i32_arr_2");
    }
}
