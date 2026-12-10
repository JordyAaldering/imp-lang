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
//! - A flat loop over an empty bound (`iv < []` at run time) runs once, with an empty `iv`;
//!   one over a bound with a zero extent never runs. Its `iv` data is allocated once, before
//!   the loop, and overwritten by each iteration.
//! - An axis with `lb > ub` has extent 0, so the index space is empty: a fold returns its
//!   neutral element and a comprehension writes nothing. The flat loop clamps each extent to 0
//!   (`ub - lb` would wrap around as `size_t`); a per-axis loop `lb <= i < ub` never runs.
//! - A comprehension's result has shape `ub`, also with a lower bound: it is zero-filled and the
//!   element for `iv` is written at position `iv`, so the elements below `lb` stay zero.
//! - Unless the types show that `lb` and `ub` have equal lengths (one constant or pattern
//!   variable), the loop is preceded by a run-time check that prints the function name and both
//!   lengths to `stderr` and calls `abort()` if they differ (Q109).
//! - Unless the types show that a bound has rank 1, the loop is preceded by a run-time check
//!   that prints the function name and the bound's rank to `stderr` and calls `abort()` if it
//!   is not a vector. `TI` already rejects a bound whose rank provably differs from 1.
//! - A comprehension whose index vector has static length 0 (`iv < []`) has one index: its
//!   result is the body's value itself, scalar or array, as `TI` types it. Its `iv` is declared
//!   as `size_t iv__data[0] = { };`, a GNU/C23 extension (TODO.md).
//!
//! ## Implementation
//!
//! Output order: runtime helpers (`HEADER`), UDF prototypes, wrapper prototypes, UDF bodies,
//! then wrapper bodies, UDFs in `FundefId` order and wrappers in family order. `Reached`, a
//! `Visit`, finds the families called through a wrapper. `FunGen` emits one UDF: each `Let`
//! declares its lhs as a C variable named by `c_var`; helper variables are named after the
//! variable they belong to (`x_3__data`, `iv_5__ub0`), so they cannot clash. Comprehensions
//! and folds become loops over the index space, with the result allocated up front. If the
//! index vector's length is statically known, that is one loop per axis; otherwise it is one
//! flat loop over the number of indices (the product of the extents), and `iv` is unravelled
//! from the flat counter in row-major order, so any rank is iterated in full.
//!
//! ## Limitations
//!
//! - Array literal and comprehension elements must be surely scalars (see Edge cases).
//! - `debug_print(x)` prints `Hello, x`, not the value, as before.
//! - Memory is never freed.
//! - `iv` must not outlive its iteration: a value that keeps it sees later indices (flat loop)
//!   or a dangling pointer (per-axis loops).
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
        ty::{AxisPattern, BaseType, Extent, Type},
    },
    diag::Diagnostic,
    driver::Ctx,
    ir::{Block, Callee, Expr, Fold, Fundef, Program, Stmt, Tensor, Typed, Visit, walk_expr, walk_fold},
};

const HEADER: &str = r#"#include <stdio.h>
#include <string.h>

// Allocate memory for an array's shape vector, for the given dimension.
#define IMP_ALLOC_SHAPE_VEC(DIM) ((size_t *)malloc((DIM) * sizeof(size_t)))

// Allocate memory to hold the array's data, for the given element type and number of elements,
// uninitialised or zero-filled.
#define IMP_ALLOC_DATA(TYPE, LEN) ((TYPE *)malloc((LEN) * sizeof(TYPE)))
#define IMP_ALLOC_ZEROED(TYPE, LEN) ((TYPE *)calloc((LEN), sizeof(TYPE)))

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

