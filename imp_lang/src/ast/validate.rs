//! The AST validator: checks the rules the flat form's types cannot express, and `impl Repr` for
//! both invariants, so the driver validates and shows the flat form like any other
//! representation.
//!
//! A broken rule is a compiler bug, never a user error: `validate` panics with a message that
//! names the rule (`AST validator: rule `use in scope` broken in fn f@0: ...`). The rules, per
//! fundef:
//!
//! - **VarId in range**: every `VarId` (defs, uses, parameters, `pattern_vars`, annotations,
//!   `VarId`s inside types) indexes the fundef's `Vars`.
//! - **VarId owned by its fundef**: `Vars::owner` is the fundef's id, and in debug builds every
//!   `VarId`'s owner is too.
//! - **defined at most once**: by a parameter, a `Let`, a comprehension's `iv`, a closure
//!   parameter, or by being a `VarKind::PatternVar`, which a `Let` thus may not define. A variable
//!   without a definition is fine (`optimise::dead_code_removal` deletes `Let`s but keeps their
//!   `VarInfo`), unless it is used.
//! - **use in scope**: a use is defined earlier in the same block or an enclosing one; an `iv`
//!   only inside its comprehension and a closure parameter only inside its closure; a
//!   parameter and a `PatternVar` everywhere. So every used variable is defined.
//! - **pattern variable defined**: every `pattern_vars` entry keeps its definition, as a
//!   parameter, a `PatternVar` or a `Let` at the body's top level: it is in scope at the end of
//!   the body. Every `PatternVar` is a `pattern_vars` entry.
//! - **types name only pattern variables**: every `VarId` in a parameter type or a
//!   `VarInfo::ty` is a `pattern_vars` entry. One in the return type is a `pattern_vars` entry or
//!   a body variable: a local in scope at the end of the body's top level. A `VarId` in a type is
//!   not a use.
//! - **annotation variable defined** (`Untyped`): every `Annotation::var` is defined.
//! - **callee exists**: a callee's family exists, and a `Udf` is a UDF of it. In `Program<Untyped>`
//!   only for a `CallTarget` that `typecheck::type_infer` has resolved.
//! - **exported function exists**: every name in `Program::exports` is the name of a fundef.
//! - **ownership** (`Counted`): a fundef has one `Ownership` per parameter, and a surely-scalar
//!   parameter is borrowed.
//! - **counted place** (`Counted`): the place of a `retain` or `release` is an array variable or
//!   an existing component of a tuple variable, and is not surely a scalar (in `RefCount`).
//! - **balanced references** (`Counted`): every reference to an array is given up exactly once
//!   on every path (`balance.rs`, after the other rules).
//! - **argument count** (`Typed`, `Counted`): a `Call` has as many arguments as the UDF has
//!   parameters, or as the family's base signature has types for a `Wrapper`. In `Program<Untyped>`
//!   a wrong count is a user error, which `typecheck::type_infer` reports.
//! - **intrinsic is the body**: an `Intrinsic` is the whole body of its fundef
//!   (`Fundef::intrinsic`), its arguments are the parameters in order, and the parameters and
//!   the return type are the rank-0 scalars of its types. Limitation: a future IMP-level
//!   inliner must skip intrinsic fundefs or relax this rule, since inlining one into a caller breaks
//!   "the whole body".
//! - **fold closure arity**: a `Fold`'s closure has exactly two parameters.
//! - **while closure arity**: each of a `While`'s closures has exactly one parameter.
//!
//! "Every `Call`, `Fold` and `While` is the rhs of exactly one `Let`" needs no check: an `Expr`
//! occurs only as a `Let`'s rhs.
//!
//! The `Validator` is a `Visit`. Checks of one node alone live in the node's `Node::validate`
//! (the callee rules in `Call`), which `visit_block`, `visit_stmt` and `visit_expr`
//! call before walking the node, so each node is checked exactly once. The fundef rules, which
//! read the validator's scope state, stay here. The scope check uses a stack of variables in
//! scope: `visit_block`, `visit_partition` and `visit_closure` open a scope and close it after
//! the walk, so an `iv` is in scope only in its own partition's body, a closure parameter only
//! in its closure, and a block's `Let`s go out of scope at the end of their region. The walk
//! order (a `Let`'s rhs before its lhs) makes `x = f(x)` a use out of scope.
//!
//! The parse form has two checks, in its node files: a `ParseTuple` and a tuple return type
//! (`ParseFundef`) have at least two elements. Its `validate` recurses by itself, since
//! the parse form has no traversal; `impl Repr for ParseProgram` only calls into it. A broken
//! check panics with a plain message, not a named rule.

use super::balance::check_balance;
use super::show::{ShowInv, show, show_parse};
use crate::driver::Repr;
use crate::prelude::*;

// TODO: might be nicer to use the `thiserror` crate instead.
const RANGE: &str = "VarId in range";
const EXPORT: &str = "exported function exists";
const OWNER: &str = "VarId owned by its fundef";
const SINGLE: &str = "defined at most once";
const SCOPE: &str = "use in scope";
const PATTERN_DEFINED: &str = "pattern variable defined";
const TYPE_VARS: &str = "types name only pattern variables";
const ANNOTATION: &str = "annotation variable defined";
const CALLEE: &str = "callee exists";
const ARGS: &str = "argument count";
const OWNERSHIP: &str = "ownership";
const INTRINSIC: &str = "intrinsic is the body";

