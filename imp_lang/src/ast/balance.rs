//! The balance check of `Program<Counted>`: every reference to an array is given up exactly once
//! on every path.
//!
//! A broken program is a compiler bug: `check_balance` panics with a message like the
//! validator's (`AST validator: rule `balanced references` broken in fn f@0: ...`). It assumes
//! a program that passes the validator's other rules.
//!
//! ## The model
//!
//! References belong to places (`Place`): an array variable, or one array component of a tuple
//! variable. `x = t.0` is another name for the place `t.0`. Each block is run forwards, with the
//! number of references it holds per place:
//!
//! - **Owned** places are an owned parameter, a parameter of a `while`'s `update` or a `fold`'s
//!   closure, and the array result (or each array component of a tuple result) of a `Let`: of a
//!   call, comprehension, `Cond`, loop, array primitive, array literal or tuple. Each starts
//!   with one reference.
//! - **Borrowed** places are a borrowed parameter, `iv`, the parameter of a `while`'s `cond`,
//!   and everything a comprehension body or closure captures. The block holds no reference, but
//!   the place stays alive.
//!
//! A consuming use (`Visit::visit_consume`, and an argument of a call where any UDF it may run
//! owns the parameter or surely takes a scalar there) and `release` take one reference, which the
//! block must hold. `retain` adds one. Every use needs the place to be alive: borrowed, or with a
//! reference left after everything the same statement consumes. So an array passed to an owned and
//! a borrowed parameter of one call needs two references. At the end of its scope every place
//! holds 0, and both branches of a `Cond` leave the outer places with equal numbers.
//!
//! A `Tensor` also reads the pattern variables that its cells' types name, since `codegen::llvm`
//! computes the cell shape from them.
//!
//! What `codegen::llvm` releases by itself has no variable and is not counted here. In
//! particular, a consuming use takes a reference also where the value is unboxed to a scalar,
//! which codegen then gives up.

use indexmap::IndexMap;

use crate::prelude::*;

/// Panics if the references of some fundef of `p` are not balanced.
pub fn check_balance(p: &Program<Counted>) {
    for (id, f) in p.fundefs.iter_enumerated() {
        let mut balance = Balance {
            p,
            id,
            f,
            held: IndexMap::new(),
            alias: VarMap::default(),
            reads: Vec::new(),
        };
        for (param, &ownership) in f.params.iter().zip(&f.ownership) {
            balance.define(param.var, ownership);
        }
        balance.visit_block(&f.body);
        balance.check_given_up(0);
    }
}

/// What the current block holds of a place in scope.
#[derive(Clone, Copy)]
struct Held {
    /// The references the block must still give up.
    refs: usize,
    /// Whether the place is alive without a reference of the block's own.
    borrowed: bool,
}

/// Checks one fundef.
struct Balance<'a> {
    p: &'a Program<Counted>,
    id: FundefId,
    f: &'a Fundef<Counted>,
    /// The places in scope, in definition order.
    held: IndexMap<Place, Held>,
    /// The variables that are another name for a tuple component.
    alias: VarMap<Option<Place>>,
    /// The places that the current statement reads, checked after what it consumes.
    reads: Vec<Place>,
}