/// Whether vectors of types `a` and `b` surely have the same length: an equal constant or
/// pattern variable as their one extent.
fn same_length(a: &Type<VarId>, b: &Type<VarId>) -> bool {
    match (a.get_vector(), b.get_vector()) {
        (Some(AxisPattern::Extent(x)), Some(AxisPattern::Extent(y))) => x == y && *x != Extent::Any,
        _ => false,
    }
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
            Prf::ReshapeVxA(shp, arr) => {
                let (shp, arr) = (self.var(*shp), self.var(*arr));
                return self.reshape(x, &shp, &arr);
            }
            Prf::SelVxA(idx, arr) => {
                let (idx, base, arr) = (self.var(*idx), self.ty(*arr).base.c_str(), self.var(*arr));
                format!("(({base} *){arr}.data)[imp_flat_index({arr}, {idx})]")
            }
            Prf::AddSxS(a, b) => bin("+", a, b),
            Prf::SubSxS(a, b) => bin("-", a, b),
            Prf::MulSxS(a, b) => bin("*", a, b),
            Prf::DivSxS(a, b) => bin("/", a, b),
            Prf::ModSxS(a, b) => {
                let (a, b) = (*a, *b);
                return self.modulo(x, ty, a, b);
            }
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

    /// `x = @modSxS(a, b)`: floored modulo. C's `%` truncates, so a signed non-zero remainder
    /// whose sign differs from `b`'s is moved into `b`'s range by adding `b`. Unsigned
    /// remainders are already floored.
    fn modulo(&mut self, x: &str, ty: &Type<VarId>, a: VarId, b: VarId) {
        let (a, b) = (self.var(a), self.var(b));
        self.line(format!("{} {x} = {a} % {b};", ty.c_str()));
        if matches!(ty.base, BaseType::I32 | BaseType::I64) {
            self.line(format!("if ({x} != 0 && (({x} < 0) != ({b} < 0))) {{ {x} += {b}; }}"));
        }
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

    /// `x = @reshapeVxA(shp, a)`: `a`'s data under a copy of `shp` as its shape. The data is
    /// shared, not copied; `prod(shp) == a.len` is assumed, not checked.
    fn reshape(&mut self, x: &str, shp: &str, a: &str) {
        self.line(format!("size_t *{x}__shp = IMP_ALLOC_SHAPE_VEC({shp}.len);"));
        self.line(format!("memcpy({x}__shp, {shp}.data, {shp}.len * sizeof(size_t));"));
        self.line(format!(
            "ImpArrayRaw {x} = IMP_MK_ARRAY({a}.len, {shp}.len, {x}__shp, {a}.data);"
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

    /// A comprehension: the result, of shape `ub`, is allocated up front (zero-filled if there
    /// is a lower bound), then filled in a loop nest at the row-major position of each `iv`.
    /// With a single flat loop (see `bounds`) and no lower bound, that position is the loop
    /// counter itself.
    fn tensor(&mut self, x: &str, ty: &Type<VarId>, t: &Tensor<Typed>) {
        let base = ty.base.c_str();
        let alloc = match t.lb {
            Some(_) => "IMP_ALLOC_ZEROED",
            None => "IMP_ALLOC_DATA",
        };
        let (iv, len) = self.bounds(t);
        let Some(rank) = len else {
            self.line(format!("size_t {x}__len = 1;"));
            self.line(format!("size_t *{x}__shp = IMP_ALLOC_SHAPE_VEC({iv}__n);"));
            self.line(format!(
                "for (size_t {iv}__k = 0; {iv}__k < {iv}__n; {iv}__k++) {{ {x}__shp[{iv}__k] = {iv}__ub[{iv}__k]; {x}__len *= {iv}__ub[{iv}__k]; }}"
            ));
            self.line(format!("{base} *{x}__data = {alloc}({base}, {x}__len);"));
            self.open_loops(t, &iv, len);
            let pos = match t.lb {
                Some(_) => {
                    self.line(format!("size_t {iv}__pos = 0;"));
                    self.line(format!(
                        "for (size_t {iv}__k = 0; {iv}__k < {iv}__n; {iv}__k++) {{ {iv}__pos = {iv}__pos * {iv}__ub[{iv}__k] + {iv}__data[{iv}__k]; }}"
                    ));
                    format!("{iv}__pos")
                }
                None => format!("{iv}__flat"),
            };
            self.stmts(&t.body);
            self.require_scalar(t.body.ret, "comprehension");
            let ret = self.var(t.body.ret);
            self.line(format!("{x}__data[{pos}] = {ret};"));
            self.close_loops(len);
            self.line(format!(
                "ImpArrayRaw {x} = IMP_MK_ARRAY({x}__len, {iv}__n, {x}__shp, {x}__data);"
            ));
            return;
        };
        if rank == 0 {
            // One index, `[]`: the result is the body's value itself, as `TI` types it.
            self.open_loops(t, &iv, len);
            self.stmts(&t.body);
            let ret = self.value(t.body.ret, ty);
            self.line(format!("{} {x} = {ret};", ty.c_str()));
            return;
        }
        let extents: Vec<String> = (0..rank).map(|d| format!("{iv}__ub{d}")).collect();
        let product = |es: &[String]| if es.is_empty() { "1".to_string() } else { es.join(" * ") };
        self.line(format!("size_t {x}__len = {};", product(&extents)));
        self.line(format!("size_t *{x}__shp = IMP_ALLOC_SHAPE_VEC({rank});"));
        for (d, e) in extents.iter().enumerate() {
            self.line(format!("{x}__shp[{d}] = {e};"));
        }
        self.line(format!("{base} *{x}__data = {alloc}({base}, {x}__len);"));
        self.open_loops(t, &iv, len);
        let terms: Vec<String> = (0..rank)
            .map(|d| format!("{iv}__i{d} * {}", product(&extents[d + 1..])))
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
        self.close_loops(len);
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
        let (iv, len) = self.bounds(t);
        self.open_loops(t, &iv, len);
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
        self.close_loops(len);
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

    /// Declares the bounds of `t`'s index space and returns `iv`'s C name and its length, if
    /// statically known. If it is, each axis `d` gets scalar bounds `<iv>__lb<d>` and
    /// `<iv>__ub<d>`. If not, `<iv>__n` is the number of axes, `<iv>__lb` and `<iv>__ub` point
    /// at the bound vectors' elements, and `<iv>__count` is the number of indices. Unless the
    /// types show that `lb` and `ub` have equal lengths, a run-time check aborts if they differ.
    /// Before that, each bound whose type does not show rank 1 is checked to be a vector.
    fn bounds(&mut self, t: &Tensor<Typed>) -> (String, Option<usize>) {
        let iv = self.var(t.iv);
        let ub = self.var(t.ub);
        if let Some(lb) = t.lb {
            self.vector_check(lb, "lower");
        }
        self.vector_check(t.ub, "upper");
        if let Some(lb) = t.lb
            && !same_length(self.ty(lb), self.ty(t.ub))
        {
            let (lb, name) = (self.var(lb), self.f.name);
            self.line(format!("if ({lb}.len != {ub}.len) {{"));
            self.line(format!(
                "    fprintf(stderr, \"bounds of different lengths in {name}: lower %zu, upper %zu\\n\", {lb}.len, {ub}.len);"
            ));
            self.line("    abort();");
            self.line("}");
        }
        let len = match self.ty(t.iv).shape.shape().as_deref() {
            Some(&[len]) => Some(len),
            _ => None,
        };
        let Some(rank) = len else {
            self.line(format!("size_t {iv}__n = {ub}.len;"));
            if let Some(lb) = t.lb {
                let lb = self.var(lb);
                self.line(format!("size_t *{iv}__lb = (size_t *){lb}.data;"));
            }
            self.line(format!("size_t *{iv}__ub = (size_t *){ub}.data;"));
            self.line(format!("size_t {iv}__count = 1;"));
            let e = self.flat_extent(t, &iv);
            self.line(format!(
                "for (size_t {iv}__k = 0; {iv}__k < {iv}__n; {iv}__k++) {{ {iv}__count *= {e}; }}"
            ));
            return (iv, None);
        };
        for d in 0..rank {
            if let Some(lb) = t.lb {
                let lb = self.var(lb);
                self.line(format!("size_t {iv}__lb{d} = ((size_t *){lb}.data)[{d}];"));
            }
            self.line(format!("size_t {iv}__ub{d} = ((size_t *){ub}.data)[{d}];"));
        }
        (iv, len)
    }

    /// Unless `b`'s type shows rank 1, a run-time check that prints the function name and
    /// `b`'s rank to `stderr` and aborts if `b`, the `which` bound, is not a vector.
    fn vector_check(&mut self, b: VarId, which: &str) {
        if self.ty(b).rank() == Some(1) {
            return;
        }
        let (b, name) = (self.var(b), self.f.name);
        self.line(format!("if ({b}.dim != 1) {{"));
        self.line(format!(
            "    fprintf(stderr, \"{which} bound of rank %zu in {name}, expected rank 1\\n\", {b}.dim);"
        ));
        self.line("    abort();");
        self.line("}");
    }

    /// The extent of axis `<iv>__k` of a flat index space (see `bounds`), as a C expression.
    /// With a lower bound it is clamped to 0 when `lb > ub`, where `ub - lb` would wrap around.
    fn flat_extent(&self, t: &Tensor<Typed>, iv: &str) -> String {
        match t.lb {
            Some(_) => format!("({iv}__ub[{iv}__k] > {iv}__lb[{iv}__k] ? {iv}__ub[{iv}__k] - {iv}__lb[{iv}__k] : 0)"),
            None => format!("{iv}__ub[{iv}__k]"),
        }
    }

    /// Opens the loops over `t`'s index space and builds `iv` in the innermost one. With a
    /// statically known length (see `bounds`), one loop per axis with counter `<iv>__i<d>`;
    /// otherwise one flat loop with counter `<iv>__flat`, whose value is unravelled into `iv`
    /// in row-major order (the last axis varies fastest).
    fn open_loops(&mut self, t: &Tensor<Typed>, iv: &str, len: Option<usize>) {
        let elem = self.ty(t.iv).base.c_str();
        let Some(rank) = len else {
            self.line(format!("{elem} *{iv}__data = IMP_ALLOC_DATA({elem}, {iv}__n);"));
            self.line(format!("size_t {iv}__shp[1] = {{ {iv}__n }};"));
            self.line(format!(
                "for (size_t {iv}__flat = 0; {iv}__flat < {iv}__count; {iv}__flat++) {{"
            ));
            self.indent += 1;
            self.line(format!("size_t {iv}__rest = {iv}__flat;"));
            self.line(format!("for (size_t {iv}__k = {iv}__n; {iv}__k-- > 0;) {{"));
            self.indent += 1;
            let e = self.flat_extent(t, iv);
            self.line(format!("size_t {iv}__e = {e};"));
            let start = match t.lb {
                Some(_) => format!("{iv}__lb[{iv}__k] + "),
                None => String::new(),
            };
            self.line(format!("{iv}__data[{iv}__k] = ({elem})({start}{iv}__rest % {iv}__e);"));
            self.line(format!("{iv}__rest /= {iv}__e;"));
            self.indent -= 1;
            self.line("}");
            self.line(format!(
                "ImpArrayRaw {iv} = IMP_MK_ARRAY({iv}__n, 1, {iv}__shp, {iv}__data);"
            ));
            return;
        };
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
        let comps: Vec<String> = (0..rank).map(|d| format!("({elem}){iv}__i{d}")).collect();
        self.line(format!("{elem} {iv}__data[{rank}] = {{ {} }};", comps.join(", ")));
        self.line(format!("size_t {iv}__shp[1] = {{ {rank} }};"));
        self.line(format!(
            "ImpArrayRaw {iv} = IMP_MK_ARRAY({rank}, 1, {iv}__shp, {iv}__data);"
        ));
    }

    /// Closes the loops that `open_loops` opened.
    fn close_loops(&mut self, len: Option<usize>) {
        for _ in 0..len.unwrap_or(1) {
            self.indent -= 1;
            self.line("}");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Phase,
        common::span::Span,
        compile,
        driver::{Ctx, Driver},
        test_util::run_to,
    };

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
    fn reshape_shares_data_and_copies_the_shape() {
        let c = c("fn r(usize[n] shp, f64[d:ashp] a) -> f64[n:shp] { @reshapeVxA(shp, a) }");
        assert!(
            c.contains("memcpy(_8__shp, shp_0.data, shp_0.len * sizeof(size_t));\n"),
            "{c}"
        );
        assert!(
            c.contains("ImpArrayRaw _8 = IMP_MK_ARRAY(a_1.len, shp_0.len, _8__shp, a_1.data);\n"),
            "{c}"
        );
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
    fn comprehension_of_unknown_length_is_one_flat_loop() {
        let c = c("fn copy(i32[d:shp] arr) -> i32[d:shp] { { @selVxA(iv, arr) | iv < shp } }");
        let start = c.find("    size_t iv_3__n").expect("number of axes");
        assert_eq!(
            &c[start..],
            "    size_t iv_3__n = shp_2.len;
    size_t *iv_3__ub = (size_t *)shp_2.data;
    size_t iv_3__count = 1;
    for (size_t iv_3__k = 0; iv_3__k < iv_3__n; iv_3__k++) { iv_3__count *= iv_3__ub[iv_3__k]; }
    size_t _5__len = 1;
    size_t *_5__shp = IMP_ALLOC_SHAPE_VEC(iv_3__n);
    for (size_t iv_3__k = 0; iv_3__k < iv_3__n; iv_3__k++) { _5__shp[iv_3__k] = iv_3__ub[iv_3__k]; _5__len *= iv_3__ub[iv_3__k]; }
    int32_t *_5__data = IMP_ALLOC_DATA(int32_t, _5__len);
    size_t *iv_3__data = IMP_ALLOC_DATA(size_t, iv_3__n);
    size_t iv_3__shp[1] = { iv_3__n };
    for (size_t iv_3__flat = 0; iv_3__flat < iv_3__count; iv_3__flat++) {
        size_t iv_3__rest = iv_3__flat;
        for (size_t iv_3__k = iv_3__n; iv_3__k-- > 0;) {
            size_t iv_3__e = iv_3__ub[iv_3__k];
            iv_3__data[iv_3__k] = (size_t)(iv_3__rest % iv_3__e);
            iv_3__rest /= iv_3__e;
        }
        ImpArrayRaw iv_3 = IMP_MK_ARRAY(iv_3__n, 1, iv_3__shp, iv_3__data);
        int32_t _4 = ((int32_t *)arr_0.data)[imp_flat_index(arr_0, iv_3)];
        _5__data[iv_3__flat] = _4;
    }
    ImpArrayRaw _5 = IMP_MK_ARRAY(_5__len, iv_3__n, _5__shp, _5__data);
    return _5;
}
"
        );
    }

    #[test]
    fn flat_loop_starts_at_the_lower_bound() {
        let c = c("
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn f(usize[k] lb, usize[k] ub) -> usize { fold(0, +, { @selVxA([0], iv) | lb <= iv < ub }) }
");
        let e = "(iv_7__ub[iv_7__k] > iv_7__lb[iv_7__k] ? iv_7__ub[iv_7__k] - iv_7__lb[iv_7__k] : 0)";
        assert!(c.contains("    size_t *iv_7__lb = (size_t *)lb_0.data;\n"), "{c}");
        assert!(c.contains(&format!("{{ iv_7__count *= {e}; }}\n")), "{c}");
        assert!(c.contains(&format!("size_t iv_7__e = {e};\n")), "{c}");
        assert!(
            c.contains("iv_7__data[iv_7__k] = (size_t)(iv_7__lb[iv_7__k] + iv_7__rest % iv_7__e);\n"),
            "{c}"
        );
    }

    #[test]
    fn inverted_axis_has_extent_zero() {
        let c = c("
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn s(usize[1] lb, usize[1] ub) -> usize { fold(0, +, { 1 | lb <= iv < ub }) }
fn f(usize[k] lb, usize[k] ub) -> usize { fold(0, +, { 1 | lb <= iv < ub }) }
");
        // Per-axis loop: `lb > ub` fails the condition before the first iteration.
        let static_loop = "for (size_t iv_3__i0 = iv_3__lb0; iv_3__i0 < iv_3__ub0; iv_3__i0++) {\n";
        assert!(c.contains(static_loop), "{c}");
        // Flat loop: the extent is clamped, so the count is 0 rather than wrapping around.
        let e = "(iv_7__ub[iv_7__k] > iv_7__lb[iv_7__k] ? iv_7__ub[iv_7__k] - iv_7__lb[iv_7__k] : 0)";
        assert!(c.contains(&format!("{{ iv_7__count *= {e}; }}\n")), "{c}");
    }

    #[test]
    fn empty_index_vector_runs_the_body_once() {
        let c = c("
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn e() -> usize { fold(0, +, { 1 | iv < [] }) }
");
        let start = c.find("size_t IMP_e__void(void) {").expect("e");
        let body = &c[start..];
        assert!(!body.contains("for ("), "{body}");
        assert!(body.contains("    size_t iv_2__shp[1] = { 0 };\n"), "{body}");
        assert!(body.contains("    _4 = IMP_add__usize_0__usize_0(_4, _3);\n"), "{body}");
    }

    #[test]
    fn zero_extent_gives_an_empty_index_space() {
        let c = c("
fn z(usize n) -> usize[n, 0] { { 1 | iv < [n, 0] } }
fn f(usize[d:shp] arr) -> usize[d:shp] { { 1 | iv < shp } }
");
        // Per-axis: the inner loop `i1 < 0` never runs, and the result has length 0.
        assert!(c.contains("    size_t _5__len = iv_3__ub0 * iv_3__ub1;\n"), "{c}");
        assert!(
            c.contains("for (size_t iv_3__i1 = 0; iv_3__i1 < iv_3__ub1; iv_3__i1++) {\n"),
            "{c}"
        );
        // Flat: the count is the product of the extents, so a zero extent makes it 0.
        assert!(c.contains("{ iv_3__count *= iv_3__ub[iv_3__k]; }\n"), "{c}");
        assert!(
            c.contains("for (size_t iv_3__flat = 0; iv_3__flat < iv_3__count; iv_3__flat++) {\n"),
            "{c}"
        );
    }

    #[test]
    fn comprehension_with_lower_bound_has_shape_ub() {
        let c = c("
fn c(usize[2] lb) -> usize[4, 3] { { 1 | lb <= iv < [4, 3] } }
fn f(usize[d:shp] arr, usize[d] lb) -> usize[d:shp] { { 1 | lb <= iv < shp } }
");
        let start = c.find("    size_t _6__len = iv_4__ub0").expect("static length");
        let end = start + c[start..].find("    ImpArrayRaw _6").expect("static result");
        assert_eq!(
            &c[start..end],
            "    size_t _6__len = iv_4__ub0 * iv_4__ub1;
    size_t *_6__shp = IMP_ALLOC_SHAPE_VEC(2);
    _6__shp[0] = iv_4__ub0;
    _6__shp[1] = iv_4__ub1;
    size_t *_6__data = IMP_ALLOC_ZEROED(size_t, _6__len);
    for (size_t iv_4__i0 = iv_4__lb0; iv_4__i0 < iv_4__ub0; iv_4__i0++) {
        for (size_t iv_4__i1 = iv_4__lb1; iv_4__i1 < iv_4__ub1; iv_4__i1++) {
            size_t iv_4__data[2] = { (size_t)iv_4__i0, (size_t)iv_4__i1 };
            size_t iv_4__shp[1] = { 2 };
            ImpArrayRaw iv_4 = IMP_MK_ARRAY(2, 1, iv_4__shp, iv_4__data);
            size_t iv_4__flat = iv_4__i0 * iv_4__ub1 + iv_4__i1 * 1;
            size_t _5 = 1;
            _6__data[iv_4__flat] = _5;
        }
    }
"
        );
        let flat = [
            "{ _6__shp[iv_4__k] = iv_4__ub[iv_4__k]; _6__len *= iv_4__ub[iv_4__k]; }\n",
            "    size_t *_6__data = IMP_ALLOC_ZEROED(size_t, _6__len);\n",
            "{ iv_4__pos = iv_4__pos * iv_4__ub[iv_4__k] + iv_4__data[iv_4__k]; }\n",
            "        _6__data[iv_4__pos] = _5;\n",
        ];
        for line in flat {
            assert!(c.contains(line), "{line}\n{c}");
        }
    }

    /// Compiles `src` to C, links it with a C `main` whose body is `main`, runs it, and returns
    /// its exit status and `stderr`. Needs a C compiler `cc` on the `PATH`.
    fn run_c(test: &str, src: &str, main: &str) -> (std::process::ExitStatus, String) {
        use std::{fs, process::Command};
        let mut d = Driver::new(Ctx::new("IMPtest"), None);
        let out = compile(&mut d, src).unwrap_or_else(|_| panic!("{src} does not compile"));
        let dir = std::env::temp_dir().join(format!("imp_cgc_{}_{test}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("IMPtest.h"), &out.h).unwrap();
        let main = format!("{}\nint main(void) {{\n{main}\n}}\n", out.c);
        fs::write(dir.join("IMPtest.c"), main).unwrap();
        let exe = dir.join("a.out");
        let cc = (Command::new("cc")
            .arg("-o")
            .arg(&exe)
            .arg(dir.join("IMPtest.c"))
            .arg("-I")
            .arg(&dir))
        .output()
        .expect("run cc");
        assert!(cc.status.success(), "{}", String::from_utf8_lossy(&cc.stderr));
        let run = Command::new(&exe).output().expect("run the program");
        fs::remove_dir_all(&dir).unwrap();
        (run.status, String::from_utf8_lossy(&run.stderr).into_owned())
    }

    const BOUNDS: &str = "
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn count(usize[_] lb, usize[_] ub) -> usize { fold(0, add, { 1 | lb <= iv < ub }) }
fn same(usize[k] lb, usize[k] ub) -> usize { fold(0, add, { 1 | lb <= iv < ub }) }
fn fixed(usize[2] lb, usize[2] ub) -> usize { fold(0, add, { 1 | lb <= iv < ub }) }
";

    #[test]
    fn bounds_not_known_equal_in_length_are_checked_at_run_time() {
        let c = c(BOUNDS);
        let check = "    if (lb_0.len != ub_1.len) {
        fprintf(stderr, \"bounds of different lengths in count: lower %zu, upper %zu\\n\", lb_0.len, ub_1.len);
        abort();
    }
";
        assert!(c.contains(check), "{c}");
        // `same` and `fixed` have bounds of one length by their types.
        assert_eq!(c.matches("abort();\n    }").count(), 1, "{c}");
    }

    #[test]
    fn bounds_of_different_lengths_abort_at_run_time() {
        let main = "
    size_t lb[2] = { 0, 0 }, lb_shp[1] = { 2 };
    size_t ub[3] = { 1, 1, 1 }, ub_shp[1] = { 3 };
    IMP_count__usize_X__usize_X(IMP_MK_ARRAY(2, 1, lb_shp, lb), IMP_MK_ARRAY(3, 1, ub_shp, ub));
    return 0;";
        let (status, stderr) = run_c("bounds", BOUNDS, main);
        assert!(!status.success(), "{stderr}");
        assert_eq!(stderr, "bounds of different lengths in count: lower 2, upper 3\n");
    }

    const RANKS: &str = "
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn count(usize[_:_] ub) -> usize { fold(0, add, { 1 | iv < ub }) }
fn count2(usize[d:s] lb, usize[_] ub) -> usize { fold(0, add, { 1 | lb <= iv < ub }) }
";

    #[test]
    fn bounds_not_known_to_be_vectors_are_checked_at_run_time() {
        let c = c(RANKS);
        let check = |b: &str, which: &str, f: &str| {
            format!(
                "    if ({b}.dim != 1) {{
        fprintf(stderr, \"{which} bound of rank %zu in {f}, expected rank 1\\n\", {b}.dim);
        abort();
    }}
"
            )
        };
        assert!(c.contains(&check("ub_0", "upper", "count")), "{c}");
        assert!(c.contains(&check("lb_0", "lower", "count2")), "{c}");
        // `count2`'s `ub` is a vector by its type; its lengths are checked once.
        assert!(!c.contains("upper bound of rank %zu in count2"), "{c}");
    }

    #[test]
    fn bound_that_is_not_a_vector_aborts_at_run_time() {
        let main = "
    size_t ub[4] = { 1, 1, 1, 1 }, ub_shp[2] = { 2, 2 };
    IMP_count__usize_X0_X(IMP_MK_ARRAY(4, 2, ub_shp, ub));
    return 0;";
        let (status, stderr) = run_c("ranks", RANKS, main);
        assert!(!status.success(), "{stderr}");
        assert_eq!(stderr, "upper bound of rank 2 in count, expected rank 1\n");
    }

    #[test]
    fn empty_static_index_vector_gives_the_body_once() {
        let src = "fn seven() -> usize { { 7 | iv < [] } }";
        let c = c(src);
        assert!(c.contains("    size_t _3 = _2;\n    return _3;\n"), "{c}");
        let (status, stderr) = run_c("seven", src, "    return IMP_seven__void() == 7 ? 0 : 1;");
        assert!(status.success(), "{stderr}");
    }

    #[test]
    fn modulo_is_floored() {
        let src = "
fn smod(i32 a, i32 b) -> i32 { @modSxS(a, b) }
fn umod(u32 a, u32 b) -> u32 { @modSxS(a, b) }
";
        let c = c(src);
        // Only the signed `smod` needs the fix-up.
        assert_eq!(c.matches(" < 0))) {").count(), 1, "{c}");
        let main = "
    int32_t s[6][3] = { { 7, 3, 1 }, { -7, 3, 2 }, { 7, -3, -2 }, { -7, -3, -1 }, { 6, 3, 0 }, { -6, 3, 0 } };
    for (int k = 0; k < 6; k++) {
        if (IMP_smod__i32_0__i32_0(s[k][0], s[k][1]) != s[k][2]) { fprintf(stderr, \"case %d\\n\", k); return 1; }
    }
    return IMP_umod__u32_0__u32_0(7, 3) == 1 ? 0 : 2;";
        let (status, stderr) = run_c("mod", src, main);
        assert!(status.success(), "{stderr}");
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
    size_t iv_4__n = shp_2.len;
    size_t *iv_4__ub = (size_t *)shp_2.data;
    size_t iv_4__count = 1;
    for (size_t iv_4__k = 0; iv_4__k < iv_4__n; iv_4__k++) { iv_4__count *= iv_4__ub[iv_4__k]; }
    size_t *iv_4__data = IMP_ALLOC_DATA(size_t, iv_4__n);
    size_t iv_4__shp[1] = { iv_4__n };
    for (size_t iv_4__flat = 0; iv_4__flat < iv_4__count; iv_4__flat++) {
        size_t iv_4__rest = iv_4__flat;
        for (size_t iv_4__k = iv_4__n; iv_4__k-- > 0;) {
            size_t iv_4__e = iv_4__ub[iv_4__k];
            iv_4__data[iv_4__k] = (size_t)(iv_4__rest % iv_4__e);
            iv_4__rest /= iv_4__e;
        }
        ImpArrayRaw iv_4 = IMP_MK_ARRAY(iv_4__n, 1, iv_4__shp, iv_4__data);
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
