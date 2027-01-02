//! # Lowering (`lower`)
//!
//! Translates the parse form into the flat form: resolves names to `VarId`s, flattens nested
//! expressions so every operand is a variable, and gives every definition its own variable (SSA).
//! In IMP these are one walk, because there are no loops, only nested regions. Also builds the
//! overload families, resolves the export statement to the exported names, and records the body
//! annotations for `typecheck::type_infer` to prove.
//!
//! **Runs:** after `parse`, before `typepattern::validate`. **Input:** `ast::ParseProgram`.
//! **Output:** `ast::Program<Untyped>`, with every type `Unknown` and every call unresolved.
//! **Establishes:** the AST validator's rules; `pattern_vars` holds every pattern variable of
//! the signature, and every parameter that a signature type names, also through a copy; a
//! pattern variable that is not a parameter is a `PatternVar` without a definition, which
//! `typepattern::analyse` adds; types name only `pattern_vars`, and the return type also body
//! variables; no `DebugPrint` without `--debug-print`.
//!
//! ## Examples
//!
//! ```imp
//! let y = a + b * c;  // before
//! _3 = *(b, c);        // after: one Let per nested expression
//! y = +(a, _3);
//! let x = y;           // binds `x` to y's VarId: no statement
//! let (a, b) = f(v);   // t = f(v); a = Proj(t, 0); b = Proj(t, 1) (`bind_pattern`)
//! ```
//!
//! ## Edge cases
//!
//! - A parameter named in a signature type is a pattern variable bound to the parameter's own
//!   `VarId`: `iota(usize n) -> usize[n]` keeps `n`.
//! - Every other name in a parameter type gets a `VarKind::PatternVar`, in order of
//!   occurrence, with the span of the first parameter that names it. In `pattern_vars` these
//!   come first, then the named parameters, then the parameters reached only through a copy.
//! - The return type is resolved after the body, in its top-level scope. A name bound by a
//!   top-level `let` is a body variable: `ret` holds its `VarId`, and it is not in
//!   `pattern_vars`. A copy `let o = n;` makes `o` another name for `n`. A name bound only in a
//!   nested block is not defined. A name that is not defined is an error, reported once per name
//!   at the return type.
//! - A body annotation that names any variable is an error: pattern variables in annotations
//!   are not supported yet; locals are never allowed. A name counts as a pattern
//!   variable only while it still resolves to that pattern variable, so a shadowing local or
//!   a copy (`let m = n;`) gets the "local" message. An unbound name gets the usual
//!   "not defined" message.
//! - An export statement may come before the functions it names. An unknown or repeated name in
//!   it is an error, also after `except`, and so is an `export all except` of every function.
//! - A copy `let y = x` binds the name, so a variable may have several source names; it keeps the
//!   first.
//! - A name in a type pattern of the signature has one definition: a top-level `let` that binds
//!   it again, also an indexed one, is an error. A nested block may shadow it, and the body may
//!   rebind a parameter that no type pattern names.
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
//!   annotation, so `typecheck::type_infer` checks it, and `optimise::dead_code_removal` removes
//!   the `Proj`. `let _ = e;` still lowers `e`. `_` may repeat. A use of `_` as a value is an
//!   error. `_` as a fundef parameter is an error.
//!
//! ## Implementation
//!
//! Per fundef: parameters, then the `PatternVar`s of the parameter types (filling
//! `pattern_vars`), then the parameters named in signature types (also into `pattern_vars`),
//! then the parameter types, then the body, then the return type (`return_type`). A
//! stack of `Ustr → VarId` environments follows the nested blocks; the parameters, the
//! pattern variables and the body's top level share the outermost one. `lower_expr`
//! returns the `VarId` holding the expression's value, appending `Let`s. Errors are collected
//! as `LowerError`s with their spans, which `lower` turns into diagnostics; lowering continues
//! with a fresh variable. The errors of the return type are inserted before those of the body,
//! to keep source order.

use std::collections::HashSet;

use indexmap::{IndexMap, IndexSet};
use thiserror::Error;

