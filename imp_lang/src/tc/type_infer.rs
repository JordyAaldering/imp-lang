//! # Type inference (`TI`)
//!
//! Gives every variable a type, resolves every call to a UDF or to its family's dispatch
//! wrapper, and proves the body annotations. Uses the shared rules in `tc::rules`, so a later
//! phase can re-type on `IR<Typed>` (Q23).
//!
//! **Runs:** after `SO`, before `DR`. **Input:** `IR<Untyped>`, families sorted by `SO`.
//! **Establishes** (when it returns `Ok`): every `VarInfo::ty` is `Known`, every
//! `CallTarget::resolved` is `Some`, every annotation holds. `DR` relies on all three.
//!
//! ## Examples
//!
//! ```imp
//! // foo(i32[5]), foo(i32[n]), foo(i32[_:_]); x: i32[_]
//! let r = foo(x);     // Wrapper(foo), r: i32[_]  (join of i32[5] and i32[n], Q45)
//! // only foo(i32[n] a, i32[n] b); a: i32[_]
//! let s = foo(a, a);  // Udf(foo#0), s: as foo's return with n := a's extent
//! let y: i32[5] = x;  // error: annotation not proven
//! ```
//!
//! ## Edge cases
//!
//! - A variable whose typing failed is `TypeState::Error`. Uses of it report nothing more, so
//!   one user error gives one diagnostic.
//! - A tuple operand of anything but `Proj` is an error (Q26), and so is a tuple element
//!   that is itself a tuple. `Proj` of a non-tuple, or past the arity, is an error (Q76).
//! - A `Cond`'s type is the join of its branches; differing base types or tuple arity are an
//!   error.
//! - A call whose name and argument base types match no family is an error ("no function"),
//!   and so is a call that no UDF of the family can match ("no matching instance").
//! - A fold function takes exactly two placeholders: the first gets the accumulator, the
//!   second the element (the selection body's type). A tuple-valued comprehension or fold body
//!   is not supported yet (Q75). A fold checks its bounds before its body.
//! - A comprehension's or fold's `lb` and `ub` whose lengths are two different constants are an
//!   error (Q109). Lengths not known equal are checked at run time by `CGC`.
//! - A bound whose rank provably differs from 1 (a known rank other than 1, or a minimum rank
//!   above 1) is an error. A bound whose rank is not known is checked at run time by `CGC`.
//! - The accumulator starts as the neutral element's type. An element or function result that
//!   provably differs from it (base type, rank, a constant extent) is an error (Q93). A less
//!   precise element is accepted as it is; a less precise result widens the accumulator to the
//!   join and the call is resolved again, until stable (Q91, Q94).
//! - Declared parameter types and annotations are put in `normal_form` first, so `join` and
//!   `satisfies` never compare two spellings of one type.
//!
//! ## Implementation
//!
//! Per fundef (`each_fundef_mut`), with `signatures` built once before (collect, then apply).
//! Parameters get their declared types. A forward `VisitMut`: `visit_tensor_mut` types the `iv`
//! from `ub` before the body; `visit_stmt_mut` walks nested blocks first, then types the
//! `Let`'s rhs with `rules::type_of`, or with `resolve` + `type_of_call` for `Call`/`Fold`,
//! writing the callee into `CallTarget::resolved`, and records the definition in a `VarMap`
//! (`rules::Defs`), from which a comprehension's leading axes are read. After the body, each
//! annotation is checked with `rules::satisfies`, and so is the body's result against the
//! declared return type, reported at that type (`Fundef::ret_span`). In debug builds, a fundef
//! that typed a variable `Error` without a diagnostic panics.
//!
//! ## Limitations
//!
//! - Proofs are syntactic (Q34), and segments are not tracked symbolically (Q52): calls on
//!   values of unknown rank usually go through a dispatch wrapper.
//! - A body's type is checked against the declared return type only after
//!   `erase_pattern_vars` (Q92): base type, tuple arity, constant ranks and constant extents.
//!   A pattern variable is not compared, so `fn f(i32[n] a, i32[m] b) -> i32[n] { b }` passes.
//! - Inherits `SO`'s ordering limits (TODO.md).

