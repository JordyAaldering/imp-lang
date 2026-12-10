//! # C code generation (`CGC`)
//!
//! Emits the C implementation of every UDF, plus a dispatch wrapper for each family that some
//! call reaches through `Callee::Wrapper`. A dispatch wrapper evaluates the family's
//! `dispatch_plan` and calls the first UDF whose tests pass; if none passes, it prints the
//! function name to `stderr` and calls `abort()`.
//!
//! **Runs:** after `CGH`. **Input:** `IR<Typed>`; names from `c_names`.
//! **Output:** the `.c` file as a `String`.
//!
//! ## Examples
//!
//! ```c
//! // foo(i32[5] a), foo(i32[n] a), and a call `foo(x)` with `x: i32[m]`
//! ImpArrayRaw IMP_foo__i32(ImpArrayRaw arg0) {
//!     if (arg0.dim == 1 && arg0.shp[0] == 5) {
//!         return imp_box_size_t(IMP_foo__i32_5(arg0));
//!     }
//!     if (arg0.dim == 1) {
//!         return imp_box_size_t(IMP_foo__i32_n(arg0));
//!     }
//!     fprintf(stderr, "runtime overload dispatch failed: foo\n");
//!     abort();
//! }
//! ```
//!
//! ## Edge cases
//!
//! - A value that is surely a scalar is a plain C value, anything else an `ImpArrayRaw`. Where
//!   a call's argument or result differs in this from the callee's, the value is boxed into a
//!   rank-0 array (`imp_box_<T>`) or unboxed (`*(T *)x.data`). Unboxing assumes rank 0, which
//!   typing (for a UDF) or the dispatch tests (in a wrapper) have proven. The same holds for a
//!   fundef's result, a fold's neutral element and a conditional's branches.
//! - Dispatch wrappers take and return only `ImpArrayRaw`s, so every call through one boxes
//!   its scalar arguments and unboxes a scalar result.
//! - A family that is reached only through `Callee::Udf` gets no dispatch wrapper. A fold
//!   whose function is called through `Callee::Wrapper` reaches that family too.
//! - An array literal or comprehension element that is not surely a scalar is reported as not
//!   yet supported, at the element's span (for a bare variable, the span of its definition).
//!
//! ## Implementation
//!
//! Output order: runtime helpers (`HEADER`), UDF prototypes, wrapper prototypes, UDF bodies,
//! then wrapper bodies, UDFs in `FundefId` order and wrappers in family order. `Reached`, a
//! `Visit`, finds the families called through a wrapper. `FunGen` emits one UDF: each `Let`
//! declares its lhs as a C variable named by `c_var`; helper variables are named after the
//! variable they belong to (`x_3__data`, `iv_5__ub0`), so they cannot clash. Comprehensions
//! and folds become loop nests over the index space, with the result allocated up front.
//!
//! ## Limitations
//!
//! - A comprehension gets one loop per axis of its index vector's *type* (its rank, so one),
//!   as before the AST refactor, not one per element of the bound: only the first axis of a
//!   multi-dimensional bound is iterated.
//! - Array literal and comprehension elements must be surely scalars (see Edge cases).
//! - `debug_print(x)` prints `Hello, x`, not the value, as before.
//! - Memory is never freed.
//! - `Tuple`, `Proj` and tuple results are `todo!("tuples in C (Q47)")`.

use crate::{
    cg::{
        AxisRef, CNames, Len, Measure, Test, c_names,
        codegen_h::{array_type, c_var, prototype},
        dispatch_plan,
    },
    common::{
        index_vec::{FamilyId, FundefId, Idx, VarId},
        prf::Prf,
        ty::{BaseType, Type},
    },
    diag::Diagnostic,
    driver::Ctx,
    ir::{Block, Callee, Expr, Fold, Fundef, Program, Stmt, Tensor, Typed, Visit, walk_expr, walk_fold},
};

const HEADER: &str = r#"#include <stdio.h>
#include <string.h>

// Allocate memory for an array's shape vector, for the given dimension.
#define IMP_ALLOC_SHAPE_VEC(DIM) ((size_t *)malloc((DIM) * sizeof(size_t)))

// Allocate memory to hold the array's data, for the given element type and number of elements.
#define IMP_ALLOC_DATA(TYPE, LEN) ((TYPE *)malloc((LEN) * sizeof(TYPE)))

#define IMP_MK_ARRAY(LEN, DIM, SHP, DATA) ((ImpArrayRaw){ .len=(LEN), .dim=(DIM), .shp=(SHP), .data=(void *)(DATA) })

