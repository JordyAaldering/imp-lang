//! The printers for `-b`: `show` for the flat form and `show_parse` for the parse form.
//!
//! `show` prints a flat-form program, for `-b` on the phases that produce one. One `Let` per line,
//! `x#2 = @addSxS(a, _7);`. A variable prints as its source name, as `x#2` for the second
//! variable with the source name `x`, or as `_7` (its `VarId`) for a temporary. The type of a
//! `Let`'s variable, a parameter or a comprehension's index vector
//! follows its name once known (`x#2: i32[n] = ...`, `i32[n] v: i32[5]`, `(iv: usize[1]) < _5`);
//! a failed typing prints as `<error>`. A callee prints as `add@3` (the UDF `FundefId` 3),
//! `add@wrapper` (the family's dispatch wrapper), or `add?` (not resolved yet). The fundef
//! header names the fundef with its id (`fn add@3(..)`) and lists `pattern_vars` as
//! `name=variable` (`n=n#2`); the body annotations follow the fundef, one `// annotation:` line
//! each. Blocks are laid out as in `show_parse`.
//!
//! `show` never panics on a malformed program, so `-b` can show what the validator rejects (Q63).
//! An out-of-range id prints as a placeholder: `?v12`, `?fundef7`, `?family3`. In debug builds, a
//! `VarId` owned by another fundef prints as `?v12@fundef1`, whatever its index.
//!
//! `show` builds one `Printer` per fundef and calls `Fundef::show`. Every node prints itself
//! (`Node::show`, in its node file) through the `Printer`'s methods; the `Printer` only holds
//! the output, the depth and the names.
//!
//! `show_parse` prints an AST as IMP-like source, for `-b` on the phases that produce one.
//! Calls are printed by name (`add(a, b)`, not `a + b`), constants with their type suffix
//! except `usize` and `bool` (`0i32`, `0`), annotations in the `let` syntax (`let i32 a = x;`),
//! a tuple as `(x, y)` and a projection as `t.0` (Q76), and a non-empty shape prelude as a
//! `// prelude` block before a `// body` block. A tuple pattern prints as written
//! (`let (a, i32 b) = e;`). A projection's operand is parenthesised unless it is a name, a call
//! or a tuple, so the text parses back (`(t.0).1`, not `t.0.1`, which lexes `0.1` as a real). A block without
//! statements stays on one line. Otherwise the statements are indented and the closing `}` gets its
//! own line. A comprehension prints as `[e : iv < n]` when it has one partition without
//! statements, and otherwise with `[` and `]` on their own lines and one partition (statements,
//! then `result : range`) per level-deeper line.
//!
//! `show_parse` calls `ParseFundef::show` with one `ParsePrinter`. As in the flat form, every
//! node prints itself (`ParseNode::show`) through the `ParsePrinter`'s methods.

