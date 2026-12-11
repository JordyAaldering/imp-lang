//! Prints an AST as IMP-like source, for `-b` on the phases that produce one.
//!
//! Calls are printed by name (`add(a, b)`, not `a + b`), constants with their type suffix
//! except `usize` and `bool` (`0i32`, `0`), annotations in the Q74 syntax (`let a: i32 = x;`),
//! a tuple as `(x, y)` and a projection as `t.0` (Q76), and a non-empty shape prelude as a
//! `// prelude` block before a `// body` block. An expanded `let a, b = e;` prints as its three
//! `let`s. A projection's operand is parenthesised unless it is a name, a call or a tuple, so
//! the text parses back (`(t.0).1`, not `t.0.1`, which lexes `0.1` as a real). A block without statements stays on one line
//! (`{ x | iv < n }`); otherwise the statements are indented and the closing `}` (or a
//! comprehension's `| iv < n }`) gets its own line.

use super::*;

pub fn show(program: &Program) -> String {
    let mut p = Printer::default();
    for (i, fundef) in program.fundefs.iter().enumerate() {
        if i > 0 {
            p.out.push('\n');
        }
        p.fundef(fundef);
    }
    p.out
}

#[derive(Default)]
struct Printer {
    out: String,
    depth: usize,
}

impl Printer {
    fn write(&mut self, s: &str) {
        self.out.push_str(s);
    }

    fn indent(&mut self) {
        self.out.push_str(&"    ".repeat(self.depth));
    }

    fn fundef(&mut self, fundef: &Fundef) {
        let params: Vec<String> = fundef.params.iter().map(|p| format!("{} {}", p.ty, p.name)).collect();
        self.write(&format!("fn {}({}) -> ", fundef.name, params.join(", ")));
        self.value_type(&fundef.ret);
        self.write(" {\n");
        self.depth += 1;
        if !fundef.shape_prelude.is_empty() {
            self.indent();
            self.write("// prelude\n");
            for assign in &fundef.shape_prelude {
                self.assign(assign);
            }
            self.indent();
            self.write("// body\n");
        }
        for stmt in &fundef.body.stmts {
            self.stmt(stmt);
        }
        self.indent();
        self.expr(&fundef.body.ret);
        self.write("\n");
        self.depth -= 1;
        self.write("}\n");
    }

    /// One type, or a parenthesised tuple of types.
    fn value_type(&mut self, ty: &ValueType<Symbol>) {
        match ty {
            ValueType::Array(ty) => self.write(&ty.to_string()),
            ValueType::Tuple(types) => {
                let types: Vec<String> = types.iter().map(Type::to_string).collect();
                self.write(&format!("({})", types.join(", ")));
            }
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Assign(assign) => self.assign(assign),
            Stmt::DebugPrint { var, .. } => {
                self.indent();
                self.write(&format!("debug_print({var});\n"));
            }
        }
    }

    fn assign(&mut self, assign: &Assign) {
        self.indent();
        match &assign.ty {
            Some(ty) => self.write(&format!("let {}: {ty} = ", assign.lhs)),
            None => self.write(&format!("let {} = ", assign.lhs)),
        }
        self.expr(&assign.rhs);
        self.write(";\n");
    }

    /// The inside of a `{ .. }` block, without the closing part: ` x` on one line when there
    /// are no statements, otherwise the statements and the result on indented lines.
    fn block(&mut self, block: &Block) {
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
        self.expr(&block.ret);
        if !block.stmts.is_empty() {
            self.depth -= 1;
        }
    }

    /// Closes a block opened with [`Printer::block`] by `}`, on its own line if it had statements.
    fn close_block(&mut self, block: &Block) {
        if block.stmts.is_empty() {
            self.write(" }");
        } else {
            self.write("\n");
            self.indent();
            self.write("}");
        }
    }

