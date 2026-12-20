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
//!   `VarId` (Q21): `iota(usize n) -> usize[n]` keeps `n`. A return-only variable becomes `_`
//!   (or an unknown segment): a flat-form type may name only `pattern_vars` (Q28).
//! - A body annotation that names any variable is an error: pattern variables in annotations
//!   are not supported yet (Q43); locals are never allowed (Q35). A name counts as a pattern
//!   variable only while it still resolves to that pattern variable, so a shadowing local or
//!   a copy (`let m = n;`) gets the "local" message.
//! - A copy `let y = x` binds the name, so a variable may have several source names; it keeps the
//!   first.
//! - A `debug_print` of an unbound name is reported even when the print is dropped.
//! - A closure is its own scope: each parameter is a fresh `ClosureParam` variable, which may
//!   shadow an outer name and be shadowed by a `let` in the body (Q7). Its annotation is
//!   recorded like a body annotation (Q9). A use of an outer variable is a plain use: there is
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
//! as diagnostics; lowering continues with a fresh variable.

use std::collections::HashSet;

use indexmap::IndexMap;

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
        symbol::Symbol,
        ty::{AxisPattern, Extent, Never, Rank, Type, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
    phase::phase_log,
};

/// Lowers every fundef, in source order, and groups them into families by name and base
/// signature.
pub fn lower(program: ast::ParseProgram, ctx: &Ctx) -> Result<Program<Untyped>, Vec<Diagnostic>> {
    let mut fundefs = IndexVec::new();
    let mut families: IndexMap<(Symbol, BaseSignature), Vec<FundefId>> = IndexMap::new();
    let mut diags = Vec::new();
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
            diags: &mut diags,
        };
        fundefs.push(lower.fundef(fundef));
    }
    if diags.is_empty() {
        Ok(Program { fundefs, families })
    } else {
        Err(diags)
    }
}

/// The state of lowering one fundef.
struct Lower<'a> {
    vars: Vars<Untyped>,
    /// The names in scope, innermost block last.
    env: Vec<IndexMap<Symbol, VarId>>,
    pattern_vars: IndexMap<Symbol, VarId>,
    annotations: Vec<Annotation>,
    debug_print: bool,
    diags: &'a mut Vec<Diagnostic>,
}

