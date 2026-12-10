//! # Rename fundefs (`RNF`)
//!
//! C has no overloading, so every instance gets a unique name by appending its mangled argument
//! types: `foo(u32[n] x)` becomes `foo__u32_n`. See the doc on `RenameFundefs` below for the
//! scheme.
//!
//! **Runs:** after `DCR`, before code generation. **Input:** `TypedAst`.
//! **Establishes:** fundef names are unique (asserted in debug builds).

use std::collections::HashSet;

use crate::legacy::{Phase, ast::*};

pub fn rename_fundefs(program: &mut Program<'_, TypedAst>) {
    RenameFundefs::default().trav_program(program);
}

/// Functions may be overloaded, e.g.
///
/// ```imp
/// foo(u32 x) -> u32
///
/// foo(u32[n] x) -> u32[n]
///
/// foo(u32[n] x, u32[n] y) -> u32[n]
///
/// foo(u32[n,m] x) -> u32[n,m]
/// ```
///
/// The number of return values must stay the same.
/// It is not possible to dispatch based on the return type.
///
/// C does not have overloading, so we need a way to consistently rename functions.
/// For this, we append each argument type to the end of the function's name.
///
/// Not only the base type, but also the type pattern.
///
/// ```imp
/// foo__u32_0(u32 x) -> u32
///
/// foo__u32_n(u32[n] x) -> u32[n]
///
/// foo__u32_n__u32_n(u32[n] x, u32[n] y) -> u32[n]
///
/// foo__u32_n__u32_m(u32[n] x, u32[m] y) -> u32[n]
///
/// foo__u32_n_m(u32[n,m] x) -> u32[n,m]
/// ```
///
/// Although in SaC foo__u32_n__u32_n and foo__u32_n__u32_m would be considered the same, we do allow it here.
/// This is not possible in general: crucially, it requires some ordering in the functions.
/// Here, foo__u32_n__u32_n is a more specific overload of foo__u32_n__u32_m.
/// Thus, foo__u32_n__u32_n < foo__u32_n__u32_m
///
/// For example, this is not allowed for bar(u32[o:oshp,i:ishp] a, u32[o:oshp] b) and bar(u32[o:oshp] a, u32[o:osho,i:ishp] b).
/// As, in the case where the shapes of a and b are the same, and thus i == 0, both overloads would be equally specific.
/// Namely, there must be a clear ordering
#[derive(Default)]
struct RenameFundefs {
    #[cfg(debug_assertions)]
    used_names: HashSet<String>,
}

#[derive(Default)]
struct MangledArgs(String);

impl From<String> for MangledArgs {
    fn from(s: String) -> Self {
        MangledArgs(s)
    }
}

impl FromIterator<MangledArgs> for MangledArgs {
    fn from_iter<T: IntoIterator<Item = MangledArgs>>(iter: T) -> Self {
        let args: Vec<_> = iter.into_iter().map(|x| x.0).collect();
        if args.is_empty() {
            Self("void".to_string())
        } else {
            Self(args.join("__"))
        }
    }
}

impl<'ast> Traverse<'ast> for RenameFundefs {
    const PHASE: Phase = Phase::RNF;

    type Ast = TypedAst;

    type DeclOut = MangledArgs;

    type ExprOut = ();

    fn trav_fundef(&mut self, fundef: &mut Fundef<'ast, Self::Ast>) {
        let arg_suffix = self.trav_fargs(&mut fundef.args).0;

        debug_assert!(
            !fundef.name.ends_with(&arg_suffix),
            "It seems we tried to mangle function `{}' twice",
            fundef.name
        );

        fundef.name.push_str("__");
        fundef.name.push_str(&arg_suffix);

        debug_assert!(
            self.used_names.insert(fundef.name.clone()),
            "Name collision: {}",
            fundef.name
        );
    }

    fn trav_farg(&mut self, arg: &mut Farg) -> Self::DeclOut {
        mangle_type(&arg.ty).into()
    }
}

pub fn mangle_type(ty: &Type) -> String {
    format!("{}_{}", ty.basetype.rs_str(), mangle_shape(&ty))
}

fn mangle_shape(ty: &Type) -> String {
    if let Some(axes) = ty.type_pattern() {
        axes.iter().map(mangle_axis).collect::<Vec<String>>().join("_")
    } else {
        "0".to_string()
    }
}

fn mangle_axis(axis: &AxisPattern) -> String {
    match axis {
        AxisPattern::FixedDim { len } => len.to_string(),
        AxisPattern::VarDim { len } => {
            let len = len.as_ref().map_or("X", |x| x);
            format!("{len}")
        }
        AxisPattern::FixedShape { dim, shp } => {
            let shp = shp.as_ref().map_or("X", |x| x);
            format!("{dim}_{shp}")
        }
        AxisPattern::VarShape { dim, min_dim, shp } => {
            let dim = dim.as_ref().map_or("X", |x| x);
            let shp = shp.as_ref().map_or("X", |x| x);
            format!("{dim}{min_dim}_{shp}")
        }
    }
}