impl Balance<'_> {
    fn fail(&self, detail: String) -> ! {
        panic!(
            "AST validator: rule `balanced references` broken in fn {}@{}: {detail}",
            self.f.name,
            self.id.index()
        )
    }

    /// The places that `v` stands for. Empty for a scalar.
    fn places(&self, v: VarId) -> Vec<Place> {
        match self.alias[v] {
            Some(place) => vec![place],
            None => Place::of(v, &self.f.vars[v].ty),
        }
    }

    /// Brings the places of `v` into scope.
    fn define(&mut self, v: VarId, ownership: Ownership) {
        let held = match ownership {
            Ownership::Owned => Held {
                refs: 1,
                borrowed: false,
            },
            Ownership::Borrowed => Held {
                refs: 0,
                borrowed: true,
            },
        };
        for place in self.places(v) {
            self.held.insert(place, held);
        }
    }

    /// `place` is used, so it must be alive.
    fn need(&self, place: Place) {
        let Held { refs, borrowed } = self.held[&place];
        if refs == 0 && !borrowed {
            self.fail(format!(
                "{} is used after its last reference was given up",
                name(place)
            ));
        }
    }

    /// Takes one reference to `place`, for a consuming use or a `release`.
    fn take(&mut self, place: Place) {
        if self.held[&place].refs == 0 {
            self.fail(format!(
                "a reference to {} is given up, but the block holds none",
                name(place)
            ));
        }
        self.held[&place].refs -= 1;
    }

    /// The places from index `from` on go out of scope, so the block must hold none of them.
    fn check_given_up(&self, from: usize) {
        for (&place, held) in self.held.iter().skip(from) {
            if held.refs != 0 {
                self.fail(format!(
                    "{} still has {} reference(s) at the end of its scope",
                    name(place),
                    held.refs
                ));
            }
        }
    }

    /// A comprehension body or closure, with its parameters. It borrows every place around it,
    /// and must leave each as it found it.
    fn nested(&mut self, params: &[VarId], ownership: Ownership, body: &Block<Counted>) {
        let outer = self.held.clone();
        for held in self.held.values_mut() {
            held.borrowed |= held.refs > 0;
            held.refs = 0;
        }
        for &param in params {
            self.define(param, ownership);
        }
        self.visit_block(body);
        self.check_given_up(0);
        self.held = outer;
    }

    /// One branch of a `Cond`, from `before`. Returns what it leaves of the places around it.
    fn branch(
        &mut self,
        before: IndexMap<Place, Held>,
        body: &Block<Counted>,
    ) -> IndexMap<Place, Held> {
        let outer = before.len();
        self.held = before;
        self.visit_block(body);
        self.check_given_up(outer);
        self.held.truncate(outer);
        std::mem::take(&mut self.held)
    }
}

/// `v3`, or `v3.0` for a tuple component.
fn name(Place { var, elem }: Place) -> String {
    let elem = elem.map_or(String::new(), |i| format!(".{i}"));
    format!("v{}{elem}", var.index())
}