/// What the validator checks per invariant.
pub trait ValidateInv: ShowInv {
    /// Checks a `Call` callee given `nargs` arguments. `Err` holds the broken rule
    /// and the details.
    fn check_callee(
        callee: &Self::Callee,
        nargs: usize,
        p: &Program<Self>,
    ) -> Result<(), (&'static str, String)>;

    /// Checks `f`'s `ownership`. `Err` holds the details.
    fn check_ownership(_f: &Fundef<Self>) -> Result<(), String> {
        Ok(())
    }

    /// The checks of the whole program that run after every fundef has passed the other rules.
    fn check_program(_p: &Program<Self>) {}
}

/// A callee is resolved only once `typecheck::type_infer` writes `CallTarget::resolved`; then it
/// must exist, so a bad id written by `typecheck::type_infer` is reported right after
/// `typecheck::type_infer`. A wrong argument count is a user error for `typecheck::type_infer`.
impl ValidateInv for Untyped {
    fn check_callee(
        callee: &CallTarget,
        _: usize,
        p: &Program<Self>,
    ) -> Result<(), (&'static str, String)> {
        match &callee.resolved {
            Some(callee) => callee_exists(callee, p).map(|_| ()),
            None => Ok(()),
        }
    }
}

impl ValidateInv for Typed {
    fn check_callee(
        callee: &Callee,
        nargs: usize,
        p: &Program<Self>,
    ) -> Result<(), (&'static str, String)> {
        resolved_callee(callee, nargs, p)
    }
}

impl ValidateInv for Counted {
    fn check_callee(
        callee: &Callee,
        nargs: usize,
        p: &Program<Self>,
    ) -> Result<(), (&'static str, String)> {
        resolved_callee(callee, nargs, p)
    }

    fn check_ownership(f: &Fundef<Self>) -> Result<(), String> {
        let (owners, params) = (f.ownership.len(), f.params.len());
        if owners != params {
            return Err(format!("{owners} entries for {params} parameters"));
        }
        for (param, ownership) in f.params.iter().zip(&f.ownership) {
            if param.ty.is_definitely_scalar() && *ownership == Ownership::Owned {
                return Err(format!("the scalar v{} is owned", param.var.index()));
            }
        }
        Ok(())
    }

    fn check_program(p: &Program<Self>) {
        check_balance(p);
    }
}

/// The rules `callee exists` and `argument count`, for a resolved callee.
fn resolved_callee<I: Inv>(
    callee: &Callee,
    nargs: usize,
    p: &Program<I>,
) -> Result<(), (&'static str, String)> {
    let (name, expected) = callee_exists(callee, p)?;
    if nargs != expected {
        return Err((
            ARGS,
            format!("{nargs} arguments to `{name}`, which takes {expected}"),
        ));
    }
    Ok(())
}

/// The `callee exists` rule. Returns the family's name and the number of arguments the callee
/// takes.
fn callee_exists<I: Inv>(
    callee: &Callee,
    p: &Program<I>,
) -> Result<(Ustr, usize), (&'static str, String)> {
    let (Callee::Udf { family, .. } | Callee::Wrapper(family)) = callee;
    let Some(((name, sig), udfs)) = p.families.get_index(family.index()) else {
        return Err((CALLEE, format!("no family {}", family.index())));
    };
    let expected = match callee {
        Callee::Udf { udf, .. } => {
            if udf.index() >= p.fundefs.len() || !udfs.contains(udf) {
                return Err((
                    CALLEE,
                    format!("fundef {} is not a UDF of `{name}`", udf.index()),
                ));
            }
            p.fundefs[*udf].params.len()
        }
        Callee::Wrapper(_) => sig.len(),
    };
    Ok((*name, expected))
}

impl<I: ValidateInv> Repr for Program<I> {
    fn validate(&self) {
        validate(self)
    }

    fn show(&self) -> String {
        show(self)
    }
}

/// Panics, naming the broken rule, if `p` breaks one of the rules in the module header.
pub fn validate<I: ValidateInv>(p: &Program<I>) {
    for export in &p.exports {
        assert!(
            p.fundefs.iter().any(|f| f.name == *export),
            "{EXPORT}: no fundef is named `{export}`"
        );
    }
    for (id, f) in p.fundefs.iter_enumerated() {
        Validator {
            p,
            id,
            f,
            defined: VarMap::default(),
            in_scope: VarMap::default(),
            stack: Vec::new(),
            scopes: Vec::new(),
        }
        .fundef();
    }
    I::check_program(p);
}

/// Validates one fundef.
pub struct Validator<'a, I: ValidateInv> {
    p: &'a Program<I>,
    id: FundefId,
    f: &'a Fundef<I>,
    defined: VarMap<bool>,
    in_scope: VarMap<bool>,
    /// The variables in scope, in definition order.
    stack: Vec<VarId>,
    /// For each open scope, the length of `stack` when it opened.
    scopes: Vec<usize>,
}