use super::{
    inv::{Annotation, CallTarget, Callee, Inv, TypeState, Typed, Untyped},
    node::{Block, Fundef, ParseBlock, ParseExpr, ParseNode, ParseProgram, ParseType, Program},
    vars::Vars,
};
use crate::common::{
    index_vec::{FundefId, Idx, VarId},
    symbol::Symbol,
    ty::ValueType,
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
        let names = fundef
            .vars
            .iter_enumerated()
            .map(|(v, info)| match info.name {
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
        fundef.show(id, &mut printer);
        out.push_str(&printer.out);
    }
    out
}

/// Runs `f` on a printer for the fundef `id` of `p`, and returns what it printed.
#[cfg(test)]
pub(crate) fn show_with<I: ShowInv>(
    p: &Program<I>,
    id: FundefId,
    f: impl FnOnce(&mut Printer<'_, I>),
) -> String {
    let fundef = &p.fundefs[id];
    let mut printer = Printer {
        p,
        vars: &fundef.vars,
        names: Names::new(fundef),
        out: String::new(),
        depth: 0,
    };
    f(&mut printer);
    printer.out
}

/// The state of `show` for one fundef. Node files print through its methods (Q4).
pub(crate) struct Printer<'a, I: ShowInv> {
    p: &'a Program<I>,
    vars: &'a Vars<I>,
    names: Names,
    out: String,
    depth: usize,
}

impl<I: ShowInv> Printer<'_, I> {
    pub(crate) fn write(&mut self, s: &str) {
        self.out.push_str(s);
    }

    /// Indents a new line to the current depth.
    pub(crate) fn indent(&mut self) {
        self.out.push_str(&"    ".repeat(self.depth));
    }

    /// Runs `f` one level deeper.
    pub(crate) fn nested(&mut self, f: impl FnOnce(&mut Self)) {
        self.depth += 1;
        f(self);
        self.depth -= 1;
    }

    pub(crate) fn var(&self, v: VarId) -> String {
        self.names.get(v)
    }

    /// `v`'s name, followed by its type once known.
    pub(crate) fn typed_var(&self, v: VarId) -> String {
        let ty = self
            .vars
            .get(v)
            .and_then(|info| I::var_type(&info.ty, &self.names));
        match ty {
            Some(ty) => format!("{}: {ty}", self.var(v)),
            None => self.var(v),
        }
    }

    /// The names of `vs`, comma-separated.
    pub(crate) fn vars(&self, vs: &[VarId]) -> String {
        vs.iter()
            .map(|v| self.var(*v))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(crate) fn value_type(&self, ty: &ValueType) -> String {
        value_type(ty, &self.names)
    }

    /// `add@3`, `add@wrapper`, or `add?`.
    pub(crate) fn callee(&self, callee: &I::Callee) -> String {
        I::callee(callee, self.p)
    }

    /// Closes a block printed with `Block::show` by `}`, on its own line if it had statements.
    pub(crate) fn close_block(&mut self, block: &Block<I>) {
        if block.stmts.is_empty() {
            self.write(" }");
        } else {
            self.write("\n");
            self.indent();
            self.write("}");
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use indexmap::IndexMap;

    use super::*;
    use crate::{
        ast::{
            AnnotationKind, Array, Call, Closure, Cond, Const, DebugPrint, Expr, Fold, FundefMut,
            Let, Param, Partition, Prf, Proj, Stmt, Tensor, Tuple, VarKind, each_fundef_mut,
        },
        common::{
            index_vec::{FamilyId, IndexVec},
            span::Span,
            symbol::Symbol,
            ty::{AxisPattern, BaseType, Extent, Type},
        },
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
        Expr::Call(Call { callee, args })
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
            self.stmts.push(Stmt::Let(Let {
                lhs,
                rhs,
                span: Span::default(),
            }));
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
        let idx = b.let_(None, Expr::Array(Array { elems: vec![zero] }));
        let shape = b.let_(None, Expr::Prf(Prf::ShapeA(v)));
        let n = b.let_(Some("n"), Expr::Prf(Prf::SelVxA(idx, shape)));
        let ub = b.let_(None, Expr::Array(Array { elems: vec![n] }));
        let prelude = std::mem::take(&mut b.stmts);
        let iv = b.var(Some("iv"), VarKind::IndexVar);
        let x = b.let_(Some("x"), Expr::Prf(Prf::SelVxA(iv, v)));
        let x2 = b.let_(Some("x"), call("inc", None, vec![x]));
        let tensor_body = b.block(x2);
        b.stmts = prelude;
        let w = b.let_(
            Some("w"),
            Expr::Tensor(Tensor {
                parts: vec![Partition {
                    iv,
                    lb: None,
                    ub,
                    body: tensor_body,
                }],
            }),
        );
        let udf = Callee::Udf {
            family: sum_family,
            udf: FundefId::new(1),
        };
        let s = b.let_(Some("s"), call("sum", Some(udf), vec![w]));
        b.vars[s].ty = TypeState::Error;
        b.stmts.push(Stmt::DebugPrint(DebugPrint {
            var: s,
            span: Span::default(),
        }));
        let t = b.let_(Some("t"), Expr::Tuple(Tuple { elems: vec![w, s] }));
        b.let_(Some("a"), Expr::Proj(Proj { tuple: t, index: 0 }));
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
                kind: AnnotationKind::Type(vector(Extent::Any)),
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
        let lb = b.let_(
            None,
            Expr::Array(Array {
                elems: vec![lb_zero],
            }),
        );
        let shape = b.let_(None, Expr::Prf(Prf::ShapeA(x)));
        let iv = b.var(Some("iv"), VarKind::IndexVar);
        let outer = std::mem::take(&mut b.stmts);
        let elem = b.let_(Some("e"), Expr::Prf(Prf::SelVxA(iv, x)));
        let tensor_body = b.block(elem);
        b.stmts = outer;
        let s = b.let_(
            Some("s"),
            Expr::Tensor(Tensor {
                parts: vec![Partition {
                    iv,
                    lb: Some(lb),
                    ub: shape,
                    body: tensor_body,
                }],
            }),
        );
        let (acc, cell) = (
            b.var(Some("acc"), VarKind::ClosureParam),
            b.var(Some("cell"), VarKind::ClosureParam),
        );
        let outer = std::mem::take(&mut b.stmts);
        let sum = b.let_(
            Some("sum"),
            call("add", Some(Callee::Wrapper(add_family)), vec![acc, cell]),
        );
        let fun = Closure {
            params: vec![acc, cell],
            body: b.block(sum),
        };
        b.stmts = outer;
        let fold = Fold {
            neutral: zero,
            fun,
            arr: s,
        };
        let r = b.let_(Some("r"), Expr::Fold(fold));
        let c = b.let_(Some("c"), Expr::Prf(Prf::EqSxS(zero, zero)));
        let then = Block {
            stmts: vec![],
            ret: r,
        };
        let els = Block {
            stmts: vec![],
            ret: zero,
        };
        let y = b.let_(Some("y"), Expr::Cond(Cond { cond: c, then, els }));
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
            (
                (sym("add"), vec![BaseType::I32, BaseType::I32]),
                vec![add_id],
            ),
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
    w = [
        x = @selVxA(iv, v);
        x#2 = inc?(x);
        x#2 : iv < _5
    ];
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
    s = [
        e = @selVxA(iv, x);
        e : _3 <= iv < _4
    ];
    r = fold(_1, |acc, cell| {
        sum = add@wrapper(acc, cell);
        sum
    }, s);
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
            stmts: vec![Stmt::Let(Let {
                lhs: y,
                rhs: Expr::Call(Call {
                    callee: Callee::Udf {
                        family: FamilyId::new(0),
                        udf: id,
                    },
                    args: vec![x],
                }),
                span: Span::default(),
            })],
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
    fn single(
        b: Body,
        params: Vec<VarId>,
        pattern_vars: IndexMap<Symbol, VarId>,
        ret: VarId,
    ) -> Program<Untyped> {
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
            body: Block {
                stmts: b.stmts,
                ret,
            },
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
        let p = single(
            b,
            vec![],
            IndexMap::from([(sym("n"), n2), (sym("m"), n2)]),
            n2,
        );
        assert!(show(&p).starts_with("fn f@0() -> i32 {  // pattern vars: n=n#2, m=n#2\n"));
    }

    /// A fundef body puts its `ret` on its own line even without statements (Decision 7).
    #[test]
    fn show_empty_fundef_body() {
        let mut b = Body::new(0);
        let x = b.var(Some("x"), VarKind::Param(0));
        let p = single(b, vec![x], IndexMap::new(), x);
        assert_eq!(show(&p), "fn f@0(i32 x) -> i32 {\n    x\n}\n");
    }

    /// A nested block with statements is one level deeper than its parent; an empty one stays
    /// on the line of its braces.
    #[test]
    fn show_nested_blocks_indent_per_level() {
        let mut b = Body::new(0);
        let c = b.var(Some("c"), VarKind::Param(0));
        let empty = Block {
            stmts: vec![],
            ret: c,
        };
        let x = b.let_(Some("x"), Expr::Prf(Prf::NegS(c)));
        let then = b.block(x);
        let cond = Cond {
            cond: c,
            then,
            els: empty.clone(),
        };
        let y = b.let_(Some("y"), Expr::Cond(cond));
        let then = b.block(y);
        let cond = Cond {
            cond: c,
            then,
            els: empty,
        };
        let z = b.let_(Some("z"), Expr::Cond(cond));
        let p = single(b, vec![c], IndexMap::new(), z);
        let expected = "\
fn f@0(i32 c) -> i32 {
    z = if c {
        y = if c {
            x = @negS(c);
            x
        } else { c };
        y
    } else { c };
    z
}
";
        assert_eq!(show(&p), expected);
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
        b.stmts.push(Stmt::Let(Let {
            lhs: stray,
            rhs: Expr::Tuple(Tuple { elems: vec![x] }),
            span: Span::default(),
        }));
        let p = single(b, vec![x], IndexMap::new(), stray);
        // A `VarId` owned by another fundef is only detectable in debug builds.
        let foreign = if cfg!(debug_assertions) {
            "?v0@fundef1"
        } else {
            "x"
        };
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
        let vector = |n| {
            ValueType::Array(Type::new(
                BaseType::Usize,
                vec![AxisPattern::Extent(Extent::Const(n))],
            ))
        };
        let x = vars.fresh_typed(
            Some(sym("x")),
            VarKind::Param(0),
            Span::default(),
            vector(3),
        );
        let ub = vars.fresh_typed(None, VarKind::Local, Span::default(), vector(1));
        let iv = vars.fresh_typed(
            Some(sym("iv")),
            VarKind::IndexVar,
            Span::default(),
            vector(1),
        );
        let w = vars.fresh_typed(Some(sym("w")), VarKind::Local, Span::default(), vector(3));
        let tensor = Tensor {
            parts: vec![Partition {
                iv,
                lb: None,
                ub,
                body: Block {
                    stmts: vec![],
                    ret: x,
                },
            }],
        };
        let let_ = |lhs, rhs| {
            Stmt::Let(Let {
                lhs,
                rhs,
                span: Span::default(),
            })
        };
        let body = Block {
            stmts: vec![
                let_(ub, Expr::Prf(Prf::ShapeA(x))),
                let_(w, Expr::Tensor(tensor)),
            ],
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
    w: usize[3] = [x : (iv: usize[1]) < _1];
    w
}
";
        assert_eq!(show(&p), expected);
    }

    /// Two partitions (D9): `;` and a newline after the first, the later one a level deeper,
    /// starting after the `;` when its body has statements; each `iv` with its own type.
    #[test]
    fn show_typed_prints_several_partitions() {
        let mut vars = Vars::<Typed>::new(FundefId::new(0));
        let vector = |extent| {
            ValueType::Array(Type::new(
                BaseType::Usize,
                vec![AxisPattern::Extent(extent)],
            ))
        };
        let mut fresh = |name: Option<&str>, kind, extent| {
            vars.fresh_typed(name.map(sym), kind, Span::default(), vector(extent))
        };
        let x = fresh(Some("x"), VarKind::Param(0), Extent::Const(3));
        let bound = fresh(None, VarKind::Local, Extent::Const(1));
        let i = fresh(Some("i"), VarKind::IndexVar, Extent::Const(1));
        let ub = fresh(None, VarKind::Local, Extent::Any);
        let j = fresh(Some("j"), VarKind::IndexVar, Extent::Any);
        let y = fresh(Some("y"), VarKind::Local, Extent::Const(3));
        let w = fresh(Some("w"), VarKind::Local, Extent::Const(3));
        let let_ = |lhs, rhs| {
            Stmt::Let(Let {
                lhs,
                rhs,
                span: Span::default(),
            })
        };
        let tensor = Tensor {
            parts: vec![
                Partition {
                    iv: i,
                    lb: Some(bound),
                    ub: bound,
                    body: Block {
                        stmts: vec![],
                        ret: x,
                    },
                },
                Partition {
                    iv: j,
                    lb: None,
                    ub,
                    body: Block {
                        stmts: vec![let_(y, Expr::Prf(Prf::ShapeA(x)))],
                        ret: y,
                    },
                },
            ],
        };
        let body = Block {
            stmts: vec![
                let_(bound, Expr::Prf(Prf::ShapeA(x))),
                let_(ub, Expr::Prf(Prf::ShapeA(x))),
                let_(w, Expr::Tensor(tensor)),
            ],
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
            ret: vector(Extent::Const(3)),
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
    _3: usize[_] = @shapeA(x);
    w: usize[3] = [
        x : _1 <= (i: usize[1]) < _1;
        y: usize[3] = @shapeA(x);
        y : (j: usize[_]) < _3
    ];
    w
}
";
        assert_eq!(show(&p), expected);
    }
}

pub fn show_parse(program: &ParseProgram) -> String {
    let mut p = ParsePrinter::default();
    for (i, fundef) in program.fundefs.iter().enumerate() {
        if i > 0 {
            p.out.push('\n');
        }
        fundef.show(&mut p);
    }
    p.out
}

/// The state of `show_parse`. Node files print through its methods (Q4).
#[derive(Default)]
pub(crate) struct ParsePrinter {
    out: String,
    depth: usize,
}

impl ParsePrinter {
    pub(crate) fn write(&mut self, s: &str) {
        self.out.push_str(s);
    }

    /// Indents a new line to the current depth.
    pub(crate) fn indent(&mut self) {
        self.out.push_str(&"    ".repeat(self.depth));
    }

    /// Runs `f` one level deeper.
    pub(crate) fn nested(&mut self, f: impl FnOnce(&mut Self)) {
        self.depth += 1;
        f(self);
        self.depth -= 1;
    }

    /// `exprs`, comma-separated.
    pub(crate) fn exprs(&mut self, exprs: &[ParseExpr]) {
        for (i, expr) in exprs.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            expr.show(self);
        }
    }

    /// The operand of a postfix `.0`: parenthesised unless `ParseExpr::is_bare_operand`.
    pub(crate) fn operand(&mut self, expr: &ParseExpr) {
        if expr.is_bare_operand() {
            expr.show(self);
        } else {
            self.write("(");
            expr.show(self);
            self.write(")");
        }
    }

    /// One type, or a parenthesised tuple of types.
    pub(crate) fn value_type(&mut self, ty: &ValueType<Symbol>) {
        match ty {
            ValueType::Array(ty) => self.write(&ty.to_string()),
            ValueType::Tuple(types) => {
                let types: Vec<String> = types.iter().map(ParseType::to_string).collect();
                self.write(&format!("({})", types.join(", ")));
            }
        }
    }

    /// Closes a block printed with `ParseBlock::show` by `}`, on its own line if it had
    /// statements.
    pub(crate) fn close_block(&mut self, block: &ParseBlock) {
        if block.stmts.is_empty() {
            self.write(" }");
        } else {
            self.write("\n");
            self.indent();
            self.write("}");
        }
    }
}

#[cfg(test)]
mod parse_tests {
    use super::*;
    use crate::{
        ast::{
            Const, ParseArray, ParseBinder, ParseCall, ParseClosure, ParseCond, ParseDebugPrint,
            ParseExprKind, ParseFold, ParseFundef, ParseLet, ParseParam, ParsePartition,
            ParsePattern, ParseProj, ParseStmt, ParseTensor, ParseTuple, ParseWhile, Prf,
        },
        common::{
            span::Span,
            ty::{AxisPattern, BaseType, Extent, TypePattern},
        },
        driver::Repr,
    };

    fn sym(s: &str) -> Symbol {
        Symbol::intern(s)
    }

    fn e(kind: ParseExprKind) -> ParseExpr {
        ParseExpr {
            kind,
            span: Span::default(),
        }
    }

    fn var(s: &str) -> ParseExpr {
        e(ParseExprKind::Var(sym(s)))
    }

    fn call(name: &str, args: Vec<ParseExpr>) -> ParseExpr {
        e(ParseExprKind::Call(ParseCall {
            name: sym(name),
            args,
        }))
    }

    fn let_(lhs: &str, ty: Option<ParseType>, rhs: ParseExpr) -> ParseLet {
        ParseLet {
            pat: ParsePattern::Binder(binder(lhs, ty)),
            rhs,
            span: Span::default(),
        }
    }

    fn binder(name: &str, ty: Option<ParseType>) -> ParseBinder {
        ParseBinder {
            name: sym(name),
            ty,
            span: Span::default(),
        }
    }

    fn proj(tuple: ParseExpr, index: usize) -> ParseExpr {
        e(ParseExprKind::Proj(ParseProj {
            tuple: Box::new(tuple),
            index,
        }))
    }

    fn block(stmts: Vec<ParseStmt>, ret: ParseExpr) -> ParseBlock {
        ParseBlock {
            stmts,
            ret: Box::new(ret),
        }
    }

    fn ty(base: BaseType, extents: Vec<Extent<Symbol>>) -> ParseType {
        let shape = TypePattern(extents.into_iter().map(AxisPattern::Extent).collect());
        ParseType { base, shape }
    }

    /// `fn f(i32[n] v) -> (i32, i32[_])`, with a prelude, a debug print, a
    /// `let (i32[_] w, b) = g(v);`, a fold, a comprehension with statements, and a tuple result
    /// holding a conditional; plus a second, minimal fundef.
    fn sample() -> ParseProgram {
        let prelude = let_(
            "n",
            None,
            e(ParseExprKind::Prf(Prf::SelVxA(
                Box::new(e(ParseExprKind::Array(ParseArray {
                    elems: vec![e(ParseExprKind::Const(Const::Usize(0)))],
                }))),
                Box::new(e(ParseExprKind::Prf(Prf::ShapeA(Box::new(var("v")))))),
            ))),
        );
        let tuple_let = ParseStmt::Let(ParseLet {
            pat: ParsePattern::Tuple {
                elems: vec![
                    binder("w", Some(ty(BaseType::I32, vec![Extent::Any]))),
                    binder("b", None),
                ],
                span: Span::default(),
            },
            rhs: call("g", vec![var("v")]),
            span: Span::default(),
        });
        let upto_n = || {
            Box::new(e(ParseExprKind::Array(ParseArray {
                elems: vec![var("n")],
            })))
        };
        let fold = e(ParseExprKind::Fold(ParseFold {
            neutral: Box::new(e(ParseExprKind::Const(Const::I32(0)))),
            fun: ParseClosure {
                params: ["a", "b"]
                    .map(|n| ParsePattern::Binder(binder(n, None)))
                    .into(),
                body: block(vec![], call("add", vec![var("a"), var("b")])),
                span: Span::default(),
            },
            arr: Box::new(e(ParseExprKind::Tensor(ParseTensor {
                parts: vec![ParsePartition {
                    iv: sym("iv"),
                    lb: None,
                    ub: upto_n(),
                    body: block(
                        vec![],
                        e(ParseExprKind::Prf(Prf::SelVxA(
                            Box::new(var("iv")),
                            Box::new(var("w")),
                        ))),
                    ),
                }],
            }))),
        }));
        let tensor = e(ParseExprKind::Tensor(ParseTensor {
            parts: vec![ParsePartition {
                iv: sym("iv"),
                lb: Some(Box::new(e(ParseExprKind::Array(ParseArray {
                    elems: vec![e(ParseExprKind::Const(Const::Usize(1)))],
                })))),
                ub: upto_n(),
                body: block(
                    vec![ParseStmt::Let(let_(
                        "x",
                        None,
                        call(
                            "add",
                            vec![var("iv"), e(ParseExprKind::Const(Const::U32(1)))],
                        ),
                    ))],
                    var("x"),
                ),
            }],
        }));
        let cond = e(ParseExprKind::Cond(ParseCond {
            cond: Box::new(var("b")),
            then: block(vec![], var("t")),
            els: block(
                vec![ParseStmt::Let(let_("y", None, call("neg", vec![var("t")])))],
                var("y"),
            ),
        }));
        let f = ParseFundef {
            name: sym("f"),
            params: vec![ParseParam {
                name: sym("v"),
                ty: ty(BaseType::I32, vec![Extent::Var(sym("n"))]),
                span: Span::default(),
            }],
            ret: ValueType::Tuple(vec![
                ty(BaseType::I32, vec![]),
                ty(BaseType::I32, vec![Extent::Any]),
            ]),
            ret_span: Span::default(),
            shape_prelude: vec![prelude],
            body: block(
                [
                    vec![ParseStmt::DebugPrint(ParseDebugPrint {
                        var: sym("v"),
                        span: Span::default(),
                    })],
                    vec![tuple_let],
                    vec![
                        ParseStmt::Let(let_("s", None, fold)),
                        ParseStmt::Let(let_("t", None, tensor)),
                    ],
                ]
                .concat(),
                e(ParseExprKind::Tuple(ParseTuple {
                    elems: vec![var("s"), cond],
                })),
            ),
            span: Span::default(),
        };
        let g = ParseFundef {
            name: sym("g"),
            params: vec![ParseParam {
                name: sym("a"),
                ty: ty(BaseType::I32, vec![Extent::Any]),
                span: Span::default(),
            }],
            ret: ValueType::Array(ty(BaseType::I32, vec![Extent::Any])),
            ret_span: Span::default(),
            shape_prelude: vec![],
            body: block(vec![], var("a")),
            span: Span::default(),
        };
        ParseProgram {
            fundefs: vec![f, g],
        }
    }

    #[test]
    fn show_sample() {
        let expected = "\
fn f(i32[n] v) -> (i32, i32[_]) {
    // prelude
    let n = @selVxA([0], @shapeA(v));
    // body
    debug_print(v);
    let (i32[_] w, b) = g(v);
    let s = fold(0i32, |a, b| add(a, b), [@selVxA(iv, w) : iv < [n]]);
    let t = [
        let x = add(iv, 1u32);
        x : [1] <= iv < [n]
    ];
    (s, if b { t } else {
        let y = neg(t);
        y
    })
}

fn g(i32[_] a) -> i32[_] {
    a
}
";
        assert_eq!(sample().show(), expected);
    }

    #[test]
    fn show_without_prelude_has_no_markers() {
        let mut program = sample();
        program.fundefs[0].shape_prelude.clear();
        let text = program.show();
        assert!(!text.contains("// prelude"));
        assert!(!text.contains("// body"));
    }

    #[test]
    fn validate_sample() {
        sample().validate();
    }

    /// A projection's operand is bare when the text parses back unchanged, else parenthesised.
    #[test]
    fn show_projection_operands() {
        let cases = [
            (proj(var("t"), 0), "t.0"),
            (proj(call("g", vec![var("x")]), 1), "g(x).1"),
            (
                proj(
                    e(ParseExprKind::Tuple(ParseTuple {
                        elems: vec![var("x"), var("y")],
                    })),
                    1,
                ),
                "(x, y).1",
            ),
            (proj(proj(var("t"), 0), 1), "(t.0).1"),
            (proj(e(ParseExprKind::Const(Const::Usize(1))), 0), "(1).0"),
            (
                proj(
                    e(ParseExprKind::Array(ParseArray {
                        elems: vec![var("x")],
                    })),
                    0,
                ),
                "([x]).0",
            ),
        ];
        for (expr, text) in cases {
            let mut p = ParsePrinter::default();
            expr.show(&mut p);
            assert_eq!(p.out, text);
        }
    }

    /// `while` prints its three arguments, the closures as in a `fold`.
    #[test]
    fn show_while() {
        let closure = |n: &str| ParseClosure {
            params: vec![ParsePattern::Binder(binder(n, None))],
            body: block(vec![], var(n)),
            span: Span::default(),
        };
        let w = ParseWhile {
            init: Box::new(var("x")),
            cond: closure("a"),
            update: closure("b"),
        };
        let mut p = ParsePrinter::default();
        w.show(&mut p);
        assert_eq!(p.out, "while(x, |a| a, |b| b)");
    }

    #[test]
    #[should_panic(expected = "f: a tuple type has at least two elements")]
    fn validate_one_type_tuple_ret() {
        let mut program = sample();
        program.fundefs[0].ret = ValueType::Tuple(vec![ty(BaseType::I32, vec![])]);
        program.validate();
    }

    #[test]
    #[should_panic(expected = "a tuple has at least two elements")]
    fn validate_one_element_tuple() {
        let mut program = sample();
        let ParseExprKind::Tuple(ParseTuple { elems }) = &mut program.fundefs[0].body.ret.kind
        else {
            unreachable!()
        };
        elems.pop();
        program.validate();
    }

    /// `validate` recurses into nested blocks: a one-element tuple as a statement's rhs inside
    /// a comprehension's body.
    #[test]
    #[should_panic(expected = "a tuple has at least two elements")]
    fn validate_one_element_tuple_in_a_tensor_body() {
        let mut program = sample();
        let ParseStmt::Let(t) = &mut program.fundefs[0].body.stmts[3] else {
            unreachable!()
        };
        let ParseExprKind::Tensor(tensor) = &mut t.rhs.kind else {
            unreachable!()
        };
        let ParseStmt::Let(x) = &mut tensor.parts[0].body.stmts[0] else {
            unreachable!()
        };
        x.rhs = e(ParseExprKind::Tuple(ParseTuple {
            elems: vec![var("iv")],
        }));
        program.validate();
    }
}