impl Visit<Counted> for Balance<'_> {
    /// A projection is another name for the component, and no use of it. Otherwise checks what
    /// the rhs reads once it has consumed, then defines the lhs as owned.
    fn visit_let(&mut self, n: &Let<Counted>) {
        if let Expr::Proj(Proj { tuple, index }) = n.rhs {
            let place = Place {
                var: tuple,
                elem: Some(index),
            };
            if self.held.contains_key(&place) {
                self.alias[n.lhs] = Some(place);
            }
            return;
        }
        // A nested body has statements of its own, which must not check these reads.
        let outer = std::mem::take(&mut self.reads);
        self.visit_expr(&n.rhs);
        for place in std::mem::replace(&mut self.reads, outer) {
            self.need(place);
        }
        self.define(n.lhs, Ownership::Owned);
    }

    fn visit_debug_print(&mut self, n: &DebugPrint) {
        for place in self.places(n.var) {
            self.need(place);
        }
    }

    /// `retain` adds a reference to a live place, and `release` takes one.
    fn visit_ref_count(&mut self, n: &RefCount) {
        let RefCount { op, mut place } = *n;
        if place.elem.is_none() {
            place = self.alias[place.var].unwrap_or(place);
        }
        match op {
            RefCountOp::Retain => {
                self.need(place);
                self.held[&place].refs += 1;
            }
            RefCountOp::Release => self.take(place),
        }
    }

    /// Both branches start from the same references and must leave the same.
    fn visit_cond(&mut self, n: &Cond<Counted>) {
        let before = std::mem::take(&mut self.held);
        let then = self.branch(before.clone(), &n.then);
        let els = self.branch(before, &n.els);
        for ((&place, a), b) in then.iter().zip(els.values()) {
            if a.refs != b.refs {
                self.fail(format!(
                    "the branches leave {} with {} and {} references",
                    name(place),
                    a.refs,
                    b.refs
                ));
            }
        }
        self.held = els;
    }

    /// An argument is consumed if any UDF the call may run owns the parameter or surely takes a
    /// scalar there, and otherwise only read.
    fn visit_call(&mut self, n: &Call<Counted>) {
        let p = self.p;
        for (i, &arg) in n.args.iter().enumerate() {
            if p.call_consumes(&n.callee, i, |udf| p.fundefs[udf].ownership[i]) {
                self.visit_consume(arg);
            } else {
                self.visit_use(arg);
            }
        }
    }

    /// Reads the bounds and what the cells' type names, then runs the body, which borrows `iv`.
    fn visit_partition(&mut self, n: &Partition<Counted>) {
        if let Some(lb) = n.lb {
            self.visit_use(lb);
        }
        self.visit_use(n.ub);
        let f = self.f;
        f.vars[n.body.ret].ty.map_vars(|&v| self.visit_use(v));
        self.nested(&[n.iv], Ownership::Borrowed, &n.body);
    }

    /// The closure owns both of its parameters.
    fn visit_fold(&mut self, n: &Fold<Counted>) {
        self.visit_consume(n.neutral);
        self.visit_use(n.arr);
        self.nested(&n.fun.params, Ownership::Owned, &n.fun.body);
    }

    /// `cond` borrows the state, and `update` owns it.
    fn visit_while(&mut self, n: &While<Counted>) {
        self.visit_consume(n.init);
        self.nested(&n.cond.params, Ownership::Borrowed, &n.cond.body);
        self.nested(&n.update.params, Ownership::Owned, &n.update.body);
    }

    fn visit_use(&mut self, v: VarId) {
        let places = self.places(v);
        self.reads.extend(places);
    }

    /// Takes one reference to each place of `v`.
    fn visit_consume(&mut self, v: VarId) {
        for place in self.places(v) {
            self.take(place);
        }
    }
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::*;
    use crate::ast::vars::VarInfo;
    use crate::common::ty::TypePattern;

    /// `g(own x, y)`, which reads `y`.
    const OWN_BORROW: usize = 1;
    /// `g(own x, own y)`.
    const OWN_OWN: usize = 2;
    /// `g(i32 x)`.
    const SCALAR: usize = 3;
    /// The two UDFs of the first family, `g(x)` and then `g(own x)`.
    const FIRST: usize = 4;
    const SECOND: usize = 5;
    /// The family of `g(x)` and `g(i32 x)`, of which only the second takes a scalar.
    const MIXED: usize = 1;
    /// The family of `g(x)` alone, so all its UDFs only read.
    const BORROWING: usize = 2;
    /// A call that only reads its argument.
    const READ: usize = FIRST;

    fn array() -> Type<VarId> {
        Type {
            base: BaseType::I32,
            shape: TypePattern::aud(),
        }
    }

    fn scalar() -> Type<VarId> {
        Type::scalar(BaseType::I32)
    }

    /// The variables and parameters of a hand-made fundef.
    struct Fun {
        vars: Vars<Counted>,
        params: Vec<Param>,
        ownership: Vec<Ownership>,
    }

    impl Fun {
        fn new(id: usize) -> Fun {
            Fun {
                vars: Vars::new(FundefId::new(id)),
                params: Vec::new(),
                ownership: Vec::new(),
            }
        }

        fn var(&mut self, ty: ValueType) -> VarId {
            self.vars.push(VarInfo {
                name: None,
                ty,
                kind: VarKind::Local,
                span: Span::default(),
            })
        }

        fn array(&mut self) -> VarId {
            self.var(ValueType::Array(array()))
        }

        fn scalar(&mut self) -> VarId {
            self.var(ValueType::Array(scalar()))
        }

        /// A tuple of two arrays.
        fn pair(&mut self) -> VarId {
            self.var(ValueType::Tuple(vec![array(), array()]))
        }

        fn param(&mut self, ty: Type<VarId>, ownership: Ownership) -> VarId {
            let var = self.var(ValueType::Array(ty.clone()));
            self.params.push(Param {
                var,
                ty,
                span: Span::default(),
            });
            self.ownership.push(ownership);
            var
        }

        fn own(&mut self) -> VarId {
            self.param(array(), Ownership::Owned)
        }

        fn borrow(&mut self) -> VarId {
            self.param(array(), Ownership::Borrowed)
        }

        fn fundef(self, name: &str, body: Block<Counted>) -> Fundef<Counted> {
            Fundef {
                name: Ustr::from(name),
                params: self.params,
                ret: self.vars[body.ret].ty.clone(),
                ret_span: Span::default(),
                vars: self.vars,
                pattern_vars: IndexMap::new(),
                annotations: (),
                ownership: self.ownership,
                body,
                span: Span::default(),
            }
        }
    }

    /// Checks `f@0`, built by `build`, next to the callees.
    fn check(build: impl FnOnce(&mut Fun) -> Block<Counted>) {
        let mut f = Fun::new(0);
        let body = build(&mut f);
        let mut fundefs: IndexVec<FundefId, _> = IndexVec::new();
        fundefs.push(f.fundef("f", body));

        let mut g = Fun::new(OWN_BORROW);
        let (x, _, r) = (g.own(), g.borrow(), g.scalar());
        fundefs.push(g.fundef("g", block(vec![release(x), constant(r)], r)));

        let mut g = Fun::new(OWN_OWN);
        let (x, y, r) = (g.own(), g.own(), g.scalar());
        fundefs.push(g.fundef("g", block(vec![release(x), release(y), constant(r)], r)));

        let mut g = Fun::new(SCALAR);
        let x = g.param(scalar(), Ownership::Borrowed);
        fundefs.push(g.fundef("g", block(vec![], x)));

        let mut g = Fun::new(FIRST);
        let (_, r) = (g.borrow(), g.scalar());
        fundefs.push(g.fundef("g", block(vec![constant(r)], r)));

        let mut g = Fun::new(SECOND);
        let (x, r) = (g.own(), g.scalar());
        fundefs.push(g.fundef("g", block(vec![release(x), constant(r)], r)));

        let udfs = vec![FundefId::new(FIRST), FundefId::new(SECOND)];
        let mixed = vec![FundefId::new(FIRST), FundefId::new(SCALAR)];
        let families = IndexMap::from([
            ((Ustr::from("g"), vec![BaseType::I32]), udfs),
            ((Ustr::from("h"), vec![BaseType::I32]), mixed),
            (
                (Ustr::from("k"), vec![BaseType::I32]),
                vec![FundefId::new(FIRST)],
            ),
        ]);
        check_balance(&Program {
            fundefs,
            families,
            exports: Default::default(),
        });
    }

    fn block(stmts: Vec<Stmt<Counted>>, ret: VarId) -> Block<Counted> {
        Block { stmts, ret }
    }

    fn let_(lhs: VarId, rhs: Expr<Counted>) -> Stmt<Counted> {
        Stmt::Let(Let {
            lhs,
            rhs,
            span: Span::default(),
        })
    }

    fn constant(lhs: VarId) -> Stmt<Counted> {
        let_(lhs, Expr::Const(Const::I32(0)))
    }

    /// `lhs = [];`, a new array.
    fn new_array(lhs: VarId) -> Stmt<Counted> {
        let_(lhs, Expr::Array(Array { elems: vec![] }))
    }

    fn count(op: RefCountOp, var: VarId, elem: Option<usize>) -> Stmt<Counted> {
        Stmt::RefCount(RefCount {
            op,
            place: Place { var, elem },
        })
    }

    fn retain(v: VarId) -> Stmt<Counted> {
        count(RefCountOp::Retain, v, None)
    }

    fn release(v: VarId) -> Stmt<Counted> {
        count(RefCountOp::Release, v, None)
    }

    fn call(udf: usize, args: Vec<VarId>) -> Expr<Counted> {
        let callee = Callee::Udf {
            family: FamilyId::new(0),
            udf: FundefId::new(udf),
        };
        Expr::Call(Call { callee, args })
    }

    /// A call of `family` through its dispatch wrapper.
    fn wrapper_call(family: usize, args: Vec<VarId>) -> Expr<Counted> {
        let callee = Callee::Wrapper(FamilyId::new(family));
        Expr::Call(Call { callee, args })
    }

    fn tuple(a: VarId, b: VarId) -> Expr<Counted> {
        Expr::Tuple(Tuple { elems: vec![a, b] })
    }

    fn proj(tuple: VarId, index: usize) -> Expr<Counted> {
        Expr::Proj(Proj { tuple, index })
    }

    fn set(iv: VarId, arr: VarId, s: VarId) -> Expr<Counted> {
        Expr::Prf(Prf::SetVxAxS(iv, arr, s))
    }

    fn cond(c: VarId, then: Block<Counted>, els: Block<Counted>) -> Expr<Counted> {
        Expr::Cond(Cond { cond: c, then, els })
    }

    fn comprehension(iv: VarId, ub: VarId, body: Block<Counted>) -> Expr<Counted> {
        Expr::Tensor(Tensor {
            parts: vec![Partition {
                iv,
                lb: None,
                ub,
                body,
            }],
        })
    }

    fn closure(params: &[VarId], body: Block<Counted>) -> Closure<Counted> {
        Closure {
            params: params.to_vec(),
            body,
        }
    }

    /// `retain a; b = set(0, a, 9); t = (a, b); t`, with an owned `a`.
    #[test]
    fn the_design_example_both() {
        check(|f| {
            let a = f.own();
            let (i, s) = (f.scalar(), f.scalar());
            let (b, t) = (f.array(), f.pair());
            let stmts = vec![
                constant(i),
                constant(s),
                retain(a),
                let_(b, set(i, a, s)),
                let_(t, tuple(a, b)),
            ];
            block(stmts, t)
        });
    }

    /// A borrowed parameter is read without counting, and retained to be returned.
    #[test]
    fn a_borrowed_parameter() {
        check(|f| {
            let a = f.borrow();
            let r = f.scalar();
            let read = let_(r, call(READ, vec![a]));
            block(vec![read, retain(a)], a)
        });
    }

    #[test]
    #[should_panic(expected = "a reference to v0 is given up, but the block holds none")]
    fn a_borrowed_parameter_returned_without_retain() {
        check(|f| {
            let a = f.borrow();
            block(vec![], a)
        });
    }

    /// One array for two owned parameters takes one `retain` at its last use. For an owned and
    /// a borrowed one it takes one too, and a `release` after the call.
    #[test]
    fn one_array_passed_twice() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            block(vec![retain(a), let_(r, call(OWN_OWN, vec![a, a]))], r)
        });
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            let twice = let_(r, call(OWN_BORROW, vec![a, a]));
            block(vec![retain(a), twice, release(a)], r)
        });
    }

    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn owned_and_borrowed_without_retain() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            block(vec![let_(r, call(OWN_BORROW, vec![a, a]))], r)
        });
    }

    #[test]
    #[should_panic(expected = "a reference to v0 is given up, but the block holds none")]
    fn two_owned_without_retain() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            block(vec![let_(r, call(OWN_OWN, vec![a, a]))], r)
        });
    }

    #[test]
    fn an_array_passed_for_a_scalar_is_consumed() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            block(vec![let_(r, call(SCALAR, vec![a]))], r)
        });
    }

    #[test]
    #[should_panic(expected = "a reference to v0 is given up, but the block holds none")]
    fn a_release_after_passing_an_array_for_a_scalar() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            block(vec![let_(r, call(SCALAR, vec![a])), release(a)], r)
        });
    }

    #[test]
    fn a_wrapper_consumes_what_any_udf_takes_as_a_scalar() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            block(vec![let_(r, wrapper_call(MIXED, vec![a]))], r)
        });
    }

    #[test]
    #[should_panic(expected = "a reference to v0 is given up, but the block holds none")]
    fn a_release_after_a_mixed_wrapper() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            let call = let_(r, wrapper_call(MIXED, vec![a]));
            block(vec![call, release(a)], r)
        });
    }

    #[test]
    fn a_borrowing_wrapper_does_not_consume() {
        check(|f| {
            let a = f.borrow();
            let r = f.scalar();
            block(vec![let_(r, wrapper_call(BORROWING, vec![a]))], r)
        });
    }

    #[test]
    #[should_panic(
        expected = "AST validator: rule `balanced references` broken in fn f@0: v0 still has 1 \
                    reference(s) at the end of its scope"
    )]
    fn a_missing_release() {
        check(|f| {
            let _ = f.own();
            let r = f.scalar();
            block(vec![constant(r)], r)
        });
    }

    #[test]
    #[should_panic(expected = "a reference to v0 is given up, but the block holds none")]
    fn a_double_release() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            block(vec![release(a), release(a), constant(r)], r)
        });
    }

    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn a_use_after_consumption() {
        check(|f| {
            let a = f.own();
            let (b, t) = (f.array(), f.pair());
            let r = f.scalar();
            let read = let_(r, call(READ, vec![a]));
            block(vec![new_array(b), let_(t, tuple(a, b)), read], t)
        });
    }

    /// `x = t.0; y = t.1; release x; release y;` counts for the components.
    #[test]
    fn a_projection_is_another_name() {
        check(|f| {
            let t = f.pair();
            let (a, b, x, y) = (f.array(), f.array(), f.array(), f.array());
            let r = f.scalar();
            let stmts = vec![
                new_array(a),
                new_array(b),
                let_(t, tuple(a, b)),
                let_(x, proj(t, 0)),
                let_(y, proj(t, 1)),
                release(x),
                count(RefCountOp::Release, t, Some(1)),
                constant(r),
            ];
            block(stmts, r)
        });
    }

    #[test]
    #[should_panic(expected = "a reference to v0.0 is given up, but the block holds none")]
    fn a_release_under_both_names() {
        check(|f| {
            let t = f.pair();
            let (a, b, x) = (f.array(), f.array(), f.array());
            let r = f.scalar();
            let stmts = vec![
                new_array(a),
                new_array(b),
                let_(t, tuple(a, b)),
                let_(x, proj(t, 0)),
                release(x),
                count(RefCountOp::Release, t, Some(0)),
                count(RefCountOp::Release, t, Some(1)),
                constant(r),
            ];
            block(stmts, r)
        });
    }

    /// `if c { a } else { release a; b = []; b }`: `a` moves into both branches.
    #[test]
    fn a_place_moves_into_both_branches() {
        check(|f| {
            let a = f.own();
            let c = f.scalar();
            let (b, r) = (f.array(), f.array());
            let then = block(vec![], a);
            let els = block(vec![release(a), new_array(b)], b);
            block(vec![constant(c), let_(r, cond(c, then, els))], r)
        });
    }

    /// `r = if c { a } else { release a; k }`, with a scalar `r`: the branch gives up `a` also
    /// though its value is unboxed.
    #[test]
    fn a_consumed_array_that_is_unboxed() {
        check(|f| {
            let a = f.own();
            let (c, k, r) = (f.scalar(), f.scalar(), f.scalar());
            let then = block(vec![], a);
            let els = block(vec![release(a), constant(k)], k);
            block(vec![constant(c), let_(r, cond(c, then, els))], r)
        });
    }

    #[test]
    #[should_panic(expected = "the branches leave v0 with 0 and 1 references")]
    fn branches_that_disagree() {
        check(|f| {
            let a = f.own();
            let c = f.scalar();
            let (b, r) = (f.array(), f.array());
            let then = block(vec![], a);
            let els = block(vec![new_array(b)], b);
            block(vec![constant(c), let_(r, cond(c, then, els))], r)
        });
    }

    /// A body retains a capture to consume it, and `iv` to return it.
    #[test]
    fn a_comprehension_borrows() {
        check(|f| {
            let a = f.own();
            let (ub, iv, b, r) = (f.array(), f.array(), f.array(), f.array());
            let (i, s) = (f.scalar(), f.scalar());
            let body = block(
                vec![constant(i), constant(s), retain(a), let_(b, set(i, a, s))],
                b,
            );
            let other = f.array();
            let (iv2, r2) = (f.array(), f.array());
            let returns_iv = block(vec![retain(iv2)], iv2);
            let stmts = vec![
                new_array(ub),
                new_array(other),
                let_(r, comprehension(iv, ub, body)),
                let_(r2, comprehension(iv2, ub, returns_iv)),
                release(a),
                release(ub),
                release(other),
                release(r2),
            ];
            block(stmts, r)
        });
    }

    #[test]
    #[should_panic(expected = "a reference to v0 is given up, but the block holds none")]
    fn a_capture_consumed_without_retain() {
        check(|f| {
            let a = f.own();
            let (ub, iv, b, r) = (f.array(), f.array(), f.array(), f.array());
            let (i, s) = (f.scalar(), f.scalar());
            let body = block(vec![constant(i), constant(s), let_(b, set(i, a, s))], b);
            let stmts = vec![
                new_array(ub),
                let_(r, comprehension(iv, ub, body)),
                release(a),
                release(ub),
            ];
            block(stmts, r)
        });
    }

    /// The cells' type names `shp`, so the comprehension reads it.
    fn cells_of_shape(f: &mut Fun, release_early: bool) -> Block<Counted> {
        let shp = f.array();
        let (ub, iv, r) = (f.array(), f.array(), f.array());
        let cell = f.var(ValueType::Array(Type::new(
            BaseType::I32,
            vec![AxisPattern::Segment {
                rank: Rank::Var { name: None, min: 0 },
                shp: Some(shp),
            }],
        )));
        let mut stmts = vec![new_array(shp), new_array(ub)];
        if release_early {
            stmts.push(release(shp));
        }
        stmts.push(let_(
            r,
            comprehension(iv, ub, block(vec![new_array(cell)], cell)),
        ));
        if !release_early {
            stmts.push(release(shp));
        }
        stmts.push(release(ub));
        block(stmts, r)
    }

    #[test]
    fn a_shape_vector_that_a_cell_type_names() {
        check(|f| cells_of_shape(f, false));
    }

    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn a_shape_vector_released_before_its_comprehension() {
        check(|f| cells_of_shape(f, true));
    }

    /// `retain a; r = fold(a, |acc, e| { release e; acc }, a); release a;`
    #[test]
    fn a_fold_over_its_own_neutral() {
        check(|f| {
            let a = f.own();
            let (acc, e, r) = (f.array(), f.array(), f.array());
            let fun = closure(&[acc, e], block(vec![release(e)], acc));
            let fold = Expr::Fold(Fold {
                neutral: a,
                fun,
                arr: a,
            });
            block(vec![retain(a), let_(r, fold), release(a)], r)
        });
    }

    /// `cond` borrows its state and `update` owns it. `init` is also captured, so it is
    /// retained first.
    #[test]
    fn a_while_owns_its_state_in_update_only() {
        check(|f| {
            let a = f.own();
            let (s, t, u, r) = (f.array(), f.array(), f.array(), f.array());
            let (c, d) = (f.scalar(), f.scalar());
            let cond = closure(&[s], block(vec![constant(c)], c));
            let read = let_(d, call(READ, vec![a]));
            let update = closure(&[t], block(vec![read, release(t), new_array(u)], u));
            let loop_ = Expr::While(While {
                init: a,
                cond,
                update,
            });
            block(vec![retain(a), let_(r, loop_), release(a)], r)
        });
    }

    /// `lhs = <a new array nothing releases>; 0`.
    fn leak(f: &mut Fun) -> Block<Counted> {
        let (b, r) = (f.array(), f.scalar());
        block(vec![new_array(b), constant(r)], r)
    }

    #[test]
    #[should_panic(expected = "v2 still has 1 reference(s)")]
    fn a_leak_in_a_comprehension_body() {
        check(|f| {
            let (ub, iv) = (f.array(), f.array());
            let body = leak(f);
            let r = f.array();
            block(
                vec![
                    new_array(ub),
                    let_(r, comprehension(iv, ub, body)),
                    release(ub),
                ],
                r,
            )
        });
    }

    #[test]
    #[should_panic(expected = "v3 still has 1 reference(s)")]
    fn a_leak_in_a_closure() {
        check(|f| {
            let a = f.own();
            let (acc, e) = (f.array(), f.array());
            let mut body = leak(f);
            body.stmts.push(release(e));
            body.ret = acc;
            let r = f.array();
            let fold = Expr::Fold(Fold {
                neutral: a,
                fun: closure(&[acc, e], body),
                arr: a,
            });
            block(vec![retain(a), let_(r, fold), release(a)], r)
        });
    }

    #[test]
    #[should_panic(expected = "v1 still has 1 reference(s)")]
    fn a_leak_in_a_branch() {
        check(|f| {
            let c = f.scalar();
            let then = leak(f);
            let k = f.scalar();
            let els = block(vec![constant(k)], k);
            let r = f.scalar();
            block(vec![constant(c), let_(r, cond(c, then, els))], r)
        });
    }

    /// A `while` that consumes its `init`, which `cond` or `update` also reads.
    fn init_captured(f: &mut Fun, by_cond: bool) -> Block<Counted> {
        let a = f.own();
        let (s, t, r) = (f.array(), f.array(), f.array());
        let (c, d) = (f.scalar(), f.scalar());
        let mut cond = block(vec![constant(c)], c);
        let mut update = block(vec![], t);
        let read = let_(d, call(READ, vec![a]));
        let reader = if by_cond { &mut cond } else { &mut update };
        reader.stmts.push(read);
        let loop_ = Expr::While(While {
            init: a,
            cond: closure(&[s], cond),
            update: closure(&[t], update),
        });
        block(vec![let_(r, loop_)], r)
    }

    /// `init` is consumed before `cond` captures it.
    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn init_captured_by_cond_without_retain() {
        check(|f| init_captured(f, true));
    }

    /// `init` is consumed before `update` captures it.
    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn init_captured_by_update_without_retain() {
        check(|f| init_captured(f, false));
    }

    /// `neutral` is consumed before the closure captures it.
    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn neutral_captured_without_retain() {
        check(|f| {
            let a = f.own();
            let (arr, acc, e, r) = (f.array(), f.array(), f.array(), f.array());
            let d = f.scalar();
            let read = let_(d, call(READ, vec![a]));
            let fold = Expr::Fold(Fold {
                neutral: a,
                fun: closure(&[acc, e], block(vec![read, release(e)], acc)),
                arr,
            });
            block(vec![new_array(arr), let_(r, fold), release(arr)], r)
        });
    }

    /// The index vector is read after the same statement consumes the array.
    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn an_array_written_at_itself_without_retain() {
        check(|f| {
            let u = f.own();
            let x = f.scalar();
            let b = f.array();
            block(vec![constant(x), let_(b, set(u, u, x))], b)
        });
    }

    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn a_retain_of_a_dead_place() {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            let stmts = vec![release(a), retain(a), release(a), constant(r)];
            block(stmts, r)
        });
    }

    /// Releases an owned array, then runs what `read` builds, which reads it.
    fn read_of_a_dead_place(read: impl FnOnce(&mut Fun, VarId) -> Stmt<Counted>) {
        check(|f| {
            let a = f.own();
            let r = f.scalar();
            let stmt = read(f, a);
            block(vec![release(a), stmt, constant(r)], r)
        });
    }

    /// A comprehension from `lb` to `ub` with a scalar cell.
    fn bounded(f: &mut Fun, lb: Option<VarId>, ub: VarId) -> Stmt<Counted> {
        let (iv, cell, r) = (f.array(), f.scalar(), f.array());
        let body = block(vec![constant(cell)], cell);
        let part = Partition { iv, lb, ub, body };
        let_(r, Expr::Tensor(Tensor { parts: vec![part] }))
    }

    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn a_dead_lower_bound() {
        read_of_a_dead_place(|f, a| {
            let ub = f.param(array(), Ownership::Borrowed);
            bounded(f, Some(a), ub)
        });
    }

    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn a_dead_upper_bound() {
        read_of_a_dead_place(|f, a| bounded(f, None, a));
    }

    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn a_dead_folded_array() {
        read_of_a_dead_place(|f, a| {
            let neutral = f.own();
            let (acc, e, r) = (f.array(), f.array(), f.array());
            let fold = Expr::Fold(Fold {
                neutral,
                fun: closure(&[acc, e], block(vec![release(e)], acc)),
                arr: a,
            });
            let_(r, fold)
        });
    }

    #[test]
    #[should_panic(expected = "v0 is used after its last reference was given up")]
    fn a_dead_array_printed() {
        read_of_a_dead_place(|_, a| {
            Stmt::DebugPrint(DebugPrint {
                var: a,
                span: Span::default(),
            })
        });
    }

    /// The first UDF of the family borrows the parameter and the second owns it, so the
    /// wrapper does.
    #[test]
    #[should_panic(expected = "a reference to v0 is given up, but the block holds none")]
    fn a_wrapper_owns_what_a_later_udf_owns() {
        check(|f| {
            let a = f.borrow();
            let r = f.scalar();
            block(vec![let_(r, wrapper_call(0, vec![a]))], r)
        });
    }

    /// `x = t.0; d = g(x);`, where `g` borrows its parameter.
    #[test]
    fn an_operand_that_is_a_component() {
        check(|f| {
            let t = f.pair();
            let (a, b, x) = (f.array(), f.array(), f.array());
            let d = f.scalar();
            let stmts = vec![
                new_array(a),
                new_array(b),
                let_(t, tuple(a, b)),
                let_(x, proj(t, 0)),
                let_(d, call(READ, vec![x])),
                count(RefCountOp::Release, t, Some(0)),
                count(RefCountOp::Release, t, Some(1)),
            ];
            block(stmts, d)
        });
    }

    /// `x = t.0; b = set(i, x, s);` takes the reference of `t.0`, so only `t.1` is released.
    #[test]
    fn a_component_consumed_under_its_other_name() {
        check(|f| {
            let t = f.pair();
            let (a, b, x, y) = (f.array(), f.array(), f.array(), f.array());
            let (i, s) = (f.scalar(), f.scalar());
            let stmts = vec![
                new_array(a),
                new_array(b),
                constant(i),
                constant(s),
                let_(t, tuple(a, b)),
                let_(x, proj(t, 0)),
                let_(y, set(i, x, s)),
                count(RefCountOp::Release, t, Some(1)),
            ];
            block(stmts, y)
        });
    }

    /// `x = t.0; release t.0; d = g(x);` reads the component after it was given up.
    #[test]
    #[should_panic(expected = "v0.0 is used after its last reference was given up")]
    fn a_dead_component_read_under_its_other_name() {
        check(|f| {
            let t = f.pair();
            let (a, b, x) = (f.array(), f.array(), f.array());
            let d = f.scalar();
            let stmts = vec![
                new_array(a),
                new_array(b),
                let_(t, tuple(a, b)),
                let_(x, proj(t, 0)),
                count(RefCountOp::Release, t, Some(0)),
                let_(d, call(READ, vec![x])),
                count(RefCountOp::Release, t, Some(1)),
            ];
            block(stmts, d)
        });
    }

    /// A scalar component of a tuple is no place.
    #[test]
    fn a_tuple_with_a_scalar_component() {
        check(|f| {
            let t = f.var(ValueType::Tuple(vec![array(), scalar()]));
            let a = f.array();
            let (i, r) = (f.scalar(), f.scalar());
            let stmts = vec![
                new_array(a),
                constant(i),
                let_(t, tuple(a, i)),
                count(RefCountOp::Release, t, Some(0)),
                constant(r),
            ];
            block(stmts, r)
        });
    }
}