impl<I: ValidateInv> Validator<'_, I> {
    /// Panics, naming the broken `rule` and this fundef.
    pub fn fail(&self, rule: &str, detail: String) -> ! {
        panic!(
            "AST validator: rule `{rule}` broken in fn {}@{}: {detail}",
            self.f.name,
            self.id.index()
        )
    }

    /// The type of `v`, after the range and owner rules.
    pub fn var_type(&self, v: VarId) -> &I::VarType {
        self.check_var(v);
        &self.f.vars[v].ty
    }

    /// The callee rules for a `Call` with `nargs` arguments
    /// (`ValidateInv::check_callee`).
    pub fn check_call(&self, callee: &I::Callee, nargs: usize) {
        if let Err((rule, detail)) = I::check_callee(callee, nargs, self.p) {
            self.fail(rule, detail);
        }
    }

    /// The rule `intrinsic is the body`, for an `Intrinsic` met while walking: it is the one
    /// `Fundef::intrinsic` finds, and its fundef has the signature this rule asks for.
    pub fn check_intrinsic(&self, n: &Intrinsic<VarId>) {
        if !self.f.intrinsic().is_some_and(|i| std::ptr::eq(i, n)) {
            self.fail(INTRINSIC, "an intrinsic is not the whole body".to_string());
        }
        let args_are_params = n.args.len() == self.f.params.len()
            && n.args.iter().zip(&self.f.params).all(|(a, p)| *a == p.var);
        if !args_are_params {
            self.fail(
                INTRINSIC,
                "its arguments are not the parameters in order".to_string(),
            );
        }
        if let Some(p) = self
            .f
            .params
            .iter()
            .find(|p| p.ty != Type::scalar(p.ty.base.clone()))
        {
            self.fail(
                INTRINSIC,
                format!("the parameter v{} is not a scalar", p.var.index()),
            );
        }
        if self.f.ret != ValueType::Array(Type::scalar(n.ret.clone())) {
            self.fail(INTRINSIC, "the result is not a scalar of `ret`".to_string());
        }
    }

    fn fundef(&mut self) {
        let Fundef {
            name: _,
            params,
            ret,
            ret_span: _,
            vars,
            pattern_vars,
            annotations,
            ownership: _,
            body,
            span: _,
        } = self.f;
        if let Err(detail) = I::check_ownership(self.f) {
            self.fail(OWNERSHIP, detail);
        }
        if vars.owner() != self.id {
            self.fail(
                OWNER,
                format!("its `Vars` belong to fundef {}", vars.owner().index()),
            );
        }
        for param in params {
            self.visit_def(param.var);
            param.ty.map_vars(|v| self.type_var(*v));
        }
        for (v, info) in vars.iter_enumerated() {
            if info.kind == VarKind::PatternVar {
                self.visit_def(v);
                if !pattern_vars.values().any(|&p| p == v) {
                    self.fail(
                        PATTERN_DEFINED,
                        format!("the `PatternVar` v{} is not in `pattern_vars`", v.index()),
                    );
                }
            }
            I::map_var_type(&info.ty, |v| {
                self.type_var(v);
                v
            });
        }
        // Not `visit_block`: the pattern variables are checked before the body's scope closes.
        self.open();
        body.validate(self);
        body.walk(self);
        ret.map_vars(|v| self.return_type_var(*v));
        for (name, &v) in pattern_vars {
            self.check_var(v);
            if !self.in_scope[v] {
                self.fail(
                    PATTERN_DEFINED,
                    format!(
                        "`{name}` is v{}, which is not in scope at the end of the body",
                        v.index()
                    ),
                );
            }
        }
        self.close();
        for a in I::annotations(annotations) {
            self.check_var(a.var);
            if !self.defined[a.var] {
                self.fail(ANNOTATION, format!("v{} has no definition", a.var.index()));
            }
        }
    }

    /// The range and owner rules, for every `VarId` the validator meets.
    fn check_var(&self, v: VarId) {
        if v.index() >= self.f.vars.len() {
            self.fail(RANGE, format!("v{} of {}", v.index(), self.f.vars.len()));
        }
        // `VarId::owner()` exists only in debug builds.
        #[cfg(debug_assertions)]
        if v.owner() != self.id {
            self.fail(
                OWNER,
                format!("v{} belongs to fundef {}", v.index(), v.owner().index()),
            );
        }
    }

    /// A `VarId` inside a type.
    fn type_var(&self, v: VarId) {
        self.check_var(v);
        if !self.f.pattern_vars.values().any(|&p| p == v) {
            self.fail(
                TYPE_VARS,
                format!("v{} is not in `pattern_vars`", v.index()),
            );
        }
    }

    /// A `VarId` inside the return type, checked while the body's top level is in scope.
    fn return_type_var(&self, v: VarId) {
        self.check_var(v);
        let is_body_var = matches!(self.f.vars[v].kind, VarKind::Local) && self.in_scope[v];
        if !is_body_var && !self.f.pattern_vars.values().any(|&p| p == v) {
            self.fail(
                TYPE_VARS,
                format!(
                    "v{} in the return type is neither in `pattern_vars` nor a body variable",
                    v.index()
                ),
            );
        }
    }

    fn open(&mut self) {
        self.scopes.push(self.stack.len());
    }

    fn close(&mut self) {
        let start = self.scopes.pop().expect("validator: close without open");
        for v in self.stack.drain(start..) {
            self.in_scope[v] = false;
        }
    }
}