impl Lower<'_> {
    fn fundef(mut self, f: ast::ParseFundef) -> Fundef<Untyped> {
        phase_log!("lowering {}", f.name);
        self.env.push(IndexMap::new());
        let param_vars: Vec<VarId> = (f.params.iter().enumerate())
            .map(|(i, p)| {
                if p.name.is_wildcard() {
                    self.diags.push(Diagnostic::error(
                        p.span,
                        "`_` is not allowed as a function parameter",
                    ));
                } else if self.find(p.name).is_some() {
                    self.diags.push(Diagnostic::error(
                        p.span,
                        format!("duplicate parameter `{}`", p.name),
                    ));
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
        // D7: a parameter named in a signature type is the pattern variable of that name.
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
    /// becomes `_`, an unknown rank, or an unknown shape (Q28).
    fn signature_type(&self, ty: &ast::ParseType) -> Type<VarId> {
        let pattern_var = |name: &Symbol| self.pattern_vars.get(name).copied();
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
    /// `Proj(value, i)`, with the span of the name. Annotations are recorded for `TI` (Q32): a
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
                    if b.name.is_wildcard() && b.ty.is_none() {
                        continue;
                    }
                    if !b.name.is_wildcard() && !seen.insert(b.name) {
                        self.diags.push(Diagnostic::error(
                            b.span,
                            format!("duplicate name `{}` in a tuple pattern", b.name),
                        ));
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

    /// Records the annotation `ty` on `var`, or reports the first name in it (Q35, Q43), as
    /// part of a `what`. A name counts as a local when it resolves to a variable other than its
    /// pattern variable.
    fn annotate(&mut self, var: VarId, ty: &ast::ParseType, span: Span, what: &str) {
        match ty.try_map_vars(|name| Err::<Never, Symbol>(*name)) {
            Ok(ty) => self.annotations.push(Annotation {
                var,
                kind: AnnotationKind::Type(ty),
                span,
            }),
            Err(name) => {
                let is_local = self
                    .find(name)
                    .is_some_and(|v| self.pattern_vars.get(&name) != Some(&v));
                let msg = if is_local {
                    format!("`{name}` in a {what}: extents must be constants or wildcards")
                } else {
                    format!("pattern variable `{name}` in a {what}: not supported yet")
                };
                self.diags.push(Diagnostic::error(span, msg));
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
                        self.diags.push(Diagnostic::error(
                            p.span,
                            format!("duplicate parameter `{}`", p.name),
                        ));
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

    /// Binds `name` to `v` in the innermost scope. `_` binds nothing (D3).
    fn bind(&mut self, name: Symbol, v: VarId) {
        if name.is_wildcard() {
            return;
        }
        self.env
            .last_mut()
            .expect("a scope is open")
            .insert(name, v);
    }

    fn find(&self, name: Symbol) -> Option<VarId> {
        self.env
            .iter()
            .rev()
            .find_map(|scope| scope.get(&name).copied())
    }

    /// The variable bound to `name`. An unbound name, and `_`, is reported and gets a fresh
    /// variable, so lowering can continue.
    fn lookup(&mut self, name: Symbol, span: Span) -> VarId {
        if name.is_wildcard() {
            self.diags.push(Diagnostic::error(
                span,
                "`_` binds nothing and cannot be used",
            ));
            return self.vars.fresh(None, VarKind::Local, span);
        }
        self.find(name).unwrap_or_else(|| {
            self.diags
                .push(Diagnostic::error(span, format!("`{name}` is not defined")));
            self.vars.fresh(Some(name), VarKind::Local, span)
        })
    }
}

/// The name a variable keeps: `_` binds nothing, so it has none (D3).
fn var_name(name: Symbol) -> Option<Symbol> {
    (!name.is_wildcard()).then_some(name)
}

fn unresolved(name: Symbol) -> CallTarget {
    CallTarget {
        name,
        resolved: None,
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Phase, compile,
        driver::{Ctx, Driver, Stop},
        test_util::{errors, run_to},
    };

    fn lowered(src: &str) -> String {
        run_to(src, Phase::LOWER).unwrap_or_else(|diags| panic!("{diags:?}"))
    }

    /// An intrinsic body lowers to one `Let` of the flat-form `Intrinsic` (S4).
    #[test]
    fn intrinsics_lower_to_a_single_let() {
        let decl = r#"intrinsic fn add(i32[], i32[]) -> i32[] = "add";"#;
        let text = lowered(decl);
        assert!(
            text.contains("intrinsic \"add\"(arg0, arg1) -> i32;"),
            "{text}"
        );
    }

    #[test]
    fn flattens_and_names_nested_expressions() {
        let src = "fn f(i32 a, i32 b, i32 c) -> i32 { let y = a + b * c; y }";
        let expected = "\
fn f@0(i32 a, i32 b, i32 c) -> i32 {
    _3 = mul?(b, c);
    y = add?(a, _3);
    y
}
";
        assert_eq!(lowered(src), expected);
    }

    #[test]
    fn copies_bind_without_a_statement() {
        let src = "fn f(i32 a) -> i32 { let x = a; let y = x; y }";
        let expected = "\
fn f@0(i32 a) -> i32 {
    a
}
";
        assert_eq!(lowered(src), expected);
    }

    /// Each block is its own scope: the inner `x`s are new variables, and after the block `x`
    /// is the parameter again. The fold's bound argument and bounds are in the outer scope, and
    /// its comprehension is lowered like any operand: its own `Let`, before the fold.
    #[test]
    fn nested_blocks_and_comprehensions_are_scopes() {
        let src = "\
fn f(i32[n] v, i32 x, bool c) -> i32 {
    let y = if c { let x = 1i32; x } else { x };
    let w = [let x = sel(iv, v); x : iv < [n]];
    let s = fold(0i32, |a, b| add(x, b), [sel(iv, w) : [0] <= iv < [n]]);
    add(y, x)
}";
        let expected = "\
fn f@0(i32[n] v, i32 x, bool c) -> i32 {  // pattern vars: n=n
    _3 = 0;
    _4 = [_3];
    _5 = @shapeA(v);
    n = @selVxA(_4, _5);
    y = if c {
        x#2 = 1i32;
        x#2
    } else { x };
    _9 = [n];
    w = [
        x#3 = sel?(iv, v);
        x#3 : iv < _9
    ];
    _13 = 0i32;
    _17 = 0;
    _18 = [_17];
    _19 = [n];
    _22 = [
        _21 = sel?(iv#2, w);
        _21 : _18 <= iv#2 < _19
    ];
    s = fold(_13, |a, b| {
        _16 = add?(x, b);
        _16
    }, _22);
    _24 = add?(y, x);
    _24
}
";
        assert_eq!(lowered(src), expected);
    }

    /// A closure is its own scope: the parameter `x` shadows the argument `x`, `let x` shadows
    /// the parameter, and `s + x` uses the argument again after the closure.
    #[test]
    fn a_closure_is_a_scope() {
        let src = "\
fn f(i32 x, i32[n] a) -> i32 {
    let s = fold(0i32, |x, y| { let x = add(x, y); x }, a);
    add(s, x)
}";
        let text = lowered(src);
        assert!(
            text.contains(
                "fold(_6, |x#2, y| {\n        x#3 = add?(x#2, y);\n        x#3\n    }, a);"
            ),
            "{text}"
        );
        assert!(text.contains("add?(s, x)"), "{text}");
    }

    /// A bound outer variable is a plain use inside the closure body.
    #[test]
    fn a_closure_uses_outer_variables() {
        let src = "fn f(i32 x, i32[n] a) -> i32 { fold(0i32, |u, v| g(x, u, v), a) }";
        let text = lowered(src);
        assert!(
            text.contains("fold(_6, |u, v| {\n        _9 = g?(x, u, v);\n        _9\n    }, a);"),
            "{text}"
        );
    }

    /// Two closure parameters with the same name are reported at the second one.
    #[test]
    fn duplicate_closure_parameters_are_reported() {
        let src = "fn f(i32[n] a) -> i32 { fold(0i32, |x, x| x, a) }";
        let diags = run_to(src, Phase::LOWER).expect_err("expected a duplicate parameter");
        let messages: Vec<_> = diags.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["duplicate parameter `x`"]);
        let lo = src.rfind("x, x").unwrap() as u32 + 3;
        assert_eq!((diags[0].span.lo, diags[0].span.hi), (lo, lo + 1));
    }

    /// A closure parameter that shadows a pattern variable binds the closure's own variable.
    #[test]
    fn a_closure_parameter_shadows_a_pattern_variable() {
        let text = lowered("fn g(i32[n] a) -> i32 { fold(0i32, |n, b| add(n, b), a) }");
        assert!(text.contains("|n#2, b|"), "{text}");
        assert!(text.contains("add?(n#2, b)"), "{text}");
    }

    /// A closure parameter annotation follows the body annotation rules: wildcards and
    /// constants only, and a name is reported as a local or a pattern variable.
    #[test]
    fn closure_parameter_annotations() {
        let ok = lowered("fn f(i32[n] a) -> i32 { fold(0i32, |i32[_] x, i32 y| add(x, y), a) }");
        assert!(ok.contains("|x, y|"), "{ok}");
        let src = |ann: &str, params: &str| {
            format!("fn g(i32[n] a) -> i32 {{ fold(0i32, |{params}| 1i32, a) }}{ann}")
        };
        assert_eq!(
            errors(&src("", "i32[n] x, y"), Phase::LOWER),
            ["pattern variable `n` in a closure parameter annotation: not supported yet"]
        );
        assert_eq!(
            errors(&src("", "n, i32[n] y"), Phase::LOWER),
            ["`n` in a closure parameter annotation: extents must be constants or wildcards"]
        );
    }

    /// Each partition's bounds are lowered into the enclosing block, in source order, and each
    /// body is its own scope: the second `i` is a new variable.
    #[test]
    fn partitions_are_separate_scopes() {
        let src = "fn f(usize n) -> usize[_] { [0 : [1] <= i < [n]; i[0] : i < [n]] }";
        let expected = "\
fn f@0(usize n) -> usize[_] {
    _1 = 1;
    _2 = [_1];
    _3 = [n];
    _6 = [n];
    _10 = [
        _5 = 0;
        _5 : _2 <= i < _3;
        _8 = 0;
        _9 = sel?(_8, i#2);
        _9 : i#2 < _6
    ];
    _10
}
";
        assert_eq!(lowered(src), expected);
    }

    /// A later partition's bounds are outside every earlier partition's body.
    #[test]
    fn earlier_index_variable_is_not_in_a_later_bound() {
        let src = "fn f(usize n) -> usize[_] { [0 : i < [n]; 1 : i <= j < [n]] }";
        assert_eq!(errors(src, Phase::LOWER), ["`i` is not defined"]);
    }

    /// The prelude defines `pattern_vars`, and the signature types name them. A parameter name
    /// in the return type (`usize[n]`) is the parameter's `VarId` (D7), and an unknown name
    /// (`m`, `q`) becomes `_` (Q28).
    #[test]
    fn signature_types_name_only_pattern_variables() {
        let src = "fn g(i32[d:shp] a, usize n) -> (usize[n], i32[d:shp], usize[m], i32[d:q]) { (n, a, n, a) }";
        let expected = "\
fn g@0(i32[d:shp] a, usize n) -> (usize[n], i32[d:shp], usize[_], i32[d:_]) {  // pattern vars: d=d, shp=shp, n=n
    d = @dimA(a);
    shp = @shapeA(a);
    _4 = (n, a, n, a);
    _4
}
";
        assert_eq!(lowered(src), expected);
    }

    /// D7: `n` in the return type is the parameter, also when no parameter type names it.
    #[test]
    fn parameter_in_return_type_is_a_pattern_variable() {
        let out = lowered("fn iota(usize n) -> usize[n] { [0 : i < [n]] }");
        assert!(
            out.starts_with("fn iota@0(usize n) -> usize[n] {  // pattern vars: n=n\n"),
            "{out}"
        );
    }

    /// An unknown rank name becomes an unnamed rank with the same minimum. `CTP` rejects it in
    /// source, so the type is built by hand.
    #[test]
    fn unknown_rank_name_becomes_unnamed() {
        use super::Lower;
        use crate::{
            ast::Vars,
            common::{
                index_vec::{FundefId, Idx},
                symbol::Symbol,
                ty::{AxisPattern, BaseType, Rank, Type},
            },
        };
        use indexmap::IndexMap;

        let mut diags = Vec::new();
        let lower = Lower {
            vars: Vars::new(FundefId::new(0)),
            env: Vec::new(),
            pattern_vars: IndexMap::new(),
            annotations: Vec::new(),
            debug_print: false,
            diags: &mut diags,
        };
        let k = Symbol::intern("k");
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

    /// `_` binds nothing: no name, no `Proj` for a `_` element, and `let _ = e;` still lowers `e`.
    #[test]
    fn wildcards_bind_nothing() {
        let src = "\
fn f(i32 x) -> (i32, i32) { (x, x) }
fn g(i32 x, i32 y) -> i32 {
    let _ = add(y, y);
    let (a, _) = f(y);
    let fold_ = fold(0i32, |_, b| b, [y : _ < [3]]);
    a
}";
        let text = lowered(src);
        assert!(text.contains("a = "), "{text}");
        assert_eq!(text.matches(".0;").count(), 1, "{text}");
        assert_eq!(text.matches(".1;").count(), 0, "{text}");
        assert!(text.contains("add?(y, y)"), "{text}");
    }

    /// A tuple pattern closure parameter is a fresh unnamed parameter `p`, and the `Proj`s start
    /// the body (D3). The `TupleArity` annotation is on `p`.
    #[test]
    fn closure_tuple_pattern_expands_to_projections() {
        let src = "\
fn p(i32 x) -> (usize, i32) { (0, x) }
fn g(usize n, i32 x) -> (usize, i32) {
    while(p(x), |(t, v)| t < n, |(t, v)| (t + 1, v))
}";
        let text = lowered(src);
        assert_eq!(text.matches(".0;").count(), 2, "{text}");
        assert_eq!(text.matches(".1;").count(), 2, "{text}");
        assert_eq!(text.matches("tuple of 2").count(), 2, "{text}");
    }

    /// A `while` reaches `TI`, which types it.
    #[test]
    fn while_reaches_type_inference() {
        let src = "\
fn lt(usize a, usize b) -> bool { @ltSxS(a, b) }
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn g(usize n) -> usize { while(0, |i| lt(i, n), |i| add(i, 1)) }";
        run_to(src, Phase::TI).unwrap_or_else(|diags| panic!("{diags:?}"));
    }

    #[test]
    fn wildcard_may_repeat_but_names_may_not() {
        let src = "\
fn f(i32 x) -> i32 { let (_, _) = (1i32, 2i32); x }";
        lowered(src);
        let src = "\
fn f(i32 x) -> (i32, i32) { (x, x) }
fn g(i32 x) -> i32 { let (a, a) = f(x); a }";
        assert_eq!(
            errors(src, Phase::LOWER),
            ["duplicate name `a` in a tuple pattern"]
        );
    }

    /// Q22: `_` is not a fundef parameter, and is reported at the parameter.
    #[test]
    fn wildcard_fundef_parameter_is_an_error() {
        let src = "fn f(i32 x, i32 _) -> i32 { x }";
        assert_eq!(
            errors(src, Phase::LOWER),
            ["`_` is not allowed as a function parameter"]
        );
    }

    /// Q22: a typed `_` element keeps its `Proj` and annotation, so `TI` checks it. The
    /// annotation `u32` contradicts the element's `i32`.
    #[test]
    fn typed_wildcard_element_is_checked() {
        let src = "\
fn p(i32 x) -> (i32, i32) { (x, x) }
fn f(i32 x) -> i32 { let (u32 _, b) = p(x); b }";
        let text = lowered(src);
        assert!(text.contains(".0;"), "{text}");
        assert!(text.contains("// annotation:"), "{text}");
        let msgs = errors(src, Phase::TI);
        assert_eq!(msgs.len(), 1, "{msgs:?}");
    }

    /// Past `LOWER`: a fold closure with a `_` parameter and a `_` comprehension index.
    #[test]
    fn wildcards_pass_type_inference() {
        let src = "\
fn f(usize n) -> (i32, i32[_]) {
    (fold(0i32, |_, b| b, [1i32 : _ < [3]]), [0i32 : _ < [n]])
}";
        run_to(src, Phase::TI).unwrap_or_else(|diags| panic!("{diags:?}"));
    }

    #[test]
    fn wildcard_as_a_value_is_an_error() {
        for body in ["_ + 1i32", "debug_print(_); x"] {
            let src = format!("fn f(i32 x) -> i32 {{ {body} }}");
            let msgs = errors(&src, Phase::LOWER);
            assert_eq!(msgs, ["`_` binds nothing and cannot be used"], "{body}");
        }
    }

    #[test]
    fn tuples_and_projections_lower_one_to_one() {
        let src = "\
fn f(i32 x) -> (i32, i32) { (x, x) }
fn h(i32 y) -> i32 { let (a, b) = f(1i32); let t = (a, b); t.0 }";
        let expected = "\
fn f@0(i32 x) -> (i32, i32) {
    _1 = (x, x);
    _1
}

fn h@1(i32 y) -> i32 {
    _1 = 1i32;
    _2 = f?(_1);
    a = _2.0;
    b = _2.1;
    t = (a, b);
    _6 = t.0;
    _6
}
// annotation: _2: tuple of 2
";
        assert_eq!(lowered(src), expected);
    }

    /// The annotation rows of the test plan: wildcards are recorded on the annotated variable
    /// (for a copy, the copied one), and any name is reported.
    #[test]
    fn wildcard_annotations_are_recorded() {
        let src = "fn f(i32[_] x) -> i32[_] { let i32[_] y = x; let i32[_:_] z = add(x, x); y }";
        let expected = "\
fn f@0(i32[_] x) -> i32[_] {
    z = add?(x, x);
    x
}
// annotation: x: i32[_]
// annotation: z: i32[_:_]
";
        assert_eq!(lowered(src), expected);
    }

    #[test]
    fn named_annotations_are_reported() {
        let src = "\
fn f(i32[m] x) -> i32[m] {
    let k = 1;
    let i32[m] c = x;
    let i32[k] e = x;
    let i32[nope] g = x;
    x
}";
        assert_eq!(
            errors(src, Phase::LOWER),
            [
                "pattern variable `m` in a body annotation: not supported yet",
                "`k` in a body annotation: extents must be constants or wildcards",
                "pattern variable `nope` in a body annotation: not supported yet",
            ]
        );
    }

    /// `m` is a local copy of the pattern variable `n`, so it is reported as a local.
    #[test]
    fn copy_of_a_pattern_variable_is_a_local_in_annotations() {
        let src = "fn f(i32[n] a) -> i32[n] { let m = n; let i32[m] z = a; a }";
        assert_eq!(
            errors(src, Phase::LOWER),
            ["`m` in a body annotation: extents must be constants or wildcards"]
        );
    }

    /// Reported at the second parameter (`i32 x`), not the first or the fundef.
    #[test]
    fn duplicate_parameters_are_reported() {
        let src = "fn f(i32 x, i32 x) -> i32 { x }";
        let diags = run_to(src, Phase::LOWER).expect_err("expected a duplicate parameter");
        let messages: Vec<_> = diags.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, ["duplicate parameter `x`"]);
        let lo = src.rfind("i32 x").unwrap() as u32;
        assert_eq!((diags[0].span.lo, diags[0].span.hi), (lo, lo + 5));
    }

    /// Lowers `src` with or without `--debug-print`.
    fn lowered_with_debug_print(src: &str, debug_print: bool) -> String {
        let mut ctx = Ctx::new("IMPtest");
        ctx.validate = true;
        ctx.debug_print = debug_print;
        match compile(&mut Driver::new(ctx, Some(Phase::LOWER)), src) {
            Err(Stop::Breakpoint {
                text,
                validator_failed: None,
            }) => text,
            other => panic!("expected a clean breakpoint, got {other:?}"),
        }
    }

    #[test]
    fn debug_print_kept_or_dropped_by_the_flag() {
        let src = "fn f(i32 x) -> i32 { debug_print(x); x }";
        let with = "\
fn f@0(i32 x) -> i32 {
    debug_print(x);
    x
}
";
        let without = "\
fn f@0(i32 x) -> i32 {
    x
}
";
        assert_eq!(lowered_with_debug_print(src, true), with);
        assert_eq!(lowered_with_debug_print(src, false), without);
    }

    /// Also in a dropped `debug_print`, and an inner block's names are gone after it.
    #[test]
    fn unbound_names_are_reported() {
        let src = "fn f(bool c) -> i32 { debug_print(p); let y = if c { let z = 1i32; z } else { 2i32 }; add(y, z) }";
        assert_eq!(
            errors(src, Phase::LOWER),
            ["`p` is not defined", "`z` is not defined"]
        );
    }

    #[test]
    fn families_group_by_name_and_base_types() {
        use crate::common::{index_vec::Idx, ty::BaseType};

        let src = "\
fn f(i32 x) -> i32 { x }
fn f(i32[5] x) -> i32[5] { x }
fn f(usize x) -> usize { x }";
        let mut d = Driver::new(Ctx::new("IMPtest"), None);
        let ast = crate::scp::scanparse(src, &d.ctx).unwrap();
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
}
