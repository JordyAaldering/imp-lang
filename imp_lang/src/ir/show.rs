//! Prints an IR program, for `-b` on the phases that produce one.
//!
//! One `Let` per line, `x#2 = @addSxS(a, _7);`. A variable prints as its source name, as
//! `x#2` for the second variable with the source name `x`, or as `_7` (its `VarId`) for a
//! temporary. The type of a `Let`'s variable, a parameter or a comprehension's index vector
//! follows its name once known (`x#2: i32[n] = ...`, `i32[n] v: i32[5]`, `iv: usize[1] < _5`);
//! a failed typing prints as `<error>`. A callee prints as `add@3` (the UDF `FundefId` 3),
//! `add@wrapper` (the family's dispatch wrapper), or `add?` (not resolved yet). The fundef
//! header names the fundef with its id (`fn add@3(..)`) and lists `pattern_vars` as
//! `name=variable` (`n=n#2`); the body annotations follow the fundef, one `// annotation:` line
//! each. Blocks are laid out as in the AST `show`.
//!
//! `show` never panics on a malformed IR, so `-b` can show what the validator rejects (Q63). An
//! out-of-range id prints as a placeholder: `?v12`, `?fundef7`, `?family3`. In debug builds, a
//! `VarId` owned by another fundef prints as `?v12@fundef1`, whatever its index.

use super::{
    inv::{Annotation, CallTarget, Callee, Inv, TypeState, Typed, Untyped},
    program::{Block, Expr, Fundef, Program, Stmt, Tensor},
    vars::Vars,
};
use crate::{
    ast::show::constant,
    common::{
        index_vec::{FundefId, Idx, VarId},
        ty::ValueType,
    },
};

/// What `show` needs from an invariant's slots.
pub trait ShowInv: Inv + Sized {
    /// The variable's type, or `None` while it is unknown.
    fn var_type(ty: &Self::VarType, names: &Names) -> Option<String>;
    /// `add@3`, `add@wrapper`, or `add?`.
    fn callee(callee: &Self::Callee, p: &Program<Self>) -> String;
    fn annotations(annotations: &Self::Annotations) -> &[Annotation];
}

impl ShowInv for Untyped {
    fn var_type(ty: &TypeState, names: &Names) -> Option<String> {
        match ty {
            TypeState::Unknown => None,
            TypeState::Known(ty) => Some(value_type(ty, names)),
            TypeState::Error => Some("<error>".to_owned()),
        }
    }

    fn callee(callee: &CallTarget, p: &Program<Self>) -> String {
        match &callee.resolved {
            Some(resolved) => resolved_callee(resolved, p),
            None => format!("{}?", callee.name),
        }
    }

    fn annotations(annotations: &Vec<Annotation>) -> &[Annotation] {
        annotations
    }
}

impl ShowInv for Typed {
    fn var_type(ty: &ValueType, names: &Names) -> Option<String> {
        Some(value_type(ty, names))
    }

    fn callee(callee: &Callee, p: &Program<Self>) -> String {
        resolved_callee(callee, p)
    }

    fn annotations(_: &()) -> &[Annotation] {
        &[]
    }
}

fn resolved_callee<I: Inv>(callee: &Callee, p: &Program<I>) -> String {
    match callee {
        Callee::Udf { udf, .. } if udf.index() < p.fundefs.len() => {
            format!("{}@{}", p.fundefs[*udf].name, udf.index())
        }
        Callee::Udf { udf, .. } => format!("?fundef{}", udf.index()),
        Callee::Wrapper(family) => match p.families.get_index(family.index()) {
            Some(((name, _), _)) => format!("{name}@wrapper"),
            None => format!("?family{}", family.index()),
        },
    }
}

fn value_type(ty: &ValueType, names: &Names) -> String {
    match ty {
        ValueType::Array(ty) => ty.map_vars(|v| names.get(*v)).to_string(),
        ValueType::Tuple(types) => {
            let types: Vec<String> = types
                .iter()
                .map(|ty| ty.map_vars(|v| names.get(*v)).to_string())
                .collect();
            format!("({})", types.join(", "))
        }
    }
}

/// The printed name of every variable of one fundef, indexed by `VarId`.
pub struct Names {
    names: Vec<String>,
    #[cfg(debug_assertions)]
    owner: FundefId,
}