impl<I: ValidateInv> Visit<I> for Validator<'_, I> {
    /// A block's `Let`s are in scope until its end. Checks the block, then walks it.
    fn visit_block(&mut self, b: &Block<I>) {
        self.open();
        b.validate(self);
        b.walk(self);
        self.close();
    }

    /// The `iv` is in scope only inside its partition. `lb` and `ub` are checked inside the
    /// new scope too, which is harmless: it holds nothing yet when they are visited. No
    /// `validate`: a `Partition` has no checks of its own.
    fn visit_partition(&mut self, p: &Partition<I>) {
        self.open();
        p.walk(self);
        self.close();
    }

    /// The parameters are in scope only inside their closure. No `validate`: a `Closure` has no
    /// checks of its own.
    fn visit_closure(&mut self, c: &Closure<I>) {
        self.open();
        c.walk(self);
        self.close();
    }

    /// Checks the statement, then walks it.
    fn visit_stmt(&mut self, s: &Stmt<I>) {
        s.validate(self);
        s.walk(self);
    }

    /// Checks the expression's node (`Expr::validate` dispatches to it), then walks it.
    fn visit_expr(&mut self, e: &Expr<I>) {
        e.validate(self);
        e.walk(self);
    }

    fn visit_use(&mut self, v: VarId) {
        self.check_var(v);
        if !self.in_scope[v] {
            self.fail(
                SCOPE,
                format!("v{} is used where it is not defined", v.index()),
            );
        }
    }

    /// Also used for parameters and `PatternVar`s, which `fundef` defines before the body's scope
    /// opens.
    fn visit_def(&mut self, v: VarId) {
        self.check_var(v);
        if self.defined[v] {
            self.fail(SINGLE, format!("v{} is defined again", v.index()));
        }
        self.defined[v] = true;
        self.in_scope[v] = true;
        self.stack.push(v);
    }
}

impl Repr for ParseProgram {
    fn validate(&self) {
        self.check()
    }

    fn show(&self) -> String {
        show_parse(self)
    }
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::*;
    use crate::{
        ast::show::tests::sample,
        common::llvm_op::LlvmOp,
        driver::{Driver, Stop},
        test_util::counted,
    };

    fn f0(p: &mut Program<Untyped>) -> &mut Fundef<Untyped> {
        &mut p.fundefs[FundefId::new(0)]
    }

    /// `f@0`'s variables: v=0, n=4, iv=6, x#2=8, w=9, a=12.
    fn var(idx: usize) -> VarId {
        VarId::new(idx, FundefId::new(0))
    }

    #[test]
    fn s9_fixture_and_typed_fixture_pass() {
        validate(&sample());
        validate(&typed(
            Callee::Udf {
                family: FamilyId::new(0),
                udf: FundefId::new(0),
            },
            1,
        ));
    }

