//! # Lowering (`LOWER`)
//!
//! Translates the parse form into the flat form: resolves names to `VarId`s, flattens nested
//! expressions so every operand is a variable, and gives every definition its own variable (SSA).
//! In IMP these are one walk, because there are no loops, only nested regions. Also builds the
//! overload families, turns the shape prelude into ordinary statements, and records the body
//! annotations for `TI` to prove.
//!
//! **Runs:** after `ATP`, before `VI`. **Input:** `ast::ParseProgram`.
//! **Output:** `ast::Program<Untyped>`, with every type `Unknown` and every call unresolved.
//! **Establishes:** the AST validator's rules; `pattern_vars` holds every pattern variable of
//! the signature, including the parameters named in it; types name only `pattern_vars`; no
//! `DebugPrint` without `--debug-print`.
//!
//! ## Examples
//!
//! ```imp
//! let y = a + b * c;  // before
//! _3 = mul(b, c);      // after: one Let per nested expression
//! y = add(a, _3);
//! let x = y;           // binds `x` to y's VarId: no statement
//! let (a, b) = f(v);   // t = f(v); a = Proj(t, 0); b = Proj(t, 1) (`bind_pattern`)
//! ```
//!
//! ## Edge cases
//!
//! - A parameter named in a signature type is a pattern variable bound to the parameter's own
//!   `VarId`: `iota(usize n) -> usize[n]` keeps `n`. A return-only variable becomes `_`
//!   (or an unknown segment): a flat-form type may name only `pattern_vars`.
//! - A body annotation that names any variable is an error: pattern variables in annotations
//!   are not supported yet; locals are never allowed. A name counts as a pattern
//!   variable only while it still resolves to that pattern variable, so a shadowing local or
//!   a copy (`let m = n;`) gets the "local" message.
//! - A copy `let y = x` binds the name, so a variable may have several source names; it keeps the
//!   first.
//! - A `debug_print` of an unbound name is reported even when the print is dropped.
//! - A closure is its own scope: each parameter is a fresh `ClosureParam` variable, which may
//!   shadow an outer name and be shadowed by a `let` in the body. Its annotation is
//!   recorded like a body annotation. A use of an outer variable is a plain use: there is
//!   no capture list. A tuple pattern parameter `|(t, v)|` is a fresh unnamed `ClosureParam`
//!   whose `Proj`s start the body, with `TupleArity` on it; `|_|` is an unnamed parameter.
//! - A duplicate parameter name (`fn f(i32 x, i32 x)`, `|x, x|`) is reported at the second
//!   parameter. A duplicate name in a tuple pattern is reported at the second occurrence.
//! - `_` binds nothing wherever a name is bound (`let`, closure parameters, tuple pattern
//!   elements, comprehension index names): the variable keeps no name, and an untyped `_`
//!   element emits no `Proj`. A typed one (`let (u32 _, b) = e;`) keeps its `Proj` and
//!   annotation, so `TI` checks it, and `DCR` removes the `Proj`. `let _ = e;` still lowers
//!   `e`. `_` may repeat. A use of `_` as a value is an error. `_` as a fundef parameter is
//!   an error.
//!
//! ## Implementation
//!
//! Per fundef: parameters, then the prelude (filling `pattern_vars`), then the parameters named
//! in signature types (also into `pattern_vars`), then the signature types, then the body. A
//! stack of `Symbol → VarId` environments follows the nested blocks; the parameters, the
//! prelude and the body's top level share the outermost one. `lower_expr`
//! returns the `VarId` holding the expression's value, appending `Let`s. Errors are collected
//! as `LowerError`s with their spans, which `lower` turns into diagnostics; lowering continues
//! with a fresh variable.

use std::collections::HashSet;

use indexmap::IndexMap;
use thiserror::Error;
use ustr::Ustr;