// Wrap a scalar in a rank-0 array, where C expects an `ImpArrayRaw`.
#define IMP_DEFINE_BOX(TYPE) \
    static inline ImpArrayRaw imp_box_##TYPE(TYPE v) { \
        TYPE *data = IMP_ALLOC_DATA(TYPE, 1); \
        *data = v; \
        return IMP_MK_ARRAY(1, 0, NULL, data); \
    }
IMP_DEFINE_BOX(bool)
IMP_DEFINE_BOX(size_t)
IMP_DEFINE_BOX(uint32_t)
IMP_DEFINE_BOX(uint64_t)
IMP_DEFINE_BOX(int32_t)
IMP_DEFINE_BOX(int64_t)
IMP_DEFINE_BOX(float)
IMP_DEFINE_BOX(double)

static size_t imp_flat_index(ImpArrayRaw arr, ImpArrayRaw idx) {
    size_t flat = 0;
    for (size_t d = 0; d < idx.len; d++) {
        flat = flat * arr.shp[d] + ((size_t *)idx.data)[d];
    }
    return flat;
}

// Whether two segments of `len` axes have the same extents, for the dispatch wrappers.
static inline bool imp_shape_eq(const size_t *a, const size_t *b, size_t len) {
    for (size_t i = 0; i < len; i++) {
        if (a[i] != b[i]) { return false; }
    }
    return true;
}
"#;

pub fn codegen_c(p: &Program<Typed>, ctx: &Ctx) -> Result<String, Vec<Diagnostic>> {
    let names = c_names(p);
    let mut reached = Reached(vec![false; p.families.len()]);
    for f in p.fundefs.iter() {
        reached.visit_block(&f.body);
    }
    let wrappers: Vec<FamilyId> = (reached.0.iter().enumerate())
        .filter(|&(_, &r)| r)
        .map(|(i, _)| FamilyId::new(i))
        .collect();

    let mut out = format!("#include \"{}.h\"\n\n", ctx.module_name);
    out.push_str(HEADER);
    section(&mut out, "Forward declarations");
    out.push('\n');
    for (id, _) in p.fundefs.iter_enumerated() {
        out.push_str(&format!("{};\n", prototype(p, &names, id)));
    }
    section(&mut out, "Wrappers");
    out.push('\n');
    for &fam in &wrappers {
        out.push_str(&format!("{};\n", wrapper_prototype(p, &names, fam)));
    }
    section(&mut out, "Implementations");
    let mut errors = Vec::new();
    for (id, f) in p.fundefs.iter_enumerated() {
        let mut g = FunGen {
            p,
            names: &names,
            f,
            out: String::new(),
            indent: 0,
            errors: Vec::new(),
        };
        g.fundef(id);
        out.push('\n');
        out.push_str(&g.out);
        errors.append(&mut g.errors);
    }
    for &fam in &wrappers {
        out.push('\n');
        out.push_str(&wrapper(p, &names, fam));
    }
    if errors.is_empty() { Ok(out) } else { Err(errors) }
}

fn section(out: &mut String, title: &str) {
    out.push_str(&format!("\n//\n// {title}\n//\n"));
}

/// The families that some call reaches through their dispatch wrapper, by family index.
struct Reached(Vec<bool>);

impl Visit<Typed> for Reached {
    /// Marks the family of a `Call` through a dispatch wrapper.
    fn visit_expr(&mut self, e: &Expr<Typed>) {
        if let Expr::Call {
            callee: Callee::Wrapper(fam),
            ..
        } = e
        {
            self.0[fam.index()] = true;
        }
        walk_expr(self, e)
    }

    /// Marks the family of a fold function called through a dispatch wrapper.
    fn visit_fold(&mut self, f: &Fold<Typed>) {
        if let Callee::Wrapper(fam) = f.fun.callee {
            self.0[fam.index()] = true;
        }
        walk_fold(self, f)
    }
}

/// Whether C holds a value of type `ty` as a plain scalar (as in `Type::c_str`).
fn scalar(ty: &Type<VarId>) -> bool {
    ty.is_array() == Some(false)
}

/// `expr`, of base type `base`, converted from a scalar or an array (`from_scalar`) to a
/// scalar or an array (`to_scalar`): boxed into a rank-0 array, or unboxed to its one element.
fn convert(expr: String, base: &BaseType, from_scalar: bool, to_scalar: bool) -> String {
    let t = base.c_str();
    match (from_scalar, to_scalar) {
        (true, false) => format!("imp_box_{t}({expr})"),
        (false, true) => format!("(*({t} *){expr}.data)"),
        _ => expr,
    }
}