impl Names {
    fn new<I: Inv>(fundef: &Fundef<I>) -> Self {
        let mut seen = std::collections::HashMap::new();
        let names = fundef.vars.iter_enumerated().map(|(v, info)| match info.name {
            None => format!("_{}", v.index()),
            Some(name) => {
                let count = seen.entry(name).or_insert(0);
                *count += 1;
                if *count == 1 {
                    name.to_string()
                } else {
                    format!("{name}#{count}")
                }
            }
        });
        Names {
            names: names.collect(),
            #[cfg(debug_assertions)]
            owner: fundef.vars.owner(),
        }
    }

    /// `v`'s name, or a placeholder if `v` is not a variable of this fundef.
    pub fn get(&self, v: VarId) -> String {
        #[cfg(debug_assertions)]
        if v.owner() != self.owner {
            return format!("?v{}@fundef{}", v.index(), v.owner().index());
        }
        match self.names.get(v.index()) {
            Some(name) => name.clone(),
            None => format!("?v{}", v.index()),
        }
    }
}

pub fn show<I: ShowInv>(p: &Program<I>) -> String {
    let mut out = String::new();
    for (id, fundef) in p.fundefs.iter_enumerated() {
        if id.index() > 0 {
            out.push('\n');
        }
        let mut printer = Printer {
            p,
            vars: &fundef.vars,
            names: Names::new(fundef),
            out: String::new(),
            depth: 0,
        };
        printer.fundef(id, fundef);
        out.push_str(&printer.out);
    }
    out
}

struct Printer<'a, I: ShowInv> {
    p: &'a Program<I>,
    vars: &'a Vars<I>,
    names: Names,
    out: String,
    depth: usize,
}