    fn exprs(&mut self, exprs: &[Expr]) {
        for (i, expr) in exprs.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            self.expr(expr);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Cond { cond, then, els } => {
                self.write("if ");
                self.expr(cond);
                self.write(" {");
                self.block(then);
                self.close_block(then);
                self.write(" else {");
                self.block(els);
                self.close_block(els);
            }
            ExprKind::Call { name, args } => {
                self.write(&format!("{name}("));
                self.exprs(args);
                self.write(")");
            }
            ExprKind::Prf(prf) => {
                self.write(&format!("{}(", prf.nameof()));
                for (i, arg) in prf.operands().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.expr(arg);
                }
                self.write(")");
            }
            ExprKind::Tensor(tensor) => self.tensor(tensor),
            ExprKind::Fold(fold) => {
                self.write("fold(");
                self.expr(&fold.neutral);
                self.write(&format!(", {}(", fold.fun.name));
                for (i, arg) in fold.fun.args.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    match arg {
                        Some(arg) => self.expr(arg),
                        None => self.write("_"),
                    }
                }
                self.write("), ");
                self.expr(&fold.arr);
                self.write(")");
            }
            ExprKind::Array(elems) => {
                self.write("[");
                self.exprs(elems);
                self.write("]");
            }
            ExprKind::Tuple(elems) => {
                self.write("(");
                self.exprs(elems);
                self.write(")");
            }
            ExprKind::Proj { tuple, index } => {
                let bare = matches!(
                    tuple.kind,
                    ExprKind::Var(_)
                        | ExprKind::Call { .. }
                        | ExprKind::Prf(_)
                        | ExprKind::Fold(_)
                        | ExprKind::Tuple(_)
                );
                if bare {
                    self.expr(tuple);
                } else {
                    self.write("(");
                    self.expr(tuple);
                    self.write(")");
                }
                self.write(&format!(".{index}"));
            }
            ExprKind::Var(name) => self.write(name.as_str()),
            ExprKind::Const(c) => self.write(&constant(c)),
        }
    }

    fn tensor(&mut self, tensor: &Tensor) {
        self.write("{");
        self.block(&tensor.body);
        if tensor.body.stmts.is_empty() {
            self.write(" | ");
        } else {
            self.write("\n");
            self.indent();
            self.write("| ");
        }
        if let Some(lb) = &tensor.lb {
            self.expr(lb);
            self.write(" <= ");
        }
        self.write(&format!("{} < ", tensor.iv));
        self.expr(&tensor.ub);
        self.write(" }");
    }
}