use crate::{
    ast,
    ast::{
        Annotation, AnnotationKind, Array, BaseSignature, Block, Call, CallTarget, Closure, Cond,
        DebugPrint, Expr, Fold, Fundef, Let, Param, Partition, Program, Proj, Stmt, Tensor, Tuple,
        Untyped, VarKind, Vars, While,
    },
    common::{
        index_vec::{FundefId, Idx, IndexVec, VarId},
        span::Span,
        ty::{AxisPattern, Extent, Never, Rank, Type, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
    phase::phase_log,
};

/// Why a name or binding in the source is rejected. `lower` turns each into a diagnostic at
/// its span.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
enum LowerError {
    #[error("`_` is not allowed as a function parameter")]
    WildcardParam,
    /// Of a fundef or a closure.
    #[error("duplicate parameter `{0}`")]
    DuplicateParam(Ustr),
    #[error("duplicate name `{0}` in a tuple pattern")]
    DuplicatePatternName(Ustr),
    /// A local `name` in a type annotation; `what` names the annotation.
    #[error("`{name}` in a {what}: extents must be constants or wildcards")]
    LocalInAnnotation { name: Ustr, what: &'static str },
    /// A pattern variable `name` in a type annotation; `what` names the annotation.
    #[error("pattern variable `{name}` in a {what}: not supported yet")]
    PatternVarInAnnotation { name: Ustr, what: &'static str },
    #[error("`_` binds nothing and cannot be used")]
    WildcardUse,
    #[error("`{0}` is not defined")]
    Undefined(Ustr),
}

/// Lowers every fundef, in source order, and groups them into families by name and base
/// signature.
pub fn lower(program: ast::ParseProgram, ctx: &Ctx) -> Result<Program<Untyped>, Vec<Diagnostic>> {
    lower_program(program, ctx).map_err(|errors| {
        (errors.into_iter())
            .map(|(e, span)| Diagnostic::error(span, e.to_string()))
            .collect()
    })
}

/// `lower`, with every error it finds, in source order.
fn lower_program(
    program: ast::ParseProgram,
    ctx: &Ctx,
) -> Result<Program<Untyped>, Vec<(LowerError, Span)>> {
    let mut fundefs = IndexVec::new();
    let mut families: IndexMap<(Ustr, BaseSignature), Vec<FundefId>> = IndexMap::new();
    let mut errors = Vec::new();
    for fundef in program.fundefs {
        let id = FundefId::new(fundefs.len());
        let signature = fundef.params.iter().map(|p| p.ty.base.clone()).collect();
        families
            .entry((fundef.name, signature))
            .or_default()
            .push(id);
        let lower = Lower {
            vars: Vars::new(id),
            env: Vec::new(),
            pattern_vars: IndexMap::new(),
            annotations: Vec::new(),
            debug_print: ctx.debug_print,
            errors: &mut errors,
        };
        fundefs.push(lower.fundef(fundef));
    }
    if errors.is_empty() {
        Ok(Program { fundefs, families })
    } else {
        Err(errors)
    }
}

/// The state of lowering one fundef.
struct Lower<'a> {
    vars: Vars<Untyped>,
    /// The names in scope, innermost block last.
    env: Vec<IndexMap<Ustr, VarId>>,
    pattern_vars: IndexMap<Ustr, VarId>,
    annotations: Vec<Annotation>,
    debug_print: bool,
    errors: &'a mut Vec<(LowerError, Span)>,
}

impl Lower<'_> {
    fn fundef(mut self, f: ast::ParseFundef) -> Fundef<Untyped> {
        phase_log!("lowering {}", f.name);
        self.env.push(IndexMap::new());
        let param_vars: Vec<VarId> = (f.params.iter().enumerate())
            .map(|(i, p)| {
                if p.name == "_" {
                    self.errors.push((LowerError::WildcardParam, p.span));
                } else if self.find(p.name).is_some() {
                    self.errors
                        .push((LowerError::DuplicateParam(p.name), p.span));
                }
                let v = self.vars.fresh(var_name(p.name), VarKind::Param(i), p.span);
                self.bind(p.name, v);
                v
            })
            .collect();

        let mut stmts = Vec::new();
        for l in f.shape_prelude {
            let ast::ParsePattern::Binder(ast::ParseBinder { name, .. }) = &l.pat else {
                unreachable!("a prelude `let` binds one name")
            };
            let name = *name;
            let v = self.let_(l, &mut stmts);
            self.pattern_vars.insert(name, v);
        }
        // A parameter named in a signature type is the pattern variable of that name.
        let mut named = HashSet::new();
        f.ret.map_vars(|name| named.insert(*name));
        for p in &f.params {
            p.ty.map_vars(|name| named.insert(*name));
        }
        for (p, &var) in f.params.iter().zip(&param_vars) {
            if named.contains(&p.name) {
                self.pattern_vars.insert(p.name, var);
            }
        }

        let params = (f.params.iter().zip(param_vars))
            .map(|(p, var)| Param {
                var,
                ty: self.signature_type(&p.ty),
                span: p.span,
            })
            .collect();
        let ret = match &f.ret {
            ValueType::Array(ty) => ValueType::Array(self.signature_type(ty)),
            ValueType::Tuple(tys) => {
                ValueType::Tuple(tys.iter().map(|ty| self.signature_type(ty)).collect())
            }
        };

        let ret_var = self.block_items(f.body, &mut stmts);
        Fundef {
            name: f.name,
            params,
            ret,
            ret_span: f.ret_span,
            vars: self.vars,
            pattern_vars: self.pattern_vars,
            annotations: self.annotations,
            body: Block {
                stmts,
                ret: ret_var,
            },
            span: f.span,
        }
    }

    /// Resolves a signature type: a name in `pattern_vars` becomes its `VarId`, any other name
    /// becomes `_`, an unknown rank, or an unknown shape.
    fn signature_type(&self, ty: &ast::ParseType) -> Type<VarId> {
        let pattern_var = |name: &Ustr| self.pattern_vars.get(name).copied();
        let axes = (ty.shape.0.iter())
            .map(|axis| match axis {
                AxisPattern::Extent(Extent::Const(k)) => AxisPattern::Extent(Extent::Const(*k)),
                AxisPattern::Extent(Extent::Var(name)) => {
                    AxisPattern::Extent(pattern_var(name).map_or(Extent::Any, Extent::Var))
                }
                AxisPattern::Extent(Extent::Any) => AxisPattern::Extent(Extent::Any),
                AxisPattern::Segment { rank, shp } => AxisPattern::Segment {
                    rank: match rank {
                        Rank::Const(k) => Rank::Const(*k),
                        Rank::Var { name, min } => Rank::Var {
                            name: name.as_ref().and_then(pattern_var),
                            min: *min,
                        },
                    },
                    shp: shp.as_ref().and_then(pattern_var),
                },
            })
            .collect();
        Type::new(ty.base.clone(), axes)
    }

    /// Lowers a nested block in its own scope.
    fn block(&mut self, b: ast::ParseBlock) -> Block<Untyped> {
        self.env.push(IndexMap::new());
        let mut stmts = Vec::new();
        let ret = self.block_items(b, &mut stmts);
        self.env.pop();
        Block { stmts, ret }
    }

    /// Lowers `b`'s statements into `out` in the current scope, and returns its result.
    fn block_items(&mut self, b: ast::ParseBlock, out: &mut Vec<Stmt<Untyped>>) -> VarId {
        for stmt in b.stmts {
            match stmt {
                ast::ParseStmt::Let(l) => {
                    self.let_(l, out);
                }
                ast::ParseStmt::DebugPrint(ast::ParseDebugPrint { var, span }) => {
                    let var = self.lookup(var, span);
                    if self.debug_print {
                        out.push(Stmt::DebugPrint(DebugPrint { var, span }));
                    }
                }
            }
        }
        self.lower_expr(*b.ret, out)
    }

    /// Lowers the rhs, then binds the pattern to its variable (`bind_pattern`), which is
    /// returned.
    fn let_(&mut self, a: ast::ParseLet, out: &mut Vec<Stmt<Untyped>>) -> VarId {
        let (var, is_fresh) = match a.rhs.kind {
            ast::ParseExprKind::Var(name) => (self.lookup(name, a.rhs.span), false),
            _ => (self.lower_expr(a.rhs, out), true),
        };
        self.bind_pattern(a.pat, var, is_fresh, a.span, out);
        var
    }

    /// Binds the names of `pat` to the value in `value`, which `span` (the whole `let`) defines.
    /// A binder `y` binds `y` to `value`: if `value` is a fresh temporary (`is_fresh`) it takes
    /// the name `y`, so no copy is made. A tuple pattern binds each name to a new `Let` of
    /// `Proj(value, i)`, with the span of the name. Annotations are recorded for `TI`: a
    /// `TupleArity` on `value` for the pattern, and a type for each typed element. An element
    /// `_` emits nothing unless it has a type, which `TI` then checks. Duplicate names in a tuple
    /// pattern are reported.
    fn bind_pattern(
        &mut self,
        pat: ast::ParsePattern,
        value: VarId,
        is_fresh: bool,
        span: Span,
        out: &mut Vec<Stmt<Untyped>>,
    ) {
        match pat {
            ast::ParsePattern::Binder(b) => {
                if is_fresh {
                    self.vars[value].name = var_name(b.name);
                }
                if let Some(ty) = &b.ty {
                    self.annotate(value, ty, span, "body annotation");
                }
                self.bind(b.name, value);
            }
            ast::ParsePattern::Tuple {
                elems,
                span: pat_span,
            } => {
                self.annotations.push(Annotation {
                    var: value,
                    kind: AnnotationKind::TupleArity(elems.len()),
                    span: pat_span,
                });
                let mut seen = HashSet::new();
                for (index, b) in elems.into_iter().enumerate() {
                    if b.name == "_" && b.ty.is_none() {
                        continue;
                    }

                    if b.name != "_" && !seen.insert(b.name) {
                        let error = LowerError::DuplicatePatternName(b.name);
                        self.errors.push((error, b.span));
                    }

                    let var = self.vars.fresh(var_name(b.name), VarKind::Local, b.span);
                    out.push(Stmt::Let(Let {
                        lhs: var,
                        rhs: Expr::Proj(Proj {
                            tuple: value,
                            index,
                        }),
                        span: b.span,
                    }));
                    if let Some(ty) = &b.ty {
                        self.annotate(var, ty, span, "body annotation");
                    }
                    self.bind(b.name, var);
                }
            }
        }
    }

    /// Records the annotation `ty` on `var`, or reports the first name in it, as
    /// part of a `what`. A name counts as a local when it resolves to a variable other than its
    /// pattern variable.
    fn annotate(&mut self, var: VarId, ty: &ast::ParseType, span: Span, what: &'static str) {
        match ty.try_map_vars(|name| Err::<Never, Ustr>(*name)) {
            Ok(ty) => self.annotations.push(Annotation {
                var,
                kind: AnnotationKind::Type(ty),
                span,
            }),
            Err(name) => {
                let is_local = self
                    .find(name)
                    .is_some_and(|v| self.pattern_vars.get(&name) != Some(&v));
                let error = if is_local {
                    LowerError::LocalInAnnotation { name, what }
                } else {
                    LowerError::PatternVarInAnnotation { name, what }
                };
                self.errors.push((error, span));
            }
        }
    }

    /// Lowers `e` into `out` and returns the variable holding its value: the bound variable for
    /// a name, otherwise a fresh temporary defined by a new `Let`.
    fn lower_expr(&mut self, e: ast::ParseExpr, out: &mut Vec<Stmt<Untyped>>) -> VarId {
        let rhs = match e.kind {
            ast::ParseExprKind::Var(name) => return self.lookup(name, e.span),
            ast::ParseExprKind::Const(c) => Expr::Const(c),
            ast::ParseExprKind::Prf(prf) => Expr::Prf(prf.map(|a| self.lower_expr(*a, out))),
            ast::ParseExprKind::Intrinsic(ast::Intrinsic { op, args, ret }) => {
                Expr::Intrinsic(ast::Intrinsic {
                    op,
                    args: self.lower_exprs(args, out),
                    ret,
                })
            }
            ast::ParseExprKind::Call(ast::ParseCall { name, args }) => Expr::Call(Call {
                callee: unresolved(name),
                args: self.lower_exprs(args, out),
            }),
            ast::ParseExprKind::Array(ast::ParseArray { elems }) => Expr::Array(Array {
                elems: self.lower_exprs(elems, out),
            }),
            ast::ParseExprKind::Tuple(ast::ParseTuple { elems }) => Expr::Tuple(Tuple {
                elems: self.lower_exprs(elems, out),
            }),
            ast::ParseExprKind::Proj(ast::ParseProj { tuple, index }) => Expr::Proj(Proj {
                tuple: self.lower_expr(*tuple, out),
                index,
            }),
            ast::ParseExprKind::Cond(ast::ParseCond { cond, then, els }) => Expr::Cond(Cond {
                cond: self.lower_expr(*cond, out),
                then: self.block(then),
                els: self.block(els),
            }),
            ast::ParseExprKind::Tensor(t) => Expr::Tensor(self.tensor(t, e.span, out)),
            ast::ParseExprKind::Fold(f) => {
                let neutral = self.lower_expr(*f.neutral, out);
                let fun = self.closure(f.fun);
                let arr = self.lower_expr(*f.arr, out);
                Expr::Fold(Fold { neutral, fun, arr })
            }
            ast::ParseExprKind::While(w) => {
                let init = self.lower_expr(*w.init, out);
                let cond = self.closure(w.cond);
                let update = self.closure(w.update);
                Expr::While(While { init, cond, update })
            }
        };
        let lhs = self.vars.fresh(None, VarKind::Local, e.span);
        out.push(Stmt::Let(Let {
            lhs,
            rhs,
            span: e.span,
        }));
        lhs
    }

    /// A closure is its own scope: each parameter is a fresh `ClosureParam` variable, bound
    /// before the next parameter's annotation is recorded, and the body is lowered in the same
    /// scope, so a `let` in it may shadow a parameter. A use of an outer variable is a plain use.
    /// A tuple pattern parameter is a fresh unnamed `ClosureParam`, whose `Proj`s start the body
    /// (`bind_pattern`). `|_|` is an unnamed `ClosureParam`.
    fn closure(&mut self, c: ast::ParseClosure) -> Closure<Untyped> {
        self.env.push(IndexMap::new());
        let mut stmts = Vec::new();
        let mut params = Vec::with_capacity(c.params.len());
        for p in c.params {
            match p {
                ast::ParsePattern::Binder(p) => {
                    if self
                        .env
                        .last()
                        .is_some_and(|scope| scope.contains_key(&p.name))
                    {
                        self.errors
                            .push((LowerError::DuplicateParam(p.name), p.span));
                    }
                    let v = self
                        .vars
                        .fresh(var_name(p.name), VarKind::ClosureParam, p.span);
                    self.bind(p.name, v);
                    if let Some(ty) = &p.ty {
                        self.annotate(v, ty, p.span, "closure parameter annotation");
                    }
                    params.push(v);
                }
                pat @ ast::ParsePattern::Tuple { span, .. } => {
                    let v = self.vars.fresh(None, VarKind::ClosureParam, span);
                    self.bind_pattern(pat, v, false, span, &mut stmts);
                    params.push(v);
                }
            }
        }
        let ret = self.block_items(c.body, &mut stmts);
        self.env.pop();
        Closure {
            params,
            body: Block { stmts, ret },
        }
    }

    fn lower_exprs(&mut self, es: Vec<ast::ParseExpr>, out: &mut Vec<Stmt<Untyped>>) -> Vec<VarId> {
        es.into_iter().map(|e| self.lower_expr(e, out)).collect()
    }

    /// Each partition in source order (`partition`).
    fn tensor(
        &mut self,
        t: ast::ParseTensor,
        span: Span,
        out: &mut Vec<Stmt<Untyped>>,
    ) -> Tensor<Untyped> {
        let parts = t
            .parts
            .into_iter()
            .map(|p| self.partition(p, span, out))
            .collect();
        Tensor { parts }
    }

    /// The bounds go into `out`; the body is its own scope, with `iv` bound in it. The AST has
    /// no span for `iv`, so it gets `span`, the comprehension's.
    fn partition(
        &mut self,
        p: ast::ParsePartition,
        span: Span,
        out: &mut Vec<Stmt<Untyped>>,
    ) -> Partition<Untyped> {
        let lb = p.lb.map(|lb| self.lower_expr(*lb, out));
        let ub = self.lower_expr(*p.ub, out);
        self.env.push(IndexMap::new());
        let iv = self.vars.fresh(var_name(p.iv), VarKind::IndexVar, span);
        self.bind(p.iv, iv);
        let mut stmts = Vec::new();
        let ret = self.block_items(p.body, &mut stmts);
        self.env.pop();
        Partition {
            iv,
            lb,
            ub,
            body: Block { stmts, ret },
        }
    }

    /// Binds `name` to `v` in the innermost scope. `_` binds nothing.
    fn bind(&mut self, name: Ustr, v: VarId) {
        if name == "_" {
            return;
        }

        self.env
            .last_mut()
            .expect("a scope is open")
            .insert(name, v);
    }

    fn find(&self, name: Ustr) -> Option<VarId> {
        self.env
            .iter()
            .rev()
            .find_map(|scope| scope.get(&name).copied())
    }

    /// The variable bound to `name`. An unbound name, and `_`, is reported and gets a fresh
    /// variable, so lowering can continue.
    fn lookup(&mut self, name: Ustr, span: Span) -> VarId {
        if name == "_" {
            self.errors.push((LowerError::WildcardUse, span));
            return self.vars.fresh(None, VarKind::Local, span);
        }
        self.find(name).unwrap_or_else(|| {
            self.errors.push((LowerError::Undefined(name), span));
            self.vars.fresh(Some(name), VarKind::Local, span)
        })
    }
}

/// The name a variable keeps: `_` binds nothing, so it has none.
fn var_name(name: Ustr) -> Option<Ustr> {
    (name != "_").then_some(name)
}

fn unresolved(name: Ustr) -> CallTarget {
    CallTarget {
        name,
        resolved: None,
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Phase,
        driver::{Ctx, Driver},
    };

    /// An unknown rank name becomes an unnamed rank with the same minimum. `CTP` rejects it in
    /// source, so the type is built by hand.
    #[test]
    fn unknown_rank_name_becomes_unnamed() {
        use super::Lower;
        use crate::{
            ast::Vars,
            common::{
                index_vec::{FundefId, Idx},
                ty::{AxisPattern, BaseType, Rank, Type},
            },
        };
        use indexmap::IndexMap;

        let mut errors = Vec::new();
        let lower = Lower {
            vars: Vars::new(FundefId::new(0)),
            env: Vec::new(),
            pattern_vars: IndexMap::new(),
            annotations: Vec::new(),
            debug_print: false,
            errors: &mut errors,
        };
        let k = ustr::Ustr::from("k");
        let ty = Type::new(
            BaseType::I32,
            vec![AxisPattern::Segment {
                rank: Rank::Var {
                    name: Some(k),
                    min: 2,
                },
                shp: Some(k),
            }],
        );
        let expected = Type::new(
            BaseType::I32,
            vec![AxisPattern::Segment {
                rank: Rank::Var { name: None, min: 2 },
                shp: None,
            }],
        );
        assert_eq!(lower.signature_type(&ty), expected);
    }

    #[test]
    fn families_group_by_name_and_base_types() {
        use crate::common::{index_vec::Idx, ty::BaseType};

        let src = "\
fn f(i32 x) -> i32 { x }
fn f(i32[5] x) -> i32[5] { x }
fn f(usize x) -> usize { x }";
        let mut d = Driver::new(Ctx::new("IMPtest"), None);
        let ast = crate::parse::scanparse(src, &d.ctx).unwrap();
        let p = d.run_into(Phase::LOWER, ast, super::lower).ok().unwrap();
        let families: Vec<_> = (p.families.iter())
            .map(|((name, sig), udfs)| {
                (
                    name.to_string(),
                    sig.clone(),
                    udfs.iter().map(|u| u.index()).collect(),
                )
            })
            .collect();
        let expected: Vec<(String, Vec<BaseType>, Vec<usize>)> = vec![
            ("f".to_owned(), vec![BaseType::I32], vec![0, 1]),
            ("f".to_owned(), vec![BaseType::Usize], vec![2]),
        ];
        assert_eq!(families, expected);
    }

    #[test]
    fn errors_are_collected_in_source_order() {
        use super::LowerError;
        use crate::common::span::Span;

        let src = "fn f(i32 _, i32 x, i32 x) -> i32 { let (a, a) = (x, x); y }";
        let ast = crate::parse::scanparse(src, &Ctx::new("IMPtest")).unwrap();
        let Err(errors) = super::lower_program(ast, &Ctx::new("IMPtest")) else {
            panic!("lowering succeeds");
        };
        let a = ustr::Ustr::from("a");
        let expected = vec![
            (LowerError::WildcardParam, Span::new(5, 10)),
            (LowerError::DuplicateParam("x".into()), Span::new(19, 24)),
            (LowerError::DuplicatePatternName(a), Span::new(43, 44)),
            (LowerError::Undefined("y".into()), Span::new(56, 57)),
        ];
        assert_eq!(errors, expected);
    }

    #[test]
    fn annotation_closure_and_wildcard_errors() {
        use super::LowerError;
        use crate::common::span::Span;

        let src = "fn f(i32[m] x) -> i32 { let k = 1; let i32[m] c = x; let i32[k] e = x; \
                   let s = fold(0i32, |a, a| a, [x]); _ }";
        let ast = crate::parse::scanparse(src, &Ctx::new("IMPtest")).unwrap();
        let Err(errors) = super::lower_program(ast, &Ctx::new("IMPtest")) else {
            panic!("lowering succeeds");
        };
        let what = "body annotation";
        let expected = vec![
            (
                LowerError::PatternVarInAnnotation {
                    name: "m".into(),
                    what,
                },
                Span::new(35, 52),
            ),
            (
                LowerError::LocalInAnnotation {
                    name: "k".into(),
                    what,
                },
                Span::new(53, 70),
            ),
            (LowerError::DuplicateParam("a".into()), Span::new(94, 95)),
            (LowerError::WildcardUse, Span::new(106, 107)),
        ];
        assert_eq!(errors, expected);
    }
}