impl<I: ShowInv> Printer<'_, I> {
    fn write(&mut self, s: &str) {
        self.out.push_str(s);
    }

    fn indent(&mut self) {
        self.out.push_str(&"    ".repeat(self.depth));
    }

    fn var(&self, v: VarId) -> String {
        self.names.get(v)
    }

    /// `v`'s name, followed by its type once known.
    fn typed_var(&self, v: VarId) -> String {
        let ty = self.vars.get(v).and_then(|info| I::var_type(&info.ty, &self.names));
        match ty {
            Some(ty) => format!("{}: {ty}", self.var(v)),
            None => self.var(v),
        }
    }

    fn vars(&self, vs: &[VarId]) -> String {
        vs.iter().map(|v| self.var(*v)).collect::<Vec<_>>().join(", ")
    }

    fn fundef(&mut self, id: FundefId, fundef: &Fundef<I>) {
        let params: Vec<String> = fundef
            .params
            .iter()
            .map(|param| format!("{} {}", param.ty.map_vars(|v| self.var(*v)), self.typed_var(param.var)))
            .collect();
        let ret = value_type(&fundef.ret, &self.names);
        self.write(&format!(
            "fn {}@{}({}) -> {ret} {{",
            fundef.name,
            id.index(),
            params.join(", ")
        ));
        if !fundef.pattern_vars.is_empty() {
            let pattern_vars: Vec<String> = fundef
                .pattern_vars
                .iter()
                .map(|(name, v)| format!("{name}={}", self.var(*v)))
                .collect();
            self.write(&format!("  // pattern vars: {}", pattern_vars.join(", ")));
        }
        self.write("\n");
        self.depth += 1;
        for stmt in &fundef.body.stmts {
            self.stmt(stmt);
        }
        self.indent();
        self.write(&format!("{}\n", self.var(fundef.body.ret)));
        self.depth -= 1;
        self.write("}\n");
        for annotation in I::annotations(&fundef.annotations) {
            let ty = annotation.ty.to_string();
            self.write(&format!("// annotation: {}: {ty}\n", self.var(annotation.var)));
        }
    }

    fn stmt(&mut self, stmt: &Stmt<I>) {
        self.indent();
        match stmt {
            Stmt::Let { lhs, rhs, .. } => {
                self.write(&format!("{} = ", self.typed_var(*lhs)));
                self.expr(rhs);
                self.write(";\n");
            }
            Stmt::DebugPrint { var, .. } => self.write(&format!("debug_print({});\n", self.var(*var))),
        }
    }

    /// The inside of a `{ .. }` block, without the closing part: ` x` on one line when there
    /// are no statements, otherwise the statements and the result on indented lines.
    fn block(&mut self, block: &Block<I>) {
        if block.stmts.is_empty() {
            self.write(" ");
        } else {
            self.write("\n");
            self.depth += 1;
            for stmt in &block.stmts {
                self.stmt(stmt);
            }
            self.indent();
        }
        self.write(&self.var(block.ret));
        if !block.stmts.is_empty() {
            self.depth -= 1;
        }
    }

    /// Closes a block opened with [`Printer::block`] by `}`, on its own line if it had statements.
    fn close_block(&mut self, block: &Block<I>) {
        if block.stmts.is_empty() {
            self.write(" }");
        } else {
            self.write("\n");
            self.indent();
            self.write("}");
        }
    }

    fn expr(&mut self, expr: &Expr<I>) {
        match expr {
            Expr::Cond { cond, then, els } => {
                self.write(&format!("if {} {{", self.var(*cond)));
                self.block(then);
                self.close_block(then);
                self.write(" else {");
                self.block(els);
                self.close_block(els);
            }
            Expr::Call { callee, args } => {
                let callee = I::callee(callee, self.p);
                self.write(&format!("{callee}({})", self.vars(args)));
            }
            Expr::Prf(prf) => {
                let args: Vec<VarId> = prf.operands().copied().collect();
                self.write(&format!("{}({})", prf.nameof(), self.vars(&args)));
            }
            Expr::Tensor(tensor) => self.tensor(tensor),
            Expr::Fold(fold) => {
                let callee = I::callee(&fold.fun.callee, self.p);
                let args: Vec<String> = fold
                    .fun
                    .args
                    .iter()
                    .map(|arg| arg.map_or("_".to_owned(), |arg| self.var(arg)))
                    .collect();
                self.write(&format!(
                    "fold({}, {callee}({}), {})",
                    self.var(fold.neutral),
                    args.join(", "),
                    self.var(fold.arr)
                ));
            }
            Expr::Array(elems) => self.write(&format!("[{}]", self.vars(elems))),
            Expr::Const(c) => self.write(&constant(c)),
            Expr::Tuple(elems) => self.write(&format!("({})", self.vars(elems))),
            Expr::Proj { tuple, index } => self.write(&format!("{}.{index}", self.var(*tuple))),
        }
    }

    fn tensor(&mut self, tensor: &Tensor<I>) {
        self.write("{");
        self.block(&tensor.body);
        if tensor.body.stmts.is_empty() {
            self.write(" | ");
        } else {
            self.write("\n");
            self.indent();
            self.write("| ");
        }
        if let Some(lb) = tensor.lb {
            self.write(&format!("{} <= ", self.var(lb)));
        }
        self.write(&format!("{} < {} }}", self.typed_var(tensor.iv), self.var(tensor.ub)));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use indexmap::IndexMap;

    use super::*;
    use crate::{
        common::{
            constval::Const,
            index_vec::{FamilyId, IndexVec},
            prf::Prf,
            span::Span,
            symbol::Symbol,
            ty::{AxisPattern, BaseType, Extent, Type},
        },
        ir::{Fold, FoldFun, Param, VarKind, each_fundef_mut, fundef_mut::FundefMut},
    };

    fn sym(s: &str) -> Symbol {
        Symbol::intern(s)
    }

    fn vector<N>(extent: Extent<N>) -> Type<N> {
        Type::new(BaseType::I32, vec![AxisPattern::Extent(extent)])
    }

    fn call(name: &str, resolved: Option<Callee>, args: Vec<VarId>) -> Expr<Untyped> {
        let callee = CallTarget {
            name: sym(name),
            resolved,
        };
        Expr::Call { callee, args }
    }

    /// Builds `Let`s on `lhs` variables of one fundef.
    struct Body {
        vars: Vars<Untyped>,
        stmts: Vec<Stmt<Untyped>>,
    }

    impl Body {
        fn new(id: usize) -> Self {
            Body {
                vars: Vars::new(FundefId::new(id)),
                stmts: Vec::new(),
            }
        }

        fn var(&mut self, name: Option<&str>, kind: VarKind) -> VarId {
            self.vars.fresh(name.map(sym), kind, Span::default())
        }

        fn let_(&mut self, name: Option<&str>, rhs: Expr<Untyped>) -> VarId {
            let lhs = self.var(name, VarKind::Local);
            self.stmts.push(Stmt::Let {
                lhs,
                rhs,
                span: Span::default(),
            });
            lhs
        }

        /// Takes the statements built so far, as a block returning `ret`.
        fn block(&mut self, ret: VarId) -> Block<Untyped> {
            Block {
                stmts: std::mem::take(&mut self.stmts),
                ret,
            }
        }
    }

    /// `f@0` has a prelude defining `n`, a comprehension, a resolved and an unresolved call, a
    /// debug print, a tuple and a projection, and an annotation; `sum@1` has a comprehension
    /// with a lower bound, a fold of it through a dispatch wrapper and a conditional; `add@2` is
    /// the UDF of that wrapper's family.
    pub(crate) fn sample() -> Program<Untyped> {
        let sum_family = FamilyId::new(0);
        let add_family = FamilyId::new(1);

        let mut b = Body::new(0);
        let v = b.var(Some("v"), VarKind::Param(0));
        let zero = b.let_(None, Expr::Const(Const::Usize(0)));
        let idx = b.let_(None, Expr::Array(vec![zero]));
        let shape = b.let_(None, Expr::Prf(Prf::ShapeA(v)));
        let n = b.let_(Some("n"), Expr::Prf(Prf::SelVxA(idx, shape)));
        let ub = b.let_(None, Expr::Array(vec![n]));
        let prelude = std::mem::take(&mut b.stmts);
        let iv = b.var(Some("iv"), VarKind::IndexVar);
        let x = b.let_(Some("x"), Expr::Prf(Prf::SelVxA(iv, v)));
        let x2 = b.let_(Some("x"), call("inc", None, vec![x]));
        let tensor_body = b.block(x2);
        b.stmts = prelude;
        let w = b.let_(
            Some("w"),
            Expr::Tensor(Tensor {
                iv,
                lb: None,
                ub,
                body: tensor_body,
            }),
        );
        let udf = Callee::Udf {
            family: sum_family,
            udf: FundefId::new(1),
        };
        let s = b.let_(Some("s"), call("sum", Some(udf), vec![w]));
        b.vars[s].ty = TypeState::Error;
        b.stmts.push(Stmt::DebugPrint {
            var: s,
            span: Span::default(),
        });
        let t = b.let_(Some("t"), Expr::Tuple(vec![w, s]));
        b.let_(Some("a"), Expr::Proj { tuple: t, index: 0 });
        let f = Fundef {
            name: sym("f"),
            params: vec![Param {
                var: v,
                ty: vector(Extent::Var(n)),
                span: Span::default(),
            }],
            ret: ValueType::Tuple(vec![vector(Extent::Var(n)), Type::scalar(BaseType::I32)]),
            ret_span: Span::default(),
            pattern_vars: IndexMap::from([(sym("n"), n)]),
            annotations: vec![Annotation {
                var: w,
                ty: vector(Extent::Any),
                span: Span::default(),
            }],
            body: b.block(t),
            vars: b.vars,
            span: Span::default(),
        };

        let mut b = Body::new(1);
        let x = b.var(Some("x"), VarKind::Param(0));
        let zero = b.let_(None, Expr::Const(Const::I32(0)));
        let lb_zero = b.let_(None, Expr::Const(Const::Usize(0)));
        let lb = b.let_(None, Expr::Array(vec![lb_zero]));
        let shape = b.let_(None, Expr::Prf(Prf::ShapeA(x)));
        let iv = b.var(Some("iv"), VarKind::IndexVar);
        let outer = std::mem::take(&mut b.stmts);
        let elem = b.let_(Some("e"), Expr::Prf(Prf::SelVxA(iv, x)));
        let tensor_body = b.block(elem);
        b.stmts = outer;
        let s = b.let_(
            Some("s"),
            Expr::Tensor(Tensor {
                iv,
                lb: Some(lb),
                ub: shape,
                body: tensor_body,
            }),
        );
        let fold = Fold {
            neutral: zero,
            fun: FoldFun {
                callee: CallTarget {
                    name: sym("add"),
                    resolved: Some(Callee::Wrapper(add_family)),
                },
                args: vec![None, None],
            },
            arr: s,
        };
        let r = b.let_(Some("r"), Expr::Fold(fold));
        let c = b.let_(Some("c"), Expr::Prf(Prf::EqSxS(zero, zero)));
        let then = Block { stmts: vec![], ret: r };
        let els = Block {
            stmts: vec![],
            ret: zero,
        };
        let y = b.let_(Some("y"), Expr::Cond { cond: c, then, els });
        let sum = Fundef {
            name: sym("sum"),
            params: vec![Param {
                var: x,
                ty: vector(Extent::Any),
                span: Span::default(),
            }],
            ret: ValueType::Array(Type::scalar(BaseType::I32)),
            ret_span: Span::default(),
            pattern_vars: IndexMap::new(),
            annotations: vec![],
            body: b.block(y),
            vars: b.vars,
            span: Span::default(),
        };

        let mut b = Body::new(2);
        let x = b.var(Some("x"), VarKind::Param(0));
        let y = b.var(Some("y"), VarKind::Param(1));
        let r = b.let_(Some("r"), Expr::Prf(Prf::AddSxS(x, y)));
        let param = |var| Param {
            var,
            ty: Type::scalar(BaseType::I32),
            span: Span::default(),
        };
        let add = Fundef {
            name: sym("add"),
            params: vec![param(x), param(y)],
            ret: ValueType::Array(Type::scalar(BaseType::I32)),
            ret_span: Span::default(),
            pattern_vars: IndexMap::new(),
            annotations: vec![],
            body: b.block(r),
            vars: b.vars,
            span: Span::default(),
        };

        let mut fundefs = IndexVec::new();
        fundefs.push(f);
        let sum_id = fundefs.push(sum);
        let add_id = fundefs.push(add);
        let families = IndexMap::from([
            ((sym("sum"), vec![BaseType::I32]), vec![sum_id]),
            ((sym("add"), vec![BaseType::I32, BaseType::I32]), vec![add_id]),
        ]);
        Program { fundefs, families }
    }

    #[test]
    fn show_after_each_fundef_mut() {
        let mut p = sample();
        // Gives every fundef's result its declared type, and counts the parameters.
        let counts = each_fundef_mut(&mut p, |f: FundefMut<'_, Untyped>| {
            f.vars[f.body.ret].ty = TypeState::Known(f.ret.clone());
            f.params.len()
        });
        assert_eq!(counts.iter().copied().collect::<Vec<_>>(), [1, 1, 2]);
        let expected = "\
fn f@0(i32[n] v) -> (i32[n], i32) {  // pattern vars: n=n
    _1 = 0;
    _2 = [_1];
    _3 = @shapeA(v);
    n = @selVxA(_2, _3);
    _5 = [n];
    w = {
        x = @selVxA(iv, v);
        x#2 = inc?(x);
        x#2
    | iv < _5 };
    s: <error> = sum@1(w);
    debug_print(s);
    t: (i32[n], i32) = (w, s);
    a = t.0;
    t
}
// annotation: w: i32[_]