fn wrapper_prototype(p: &Program<Typed>, names: &CNames, fam: FamilyId) -> String {
    let ((_, sig), _) = (p.families.get_index(fam.index())).expect("a FamilyId indexes Program::families");
    let params: Vec<String> = (0..sig.len()).map(|i| format!("ImpArrayRaw arg{i}")).collect();
    format!("ImpArrayRaw {}({})", names.wrappers[fam], params.join(", "))
}

/// The dispatch wrapper of `fam`: one `if` per UDF of its plan, in plan order, then `abort()`.
fn wrapper(p: &Program<Typed>, names: &CNames, fam: FamilyId) -> String {
    let ((name, _), _) = (p.families.get_index(fam.index())).expect("a FamilyId indexes Program::families");
    let mut out = format!("{} {{\n", wrapper_prototype(p, names, fam));
    for (udf, tests) in dispatch_plan(p, fam) {
        let cond: Vec<String> = tests.iter().map(test).collect();
        let cond = if cond.is_empty() {
            "true".to_string()
        } else {
            cond.join(" && ")
        };
        let f = &p.fundefs[udf];
        let args: Vec<String> = (f.params.iter().enumerate())
            .map(|(i, param)| convert(format!("arg{i}"), &param.ty.base, false, scalar(&param.ty)))
            .collect();
        let ret = array_type(&f.ret);
        let call = format!("{}({})", names.udfs[udf], args.join(", "));
        out.push_str(&format!("    if ({cond}) {{\n"));
        out.push_str(&format!(
            "        return {};\n",
            convert(call, &ret.base, scalar(ret), false)
        ));
        out.push_str("    }\n");
    }
    out.push_str(&format!(
        "    fprintf(stderr, \"runtime overload dispatch failed: {name}\\n\");\n"
    ));
    out.push_str("    abort();\n}\n");
    out
}

/// A dispatch test as a C condition on the wrapper's `arg<i>` parameters.
fn test(t: &Test) -> String {
    match t {
        Test::RankEq(arg, l) => format!("arg{arg}.dim == {}", len(l)),
        Test::RankGe(arg, l) => format!("arg{arg}.dim >= {}", len(l)),
        Test::LenGe(l, k) => format!("{} >= {k}", len(l)),
        Test::ExtentEq { arg, axis, value } => format!("arg{arg}.shp[{}] == {value}", pos(*arg, axis)),
        Test::Equal(x @ Measure::Segment { arg: a, start: sa, .. }, y @ Measure::Segment { arg: b, start: sb, .. }) => {
            let n = num(x);
            format!(
                "({n} == {} && imp_shape_eq(arg{a}.shp + {}, arg{b}.shp + {}, {n}))",
                num(y),
                pos(*a, sa),
                pos(*b, sb)
            )
        }
        Test::Equal(x, y) => format!("{} == {}", num(x), num(y)),
    }
}

/// A `Len` as a C expression: its constant plus its measures, parenthesised if a sum.
fn len(l: &Len) -> String {
    let mut parts = Vec::new();
    if l.axes > 0 || l.plus.is_empty() {
        parts.push(l.axes.to_string());
    }
    parts.extend(l.plus.iter().map(num));
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        format!("({})", parts.join(" + "))
    }
}

/// The axis index of a boundary of `arg`.
fn pos(arg: usize, r: &AxisRef) -> String {
    match r {
        AxisRef::Front(l) => len(l),
        AxisRef::Back(l) => format!("(arg{arg}.dim - {})", len(l)),
    }
}

/// A measure as a number; a segment's number is its length.
fn num(m: &Measure) -> String {
    match m {
        Measure::Rank(arg) => format!("arg{arg}.dim"),
        Measure::Extent(arg, r) => format!("arg{arg}.shp[{}]", pos(*arg, r)),
        Measure::Segment { arg, start, end } => format!("({} - {})", pos(*arg, end), pos(*arg, start)),
    }
}

/// Emits the body of one UDF.
struct FunGen<'a> {
    p: &'a Program<Typed>,
    names: &'a CNames,
    f: &'a Fundef<Typed>,
    out: String,
    indent: usize,
    errors: Vec<Diagnostic>,
}

impl<'a> FunGen<'a> {
    fn line(&mut self, line: impl AsRef<str>) {
        self.out.push_str(&"    ".repeat(self.indent));
        self.out.push_str(line.as_ref());
        self.out.push('\n');
    }

    fn var(&self, v: VarId) -> String {
        c_var(self.f, v)
    }

