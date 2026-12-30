//! `fn f(i32[n] v) -> i32 { .. }`: a function definition, its parameters and their types.
//!
//! Per-fundef access: `each_fundef_mut` hands every fundef to a phase with its borrows
//! already split, so the phase can walk `body` while it reads or adds `vars`.

use indexmap::IndexMap;

use super::prelude::*;
use super::{Expr, Intrinsic, Let, ParseBlock, ParseExprKind, Program};
use crate::common::derivation::pattern_uses;
use crate::common::ty;

/// A type in the parse form: pattern variables are named by `Ustr`.
pub type ParseType = ty::Type<Ustr>;

#[derive(Clone, Debug, PartialEq)]
pub struct ParseFundef {
    pub name: Ustr,
    pub params: Vec<ParseParam>,
    pub ret: ValueType<Ustr>,
    /// The return type after `->`, including the parentheses of a tuple return type.
    pub ret_span: Span,
    pub body: ParseBlock,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParseParam {
    pub name: Ustr,
    pub ty: ParseType,
    pub span: Span,
}

impl ParseFundef {
    /// `fn f(i32[n] v) -> i32 {`, then one level deeper the body's statements and its `ret` on
    /// its own line, then `}`. As in `Fundef::show`, the body does not go through
    /// `ParseBlock::show`.
    pub fn show(&self, p: &mut ParsePrinter) {
        let params: Vec<String> = self
            .params
            .iter()
            .map(|param| format!("{} {}", param.ty, param.name))
            .collect();
        p.write(&format!("fn {}({}) -> ", self.name, params.join(", ")));
        p.write(&self.ret.to_string());
        p.write(" {\n");
        p.nested(|p| {
            for stmt in &self.body.stmts {
                stmt.show(p);
            }
            p.indent();
            self.body.ret.show(p);
            p.write("\n");
        });
        p.write("}\n");
    }

    /// A tuple return type has at least two types; then the body.
    /// Panics on a broken rule.
    pub fn validate(&self) {
        if let ValueType::Tuple(types) = &self.ret {
            assert!(
                types.len() >= 2,
                "{}: a tuple type has at least two elements",
                self.name
            );
        }
        if let ParseExprKind::Intrinsic(i) = &self.body.ret.kind {
            self.validate_intrinsic(i);
            return;
        }
        self.body.validate();
    }

    /// The body is only the `Intrinsic`, whose arguments are the parameters in order, and
    /// every parameter and the result is a rank-0 scalar of the intrinsic's types.
    fn validate_intrinsic(&self, i: &Intrinsic<ParseExpr>) {
        let name = self.name;
        assert!(
            self.body.stmts.is_empty(),
            "{name}: an intrinsic body has no statements"
        );
        assert_eq!(
            i.args.len(),
            self.params.len(),
            "{name}: an intrinsic takes every parameter"
        );
        for (arg, param) in i.args.iter().zip(&self.params) {
            assert_eq!(
                arg.kind,
                ParseExprKind::Var(param.name),
                "{name}: an intrinsic's arguments are the parameters in order"
            );
            assert_eq!(
                param.ty,
                ParseType::scalar(param.ty.base.clone()),
                "{name}: an intrinsic's parameters are scalars"
            );
        }
        assert_eq!(
            self.ret,
            ValueType::Array(ParseType::scalar(i.ret.clone())),
            "{name}: an intrinsic returns a scalar of its `ret`"
        );
    }
}

#[derive(Clone, Debug)]
pub struct Fundef<I: Inv> {
    pub name: Ustr,
    pub params: Vec<Param>,
    pub ret: ValueType,
    /// The declared return type, where a mismatch with the body is reported.
    pub ret_span: Span,
    pub vars: Vars<I>,
    /// The signature's pattern variables (`n`, `d`, `shp`) and the variable defining each.
    pub pattern_vars: IndexMap<Ustr, VarId>,
    /// Body annotations, until `typecheck::type_infer` proves them.
    pub annotations: I::Annotations,
    /// Which parameters the function owns, once `refcount` has inferred it.
    pub ownership: I::Ownership,
    /// Starts, from `typepattern::analyse` on, with the `Let`s that define the pattern
    /// variables.
    pub body: Block<I>,
    pub span: Span,
}

impl<I: Inv> Fundef<I> {
    /// The `Intrinsic` when the body is exactly `x = intrinsic ..` returning `x`.
    pub fn intrinsic(&self) -> Option<&Intrinsic<VarId>> {
        let [
            Stmt::Let(Let {
                lhs,
                rhs: Expr::Intrinsic(i),
                ..
            }),
        ] = self.body.stmts.as_slice()
        else {
            return None;
        };
        (self.body.ret == *lhs).then_some(i)
    }