fn sum@1(i32[_] x) -> i32 {
    _1 = 0i32;
    _2 = 0;
    _3 = [_2];
    _4 = @shapeA(x);
    s = {
        e = @selVxA(iv, x);
        e
    | _3 <= iv < _4 };
    r = fold(_1, add@wrapper(_, _), s);
    c = @eqSxS(_1, _1);
    y: i32 = if c { r } else { _1 };
    y
}

fn add@2(i32 x, i32 y) -> i32 {
    r: i32 = @addSxS(x, y);
    r
}
";
        assert_eq!(show(&p), expected);
    }

    #[test]
    fn show_typed_prints_every_type() {
        let mut vars = Vars::<Typed>::new(FundefId::new(0));
        let i32_ = || ValueType::Array(Type::scalar(BaseType::I32));
        let x = vars.fresh_typed(Some(sym("x")), VarKind::Param(0), Span::default(), i32_());
        let y = vars.fresh_typed(Some(sym("x")), VarKind::Local, Span::default(), i32_());
        let id = FundefId::new(0);
        let body = Block {
            stmts: vec![Stmt::Let {
                lhs: y,
                rhs: Expr::Call {
                    callee: Callee::Udf {
                        family: FamilyId::new(0),
                        udf: id,
                    },
                    args: vec![x],
                },
                span: Span::default(),
            }],
            ret: y,
        };
        let mut fundefs = IndexVec::new();
        fundefs.push(Fundef {
            name: sym("g"),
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
            body,
            span: Span::default(),
        });
        let families = IndexMap::from([((sym("g"), vec![BaseType::I32]), vec![id])]);
        let p = Program::<Typed> { fundefs, families };
        assert_eq!(
            show(&p),
            "fn g@0(i32 x: i32) -> i32 {\n    x#2: i32 = g@0(x);\n    x#2\n}\n"
        );
    }

    /// A program with the one fundef `f@0` of type `i32 -> i32`, from `b`.
    fn single(b: Body, params: Vec<VarId>, pattern_vars: IndexMap<Symbol, VarId>, ret: VarId) -> Program<Untyped> {
        let params = params
            .into_iter()
            .map(|var| Param {
                var,
                ty: Type::scalar(BaseType::I32),
                span: Span::default(),
            })
            .collect();
        let mut fundefs = IndexVec::new();
        fundefs.push(Fundef {
            name: sym("f"),
            params,
            ret: ValueType::Array(Type::scalar(BaseType::I32)),
            ret_span: Span::default(),
            vars: b.vars,
            pattern_vars,
            annotations: vec![],
            body: Block { stmts: b.stmts, ret },
            span: Span::default(),
        });
        Program {
            fundefs,
            families: IndexMap::new(),
        }
    }

    #[test]
    fn show_header_prints_the_pattern_var_map() {
        let mut b = Body::new(0);
        b.var(Some("n"), VarKind::Param(0));
        let n2 = b.let_(Some("n"), Expr::Const(Const::Usize(1)));
        let p = single(b, vec![], IndexMap::from([(sym("n"), n2), (sym("m"), n2)]), n2);
        assert!(show(&p).starts_with("fn f@0() -> i32 {  // pattern vars: n=n#2, m=n#2\n"));
    }

    #[test]
    fn show_prints_placeholders_for_bad_ids() {
        let mut b = Body::new(0);
        let x = b.var(Some("x"), VarKind::Param(0));
        let stray = VarId::new(12, FundefId::new(0));
        let foreign = VarId::new(0, FundefId::new(1));
        let bad_udf = Callee::Udf {
            family: FamilyId::new(0),
            udf: FundefId::new(7),
        };
        b.let_(Some("a"), call("g", Some(bad_udf), vec![stray]));
        b.let_(
            Some("b"),
            call("h", Some(Callee::Wrapper(FamilyId::new(3))), vec![foreign]),
        );
        b.stmts.push(Stmt::Let {
            lhs: stray,
            rhs: Expr::Tuple(vec![x]),
            span: Span::default(),
        });
        let p = single(b, vec![x], IndexMap::new(), stray);
        // A `VarId` owned by another fundef is only detectable in debug builds.
        let foreign = if cfg!(debug_assertions) { "?v0@fundef1" } else { "x" };
        let expected = format!(
            "\
fn f@0(i32 x) -> i32 {{
    a = ?fundef7(?v12);
    b = ?family3({foreign});
    ?v12 = (x);
    ?v12
}}
"
        );
        assert_eq!(show(&p), expected);
    }

    #[test]
    fn show_typed_prints_param_and_index_var_types() {
        let mut vars = Vars::<Typed>::new(FundefId::new(0));
        let vector = |n| ValueType::Array(Type::new(BaseType::Usize, vec![AxisPattern::Extent(Extent::Const(n))]));
        let x = vars.fresh_typed(Some(sym("x")), VarKind::Param(0), Span::default(), vector(3));
        let ub = vars.fresh_typed(None, VarKind::Local, Span::default(), vector(1));
        let iv = vars.fresh_typed(Some(sym("iv")), VarKind::IndexVar, Span::default(), vector(1));
        let w = vars.fresh_typed(Some(sym("w")), VarKind::Local, Span::default(), vector(3));
        let tensor = Tensor {
            iv,
            lb: None,
            ub,
            body: Block { stmts: vec![], ret: x },
        };
        let let_ = |lhs, rhs| Stmt::Let {
            lhs,
            rhs,
            span: Span::default(),
        };
        let body = Block {
            stmts: vec![let_(ub, Expr::Prf(Prf::ShapeA(x))), let_(w, Expr::Tensor(tensor))],
            ret: w,
        };
        let mut fundefs = IndexVec::new();
        fundefs.push(Fundef {
            name: sym("g"),
            params: vec![Param {
                var: x,
                ty: Type::new(BaseType::Usize, vec![AxisPattern::Extent(Extent::Any)]),
                span: Span::default(),
            }],
            ret: vector(3),
            ret_span: Span::default(),
            vars,
            pattern_vars: IndexMap::new(),
            annotations: (),
            body,
            span: Span::default(),
        });
        let p = Program::<Typed> {
            fundefs,
            families: IndexMap::new(),
        };
        let expected = "\
fn g@0(usize[_] x: usize[3]) -> usize[3] {
    _1: usize[1] = @shapeA(x);
    w: usize[3] = { x | iv: usize[1] < _1 };
    w
}
";
        assert_eq!(show(&p), expected);
    }
}