    #[test]
    #[should_panic(expected = "exported function exists")]
    fn export_of_an_unknown_function() {
        let mut p = sample();
        p.exports.insert(Ustr::from("unknown"));
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `VarId in range` broken in fn f@0: v99")]
    fn out_of_range_var() {
        let mut p = sample();
        f0(&mut p).body.ret = var(99);
        validate(&p);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(
        expected = "rule `VarId owned by its fundef` broken in fn f@0: v0 belongs to fundef 1"
    )]
    fn var_of_another_fundef() {
        let mut p = sample();
        f0(&mut p).body.ret = VarId::new(0, FundefId::new(1));
        validate(&p);
    }

    #[test]
    #[should_panic(
        expected = "rule `VarId owned by its fundef` broken in fn f@0: its `Vars` belong to fundef 1"
    )]
    fn vars_of_another_fundef() {
        let mut p = sample();
        // As many variables as `f@0`'s own, so its `VarId`s stay in range.
        let mut other = Vars::<Untyped>::new(FundefId::new(1));
        for _ in 0..f0(&mut p).vars.len() {
            other.fresh(None, VarKind::Local, Span::default());
        }
        f0(&mut p).vars = other;
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `defined at most once` broken in fn f@0: v12")]
    fn defined_twice() {
        let mut p = sample();
        let f = f0(&mut p);
        let rhs = Expr::Tuple(Tuple {
            elems: vec![var(9), var(9)],
        });
        f.body.stmts.push(Stmt::Let(Let {
            lhs: var(12),
            rhs,
            span: Span::default(),
        }));
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `use in scope` broken in fn f@0")]
    fn use_without_definition() {
        let mut p = sample();
        let f = f0(&mut p);
        f.body.ret = f.vars.fresh(None, VarKind::Local, Span::default());
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `use in scope` broken in fn f@0: v6")]
    fn index_var_outside_its_comprehension() {
        let mut p = sample();
        f0(&mut p).body.ret = var(6);
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `use in scope` broken in fn f@0: v8")]
    fn let_outside_its_block() {
        let mut p = sample();
        f0(&mut p).body.ret = var(8);
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `use in scope` broken in fn f@0: v12")]
    fn use_before_definition() {
        let mut p = sample();
        // `a = t.0` becomes `a = a.0`.
        let Some(Stmt::Let(Let { rhs, .. })) = f0(&mut p).body.stmts.last_mut() else {
            panic!("f@0 ends with `a = t.0`");
        };
        *rhs = Expr::Proj(Proj {
            tuple: var(12),
            index: 0,
        });
        validate(&p);
    }

    /// `fn f(usize n) -> usize { n }` whose `pattern_vars` maps `n` to the parameter: a
    /// parameter is in scope at the end of the body.
    #[test]
    fn pattern_variable_is_a_parameter() {
        let usize_ = || Type::scalar(BaseType::Usize);
        let n_sym = Ustr::from("n");
        let mut vars = Vars::<Untyped>::new(FundefId::new(0));
        let n = vars.fresh(Some(n_sym), VarKind::Param(0), Span::default());
        let mut fundefs = IndexVec::new();
        let id = fundefs.push(Fundef {
            name: Ustr::from("f"),
            params: vec![Param {
                var: n,
                ty: usize_(),
                span: Span::default(),
            }],
            ret: ValueType::Array(usize_()),
            ret_span: Span::default(),
            vars,
            pattern_vars: IndexMap::from([(n_sym, n)]),
            annotations: vec![],
            ownership: (),
            body: Block {
                stmts: vec![],
                ret: n,
            },
            span: Span::default(),
        });
        let families = IndexMap::from([((Ustr::from("f"), vec![BaseType::Usize]), vec![id])]);
        validate(&Program {
            fundefs,
            families,
            exports: Default::default(),
        });
    }

    /// Adds a `PatternVar` `m` to `f@0` in `p`, as an entry of `pattern_vars`.
    fn pattern_var(p: &mut Program<Untyped>) -> VarId {
        let f = f0(p);
        let m_sym = Ustr::from("m");
        let m = (f.vars).fresh(Some(m_sym), VarKind::PatternVar, Span::default());
        f.pattern_vars.insert(m_sym, m);
        m
    }

    #[test]
    fn a_used_pattern_var_needs_no_let() {
        let mut p = sample();
        let m = pattern_var(&mut p);
        f0(&mut p).body.ret = m;
        validate(&p);
    }

    #[test]
    fn a_pattern_var_in_the_return_type_and_a_nested_block() {
        let mut p = sample();
        let m = pattern_var(&mut p);
        return_extent(&mut p, m);
        let stmts = &mut f0(&mut p).body.stmts;
        let tensor = stmts.iter_mut().find_map(|s| match s {
            Stmt::Let(Let {
                rhs: Expr::Tensor(t),
                ..
            }) => Some(t),
            _ => None,
        });
        tensor.expect("f@0 has a comprehension").parts[0].body.ret = m;
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "the `PatternVar` v13 is not in `pattern_vars`")]
    fn pattern_var_outside_pattern_vars() {
        let mut p = sample();
        let f = f0(&mut p);
        f.vars.fresh(None, VarKind::PatternVar, Span::default());
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `defined at most once` broken in fn f@0: v4")]
    fn a_let_defines_a_pattern_var() {
        let mut p = sample();
        f0(&mut p).vars[var(4)].kind = VarKind::PatternVar;
        validate(&p);
    }

    /// Sets the return type of `f@0` in `p` to `usize[v]`.
    fn return_extent(p: &mut Program<Untyped>, v: VarId) {
        let extent = AxisPattern::Extent(Extent::Var(v));
        f0(p).ret = ValueType::Array(Type::new(BaseType::Usize, vec![extent]));
    }

    #[test]
    #[should_panic(
        expected = "rule `types name only pattern variables` broken in fn f@0: v8 in the return type"
    )]
    fn return_type_names_a_variable_of_a_nested_block() {
        let mut p = sample();
        return_extent(&mut p, var(8));
        validate(&p);
    }

    #[test]
    #[should_panic(
        expected = "in the return type is neither in `pattern_vars` nor a body variable"
    )]
    fn return_type_names_an_undefined_variable() {
        let mut p = sample();
        let m = (f0(&mut p).vars).fresh(None, VarKind::Local, Span::default());
        return_extent(&mut p, m);
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `pattern variable defined` broken in fn f@0: `m`")]
    fn pattern_variable_without_definition() {
        let mut p = sample();
        let f = f0(&mut p);
        let m = f.vars.fresh(None, VarKind::Local, Span::default());
        f.pattern_vars.insert(Ustr::from("m"), m);
        validate(&p);
    }

    /// `n`'s `Let` moves into the comprehension body; `ub = [n]` becomes `ub = [0]`, so no use
    /// of `n` goes out of scope. `n` is still defined, but not at the body's top level.
    #[test]
    #[should_panic(expected = "rule `pattern variable defined` broken in fn f@0: `n` is v4")]
    fn pattern_variable_defined_in_a_comprehension() {
        let mut p = sample();
        let f = f0(&mut p);
        let lhs_is =
            |s: &Stmt<Untyped>, v: VarId| matches!(s, Stmt::Let(Let { lhs, .. }) if *lhs == v);
        let at = f
            .body
            .stmts
            .iter()
            .position(|s| lhs_is(s, var(4)))
            .expect("n = ..");
        let def_n = f.body.stmts.remove(at);
        for s in &mut f.body.stmts {
            match s {
                Stmt::Let(Let {
                    lhs,
                    rhs: Expr::Array(Array { elems }),
                    ..
                }) if *lhs == var(5) => *elems = vec![var(1)],
                Stmt::Let(Let {
                    rhs: Expr::Tensor(t),
                    ..
                }) => t.parts[0].body.stmts.insert(0, def_n.clone()),
                _ => {}
            }
        }
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `types name only pattern variables` broken in fn f@0: v0")]
    fn type_names_a_parameter() {
        let mut p = sample();
        let ty = Type::new(
            BaseType::I32,
            vec![AxisPattern::Extent(Extent::Var(var(0)))],
        );
        f0(&mut p).params[0].ty = ty;
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `types name only pattern variables` broken in fn f@0: v9")]
    fn var_type_names_a_local() {
        let mut p = sample();
        let ty = Type::new(
            BaseType::I32,
            vec![AxisPattern::Extent(Extent::Var(var(9)))],
        );
        f0(&mut p).vars[var(12)].ty = TypeState::Known(ValueType::Array(ty));
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `annotation variable defined` broken in fn f@0")]
    fn annotation_without_definition() {
        let mut p = sample();
        let f = f0(&mut p);
        f.annotations[0].var = f.vars.fresh(None, VarKind::Local, Span::default());
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `ownership` broken in fn f@0: 2 entries for 1 parameters")]
    fn too_many_ownerships() {
        let mut p = counted("fn f(i32 x) -> i32 { x }");
        let ownership = &mut p.fundefs[FundefId::new(0)].ownership;
        ownership.push(Ownership::Borrowed);
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `ownership` broken in fn f@0: the scalar v0 is owned")]
    fn an_owned_scalar() {
        let mut p = counted("fn f(i32 x) -> i32 { x }");
        p.fundefs[FundefId::new(0)].ownership[0] = Ownership::Owned;
        validate(&p);
    }

    /// `fn g@0(i32 x) -> i32 { r = <callee>(x, ..); r }` with `nargs` copies of `x`, in the
    /// family `g(i32)`.
    fn typed(callee: Callee, nargs: usize) -> Program<Typed> {
        let i32_ = || ValueType::Array(Type::scalar(BaseType::I32));
        let mut vars = Vars::<Typed>::new(FundefId::new(0));
        let x = vars.fresh_typed(None, VarKind::Param(0), Span::default(), i32_());
        let r = vars.fresh_typed(None, VarKind::Local, Span::default(), i32_());
        let body = Block {
            stmts: vec![Stmt::Let(Let {
                lhs: r,
                rhs: Expr::Call(Call {
                    callee,
                    args: vec![x; nargs],
                }),
                span: Span::default(),
            })],
            ret: r,
        };
        let mut fundefs = IndexVec::new();
        let id = fundefs.push(Fundef {
            name: Ustr::from("g"),
            params: vec![Param {
                var: x,
                ty: Type::scalar(BaseType::I32),
                span: Span::default(),
            }],
            ret: i32_(),
            ret_span: Span::default(),
            vars,
            pattern_vars: IndexMap::new(),
            annotations: (),
            ownership: (),
            body,
            span: Span::default(),
        });
        let families = IndexMap::from([((Ustr::from("g"), vec![BaseType::I32]), vec![id])]);
        Program {
            fundefs,
            families,
            exports: Default::default(),
        }
    }

    /// `g@0(i32 x) -> i32` whose body is `r = intrinsic "fneg"(x) -> i32`.
    fn intrinsic_program() -> Program<Typed> {
        let mut p = typed(Callee::Wrapper(FamilyId::new(0)), 1);
        let f = &mut p.fundefs[FundefId::new(0)];
        let x = f.params[0].var;
        let Stmt::Let(Let { rhs, .. }) = &mut f.body.stmts[0] else {
            panic!("g@0's statement is `r = ..`");
        };
        *rhs = Expr::Intrinsic(Intrinsic {
            op: LlvmOp::parse("fneg").unwrap(),
            args: vec![x],
            ret: BaseType::I32,
        });
        p
    }

    #[test]
    fn an_intrinsic_as_the_whole_body_passes() {
        let p = intrinsic_program();
        assert!(p.fundefs[FundefId::new(0)].intrinsic().is_some());
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `intrinsic is the body` broken in fn g@0: an intrinsic is not")]
    fn an_intrinsic_after_another_statement() {
        let mut p = intrinsic_program();
        let f = &mut p.fundefs[FundefId::new(0)];
        let extra = f.vars.fresh_typed(
            None,
            VarKind::Local,
            Span::default(),
            ValueType::Array(Type::scalar(BaseType::I32)),
        );
        let first = f.body.stmts[0].clone();
        let Stmt::Let(Let { lhs, .. }) = &first else {
            panic!("g@0's statement is `r = ..`");
        };
        f.body.stmts.push(Stmt::Let(Let {
            lhs: extra,
            rhs: Expr::Const(Const::U32(0)),
            span: Span::default(),
        }));
        f.body.ret = *lhs;
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `intrinsic is the body` broken in fn g@0: an intrinsic is not")]
    fn an_intrinsic_in_a_conditional_branch() {
        let mut p = intrinsic_program();
        let f = &mut p.fundefs[FundefId::new(0)];
        let x = f.params[0].var;
        let [Stmt::Let(Let { lhs: r, rhs, .. })] = f.body.stmts.as_mut_slice() else {
            panic!("g@0's statement is `r = intrinsic ..`");
        };
        let (r, intrinsic) = (*r, rhs.clone());
        let mut fresh = |ty| {
            f.vars
                .fresh_typed(None, VarKind::Local, Span::default(), ty)
        };
        let c = fresh(ValueType::Array(Type::scalar(BaseType::Bool)));
        let t = fresh(ValueType::Array(Type::scalar(BaseType::I32)));
        let let_ = |lhs, rhs| {
            Stmt::Let(Let {
                lhs,
                rhs,
                span: Span::default(),
            })
        };
        let then = Block {
            stmts: vec![let_(t, intrinsic)],
            ret: t,
        };
        let els = Block {
            stmts: vec![],
            ret: x,
        };
        f.body.stmts = vec![
            let_(c, Expr::Const(Const::Bool(true))),
            let_(r, Expr::Cond(Cond { cond: c, then, els })),
        ];
        validate(&p);
    }

    #[test]
    #[should_panic(
        expected = "rule `intrinsic is the body` broken in fn g@0: its arguments are not the parameters"
    )]
    fn an_intrinsic_with_other_arguments() {
        let mut p = intrinsic_program();
        let f = &mut p.fundefs[FundefId::new(0)];
        let Stmt::Let(Let {
            lhs,
            rhs: Expr::Intrinsic(i),
            ..
        }) = &mut f.body.stmts[0]
        else {
            panic!("g@0's statement is `r = intrinsic ..`");
        };
        i.args = vec![*lhs];
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `intrinsic is the body` broken in fn g@0: the result is not")]
    fn an_intrinsic_with_another_result_type() {
        let mut p = intrinsic_program();
        let f = &mut p.fundefs[FundefId::new(0)];
        f.ret = ValueType::Array(Type::scalar(BaseType::F64));
        validate(&p);
    }

    #[test]
    #[should_panic(expected = "rule `callee exists` broken in fn g@0: no family 3")]
    fn missing_family() {
        validate(&typed(Callee::Wrapper(FamilyId::new(3)), 1));
    }

    #[test]
    #[should_panic(
        expected = "rule `callee exists` broken in fn g@0: fundef 4 is not a UDF of `g`"
    )]
    fn udf_outside_its_family() {
        let callee = Callee::Udf {
            family: FamilyId::new(0),
            udf: FundefId::new(4),
        };
        validate(&typed(callee, 1));
    }

    #[test]
    #[should_panic(
        expected = "rule `argument count` broken in fn g@0: 2 arguments to `g`, which takes 1"
    )]
    fn wrong_argument_count() {
        validate(&typed(Callee::Wrapper(FamilyId::new(0)), 2));
    }

    /// A `Typed` fold whose closure calls `g` with the wrong number of arguments:
    /// `r = fold(x, |a, b| { z = g(a, b); z }, x)`, while `g` takes 1.
    #[test]
    #[should_panic(
        expected = "rule `argument count` broken in fn g@0: 2 arguments to `g`, which takes 1"
    )]
    fn typed_fold_wrong_argument_count() {
        let mut p = typed(Callee::Wrapper(FamilyId::new(0)), 1);
        let f = &mut p.fundefs[FundefId::new(0)];
        let x = f.params[0].var;
        let i32_ = || ValueType::Array(Type::scalar(BaseType::I32));
        let mut fresh = |kind| f.vars.fresh_typed(None, kind, Span::default(), i32_());
        let (a, b) = (fresh(VarKind::ClosureParam), fresh(VarKind::ClosureParam));
        let z = fresh(VarKind::Local);
        let Stmt::Let(Let { rhs, .. }) = &mut f.body.stmts[0] else {
            panic!("g@0's statement is `r = ..`");
        };
        *rhs = Expr::Fold(Fold {
            neutral: x,
            fun: Closure {
                params: vec![a, b],
                body: Block {
                    stmts: vec![Stmt::Let(Let {
                        lhs: z,
                        rhs: Expr::Call(Call {
                            callee: Callee::Wrapper(FamilyId::new(0)),
                            args: vec![a, b],
                        }),
                        span: Span::default(),
                    })],
                    ret: z,
                },
            },
            arr: x,
        });
        validate(&p);
    }

    /// The `Let` in `f@0` that calls `sum`, with its `CallTarget::resolved` set to `resolved`.
    fn resolve_sum_call(p: &mut Program<Untyped>, resolved: Callee) {
        for s in &mut f0(p).body.stmts {
            if let Stmt::Let(Let {
                rhs: Expr::Call(Call { callee, .. }),
                ..
            }) = s
            {
                callee.resolved = Some(resolved);
                return;
            }
        }
        panic!("f@0 calls `sum`");
    }

    #[test]
    #[should_panic(expected = "rule `callee exists` broken in fn f@0: no family 7")]
    fn untyped_resolved_to_a_missing_family() {
        let mut p = sample();
        resolve_sum_call(&mut p, Callee::Wrapper(FamilyId::new(7)));
        validate(&p);
    }

    #[test]
    #[should_panic(
        expected = "rule `callee exists` broken in fn f@0: fundef 2 is not a UDF of `sum`"
    )]
    fn untyped_resolved_to_a_udf_outside_its_family() {
        let mut p = sample();
        let callee = Callee::Udf {
            family: FamilyId::new(0),
            udf: FundefId::new(2),
        };
        resolve_sum_call(&mut p, callee);
        validate(&p);
    }

    /// The first fold at the top level of `sum@1`'s body.
    fn sum_fold(p: &mut Program<Untyped>) -> &mut Fold<Untyped> {
        let stmts = &mut p.fundefs[FundefId::new(1)].body.stmts;
        stmts
            .iter_mut()
            .find_map(|s| match s {
                Stmt::Let(Let {
                    rhs: Expr::Fold(fold),
                    ..
                }) => Some(fold),
                _ => None,
            })
            .expect("sum@1 has a fold")
    }

    /// The call in `sum_fold`'s closure body.
    fn closure_call(p: &mut Program<Untyped>) -> &mut Call<Untyped> {
        match &mut sum_fold(p).fun.body.stmts[0] {
            Stmt::Let(Let {
                rhs: Expr::Call(call),
                ..
            }) => call,
            _ => panic!("the closure's statement is a call"),
        }
    }

    #[test]
    #[should_panic(expected = "rule `callee exists` broken in fn sum@1: no family 5")]
    fn untyped_fold_resolved_to_a_missing_family() {
        let mut p = sample();
        closure_call(&mut p).callee.resolved = Some(Callee::Wrapper(FamilyId::new(5)));
        validate(&p);
    }

    /// A closure parameter is in scope only inside its closure.
    #[test]
    #[should_panic(expected = "rule `use in scope` broken in fn sum@1")]
    fn closure_parameter_used_outside_its_closure() {
        let mut p = sample();
        let acc = sum_fold(&mut p).fun.params[0];
        p.fundefs[FundefId::new(1)].body.ret = acc;
        validate(&p);
    }

    #[test]
    #[should_panic(
        expected = "rule `fold closure arity` broken in fn sum@1: a fold closure has 1 parameters, expected 2"
    )]
    fn fold_closure_with_one_parameter() {
        let mut p = sample();
        sum_fold(&mut p).fun.params.pop();
        validate(&p);
    }

    /// A call resolved to the missing family 9.
    fn bad_call() -> Expr<Untyped> {
        Expr::Call(Call {
            callee: CallTarget {
                name: Ustr::from("bad"),
                resolved: Some(Callee::Wrapper(FamilyId::new(9))),
            },
            args: vec![],
        })
    }

    /// `sum@1`'s conditional gets `b = bad()` in its `then` branch: `Call::validate` runs inside
    /// a nested block.
    #[test]
    #[should_panic(expected = "rule `callee exists` broken in fn sum@1: no family 9")]
    fn bad_callee_in_a_cond_branch() {
        let mut p = sample();
        let f = &mut p.fundefs[FundefId::new(1)];
        let lhs = f.vars.fresh(None, VarKind::Local, Span::default());
        let then = f
            .body
            .stmts
            .iter_mut()
            .find_map(|s| match s {
                Stmt::Let(Let {
                    rhs: Expr::Cond(Cond { then, .. }),
                    ..
                }) => Some(then),
                _ => None,
            })
            .expect("sum@1 has a conditional");
        then.stmts.push(Stmt::Let(Let {
            lhs,
            rhs: bad_call(),
            span: Span::default(),
        }));
        validate(&p);
    }

    /// `f@0`'s comprehension body gets `b = bad()`: `Call::validate` runs inside a `Tensor`.
    #[test]
    #[should_panic(expected = "rule `callee exists` broken in fn f@0: no family 9")]
    fn bad_callee_in_a_tensor_body() {
        let mut p = sample();
        let f = f0(&mut p);
        let lhs = f.vars.fresh(None, VarKind::Local, Span::default());
        let body = f
            .body
            .stmts
            .iter_mut()
            .find_map(|s| match s {
                Stmt::Let(Let {
                    rhs: Expr::Tensor(t),
                    ..
                }) => Some(&mut t.parts[0].body),
                _ => None,
            })
            .expect("f@0 has a comprehension");
        body.stmts.push(Stmt::Let(Let {
            lhs,
            rhs: bad_call(),
            span: Span::default(),
        }));
        validate(&p);
    }

    /// `f@0`'s comprehension loses its partitions.
    #[test]
    #[should_panic(expected = "rule `comprehension has a partition` broken in fn f@0")]
    fn tensor_without_partitions() {
        let mut p = sample();
        for s in &mut f0(&mut p).body.stmts {
            if let Stmt::Let(Let {
                rhs: Expr::Tensor(t),
                ..
            }) = s
            {
                t.parts.clear();
            }
        }
        validate(&p);
    }

    /// A second partition whose body uses the first partition's `iv` (v6): each `iv` is in
    /// scope only in its own partition's body.
    #[test]
    #[should_panic(expected = "rule `use in scope` broken in fn f@0: v6")]
    fn index_var_of_another_partition() {
        let mut p = sample();
        let f = f0(&mut p);
        let iv = f.vars.fresh(None, VarKind::IndexVar, Span::default());
        for s in &mut f.body.stmts {
            if let Stmt::Let(Let {
                rhs: Expr::Tensor(t),
                ..
            }) = s
            {
                let first = &t.parts[0];
                let second = Partition {
                    iv,
                    lb: None,
                    ub: first.ub,
                    body: Block {
                        stmts: vec![],
                        ret: first.iv,
                    },
                };
                t.parts.push(second);
            }
        }
        validate(&p);
    }

    /// Through the driver, as `-b lower` would: the `show` text plus the failure, which
    /// `main.rs` prints to stderr before exiting 1.
    #[test]
    fn breakpoint_reports_the_broken_rule() {
        let mut p = sample();
        f0(&mut p).body.ret = var(6);
        let expected_text = show(&p);
        let mut d = Driver::new(Ctx::new("IMPtest"), Some(Pass::Lower));
        d.ctx.validate = true;
        match d.run_into(Pass::Lower, p, |p, _| Ok(p)) {
            Err(Stop::Breakpoint {
                text,
                validator_failed,
            }) => {
                assert_eq!(text, expected_text);
                let msg = validator_failed.expect("validator failure");
                assert!(msg.contains("after lower"), "{msg}");
                assert!(
                    msg.contains("rule `use in scope` broken in fn f@0: v6"),
                    "{msg}"
                );
            }
            Err(Stop::Errors(_)) => panic!("expected a breakpoint, got errors"),
            Ok(_) => panic!("expected a breakpoint"),
        }
    }

    /// In `Program<Untyped>` a wrong count is a user error, for `typecheck::type_infer`.
    #[test]
    fn untyped_argument_count_is_not_checked() {
        let mut p = sample();
        let x = closure_call(&mut p).args[0];
        closure_call(&mut p).args.push(x);
        validate(&p);
    }
}