use crate::prelude::*;
use crate::{ast, common::ty::Never};

#[derive(Clone, Debug, Error, PartialEq, Eq)]
enum LowerError {
    #[error("`_` is not allowed as a function parameter")]
    WildcardParam,
    /// Of a fundef or a closure.
    #[error("duplicate parameter `{0}`")]
    DuplicateParam(Ustr),
    #[error("duplicate name `{0}` in a tuple pattern")]
    DuplicatePatternName(Ustr),
    /// A second top-level definition of a name in a type pattern of the signature.
    #[error(
        "`{0}` has two definitions: a name in a type pattern of the signature can only be \
         redefined in a nested block"
    )]
    Redefined(Ustr),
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
    /// A name in the export statement that no function has.
    #[error("function `{0}` is not defined")]
    UndefinedExport(Ustr),
    #[error("duplicate name `{0}` in the `export` list")]
    DuplicateExport(Ustr),
    /// An `export all except` that lists every function.
    #[error("nothing is exported: `export all except` lists every function")]
    NothingExported,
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
            signature: HashSet::new(),
            annotations: Vec::new(),
            debug_print: ctx.debug_print,
            errors: &mut errors,
        };

        fundefs.push(lower.fundef(fundef));
    }

    let defined = families.keys().map(|(name, _)| *name).collect();
    let (exports, export_errors) = resolve_export(&program.export, defined);
    if let Some((_, first)) = export_errors.first() {
        // The statement is not inside a fundef, so this keeps the source order.
        let at = errors.partition_point(|(_, span)| span.lo < first.lo);
        errors.splice(at..at, export_errors);
    }

    if errors.is_empty() {
        Ok(Program {
            fundefs,
            families,
            exports,
        })
    } else {
        Err(errors)
    }
}

/// The names of `defined`, the functions of the module, that `export` exports, and the errors
/// in its list.
fn resolve_export(
    export: &ast::ParseExport,
    mut defined: IndexSet<Ustr>,
) -> (IndexSet<Ustr>, Vec<(LowerError, Span)>) {
    let (names, listed_are_exported) = match export {
        ast::ParseExport::All => return (defined, Vec::new()),
        ast::ParseExport::Only(names) => (names, true),
        ast::ParseExport::AllExcept(names) => (names, false),
    };
    let mut listed = HashSet::new();
    let mut errors = Vec::new();
    for &(name, span) in names {
        if !listed.insert(name) {
            errors.push((LowerError::DuplicateExport(name), span));
        } else if !defined.contains(&name) {
            errors.push((LowerError::UndefinedExport(name), span));
        }
    }
    defined.retain(|name| listed.contains(name) == listed_are_exported);
    if errors.is_empty() && defined.is_empty() {
        // The parser rejects an empty list.
        let span = names[0].1.to(names[names.len() - 1].1);
        errors.push((LowerError::NothingExported, span));
    }
    (defined, errors)
}