    /// `fn add@3(own i32[_] x, i32 y) -> i32 {`, an owned parameter marked `own`, with the pattern
    /// variables in a comment, then the body one level deeper and `}`, then one `// annotation:`
    /// line per annotation. Unlike a nested block (`Block::show`), the body puts its `ret` on its
    /// own line even without statements.
    pub fn show(&self, id: FundefId, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let params: Vec<String> = self
            .params
            .iter()
            .enumerate()
            .map(|(i, param)| {
                let own = match I::ownership(&self.ownership).get(i) {
                    Some(Ownership::Owned) => "own ",
                    Some(Ownership::Borrowed) | None => "",
                };
                format!(
                    "{own}{} {}",
                    param.ty.map_vars(|v| p.var(*v)),
                    p.typed_var(param.var)
                )
            })
            .collect();
        let ret = p.value_type(&self.ret);
        p.write(&format!(
            "fn {}@{}({}) -> {ret} {{",
            self.name,
            id.index(),
            params.join(", ")
        ));
        if !self.pattern_vars.is_empty() {
            let pattern_vars: Vec<String> = self
                .pattern_vars
                .iter()
                .map(|(name, v)| format!("{name}={}", p.var(*v)))
                .collect();
            p.write(&format!("  // pattern vars: {}", pattern_vars.join(", ")));
        }
        p.write("\n");
        p.nested(|p| {
            for stmt in &self.body.stmts {
                stmt.show(p);
            }
            p.indent();
            p.write(&format!("{}\n", p.var(self.body.ret)));
        });
        p.write("}\n");
        for annotation in I::annotations(&self.annotations) {
            let claim = match &annotation.kind {
                AnnotationKind::Type(ty) => ty.to_string(),
                AnnotationKind::TupleArity(k) => format!("tuple of {k}"),
            };
            p.write(&format!(
                "// annotation: {}: {claim}\n",
                p.var(annotation.var)
            ));
        }
    }
}

impl<F: Inv, T: Inv> RebuildNode<F, T> for Fundef<F> {
    type Out = Fundef<T>;

    /// `vars` through `rebuild_var_type` (in `VarId` order), then `annotations` through
    /// `rebuild_annotations`, `ownership` through `rebuild_ownership`, then `body` through
    /// `rebuild_block`.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Fundef<T> {
        let Fundef {
            name,
            params,
            ret,
            ret_span,
            vars,
            pattern_vars,
            annotations,
            ownership,
            body,
            span,
        } = self;
        let vars = vars.map_types(|v, ty| r.rebuild_var_type(v, ty));
        let annotations = r.rebuild_annotations(annotations);
        let ownership = r.rebuild_ownership(ownership);
        let body = r.rebuild_block(body);
        Fundef {
            name,
            params,
            ret,
            ret_span,
            vars,
            pattern_vars,
            annotations,
            ownership,
            body,
            span,
        }
    }
}

/// A parameter with its declared type pattern, which never changes. The inferred type is
/// `VarInfo::ty`.
#[derive(Clone, Debug)]
pub struct Param {
    pub var: VarId,
    pub ty: Type<VarId>,
    #[allow(dead_code)] // for diagnostics about a parameter; none needs it yet
    pub span: Span,
}

/// One fundef, split into what a phase reads and what it may change.
pub struct FundefMut<'a, I: Inv> {
    pub name: Ustr,
    pub params: &'a [Param],
    pub ret: &'a ValueType,
    pub ret_span: Span,
    pub pattern_vars: &'a IndexMap<Ustr, VarId>,
    pub annotations: &'a I::Annotations,
    pub vars: &'a mut Vars<I>,
    pub body: &'a mut Block<I>,
}

impl<I: Inv> FundefMut<'_, I> {
    /// The variables that the signature names: those of `pattern_vars` and of `ret`. No pass
    /// may delete their `Let`s.
    pub fn signature_vars(&self) -> VarMap<bool> {
        let ret = match self.ret {
            ValueType::Array(ty) => std::slice::from_ref(ty),
            ValueType::Tuple(types) => types.as_slice(),
        };
        let in_ret = ret.iter().flat_map(pattern_uses).map(|(v, _)| v);
        (self.pattern_vars.values().copied())
            .chain(in_ret)
            .map(|v| (v, true))
            .collect()
    }
}

/// Calls `f` for every fundef, in `FundefId` order, and collects the results.
pub fn each_fundef_mut<I: Inv, R>(
    p: &mut Program<I>,
    mut f: impl FnMut(FundefMut<'_, I>) -> R,
) -> IndexVec<FundefId, R> {
    (p.fundefs.iter_mut())
        .map(|fundef| {
            f(FundefMut {
                name: fundef.name,
                params: &fundef.params,
                ret: &fundef.ret,
                ret_span: fundef.ret_span,
                pattern_vars: &fundef.pattern_vars,
                annotations: &fundef.annotations,
                vars: &mut fundef.vars,
                body: &mut fundef.body,
            })
        })
        .collect()
}