/// A constant with a type suffix unless the type is `usize` or `bool`. Most constants lex back
/// as themselves (a negative one through Q73), but not all: NaN and infinity do not lex (Q69).
pub(crate) fn constant(c: &Const) -> String {
    match c {
        Const::Bool(_) | Const::Usize(_) => c.to_string(),
        Const::U32(_) => format!("{c}u32"),
        Const::U64(_) => format!("{c}u64"),
        Const::I32(_) => format!("{c}i32"),
        Const::I64(_) => format!("{c}i64"),
        Const::F32(_) => format!("{c}f32"),
        Const::F64(_) => format!("{c}f64"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::ty::{AxisPattern, BaseType, Extent, TypePattern};

    fn sym(s: &str) -> Symbol {
        Symbol::intern(s)
    }

    fn e(kind: ExprKind) -> Expr {
        Expr {
            kind,
            span: Span::default(),
        }
    }

    fn var(s: &str) -> Expr {
        e(ExprKind::Var(sym(s)))
    }

    fn call(name: &str, args: Vec<Expr>) -> Expr {
        e(ExprKind::Call { name: sym(name), args })
    }

    fn assign(lhs: &str, ty: Option<Type>, rhs: Expr) -> Assign {
        Assign {
            lhs: sym(lhs),
            ty,
            rhs,
            span: Span::default(),
        }
    }

    fn proj(tuple: Expr, index: usize) -> Expr {
        e(ExprKind::Proj {
            tuple: Box::new(tuple),
            index,
        })
    }

    fn block(stmts: Vec<Stmt>, ret: Expr) -> Block {
        Block {
            stmts,
            ret: Box::new(ret),
        }
    }

    fn ty(base: BaseType, extents: Vec<Extent<Symbol>>) -> Type {
        let shape = TypePattern(extents.into_iter().map(AxisPattern::Extent).collect());
        Type { base, shape }
    }

    /// `fn f(i32[n] v) -> (i32, i32[_])`, with a prelude, a debug print, an expanded
    /// `let w: i32[_], b = g(v);`, a fold, a comprehension with statements, and a tuple result holding a
    /// conditional; plus a second, minimal fundef.
    fn sample() -> Program {
        let prelude = assign(
            "n",
            None,
            e(ExprKind::Prf(Prf::SelVxA(
                Box::new(e(ExprKind::Array(vec![e(ExprKind::Const(Const::Usize(0)))]))),
                Box::new(e(ExprKind::Prf(Prf::ShapeA(Box::new(var("v")))))),
            ))),
        );
        let tuple_assign = [
            assign("__scp1", None, call("g", vec![var("v")])),
            assign("w", Some(ty(BaseType::I32, vec![Extent::Any])), proj(var("__scp1"), 0)),
            assign("b", None, proj(var("__scp1"), 1)),
        ]
        .map(Stmt::Assign);
        let upto_n = || Box::new(e(ExprKind::Array(vec![var("n")])));
        let fold = e(ExprKind::Fold(Fold {
            neutral: Box::new(e(ExprKind::Const(Const::I32(0)))),
            fun: FoldFun {
                name: sym("add"),
                args: vec![None, None],
                span: Span::default(),
            },
            arr: Box::new(e(ExprKind::Tensor(Tensor {
                iv: sym("iv"),
                lb: None,
                ub: upto_n(),
                body: block(
                    vec![],
                    e(ExprKind::Prf(Prf::SelVxA(Box::new(var("iv")), Box::new(var("w"))))),
                ),
            }))),
        }));
        let tensor = e(ExprKind::Tensor(Tensor {
            iv: sym("iv"),
            lb: Some(Box::new(e(ExprKind::Array(vec![e(ExprKind::Const(Const::Usize(1)))])))),
            ub: upto_n(),
            body: block(
                vec![Stmt::Assign(assign(
                    "x",
                    None,
                    call("add", vec![var("iv"), e(ExprKind::Const(Const::U32(1)))]),
                ))],
                var("x"),
            ),
        }));
        let cond = e(ExprKind::Cond {
            cond: Box::new(var("b")),
            then: block(vec![], var("t")),
            els: block(
                vec![Stmt::Assign(assign("y", None, call("neg", vec![var("t")])))],
                var("y"),
            ),
        });
        let f = Fundef {
            name: sym("f"),
            params: vec![Param {
                name: sym("v"),
                ty: ty(BaseType::I32, vec![Extent::Var(sym("n"))]),
                span: Span::default(),
            }],
            ret: ValueType::Tuple(vec![ty(BaseType::I32, vec![]), ty(BaseType::I32, vec![Extent::Any])]),
            ret_span: Span::default(),
            shape_prelude: vec![prelude],
            body: block(
                [
                    vec![Stmt::DebugPrint {
                        var: sym("v"),
                        span: Span::default(),
                    }],
                    tuple_assign.to_vec(),
                    vec![
                        Stmt::Assign(assign("s", None, fold)),
                        Stmt::Assign(assign("t", None, tensor)),
                    ],
                ]
                .concat(),
                e(ExprKind::Tuple(vec![var("s"), cond])),
            ),
            span: Span::default(),
        };
        let g = Fundef {
            name: sym("g"),
            params: vec![Param {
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
        Program { fundefs: vec![f, g] }
    }

    #[test]
    fn show_sample() {
        let expected = "\
fn f(i32[n] v) -> (i32, i32[_]) {
    // prelude
    let n = @selVxA([0], @shapeA(v));
    // body
    debug_print(v);
    let __scp1 = g(v);
    let w: i32[_] = __scp1.0;
    let b = __scp1.1;
    let s = fold(0i32, add(_, _), { @selVxA(iv, w) | iv < [n] });
    let t = {
        let x = add(iv, 1u32);
        x
    | [1] <= iv < [n] };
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
    fn show_constants_with_suffix() {
        let cases = [
            (Const::Bool(true), "true"),
            (Const::Usize(3), "3"),
            (Const::U64(3), "3u64"),
            (Const::I64(3), "3i64"),
            (Const::F32(2.5), "2.5f32"),
            (Const::F64(1.5), "1.5f64"),
        ];
        for (c, text) in cases {
            assert_eq!(constant(&c), text);
        }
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
            (proj(e(ExprKind::Tuple(vec![var("x"), var("y")])), 1), "(x, y).1"),
            (proj(proj(var("t"), 0), 1), "(t.0).1"),
            (proj(e(ExprKind::Const(Const::Usize(1))), 0), "(1).0"),
            (proj(e(ExprKind::Array(vec![var("x")])), 0), "([x]).0"),
        ];
        for (expr, text) in cases {
            let mut p = Printer::default();
            p.expr(&expr);
            assert_eq!(p.out, text);
        }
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
        let ExprKind::Tuple(elems) = &mut program.fundefs[0].body.ret.kind else {
            unreachable!()
        };
        elems.pop();
        program.validate();
    }
}