use indexmap::IndexMap;

use super::{
    rules::{
        Def, Defs, TypeError, array, bounds, erase_pattern_vars, iv_type, join_type, normal_form, provably_differs,
        resolve, satisfies, type_of, type_of_call,
    },
    signatures::{Signatures, signatures},
};
use crate::{
    common::{
        index_vec::{FamilyId, Idx, VarId, VarMap},
        symbol::Symbol,
        ty::{Type, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
    ir::{
        BaseSignature, CallTarget, Expr, Fold, Program, Stmt, Tensor, TypeState, Untyped, Vars, VisitMut,
        each_fundef_mut, walk_stmt_mut, walk_tensor_mut,
    },
    phase::phase_log,
};

pub fn type_infer(p: &mut Program<Untyped>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let sigs = signatures(p);
    let families: IndexMap<(Symbol, BaseSignature), FamilyId> = (p.families.keys().enumerate())
        .map(|(i, key)| (key.clone(), FamilyId::new(i)))
        .collect();
    let mut diags = Vec::new();
    each_fundef_mut(p, |f| {
        phase_log!("typing {}", f.name);
        for param in f.params {
            f.vars[param.var].ty = TypeState::Known(ValueType::Array(normal_form(&param.ty)));
        }
        let before = diags.len();
        TypeInfer {
            vars: &mut *f.vars,
            sigs: &sigs,
            families: &families,
            defs: Defs {
                defs: VarMap::default(),
                pattern_vars: f.pattern_vars,
            },
            diags: &mut diags,
        }
        .visit_block_mut(f.body);
        debug_assert!(
            diags.len() > before || f.vars.iter_enumerated().all(|(_, v)| !matches!(v.ty, TypeState::Error)),
            "TI: `{}` has an `Error` type without a diagnostic",
            f.name
        );

        for ann in f.annotations {
            let message = match &f.vars[ann.var].ty {
                TypeState::Known(ValueType::Array(ty)) if satisfies(ty, &normal_form(&ann.ty)) => continue,
                TypeState::Known(ValueType::Array(ty)) => format!(
                    "cannot prove the annotation `{}`: the value has type `{}`",
                    ann.ty,
                    show_type(f.vars, ty)
                ),
                TypeState::Known(ValueType::Tuple(_)) => {
                    format!("cannot prove the annotation `{}`: the value is a tuple", ann.ty)
                }
                TypeState::Error => continue,
                TypeState::Unknown => panic!("TI: an annotated variable is typed with its body"),
            };
            diags.push(Diagnostic::error(ann.span, message));
        }

        if let TypeState::Known(body) = &f.vars[f.body.ret].ty
            && let Some(message) = check_return(f.vars, body, f.ret)
        {
            diags.push(Diagnostic::error(f.ret_span, message));
        }
    });
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

/// Why the body's type `body` does not prove the declared return type `ret`, checked per tuple
/// element like an annotation, after `erase_pattern_vars` (Q92).
fn check_return(vars: &Vars<Untyped>, body: &ValueType, ret: &ValueType) -> Option<String> {
    let pairs: Vec<_> = match (body, ret) {
        (ValueType::Array(b), ValueType::Array(r)) => vec![(b, r)],
        (ValueType::Tuple(b), ValueType::Tuple(r)) if b.len() == r.len() => b.iter().zip(r).collect(),
        _ => {
            let describe = |t: &ValueType| match t {
                ValueType::Array(_) => "an array".to_owned(),
                ValueType::Tuple(ts) => format!("a tuple of {} elements", ts.len()),
            };
            return Some(format!(
                "the body is {}, but the declared return type is {}",
                describe(body),
                describe(ret)
            ));
        }
    };
    let (b, r) = (pairs.into_iter()).find(|(b, r)| !satisfies(b, &normal_form(&erase_pattern_vars(r))))?;
    Some(format!(
        "cannot prove the return type `{}`: the body has type `{}`",
        show_type(vars, r),
        show_type(vars, b)
    ))
}

/// `ty` with the fundef's names for its pattern variables.
fn show_type(vars: &Vars<Untyped>, ty: &Type<VarId>) -> String {
    ty.map_vars(|v| vars[*v].name.map_or_else(|| "?".to_owned(), |s| s.to_string()))
        .to_string()
}

/// Types one fundef's body.
struct TypeInfer<'a> {
    vars: &'a mut Vars<Untyped>,
    sigs: &'a Signatures,
    /// Every family by name and base signature.
    families: &'a IndexMap<(Symbol, BaseSignature), FamilyId>,
    /// Filled as each `Let` is passed.
    defs: Defs<'a>,
    diags: &'a mut Vec<Diagnostic>,
}

impl TypeInfer<'_> {
    /// `v`'s type, or `Err(())` if its typing failed. Panics if `v` is not typed yet, which the
    /// walk order rules out (Q85).
    fn ty(&self, v: VarId) -> Result<&ValueType, ()> {
        match &self.vars[v].ty {
            TypeState::Known(ty) => Ok(ty),
            TypeState::Error => Err(()),
            TypeState::Unknown => panic!("TI: variable {} is used before it is typed", v.index()),
        }
    }

    /// The type of `lhs = rhs`. Resolves a `Call`'s or `Fold`'s callee.
    fn infer(&self, lhs: VarId, rhs: &mut Expr<Untyped>) -> Result<ValueType, TypeError> {
        match rhs {
            Expr::Call { callee, args } => {
                let args = (args.iter())
                    .map(|&v| Ok((v, array(self.ty(v))?)))
                    .collect::<Result<Vec<_>, TypeError>>()?;
                self.call(callee, &args)
            }
            Expr::Fold(fold) => self.fold(lhs, fold),
            rhs => type_of(rhs, |v| self.ty(v), Some(&self.defs)),
        }
    }

    /// Looks up the family by name and argument base types, resolves the callee and types the
    /// call.
    fn call(&self, target: &mut CallTarget, args: &[(VarId, &Type<VarId>)]) -> Result<ValueType, TypeError> {
        let name = target.name;
        let bases: BaseSignature = args.iter().map(|(_, ty)| ty.base.clone()).collect();
        let Some(&family) = self.families.get(&(name, bases.clone())) else {
            let bases: Vec<String> = bases.iter().map(|b| b.to_string()).collect();
            return Err(TypeError::Invalid(format!(
                "no function `{name}` for ({})",
                bases.join(", ")
            )));
        };
        let Some(callee) = resolve(family, self.sigs, args) else {
            let types: Vec<String> = args.iter().map(|(_, ty)| show_type(self.vars, ty)).collect();
            return Err(TypeError::Invalid(format!(
                "no matching instance of `{name}` for ({})",
                types.join(", ")
            )));
        };
        phase_log!("`{name}` resolved to {callee:?}");
        target.resolved = Some(callee);
        Ok(type_of_call(&callee, self.sigs, args))
    }

    /// A fold is a call of its function, with the accumulator and the element in the two
    /// placeholders. The fold's own `lhs` stands for the accumulator's variable: it is never
    /// another argument, so `bind` proves nothing equal through it. The accumulator starts as
    /// the neutral element's type and is widened to its join with the call's result until
    /// stable (Q91); an element or result that provably differs from it is an error (Q93). The
    /// element never widens the accumulator (Q94).
    fn fold(&self, lhs: VarId, fold: &mut Fold<Untyped>) -> Result<ValueType, TypeError> {
        let neutral = array(self.ty(fold.neutral))?;
        // The bounds first: a tuple `ub` leaves the body `Error` without a diagnostic.
        let selection = &fold.selection;
        bounds(selection, |v| self.ty(v))?;
        let body = selection.body.ret;
        let elem = match self.ty(body) {
            Err(()) => return Err(TypeError::FromErrorOperand),
            Ok(ValueType::Tuple(_)) => {
                return Err(TypeError::Invalid(
                    "a tuple-valued fold body is not supported yet".to_owned(),
                ));
            }
            Ok(ValueType::Array(elem)) => elem,
        };
        let placeholders = fold.fun.args.iter().filter(|a| a.is_none()).count();
        if placeholders != 2 {
            return Err(TypeError::Invalid(format!(
                "a fold function takes exactly two placeholders `_`, found {placeholders}"
            )));
        }
        if provably_differs(neutral, elem) {
            return Err(TypeError::Invalid(
                "the fold's element type differs from the accumulator's type".to_owned(),
            ));
        }
        let changes = || TypeError::Invalid("the fold function changes the accumulator's type".to_owned());
        let mut acc = neutral.clone();
        loop {
            let result = {
                let mut fill = [(lhs, &acc), (body, elem)].into_iter();
                let args = (fold.fun.args.iter())
                    .map(|a| match a {
                        Some(v) => Ok((*v, array(self.ty(*v))?)),
                        None => Ok(fill.next().expect("two placeholders")),
                    })
                    .collect::<Result<Vec<_>, TypeError>>()?;
                self.call(&mut fold.fun.callee, &args)?
            };
            let ValueType::Array(result) = result else {
                return Err(changes());
            };
            if provably_differs(&acc, &result) {
                return Err(changes());
            }
            let joined = join_type(&acc, &result).expect("equal base types");
            if joined == acc {
                return Ok(ValueType::Array(acc));
            }
            phase_log!("fold accumulator widened to {}", show_type(self.vars, &joined));
            acc = joined;
        }
    }
}

impl VisitMut<Untyped> for TypeInfer<'_> {
    /// Walks nested blocks first, then types a `Let`'s lhs and records its definition in
    /// `defs`. A failure is reported at the `Let`'s span, unless an operand already failed, and
    /// the lhs becomes `TypeState::Error`.
    fn visit_stmt_mut(&mut self, s: &mut Stmt<Untyped>) {
        walk_stmt_mut(self, s);
        let Stmt::Let { lhs, rhs, span } = s else {
            return;
        };
        self.defs.defs[*lhs] = Def::of(rhs);
        let ty = match self.infer(*lhs, rhs) {
            Ok(ty) => TypeState::Known(ty),
            Err(TypeError::FromErrorOperand) => TypeState::Error,
            Err(e) => {
                self.diags.push(e.at(*span));
                TypeState::Error
            }
        };
        self.vars[*lhs].ty = ty;
    }

    /// Types the `iv` from `ub` before the body (`iv_type`). A `ub` that failed or is a tuple
    /// makes the `iv` `Error`; the comprehension's `Let` reports the tuple.
    fn visit_tensor_mut(&mut self, t: &mut Tensor<Untyped>) {
        self.vars[t.iv].ty = match self.ty(t.ub) {
            Ok(ValueType::Array(ub)) => TypeState::Known(ValueType::Array(iv_type(ub))),
            Ok(ValueType::Tuple(_)) | Err(()) => TypeState::Error,
        };
        walk_tensor_mut(self, t);
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Phase,
        test_util::{errors, run_to},
    };

    /// The `show` text after `TI`; panics on errors.
    fn typed(src: &str) -> String {
        match run_to(src, Phase::TI) {
            Ok(text) => text,
            Err(diags) => panic!("unexpected errors: {diags:?}"),
        }
    }

    #[test]
    fn annotations_are_proven() {
        let src = "\
fn f(i32[_] x, i32[_:_] v) -> i32 {
    let y: i32[_] = x;
    let z: i32[_:_] = v;
    let w: i32[2:_] = [x, x];
    0i32
}";
        typed(src);
        assert_eq!(
            errors("fn f(i32[_] x) -> i32 { let a: i32[5] = x; 0i32 }", Phase::TI),
            ["cannot prove the annotation `i32[5]`: the value has type `i32[_]`"]
        );
        assert_eq!(
            errors("fn f(i32[_:_] v) -> i32 { let b: i32[_] = v; 0i32 }", Phase::TI),
            ["cannot prove the annotation `i32[_]`: the value has type `i32[_:_]`"]
        );
    }

    #[test]
    fn wrapper_call_is_typed_as_the_join_of_the_selectable_udfs() {
        let src = "\
fn foo(i32[5] a) -> i32[5] { a }
fn foo(i32[n] a) -> i32[n] { a }
fn foo(i32[d:s] a) -> i32[d:s] { a }
fn g(i32[_] x) -> i32[_] { foo(x) }";
        assert!(typed(src).contains("_1: i32[_] = foo@wrapper(x);"), "{}", typed(src));
    }

    #[test]
    fn rank_mismatch_is_no_matching_instance() {
        let src = "\
fn foo(i32[n] a) -> i32[n] { a }
fn g(i32[_,_] y) -> i32[_] { foo(y) }";
        assert_eq!(errors(src, Phase::TI), ["no matching instance of `foo` for (i32[_,_])"]);
    }

    /// Q53: two constant vectors of different lengths match no `add`, even though the
    /// rank-polymorphic instances accept each operand on its own.
    #[test]
    fn known_shape_mismatch_is_no_matching_instance() {
        let src = "\
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn add(usize[d>0:shp] a, usize[d>0:shp] b) -> usize[d>0:shp] { { @selVxA(iv, a) + @selVxA(iv, b) | iv < shp } }
fn g() -> usize[5] {
    let four = [0, 1, 2, 3];
    let five = [0, 1, 2, 3, 4];
    four + five
}";
        let diags = run_to(src, Phase::TI).unwrap_err();
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(
            diags[0].message,
            "no matching instance of `add` for (usize[4], usize[5])"
        );
        assert_eq!(&src[diags[0].span.range()], "four + five");
    }

    #[test]
    fn missing_family_is_reported() {
        let src = "\
fn foo(i32 a) -> i32 { a }
fn g(usize x) -> i32 { foo(x) }";
        assert_eq!(errors(src, Phase::TI), ["no function `foo` for (usize)"]);
    }

    #[test]
    fn an_error_propagates_without_more_diagnostics() {
        let src = "\
fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn g(i32 x) -> i32 {
    let a = h(x);
    let b = a + 1i32;
    let t = (a, b);
    let c = t.0;
    [c, c]
}";
        assert_eq!(errors(src, Phase::TI), ["no function `h` for (i32)"]);
    }

    #[test]
    fn tuple_conditional_is_typed_as_one_tuple() {
        let src = "\
fn f(bool c, i32[5] x, i32[n] y) -> i32[_] {
    let res, b = if c { (x, y) } else { (y, x) };
    res
}";
        let text = typed(src);
        assert!(text.contains("__scp1: (i32[_], i32[_]) = if c"), "{text}");
        assert!(text.contains("res: i32[_] = __scp1.0;"), "{text}");
    }

    #[test]
    fn wrong_name_count_is_a_projection_out_of_range_at_the_name() {
        let src = "\
fn f(i32 x) -> (i32, i32) { (x, x) }
fn g() -> i32 {
    let a, b, c = f(1i32);
    a
}";
        let diags = run_to(src, Phase::TI).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(
            diags[0].message,
            "tuple index 2 is out of range for a tuple of 2 elements"
        );
        assert_eq!(&src[diags[0].span.range()], "c");
    }

    #[test]
    fn tuple_misuse_is_reported() {
        let prelude = "\
fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn g(i32 a) -> i32 { a }
";
        let operand = "a tuple cannot be an operand; take it apart first (`t.0`)";
        let cases = [
            ("fn f(i32 x, i32 y) -> i32 { (x, y) + 1i32 }", operand),
            ("fn f(i32 x, i32 y) -> i32 { g((x, y)) }", operand),
            ("fn f(i32 x, i32 y) -> i32[1] { [(x, y)] }", operand),
            ("fn f(i32 x) -> i32 { x.0 }", "only a tuple can be projected"),
            (
                "fn f(i32 x) -> i32[3] { { (x, x) | iv < [3] } }",
                "a tuple-valued comprehension body is not supported yet",
            ),
            (
                "fn f(i32 x) -> i32 { fold(x, add, { (x, x) | iv < [3] }) }",
                "a tuple-valued fold body is not supported yet",
            ),
            // The bound is checked before the body, which the tuple `ub` leaves untyped.
            (
                "fn f(i32 x) -> i32 { let t = ([3], [3]); fold(x, add, { x | iv < t }) }",
                operand,
            ),
        ];
        for (f, message) in cases {
            assert_eq!(errors(&format!("{prelude}{f}"), Phase::TI), [message], "{f}");
        }
    }

    #[test]
    fn fold_fills_the_placeholders() {
        let src = "\
fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn mad(i32 k, i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn f(i32[n] x) -> i32 {
    let s = fold(0i32, add, { @selVxA(iv, x) | iv < [n] });
    fold(s, mad(s, _, _), { @selVxA(iv, x) | iv < [n] })
}";
        let text = typed(src);
        assert!(text.contains("s: i32 = fold(_5, add@0(_, _), {"), "{text}");
        assert!(text.contains("_13: i32 = fold(s, mad@1(s, _, _), {"), "{text}");
        assert_eq!(
            errors(
                "fn add(i32 a, i32 b) -> i32 { a }\nfn f(i32 x) -> i32 { fold(x, add(_, _, _), { x | iv < [3] }) }",
                Phase::TI
            ),
            ["a fold function takes exactly two placeholders `_`, found 3"]
        );
    }

    #[test]
    fn fold_function_must_keep_the_accumulator_type() {
        // `foo@0` fits the first step, but its `i32[6]` result does not fit `foo@0` again.
        let src = "\
fn foo(i32[5] a, i32[5] b) -> i32[6] { { 0i32 | iv < [6] } }
fn foo(i32[n] a, i32[n] b) -> i32[n] { a }
fn f(i32[5] x) -> i32[_] { fold(x, foo, { x | iv < [3] }) }";
        assert_eq!(
            errors(src, Phase::TI),
            ["the fold function changes the accumulator's type"]
        );
    }

    #[test]
    fn a_less_precise_fold_result_widens_the_accumulator() {
        let src = "\
fn foo(i32[5] a, i32[5] b) -> i32[_] { a }
fn foo(i32[n] a, i32[n] b) -> i32[n] { a }
fn f(i32[5] x) -> i32[_] { fold(x, foo, { x | iv < [3] }) }";
        let text = typed(src);
        assert!(text.contains(": i32[_] = fold(x, foo@wrapper(_, _), { x |"), "{text}");
    }

    #[test]
    fn fold_element_must_have_the_accumulator_type() {
        let src = "\
fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn f(i32 x) -> i32 { fold(0i32, add, { [x, x] | iv < [3] }) }";
        assert_eq!(
            errors(src, Phase::TI),
            ["the fold's element type differs from the accumulator's type"]
        );
        // A less precise element is accepted and does not widen the accumulator (Q94).
        let src = "\
fn foo(i32[n] a, i32[n] b) -> i32[n] { a }
fn f(i32[5] x, i32[m] y) -> i32[_] { fold(x, foo, { y | iv < [3] }) }";
        let text = typed(src);
        assert!(text.contains(": i32[5] = fold(x, foo@wrapper(_, _), { y |"), "{text}");
    }

    #[test]
    fn return_type_mismatch_is_reported_at_the_return_type() {
        let src = "fn g(i32 x) -> bool { x }";
        let diags = run_to(src, Phase::TI).unwrap_err();
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(&src[diags[0].span.range()], "bool");
    }

    #[test]
    fn annotation_on_a_tuple_or_a_failed_variable() {
        assert_eq!(
            errors("fn f(i32 x) -> i32 { let t: i32 = (x, x); x }", Phase::TI),
            ["cannot prove the annotation `i32`: the value is a tuple"]
        );
        assert_eq!(
            errors("fn f(i32 x) -> i32 { let a: i32 = h(x); x }", Phase::TI),
            ["no function `h` for (i32)"]
        );
    }

    #[test]
    fn body_is_checked_against_the_return_type() {
        assert_eq!(
            errors("fn f(i32 x) -> bool { x }", Phase::TI),
            ["cannot prove the return type `bool`: the body has type `i32`"]
        );
        assert_eq!(
            errors("fn f(usize[4] x) -> usize[5] { x }", Phase::TI),
            ["cannot prove the return type `usize[5]`: the body has type `usize[4]`"]
        );
        assert_eq!(
            errors("fn f(i32 x) -> (i32, bool) { (x, x) }", Phase::TI),
            ["cannot prove the return type `bool`: the body has type `i32`"]
        );
        assert_eq!(
            errors("fn f(i32 x) -> (i32, i32) { x }", Phase::TI),
            ["the body is an array, but the declared return type is a tuple of 2 elements"]
        );
        // Erased to `i32[_:_]`, which the comprehension's `i32[_:_]` proves.
        typed("fn f(i32 a, i32[d>0:shp] b) -> i32[d>0:shp] { { @addSxS(a, @selVxA(iv, b)) | iv < shp } }");
    }

    #[test]
    fn bounds_of_provably_different_lengths_are_an_error() {
        let msg = "the lower bound has length 2, but the upper bound has length 3";
        assert_eq!(
            errors(
                "fn f(usize[2] lb) -> usize[4, 4, 4] { { 1 | lb <= iv < [4, 4, 4] } }",
                Phase::TI
            ),
            [msg]
        );
        assert_eq!(
            errors(
                "fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn f(usize[2] lb, usize[3] ub) -> usize { fold(0, add, { 1 | lb <= iv < ub }) }",
                Phase::TI
            ),
            [msg]
        );
        // Not provably different: left to the run-time check in `CGC`.
        typed("fn f(usize[k] lb, usize[3] ub) -> usize[_, _, _] { { 1 | lb <= iv < ub } }");
    }

    #[test]
    fn bounds_of_a_rank_other_than_1_are_an_error() {
        assert_eq!(
            errors("fn f(usize lb) -> usize[_] { { 1 | lb <= iv < [4] } }", Phase::TI),
            ["the lower bound must be a vector, but its rank is 0"]
        );
        assert_eq!(
            errors(
                "fn f(usize[2, 2] lb) -> usize[_, _] { { 1 | lb <= iv < [4, 4] } }",
                Phase::TI
            ),
            ["the lower bound must be a vector, but its rank is 2"]
        );
        assert_eq!(
            errors(
                "fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn f(usize[d>1:s] ub) -> usize { fold(0, add, { 1 | iv < ub }) }",
                Phase::TI
            ),
            ["the upper bound must be a vector, but its rank is at least 2"]
        );
        // An unknown rank is not provably different from 1.
        typed("fn f(usize[d:s] ub) -> usize[d:s] { { 1 | iv < ub } }");
    }

    #[test]
    fn return_type_pattern_variables_are_not_compared() {
        // A known gap (Q92): `n` is erased to `_`, so an `i32[m]` body passes.
        typed("fn f(i32[n] a, i32[m] b) -> i32[n] { b }");
    }

    #[test]
    fn stdlib_is_fully_typed_and_resolved() {
        let text = typed(include_str!("../../../stdlib/src/stdlib.imp"));
        assert!(!text.contains('?'), "an unresolved call:\n{text}");
        assert!(!text.contains("<error>"), "{text}");
    }

    #[test]
    fn simple_imp_is_typed_and_add_demo_goes_through_the_wrapper() {
        let text = typed(include_str!("../../../example/src/simple.imp"));
        let add_demo = &text[text.find("fn add_demo").unwrap()..];
        let add_demo = &add_demo[..add_demo.find("\n}\n").unwrap()];
        assert!(add_demo.contains("add@wrapper(four, five)"), "{add_demo}");
    }
}