/// The state of lowering one fundef.
struct Lower<'a> {
    vars: Vars<Untyped>,
    /// The names in scope, innermost block last.
    env: Vec<IndexMap<Ustr, VarId>>,
    pattern_vars: IndexMap<Ustr, VarId>,
    /// The names written in the parameter types and the return type.
    signature: HashSet<Ustr>,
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
                }
                self.check_duplicate_param(p.name, p.span);
                let v = self.vars.fresh(var_name(p.name), VarKind::Param(i), p.span);
                self.bind(p.name, v);
                v
            })
            .collect();

        f.ret.map_vars(|name| self.signature.insert(*name));
        for p in &f.params {
            p.ty.map_vars(|name| self.signature.insert(*name));
        }

        // Every other name in a parameter type is a pattern variable without a definition yet.
        for p in &f.params {
            p.ty.map_vars(|&name| {
                if self.find(name).is_none() {
                    let v = self.vars.fresh(Some(name), VarKind::PatternVar, p.span);
                    self.bind(name, v);
                    self.pattern_vars.insert(name, v);
                }
            });
        }
        // A parameter named in a signature type is the pattern variable of that name.
        for (p, &var) in f.params.iter().zip(&param_vars) {
            if self.signature.contains(&p.name) {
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
        let mut stmts = Vec::new();
        let errors_before_body = self.errors.len();
        let ret_var = self.block_items(f.body, &mut stmts);
        let ret = self.return_type(&f.ret, f.ret_span, errors_before_body);
        Fundef {
            name: f.name,
            params,
            ret,
            ret_span: f.ret_span,
            vars: self.vars,
            pattern_vars: self.pattern_vars,
            annotations: self.annotations,
            ownership: (),
            body: Block {
                stmts,
                ret: ret_var,
            },
            span: f.span,
        }
    }

    /// Resolves a parameter type: every name in it becomes its `VarId`. Each is in
    /// `pattern_vars` by now, as a named parameter or as a `PatternVar`.
    fn signature_type(&self, ty: &ast::ParseType) -> Type<VarId> {
        ty.map_vars(|name| {
            *(self.pattern_vars.get(name))
                .expect("a name in a parameter type is a pattern variable")
        })
    }

    /// Resolves the return type, after the body, in its top-level scope: a name bound there
    /// becomes its `VarId`. Any other name is reported at `span`, once, as the error at index
    /// `at`, and erased so that lowering can continue. A parameter that the return type reaches
    /// only through a copy becomes a pattern variable.
    fn return_type(&mut self, ret: &ValueType<Ustr>, span: Span, at: usize) -> ValueType {
        let mut undefined = Vec::new();
        let ret = ret.map(|ty| {
            ty.filter_map_vars(|name| {
                let var = self.env[0].get(name).copied();
                if var.is_none() && !undefined.contains(name) {
                    undefined.push(*name);
                }
                var
            })
        });
        let errors = (undefined.into_iter()).map(|name| (LowerError::Undefined(name), span));
        self.errors.splice(at..at, errors);
        ret.map_vars(|&v| {
            if matches!(self.vars[v].kind, VarKind::Param(_))
                && !self.pattern_vars.values().any(|&p| p == v)
            {
                let name = self.vars[v].name.expect("a bound parameter has a name");
                self.pattern_vars.insert(name, v);
            }
        });
        ret
    }

    /// Lowers a nested block in its own scope.
    fn block(&mut self, b: ast::ParseBlock) -> Block<Untyped> {
        self.scope(b, |_, _| {})
    }

    /// Lowers `b` in a new scope, after `open` has bound names in it, which may emit the
    /// first statements.
    fn scope(
        &mut self,
        b: ast::ParseBlock,
        open: impl FnOnce(&mut Self, &mut Vec<Stmt<Untyped>>),
    ) -> Block<Untyped> {
        self.env.push(IndexMap::new());
        let mut stmts = Vec::new();
        open(self, &mut stmts);
        let ret = self.block_items(b, &mut stmts);
        self.env.pop();
        Block { stmts, ret }
    }

    /// Lowers `b`'s statements into `out` in the current scope, and returns its result.
    fn block_items(&mut self, b: ast::ParseBlock, out: &mut Vec<Stmt<Untyped>>) -> VarId {
        for stmt in b.stmts {
            match stmt {
                ast::ParseStmt::Let(l) => self.let_(l, out),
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

    /// Lowers the rhs, then binds the pattern to its variable (`bind_pattern`).
    fn let_(&mut self, a: ast::ParseLet, out: &mut Vec<Stmt<Untyped>>) {
        let (var, is_fresh) = match a.rhs.kind {
            ast::ParseExprKind::Var(name) => (self.lookup(name, a.rhs.span), false),
            _ => (self.lower_expr(a.rhs, out), true),
        };
        self.bind_pattern(a.pat, var, is_fresh, a.span, out);
    }

    /// Binds the names of `pat` to the value in `value`, which `span` (the whole `let`) defines.
    /// A binder `y` binds `y` to `value`: if `value` is a fresh temporary (`is_fresh`) it takes
    /// the name `y`, so no copy is made. A tuple pattern binds each name to a new `Let` of
    /// `Proj(value, i)`, with the span of the name. Annotations are recorded for
    /// `typecheck::type_infer`: a `TupleArity` on `value` for the pattern, and a type for each
    /// typed element. An element `_` emits nothing unless it has a type, which
    /// `typecheck::type_infer` then checks. Duplicate names in a tuple pattern are reported, and
    /// so is a second definition of a signature name (`check_redefinition`).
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
                self.check_redefinition(b.name, b.span);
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
                    } else {
                        self.check_redefinition(b.name, b.span);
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
    /// pattern variable; an unbound name is reported as undefined.
    fn annotate(&mut self, var: VarId, ty: &ast::ParseType, span: Span, what: &'static str) {
        match ty.try_map_vars(|name| Err::<Never, Ustr>(*name)) {
            Ok(ty) => self.annotations.push(Annotation {
                var,
                kind: AnnotationKind::Type(ty),
                span,
            }),
            Err(name) => {
                let error = match self.find(name) {
                    None => LowerError::Undefined(name),
                    Some(v) if self.pattern_vars.get(&name) == Some(&v) => {
                        LowerError::PatternVarInAnnotation { name, what }
                    }
                    Some(_) => LowerError::LocalInAnnotation { name, what },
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
            ast::ParseExprKind::Tensor(t) => Expr::Tensor(Tensor {
                parts: (t.parts.into_iter())
                    .map(|p| self.partition(p, e.span, out))
                    .collect(),
            }),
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
        let mut params = Vec::with_capacity(c.params.len());
        let body = self.scope(c.body, |this, stmts| {
            for p in c.params {
                let v = match p {
                    ast::ParsePattern::Binder(p) => {
                        this.check_duplicate_param(p.name, p.span);
                        let v = (this.vars).fresh(var_name(p.name), VarKind::ClosureParam, p.span);
                        this.bind(p.name, v);
                        if let Some(ty) = &p.ty {
                            this.annotate(v, ty, p.span, "closure parameter annotation");
                        }
                        v
                    }
                    pat @ ast::ParsePattern::Tuple { span, .. } => {
                        let v = this.vars.fresh(None, VarKind::ClosureParam, span);
                        this.bind_pattern(pat, v, false, span, stmts);
                        v
                    }
                };
                params.push(v);
            }
        });
        Closure { params, body }
    }

    fn lower_exprs(&mut self, es: Vec<ast::ParseExpr>, out: &mut Vec<Stmt<Untyped>>) -> Vec<VarId> {
        es.into_iter().map(|e| self.lower_expr(e, out)).collect()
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
        let iv = self.vars.fresh(var_name(p.iv), VarKind::IndexVar, span);
        let body = self.scope(p.body, |this, _| this.bind(p.iv, iv));
        Partition { iv, lb, ub, body }
    }

    /// Reports `name` at `span` if an earlier parameter of the same list has it. `_` binds
    /// nothing, so it is never a duplicate.
    fn check_duplicate_param(&mut self, name: Ustr, span: Span) {
        if self
            .env
            .last()
            .is_some_and(|scope| scope.contains_key(&name))
        {
            self.errors.push((LowerError::DuplicateParam(name), span));
        }
    }

    /// Reports `name` at `span` if it is a signature name that the outermost scope, which is the
    /// innermost one too, already binds.
    fn check_redefinition(&mut self, name: Ustr, span: Span) {
        if let [outermost] = self.env.as_slice()
            && outermost.contains_key(&name)
            && self.signature.contains(&name)
        {
            self.errors.push((LowerError::Redefined(name), span));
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
    use crate::driver::Driver;
    use crate::prelude::*;

    #[test]
    fn families_group_by_name_and_base_types() {
        let src = "\
fn f(i32 x) -> i32 { x }
fn f(i32[5] x) -> i32[5] { x }
fn f(usize x) -> usize { x }";
        let mut d = Driver::new(Ctx::new("IMPtest"), None);
        let ast = crate::parse::scanparse(src, &d.ctx).unwrap();
        let p = d.run_into(Pass::Lower, ast, super::lower).ok().unwrap();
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