    fn ty(&self, v: VarId) -> &'a Type<VarId> {
        array_type(&self.f.vars[v].ty)
    }

    /// Reports `v`, an element of a `what`, unless it is surely a scalar.
    fn require_scalar(&mut self, v: VarId, what: &str) {
        if !scalar(self.ty(v)) {
            let msg = format!("{what} elements that are not surely scalars are not yet supported");
            self.errors.push(Diagnostic::error(self.f.vars[v].span, msg));
        }
    }

    /// `v` converted to the C representation of type `to`.
    fn value(&self, v: VarId, to: &Type<VarId>) -> String {
        convert(self.var(v), &to.base, scalar(self.ty(v)), scalar(to))
    }

    fn fundef(&mut self, id: FundefId) {
        let f = self.f;
        self.line(format!("{} {{", prototype(self.p, self.names, id)));
        self.indent += 1;
        self.stmts(&f.body);
        let ret = self.value(f.body.ret, array_type(&f.ret));
        self.line(format!("return {ret};"));
        self.indent -= 1;
        self.line("}");
    }

    fn stmts(&mut self, b: &Block<Typed>) {
        for s in &b.stmts {
            match s {
                Stmt::Let { lhs, rhs, span: _ } => self.let_(*lhs, rhs),
                Stmt::DebugPrint { var, span: _ } => {
                    let v = self.var(*var);
                    self.line(format!("printf(\"Hello, {v}\\n\");"));
                }
            }
        }
    }

    /// Declares the C variable of `lhs` and computes `rhs` into it.
    fn let_(&mut self, lhs: VarId, rhs: &Expr<Typed>) {
        let x = self.var(lhs);
        let ty = self.ty(lhs);
        match rhs {
            Expr::Const(c) => self.line(format!("{} {x} = {c};", ty.c_str())),
            Expr::Prf(prf) => self.prf(&x, ty, prf),
            Expr::Call { callee, args } => {
                let args: Vec<(String, &Type<VarId>)> = args.iter().map(|&a| (self.var(a), self.ty(a))).collect();
                let call = self.call(*callee, &args, ty);
                self.line(format!("{} {x} = {call};", ty.c_str()));
            }
            Expr::Array(elems) => self.array(&x, ty, elems),
            Expr::Tensor(t) => self.tensor(&x, ty, t),
            Expr::Fold(f) => self.fold(&x, ty, f),
            Expr::Cond { cond, then, els } => self.cond(&x, ty, *cond, then, els),
            Expr::Tuple(_) | Expr::Proj { .. } => todo!("tuples in C (Q47)"),
        }
    }

    /// A call of `callee` on `args` (C expression and type each), converted to type `to`.
    fn call(&self, callee: Callee, args: &[(String, &Type<VarId>)], to: &Type<VarId>) -> String {
        let (name, params, ret_scalar) = match callee {
            Callee::Udf { udf, .. } => {
                let g = &self.p.fundefs[udf];
                let params: Vec<bool> = g.params.iter().map(|param| scalar(&param.ty)).collect();
                (&self.names.udfs[udf], params, scalar(array_type(&g.ret)))
            }
            Callee::Wrapper(fam) => (&self.names.wrappers[fam], vec![false; args.len()], false),
        };
        let args: Vec<String> = (args.iter().zip(params))
            .map(|((e, ty), to_scalar)| convert(e.clone(), &ty.base, scalar(ty), to_scalar))
            .collect();
        convert(format!("{name}({})", args.join(", ")), &to.base, ret_scalar, scalar(to))
    }

    fn prf(&mut self, x: &str, ty: &Type<VarId>, prf: &Prf<VarId>) {
        let bin = |op: &str, a: &VarId, b: &VarId| format!("{} {op} {}", self.var(*a), self.var(*b));
        let rhs = match prf {
            Prf::DimA(a) => format!("{}.dim", self.var(*a)),
            Prf::ShapeA(a) => {
                let a = self.var(*a);
                return self.shape(x, &a);
            }
            Prf::SelVxA(idx, arr) => {
                let (idx, base, arr) = (self.var(*idx), self.ty(*arr).base.c_str(), self.var(*arr));
                format!("(({base} *){arr}.data)[imp_flat_index({arr}, {idx})]")
            }
            Prf::AddSxS(a, b) => bin("+", a, b),
            Prf::SubSxS(a, b) => bin("-", a, b),
            Prf::MulSxS(a, b) => bin("*", a, b),
            Prf::DivSxS(a, b) => bin("/", a, b),
            Prf::LtSxS(a, b) => bin("<", a, b),
            Prf::LeSxS(a, b) => bin("<=", a, b),
            Prf::GtSxS(a, b) => bin(">", a, b),
            Prf::GeSxS(a, b) => bin(">=", a, b),
            Prf::EqSxS(a, b) => bin("==", a, b),
            Prf::NeSxS(a, b) => bin("!=", a, b),
            Prf::NegS(a) => format!("-{}", self.var(*a)),
            Prf::NotS(a) => format!("!{}", self.var(*a)),
        };
        self.line(format!("{} {x} = {rhs};", ty.c_str()));
    }

    /// `x = @shapeA(a)`: a new vector holding `a`'s shape.
    fn shape(&mut self, x: &str, a: &str) {
        self.line(format!("size_t *{x}__shp = IMP_ALLOC_SHAPE_VEC(1);"));
        self.line(format!("*{x}__shp = {a}.dim;"));
        self.line(format!("size_t *{x}__data = IMP_ALLOC_SHAPE_VEC({a}.dim);"));
        self.line(format!(
            "for (size_t {x}__i = 0; {x}__i < {a}.dim; {x}__i++) {{ {x}__data[{x}__i] = {a}.shp[{x}__i]; }}"
        ));
        self.line(format!(
            "ImpArrayRaw {x} = IMP_MK_ARRAY({a}.dim, 1, {x}__shp, {x}__data);"
        ));
    }

    fn array(&mut self, x: &str, ty: &Type<VarId>, elems: &[VarId]) {
        let base = ty.base.c_str();
        self.line(format!("size_t {x}__len = {};", elems.len()));
        self.line(format!("{base} *{x}__data = IMP_ALLOC_DATA({base}, {x}__len);"));
        for (i, &e) in elems.iter().enumerate() {
            self.require_scalar(e, "array literal");
            let e = self.var(e);
            self.line(format!("{x}__data[{i}] = {e};"));
        }
        self.line(format!("size_t *{x}__shp = IMP_ALLOC_SHAPE_VEC(1);"));
        self.line(format!("{x}__shp[0] = {x}__len;"));
        self.line(format!(
            "ImpArrayRaw {x} = IMP_MK_ARRAY({x}__len, 1, {x}__shp, {x}__data);"
        ));
    }

    /// A comprehension: the result is allocated up front, then filled in a loop nest at the
    /// row-major position of each index.
    fn tensor(&mut self, x: &str, ty: &Type<VarId>, t: &Tensor<Typed>) {
        let base = ty.base.c_str();
        let (iv, rank) = self.bounds(t);
        let extents: Vec<String> = (0..rank)
            .map(|d| match t.lb {
                Some(_) => format!("({iv}__ub{d} - {iv}__lb{d})"),
                None => format!("{iv}__ub{d}"),
            })
            .collect();
        let product = |es: &[String]| if es.is_empty() { "1".to_string() } else { es.join(" * ") };
        self.line(format!("size_t {x}__len = {};", product(&extents)));
        self.line(format!("size_t *{x}__shp = IMP_ALLOC_SHAPE_VEC({rank});"));
        for (d, e) in extents.iter().enumerate() {
            self.line(format!("{x}__shp[{d}] = {e};"));
        }
        self.line(format!("{base} *{x}__data = IMP_ALLOC_DATA({base}, {x}__len);"));
        self.open_loops(t, &iv, rank);
        let terms: Vec<String> = (0..rank)
            .map(|d| {
                let i = match t.lb {
                    Some(_) => format!("({iv}__i{d} - {iv}__lb{d})"),
                    None => format!("{iv}__i{d}"),
                };
                format!("{i} * {}", product(&extents[d + 1..]))
            })
            .collect();
        let flat = if terms.is_empty() {
            "0".to_string()
        } else {
            terms.join(" + ")
        };
        self.line(format!("size_t {iv}__flat = {flat};"));
        self.stmts(&t.body);
        self.require_scalar(t.body.ret, "comprehension");
        let ret = self.var(t.body.ret);
        self.line(format!("{x}__data[{iv}__flat] = {ret};"));
        self.close_loops(rank);
        self.line(format!(
            "ImpArrayRaw {x} = IMP_MK_ARRAY({x}__len, {rank}, {x}__shp, {x}__data);"
        ));
    }

    /// A fold: the accumulator `x` starts as the neutral element, and the fold function is
    /// applied to it and each element of the selection. The first placeholder is the
    /// accumulator, any other the element.
    fn fold(&mut self, x: &str, ty: &Type<VarId>, f: &Fold<Typed>) {
        let neutral = self.value(f.neutral, ty);
        self.line(format!("{} {x} = {neutral};", ty.c_str()));
        let t = &f.selection;
        let (iv, rank) = self.bounds(t);
        self.open_loops(t, &iv, rank);
        self.stmts(&t.body);
        let mut holes = 0;
        let args: Vec<(String, &Type<VarId>)> = (f.fun.args.iter())
            .map(|arg| match arg {
                Some(v) => (self.var(*v), self.ty(*v)),
                None => {
                    holes += 1;
                    if holes == 1 {
                        (x.to_string(), ty)
                    } else {
                        (self.var(t.body.ret), self.ty(t.body.ret))
                    }
                }
            })
            .collect();
        let call = self.call(f.fun.callee, &args, ty);
        self.line(format!("{x} = {call};"));
        self.close_loops(rank);
    }

    fn cond(&mut self, x: &str, ty: &Type<VarId>, cond: VarId, then: &Block<Typed>, els: &Block<Typed>) {
        let c = self.var(cond);
        if then.stmts.is_empty() && els.stmts.is_empty() {
            let (t, e) = (self.value(then.ret, ty), self.value(els.ret, ty));
            self.line(format!("{} {x} = {c} ? {t} : {e};", ty.c_str()));
        } else {
            self.line(format!("{} {x};", ty.c_str()));
            self.line(format!("if ({c}) {{"));
            self.branch(x, ty, then);
            self.line("} else {");
            self.branch(x, ty, els);
            self.line("}");
        }
    }

    fn branch(&mut self, x: &str, ty: &Type<VarId>, b: &Block<Typed>) {
        self.indent += 1;
        self.stmts(b);
        let ret = self.value(b.ret, ty);
        self.line(format!("{x} = {ret};"));
        self.indent -= 1;
    }

    /// Declares the scalar bounds `<iv>__lb<d>` and `<iv>__ub<d>` of each axis of `t`'s index
    /// space. Returns `iv`'s C name and the number of axes (see Limitations).
    fn bounds(&mut self, t: &Tensor<Typed>) -> (String, usize) {
        let iv = self.var(t.iv);
        let rank = (self.ty(t.iv).rank()).expect("a comprehension's index vector has a known rank");
        for d in 0..rank {
            if let Some(lb) = t.lb {
                let lb = self.var(lb);
                self.line(format!("size_t {iv}__lb{d} = ((size_t *){lb}.data)[{d}];"));
            }
            let ub = self.var(t.ub);
            self.line(format!("size_t {iv}__ub{d} = ((size_t *){ub}.data)[{d}];"));
        }
        (iv, rank)
    }

    /// Opens one loop per axis, with counters `<iv>__i<d>`, and builds `iv` from them.
    fn open_loops(&mut self, t: &Tensor<Typed>, iv: &str, rank: usize) {
        for d in 0..rank {
            let start = match t.lb {
                Some(_) => format!("{iv}__lb{d}"),
                None => "0".to_string(),
            };
            self.line(format!(
                "for (size_t {iv}__i{d} = {start}; {iv}__i{d} < {iv}__ub{d}; {iv}__i{d}++) {{"
            ));
            self.indent += 1;
        }
        let elem = self.ty(t.iv).base.c_str();
        let comps: Vec<String> = (0..rank).map(|d| format!("({elem}){iv}__i{d}")).collect();
        self.line(format!("{elem} {iv}__data[{rank}] = {{ {} }};", comps.join(", ")));
        self.line(format!("size_t {iv}__shp[1] = {{ {rank} }};"));
        self.line(format!(
            "ImpArrayRaw {iv} = IMP_MK_ARRAY({rank}, 1, {iv}__shp, {iv}__data);"
        ));
    }

    fn close_loops(&mut self, rank: usize) {
        for _ in 0..rank {
            self.indent -= 1;
            self.line("}");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Phase, common::span::Span, test_util::run_to};

    fn c(src: &str) -> String {
        run_to(src, Phase::CGC).unwrap_or_else(|diags| panic!("{diags:?}"))
    }

    const FOO: &str = "
fn foo(i32[5] a) -> usize { 1 }
fn foo(i32[n] a) -> usize { 2 }
fn bar(i32 a) -> i32 { a }
fn g(i32[m] x) -> usize { foo(x) }
fn h(i32 x) -> i32 { bar(x) }
";

    #[test]
    fn wrapper_only_for_families_reached_through_it() {
        let c = c(FOO);
        assert!(c.contains("ImpArrayRaw IMP_foo__i32(ImpArrayRaw arg0);\n"), "{c}");
        assert!(c.contains("ImpArrayRaw IMP_foo__i32(ImpArrayRaw arg0) {\n"), "{c}");
        assert!(!c.contains("IMP_bar__i32("), "{c}");
        assert!(c.contains("int32_t _1 = IMP_bar__i32_0(x_0);\n"), "{c}");
    }

    #[test]
    fn wrapper_tests_the_plan_in_order_and_aborts() {
        let c = c(FOO);
        let start = c.find("ImpArrayRaw IMP_foo__i32(ImpArrayRaw arg0) {").expect("wrapper");
        assert_eq!(
            &c[start..],
            "ImpArrayRaw IMP_foo__i32(ImpArrayRaw arg0) {
    if (arg0.dim == 1 && arg0.shp[0] == 5) {
        return imp_box_size_t(IMP_foo__i32_5(arg0));
    }
    if (arg0.dim == 1) {
        return imp_box_size_t(IMP_foo__i32_n(arg0));
    }
    fprintf(stderr, \"runtime overload dispatch failed: foo\\n\");
    abort();
}
"
        );
    }

    #[test]
    fn wrapper_for_a_fold_function() {
        let c = c("
fn add(i32 a, i32 b) -> i32 { a }
fn add(i32[d>0:s] a, i32 b) -> i32[d>0:s] { a }
fn f(i32[d:s] n, i32[k] arr) -> i32[d:s] { fold(n, +, { @selVxA(iv, arr) | iv < [k] }) }
");
        assert!(
            c.contains("_11 = IMP_add__i32_i32(_11, imp_box_int32_t(_10));\n"),
            "{c}"
        );
        assert!(
            c.contains("ImpArrayRaw IMP_add__i32_i32(ImpArrayRaw arg0, ImpArrayRaw arg1) {\n"),
            "{c}"
        );
    }

    /// The source text of each diagnostic that running `src` to `CGC` reports, with its message.
    fn errors_at(src: &str) -> Vec<(String, &str)> {
        let diags = run_to(src, Phase::CGC).expect_err("expected diagnostics");
        (diags.into_iter())
            .map(|d| {
                let Span { lo, hi } = d.span;
                (d.message, &src[lo as usize..hi as usize])
            })
            .collect()
    }

    #[test]
    fn non_scalar_array_literal_elements_are_reported() {
        let errors = errors_at("fn nest(i32 x) -> i32[2,2] { [[x,x],[x,x]] }");
        let msg = "array literal elements that are not surely scalars are not yet supported";
        assert_eq!(errors, vec![(msg.to_string(), "[x,x]"), (msg.to_string(), "[x,x]")]);
    }

    #[test]
    fn non_scalar_comprehension_elements_are_reported() {
        let errors = errors_at("fn f(i32 x, usize n) -> i32[n,2] { { [x, x] | _ < [n] } }");
        let msg = "comprehension elements that are not surely scalars are not yet supported";
        assert_eq!(errors, vec![(msg.to_string(), "[x, x]")]);
    }

    #[test]
    fn wildcard_index_vector_is_not_a_reserved_c_name() {
        let c = c("fn zeros(usize n) -> usize[n] { { 0 | _ < [n] } }");
        assert!(
            c.contains("ImpArrayRaw _2 = IMP_MK_ARRAY(1, 1, _2__shp, _2__data);\n"),
            "{c}"
        );
        assert!(!c.contains(" __"), "{c}");
    }

    #[test]
    fn scalar_result_of_a_wrapper_call_is_unboxed() {
        let c = c(FOO);
        assert!(c.contains("size_t _5 = (*(size_t *)IMP_foo__i32(x_0).data);\n"), "{c}");
    }

    #[test]
    fn scalar_arguments_are_boxed_for_a_wrapper() {
        let c = c("
fn foo(i32 a, i32 b) -> i32 { a }
fn foo(i32[d>0:shp] a, i32 b) -> i32 { b }
fn g(i32[_:_] x, i32 y) -> i32 { foo(x, y) }
");
        assert!(
            c.contains("int32_t _2 = (*(int32_t *)IMP_foo__i32_i32(x_0, imp_box_int32_t(y_1)).data);\n"),
            "{c}"
        );
        assert!(
            c.contains(
                "return imp_box_int32_t(IMP_foo__i32_0__i32_0((*(int32_t *)arg0.data), (*(int32_t *)arg1.data)));"
            ),
            "{c}"
        );
    }

    #[test]
    fn segment_tests_compare_shapes() {
        let c = c("
fn add(i32[d>0:shp] a, i32[d>0:shp] b) -> i32 { 1i32 }
fn add(i32[d:shp] a, i32[3] b) -> i32 { 2i32 }
fn g(i32[2, 3] x, i32[_:_] y) -> i32 { add(x, y) }
");
        assert!(
            c.contains("imp_shape_eq(arg0.shp + 0, arg1.shp + 0, ((arg0.dim - 0) - 0))"),
            "{c}"
        );
        assert!(c.contains("arg1.dim == 1 && arg1.shp[0] == 3"), "{c}");
    }

    #[test]
    fn axis_from_the_back_is_indexed_from_the_rank() {
        let c = c("
fn foo(i32[d:shp, 3] a) -> i32 { 1i32 }
fn foo(i32[_:_] a) -> i32 { 2i32 }
fn g(i32[_:_] x) -> i32 { foo(x) }
");
        assert!(
            c.contains("if (arg0.dim >= 1 && arg0.shp[(arg0.dim - 1)] == 3) {"),
            "{c}"
        );
    }

    #[test]
    fn comprehension_fills_a_new_array() {
        let c = c("fn iota(usize n) -> usize[n] { { @selVxA([0], iv) | iv < [n] } }");
        let start = c.find("    size_t iv_2__ub0").expect("upper bound");
        assert_eq!(
            &c[start..],
            "    size_t iv_2__ub0 = ((size_t *)_1.data)[0];
    size_t _6__len = iv_2__ub0;
    size_t *_6__shp = IMP_ALLOC_SHAPE_VEC(1);
    _6__shp[0] = iv_2__ub0;
    size_t *_6__data = IMP_ALLOC_DATA(size_t, _6__len);
    for (size_t iv_2__i0 = 0; iv_2__i0 < iv_2__ub0; iv_2__i0++) {
        size_t iv_2__data[1] = { (size_t)iv_2__i0 };
        size_t iv_2__shp[1] = { 1 };
        ImpArrayRaw iv_2 = IMP_MK_ARRAY(1, 1, iv_2__shp, iv_2__data);
        size_t iv_2__flat = iv_2__i0 * 1;
        size_t _3 = 0;
        size_t _4__len = 1;
        size_t *_4__data = IMP_ALLOC_DATA(size_t, _4__len);
        _4__data[0] = _3;
        size_t *_4__shp = IMP_ALLOC_SHAPE_VEC(1);
        _4__shp[0] = _4__len;
        ImpArrayRaw _4 = IMP_MK_ARRAY(_4__len, 1, _4__shp, _4__data);
        size_t _5 = ((size_t *)iv_2.data)[imp_flat_index(iv_2, _4)];
        _6__data[iv_2__flat] = _5;
    }
    ImpArrayRaw _6 = IMP_MK_ARRAY(_6__len, 1, _6__shp, _6__data);
    return _6;
}
"
        );
    }

    #[test]
    fn fold_calls_its_function_on_the_accumulator_and_the_element() {
        let c = c("
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn sum(usize[d:shp] arr) -> usize { fold(0, +, { @selVxA(iv, arr) | iv < shp }) }
");
        let start = c.find("    size_t _3 = 0;").expect("neutral");
        assert_eq!(
            &c[start..],
            "    size_t _3 = 0;
    size_t _6 = _3;
    size_t iv_4__ub0 = ((size_t *)shp_2.data)[0];
    for (size_t iv_4__i0 = 0; iv_4__i0 < iv_4__ub0; iv_4__i0++) {
        size_t iv_4__data[1] = { (size_t)iv_4__i0 };
        size_t iv_4__shp[1] = { 1 };
        ImpArrayRaw iv_4 = IMP_MK_ARRAY(1, 1, iv_4__shp, iv_4__data);
        size_t _5 = ((size_t *)arr_0.data)[imp_flat_index(arr_0, iv_4)];
        _6 = IMP_add__usize_0__usize_0(_6, _5);
    }
    return _6;
}
"
        );
    }

    #[test]
    fn conditional_with_statements_assigns_in_each_branch() {
        let c = c("
fn f(bool c, i32 x, i32 y) -> i32 { if c { @addSxS(x, y) } else { y } }
fn g(bool c, i32 x, i32 y) -> i32 { if c { x } else { y } }
");
        assert!(
            c.contains(
                "    int32_t _4;
    if (c_0) {
        int32_t _3 = x_1 + y_2;
        _4 = _3;
    } else {
        _4 = y_2;
    }
    return _4;
"
            ),
            "{c}"
        );
        assert!(c.contains("    int32_t _3 = c_0 ? x_1 : y_2;\n"), "{c}");
    }
}
