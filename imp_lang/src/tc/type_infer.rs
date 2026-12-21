//! # Type inference (`TI`)
//!
//! Gives every variable a type, resolves every call to a UDF or to its family's dispatch
//! wrapper, and proves the body annotations. Uses the shared rules in `tc::rules`, so a later
//! phase can re-type on `Program<Typed>` (Q23).
//!
//! **Runs:** after `SO`, before `DR`. **Input:** `Program<Untyped>`, families sorted by `SO`.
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
//! let i32[5] y = x;  // error: annotation not proven
//! ```
//!
//! ## Edge cases
//!
//! - A variable whose typing failed is `TypeState::Error`. Uses of it report nothing more, so
//!   one user error gives one diagnostic.
//! - A tuple pattern's `TupleArity(k)` annotation is proven with the other annotations: "the
//!   tuple pattern has k elements, but the value has m components" (or "is not a tuple"). A
//!   `Proj` of a variable whose arity annotation fails is `Error` without a diagnostic, so
//!   the annotation's message is the only one.
//! - A `while`'s state type `S` is its `init`'s type, and both closures' parameters get `S`.
//!   `cond`'s result must be a `bool` scalar. `update`'s result must provably be `S`
//!   (`rules::refines`): same base types and arity, every constant and pattern variable of `S`
//!   kept, only `_` refined (Q3, Q8, Q18). There is no widening, so each body is walked once.
//!   An `init` that failed types the parameters `Error` and walks both bodies. Otherwise the
//!   `while` has type `S` even when a check fails, and a body result that is `Error` is not
//!   checked, so one mistake gives one diagnostic.
//! - A tuple operand of anything but `Proj` is an error (Q26), and so is a tuple element
//!   that is itself a tuple. `Proj` of a non-tuple, or past the arity, is an error (Q76).
//! - A `Cond`'s type is the join of its branches; differing base types or tuple arity are an
//!   error.
//! - A call whose name and argument base types match no family is an error ("no function"),
//!   and so is a call that no UDF of the family can match ("no matching instance", Q13). The
//!   message lists each UDF's signature with its first test proven false and the values that
//!   differ: `` `sel(usize[o] idx, ..)` needs `dim(arr) >= shape(idx)[0]` (2 < 3) `` (D9).
//! - A fold splits its array by the neutral element's rank (`rules::fold_cells`): the cells
//!   are the trailing `rank(neutral)` axes, typed as far as the array's type shows them
//!   (`T[_:_]` when the neutral's rank is not known). A tuple
//!   is an error, and so are a base type other than the neutral's, a neutral rank above the
//!   array's known rank, and a cell extent that provably differs from the neutral's. Anything
//!   else is checked at run time by `CGL`.
//! - A fold's closure is typed in place: its first parameter has the accumulator type, its
//!   second the `meet_type` of the neutral's type and the cell type from `fold_cells` (Q15),
//!   which the split check guarantees at run time. A fold that fails before that types its
//!   parameters `Error` and walks the body once.
//! - A call argument carries what `defs` shows of its value (D8): a `usize` constant, the
//!   caller's own pattern variable, or an array literal of them. So `r(3, a)` with
//!   `r(usize n, i32[n] a)` and `a: i32[3]` resolves to the UDF, and `iota(5)` with
//!   `iota(usize n) -> usize[n]` is `usize[5]` (Q17).
//! - A tuple-valued comprehension body is not supported yet (Q75).
//! - A comprehension's `lb` and `ub` whose lengths are two different constants are an
//!   error (Q109). Lengths not known equal are checked at run time by `CGL`.
//! - A bound whose rank provably differs from 1 (a known rank other than 1, or a minimum rank
//!   above 1) is an error. A bound whose rank is not known is checked at run time by `CGL`.
//! - The bounds of all partitions of a comprehension must have equal lengths: two different
//!   constants are an error, other lengths are checked at run time by `CGL` (Q8).
//! - The bodies of a comprehension's partitions must not provably differ in base type, rank or
//!   a constant extent (Q12); the cell is their `meet_type` (D10): `i32[2]` and `i32[n]` give
//!   `i32[2]`, checked at run time by `CGL`.
//! - The elements of an array literal must not provably differ either; the element type is
//!   their `meet_type`, so `[a, b]` with `a: i32[2]`, `b: i32[n]` is `i32[2,2]`. The error
//!   names the meet of the earlier elements and the offending element's type.
//! - A comprehension's leading extent on axis `d` is the max of the partitions' `ub` elements
//!   when all are constants, the pattern variable when all are the same one, else `_`.
//! - The accumulator starts as the neutral element's type. A function result that provably
//!   differs from it (base type, rank, a constant extent) is an error (Q93). The cell is met
//!   with the neutral and never widens the accumulator (Q15, Q94); a less precise result
//!   widens the accumulator to the join and the body is typed again, until stable (Q91). Only
//!   the last iteration's diagnostics are kept.
//! - An `Intrinsic` (the body of an intrinsic declaration) has the scalar type of its `ret`;
//!   its parameters already have their declared scalar types (`rules::type_of`).
//! - Declared parameter types and annotations are put in `normal_form` first, so `join` and
//!   `satisfies` never compare two spellings of one type.
//!
//! ## Implementation
//!
//! Per fundef (`each_fundef_mut`), with `signatures` built once before (collect, then apply).
//! Parameters get their declared types. A forward `VisitMut`: `visit_partition_mut` types each
//! `iv` from its own `ub` before its body; `visit_stmt_mut` walks nested blocks first, then
//! types the `Let`'s rhs with `rules::type_of`, or with `resolve` + `type_of_call` for a `Call`,
//! writing the callee into `CallTarget::resolved`. A `Fold` or a `While` is typed by its own
//! method. `fold` computes the cell type with `fold_cells`, types the closure's parameters, and
//! walks the closure body itself (`visit_closure_mut` does nothing, so the generic walk does
//! not enter it early).
//! Each widening iteration re-types the whole body, overwriting types, `defs` and resolved
//! callees; nested folds multiply the iterations, which the shallow type lattice keeps small.
//! Types are not kept between iterations. `TI` records the definition in a `VarMap`
//! (`rules::Defs`), from which a comprehension's leading axes are read. After the body, each
//! annotation is checked with `rules::satisfies`, and so is the body's result against the
//! declared return type, reported at that type (`Fundef::ret_span`). In debug builds, a fundef
//! that typed a variable `Error` without a diagnostic panics.
//!
//! ## Limitations
//!
//! - `refines` proves a named segment of `S` only by an identical type.
//! - Proofs are syntactic (Q34), and segments are not tracked symbolically (Q52): calls on
//!   values of unknown rank usually go through a dispatch wrapper.
//! - A body's type is checked against the declared return type only after
//!   `erase_pattern_vars` (Q92): base type, tuple arity, constant ranks and constant extents.
//!   A pattern variable is not compared, so `fn f(i32[n] a, i32[m] b) -> i32[n] { b }` passes.
//! - Inherits `SO`'s ordering limits (TODO.md).

use indexmap::IndexMap;
use ustr::Ustr;

use super::{
    rules::{
        Arg, Def, Defs, TypeError, array, bind, erase_pattern_vars, fold_cells, iv_type, join_type,
        meet_type, normal_form, provably_differs, refines, resolve, satisfies, type_of,
        type_of_call,
    },
    signatures::{Signatures, signatures},
};
use crate::{
    ast::{
        AnnotationKind, BaseSignature, Call, CallTarget, Closure, Expr, Fold, Fundef, Let, Node,
        Partition, Program, Proj, Stmt, TypeState, Untyped, Vars, VisitMut, While, each_fundef_mut,
    },
    common::{
        index_vec::{FamilyId, Idx, VarId, VarMap},
        span::Span,
        ty::{BaseType, Type, ValueType},
    },
    diag::Diagnostic,
    driver::Ctx,
    phase::phase_log,
};

pub fn type_infer(p: &mut Program<Untyped>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    let sigs = signatures(p);
    let udfs: Vec<UdfText> = p.fundefs.iter().map(UdfText::of).collect();
    let families: IndexMap<(Ustr, BaseSignature), FamilyId> = (p.families.keys().enumerate())
        .map(|(i, key)| (key.clone(), FamilyId::new(i)))
        .collect();
    let mut diags = Vec::new();
    each_fundef_mut(p, |f| {
        phase_log!("typing {}", f.name);
        for param in f.params {
            f.vars[param.var].ty = TypeState::Known(ValueType::Array(normal_form(&param.ty)));
        }
        let before = diags.len();
        let mut arities: VarMap<Vec<usize>> = VarMap::default();
        for ann in &*f.annotations {
            if let AnnotationKind::TupleArity(k) = ann.kind {
                arities[ann.var].push(k);
            }
        }
        TypeInfer {
            vars: &mut *f.vars,
            sigs: &sigs,
            udfs: &udfs,
            families: &families,
            defs: Defs {
                defs: VarMap::default(),
                pattern_vars: f.pattern_vars,
            },
            arities,
            diags: &mut diags,
        }
        .visit_block_mut(f.body);

        for ann in f.annotations {
            let message = match (&ann.kind, &f.vars[ann.var].ty) {
                (_, TypeState::Error) => continue,
                (_, TypeState::Unknown) => {
                    panic!("TI: an annotated variable is typed with its body")
                }
                (AnnotationKind::Type(want), TypeState::Known(ValueType::Array(ty))) => {
                    if satisfies(ty, &normal_form(want)) {
                        continue;
                    }
                    format!(
                        "cannot prove the annotation `{want}`: the value has type `{}`",
                        show_type(f.vars, ty)
                    )
                }
                (AnnotationKind::Type(want), TypeState::Known(ValueType::Tuple(_))) => {
                    format!("cannot prove the annotation `{want}`: the value is a tuple")
                }
                (AnnotationKind::TupleArity(k), TypeState::Known(ValueType::Tuple(ts))) => {
                    if ts.len() == *k {
                        continue;
                    }
                    format!(
                        "the tuple pattern has {k} elements, but the value has {} components",
                        ts.len()
                    )
                }
                (AnnotationKind::TupleArity(k), TypeState::Known(ValueType::Array(_))) => {
                    format!("the tuple pattern has {k} elements, but the value is not a tuple")
                }
            };
            diags.push(Diagnostic::error(ann.span, message));
        }

        if let TypeState::Known(body) = &f.vars[f.body.ret].ty
            && let Some(message) = check_return(f.vars, body, f.ret)
        {
            diags.push(Diagnostic::error(f.ret_span, message));
        }
        debug_assert!(
            diags.len() > before
                || f.vars
                    .iter_enumerated()
                    .all(|(_, v)| !matches!(v.ty, TypeState::Error)),
            "TI: `{}` has an `Error` type without a diagnostic",
            f.name
        );
    });
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

/// Why the body's type `body` does not prove the declared return type `ret`, checked per tuple
/// element like an annotation, after `erase_pattern_vars` (Q92).
fn check_return(vars: &Vars<Untyped>, body: &ValueType, ret: &ValueType) -> Option<String> {
    let pairs: Vec<_> = match (body, ret) {
        (ValueType::Array(b), ValueType::Array(r)) => vec![(b, r)],
        (ValueType::Tuple(b), ValueType::Tuple(r)) if b.len() == r.len() => {
            b.iter().zip(r).collect()
        }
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
    let (b, r) =
        (pairs.into_iter()).find(|(b, r)| !satisfies(b, &normal_form(&erase_pattern_vars(r))))?;
    Some(format!(
        "cannot prove the return type `{}`: the body has type `{}`",
        show_type(vars, r),
        show_type(vars, b)
    ))
}

/// `ty` with the fundef's names for its pattern variables.
fn show_type(vars: &Vars<Untyped>, ty: &Type<VarId>) -> String {
    ty.map_vars(|v| {
        vars[*v]
            .name
            .map_or_else(|| "?".to_owned(), |s| s.to_string())
    })
    .to_string()
}

/// `ty` as written, a tuple as `(usize, f64[2])`.
fn show_value_type(vars: &Vars<Untyped>, ty: &ValueType) -> String {
    match ty {
        ValueType::Array(ty) => show_type(vars, ty),
        ValueType::Tuple(ts) => {
            let ts: Vec<String> = ts.iter().map(|t| show_type(vars, t)).collect();
            format!("({})", ts.join(", "))
        }
    }
}

/// A UDF's parameter names and its signature as written, for "no matching instance" (D9).
struct UdfText {
    params: Vec<Ustr>,
    sig: String,
}

impl UdfText {
    fn of(f: &Fundef<Untyped>) -> Self {
        let params: Vec<Ustr> = (f.params.iter())
            .map(|p| f.vars[p.var].name.expect("a parameter has a name"))
            .collect();
        let shown: Vec<String> = (f.params.iter().zip(&params))
            .map(|(p, name)| format!("{} {name}", show_type(&f.vars, &p.ty)))
            .collect();
        UdfText {
            params,
            sig: format!("{}({})", f.name, shown.join(", ")),
        }
    }
}

/// Types one fundef's body.
struct TypeInfer<'a> {
    vars: &'a mut Vars<Untyped>,
    sigs: &'a Signatures,
    /// Indexed by `FundefId`.
    udfs: &'a [UdfText],
    /// Every family by name and base signature.
    families: &'a IndexMap<(Ustr, BaseSignature), FamilyId>,
    /// Filled as each `Let` is passed.
    defs: Defs<'a>,
    /// The `TupleArity` annotations of each variable. A `Proj` of a variable whose type fails
    /// one of them is silent: the annotation reports.
    arities: VarMap<Vec<usize>>,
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

    /// Whether `v` has a `TupleArity` annotation that its type does not satisfy.
    fn arity_fails(&self, v: VarId) -> bool {
        let ty = self.ty(v);
        self.arities[v]
            .iter()
            .any(|k| !matches!(ty, Ok(ValueType::Tuple(ts)) if ts.len() == *k))
    }

    /// The type of a `Let`'s `rhs`, at `span`. Resolves a `Call`'s callee, and types the closures
    /// of a `Fold` or `While`.
    fn infer(&mut self, rhs: &mut Expr<Untyped>, span: Span) -> Result<ValueType, TypeError> {
        match rhs {
            Expr::Call(Call { callee, args }) => {
                let args = (args.iter())
                    .map(|&v| Ok(self.defs.arg(v, array(self.ty(v))?)))
                    .collect::<Result<Vec<_>, TypeError>>()?;
                self.call(callee, &args)
            }
            Expr::Fold(fold) => self.fold(fold),
            Expr::While(w) => self.while_(w, span),
            Expr::Proj(Proj { tuple, .. }) if self.arity_fails(*tuple) => {
                Err(TypeError::FromErrorOperand)
            }
            rhs => type_of(rhs, |v| self.ty(v), Some(&self.defs)).map_err(|e| match e {
                TypeError::BodiesDiffer { first, other } => TypeError::Invalid(format!(
                    "the bodies of a comprehension differ in shape or base type: `{}` and `{}`",
                    show_type(self.vars, &first),
                    show_type(self.vars, &other)
                )),
                TypeError::ElementsDiffer {
                    index,
                    earlier,
                    other,
                } => TypeError::Invalid(format!(
                    "array element {index} differs from the earlier elements in shape or base type: `{}` and `{}`",
                    show_type(self.vars, &earlier),
                    show_type(self.vars, &other)
                )),
                e => e,
            }),
        }
    }

    /// A `while` types its closures in place (D6). With `S` the type of `init`, both parameters
    /// get `S`, `cond`'s body must be a `bool` scalar and `update`'s body must refine `S`
    /// (`rules::refines`). Each body is walked once. The `while` has type `S` even when a check
    /// fails, and a body result that is `Error` is not checked, so one mistake gives one
    /// diagnostic. A `while` whose `init` failed types its parameters `Error` and walks the
    /// bodies once.
    fn while_(&mut self, w: &mut While<Untyped>, span: Span) -> Result<ValueType, TypeError> {
        let (&[cond_var], &[update_var]) = (&w.cond.params[..], &w.update.params[..]) else {
            unreachable!("validate: a while closure takes one parameter");
        };
        let bool_scalar = Type::new(BaseType::Bool, vec![]);
        let Ok(state) = self.ty(w.init).cloned() else {
            for p in [cond_var, update_var] {
                self.vars[p].ty = TypeState::Error;
            }
            self.visit_block_mut(&mut w.cond.body);
            self.visit_block_mut(&mut w.update.body);
            return Err(TypeError::FromErrorOperand);
        };
        self.vars[cond_var].ty = TypeState::Known(state.clone());
        self.visit_block_mut(&mut w.cond.body);
        if let Ok(ty) = self.ty(w.cond.body.ret)
            && !matches!(ty, ValueType::Array(t) if satisfies(t, &bool_scalar))
        {
            let message = format!(
                "the `while` condition has type `{}`, expected `bool`",
                show_value_type(self.vars, ty)
            );
            self.diags.push(Diagnostic::error(span, message));
        }
        self.vars[update_var].ty = TypeState::Known(state.clone());
        self.visit_block_mut(&mut w.update.body);
        if let Ok(ty) = self.ty(w.update.body.ret)
            && !refines(ty, &state)
        {
            let message = format!(
                "the `while` update returns `{}`, which is not provably the state type `{}`",
                show_value_type(self.vars, ty),
                show_value_type(self.vars, &state)
            );
            self.diags.push(Diagnostic::error(span, message));
        }
        Ok(state)
    }

    /// Looks up the family by name and argument base types, resolves the callee and types the
    /// call.
    fn call(&self, target: &mut CallTarget, args: &[Arg]) -> Result<ValueType, TypeError> {
        let name = target.name;
        let bases: BaseSignature = args.iter().map(|a| a.ty.base.clone()).collect();
        let Some(&family) = self.families.get(&(name, bases.clone())) else {
            let bases: Vec<String> = bases.iter().map(|b| b.to_string()).collect();
            return Err(TypeError::Invalid(format!(
                "no function `{name}` for ({})",
                bases.join(", ")
            )));
        };
        let Some(callee) = resolve(family, self.sigs, args) else {
            let types: Vec<String> = args.iter().map(|a| show_type(self.vars, a.ty)).collect();
            // Q13, D9: each UDF with its first test that the argument types prove false.
            let reasons: Vec<String> = (self.sigs.families[family].iter())
                .map(|&udf| {
                    let m = bind(&self.sigs.fundefs[udf], args);
                    let (test, values) = m.failure().expect("no UDF can match");
                    let text = &self.udfs[udf.index()];
                    format!(
                        "`{}` needs `{}` ({values})",
                        text.sig,
                        test.display(&text.params)
                    )
                })
                .collect();
            return Err(TypeError::Invalid(format!(
                "no matching instance of `{name}` for ({}): {}",
                types.join(", "),
                reasons.join("; ")
            )));
        };
        phase_log!("`{name}` resolved to {callee:?}");
        target.resolved = Some(callee);
        Ok(type_of_call(&callee, self.sigs, args))
    }

    /// A fold types its closure in place (D9). The first parameter is the accumulator, which
    /// starts as the neutral element's type; the second is the meet of the cell from
    /// `fold_cells` and the neutral (Q15), where `fold_cells` also rejects a split that
    /// provably fails. The body is walked, and its result is joined
    /// with the accumulator: a result that provably differs from it is an error (Q93), a less
    /// precise one widens the accumulator and the body is walked again until stable (Q91). Only
    /// the last walk's diagnostics are kept. The cell never widens the accumulator (Q94). A
    /// fold that fails before the loop types its parameters `Error` and walks the body once.
    fn fold(&mut self, fold: &mut Fold<Untyped>) -> Result<ValueType, TypeError> {
        let &[acc_var, cell_var] = &fold.fun.params[..] else {
            unreachable!("PARSE: a fold closure takes two parameters");
        };
        match self.fold_start(fold) {
            Ok((neutral, cell)) => {
                self.vars[cell_var].ty = TypeState::Known(ValueType::Array(cell));
                self.fold_loop(&mut fold.fun, acc_var, neutral)
            }
            Err(e) => {
                for p in [acc_var, cell_var] {
                    self.vars[p].ty = TypeState::Error;
                }
                self.visit_block_mut(&mut fold.fun.body);
                Err(e)
            }
        }
    }

    /// The neutral element's type and the cell type of `fold`, or why the fold cannot be typed.
    fn fold_start(&self, fold: &Fold<Untyped>) -> Result<(Type<VarId>, Type<VarId>), TypeError> {
        let neutral = array(self.ty(fold.neutral))?;
        let arr = match self.ty(fold.arr) {
            Err(()) => return Err(TypeError::FromErrorOperand),
            Ok(ValueType::Tuple(_)) => {
                return Err(TypeError::Invalid("the folded value is a tuple".to_owned()));
            }
            Ok(ValueType::Array(arr)) => arr,
        };
        match fold_cells(neutral, arr) {
            Ok(cells) => {
                let cell = meet_type(neutral, &cells.ty).expect("`fold_cells` rejected a mismatch");
                Ok((neutral.clone(), cell))
            }
            Err(TypeError::CellsDiffer { cell, neutral }) => Err(TypeError::Invalid(format!(
                "the folded array's cells ({}) differ from the neutral element ({})",
                show_type(self.vars, &cell),
                show_type(self.vars, &neutral)
            ))),
            Err(e) => Err(e),
        }
    }

    /// Walks the body with the accumulator `acc_var` typed `neutral`, widening it until the
    /// body's result joins to it. Each walk overwrites the types, `defs` and resolved callees
    /// of the body; nothing is kept between walks.
    fn fold_loop(
        &mut self,
        fun: &mut Closure<Untyped>,
        acc_var: VarId,
        neutral: Type<VarId>,
    ) -> Result<ValueType, TypeError> {
        let changes =
            || TypeError::Invalid("the fold function changes the accumulator's type".to_owned());
        let mut acc = neutral;
        loop {
            self.vars[acc_var].ty = TypeState::Known(ValueType::Array(acc.clone()));
            let mark = self.diags.len();
            self.visit_block_mut(&mut fun.body);
            let result = match self.ty(fun.body.ret) {
                Err(()) => return Err(TypeError::FromErrorOperand),
                Ok(ValueType::Tuple(_)) => return Err(changes()),
                Ok(ValueType::Array(result)) => result,
            };
            if provably_differs(&acc, result) {
                return Err(changes());
            }
            let joined = join_type(&acc, result).expect("equal base types");
            if joined == acc {
                return Ok(ValueType::Array(acc));
            }
            phase_log!(
                "fold accumulator widened to {}",
                show_type(self.vars, &joined)
            );
            self.diags.truncate(mark);
            acc = joined;
        }
    }
}

impl VisitMut<Untyped> for TypeInfer<'_> {
    /// Walks nested blocks first, then types a `Let`'s lhs and records its definition in
    /// `defs`. A failure is reported at the `Let`'s span, unless an operand already failed, and
    /// the lhs becomes `TypeState::Error`.
    fn visit_stmt_mut(&mut self, s: &mut Stmt<Untyped>) {
        s.walk_mut(self);
        let Stmt::Let(Let { lhs, rhs, span }) = s else {
            return;
        };
        self.defs.defs[*lhs] = Def::of(rhs);
        let ty = match self.infer(rhs, *span) {
            Ok(ty) => TypeState::Known(ty),
            Err(TypeError::FromErrorOperand) => TypeState::Error,
            Err(e) => {
                self.diags.push(e.at(*span));
                TypeState::Error
            }
        };
        self.vars[*lhs].ty = ty;
    }

    /// Does nothing: `fold` types the closure itself, after typing its parameters, so the
    /// generic walk must not enter the body first.
    fn visit_closure_mut(&mut self, _: &mut Closure<Untyped>) {}

    /// Types the partition's `iv` from its own `ub` before its body (`iv_type`). A `ub` that
    /// failed or is a tuple makes the `iv` `Error`; the comprehension's `Let` reports the tuple.
    fn visit_partition_mut(&mut self, p: &mut Partition<Untyped>) {
        self.vars[p.iv].ty = match self.ty(p.ub) {
            Ok(ValueType::Array(ub)) => TypeState::Known(ValueType::Array(iv_type(ub))),
            Ok(ValueType::Tuple(_)) | Err(()) => TypeState::Error,
        };
        p.walk_mut(self);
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
    let i32[_] y = x;
    let i32[_:_] z = v;
    let i32[2:_] w = [x, x];
    0i32
}";
        typed(src);
        assert_eq!(
            errors(
                "fn f(i32[_] x) -> i32 { let i32[5] a = x; 0i32 }",
                Phase::TI
            ),
            ["cannot prove the annotation `i32[5]`: the value has type `i32[_]`"]
        );
        assert_eq!(
            errors(
                "fn f(i32[_:_] v) -> i32 { let i32[_] b = v; 0i32 }",
                Phase::TI
            ),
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
        assert!(
            typed(src).contains("_1: i32[_] = foo@wrapper(x);"),
            "{}",
            typed(src)
        );
    }

    #[test]
    fn rank_mismatch_is_no_matching_instance() {
        let src = "\
fn foo(i32[n] a) -> i32[n] { a }
fn g(i32[_,_] y) -> i32[_] { foo(y) }";
        assert_eq!(
            errors(src, Phase::TI),
            [
                "no matching instance of `foo` for (i32[_,_]): `foo(i32[n] a)` needs `dim(a) == 1` (2 != 1)"
            ]
        );
    }

    /// Q53: two constant vectors of different lengths match no `add`, even though the
    /// rank-polymorphic instances accept each operand on its own.
    #[test]
    fn known_shape_mismatch_is_no_matching_instance() {
        let src = "\
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn add(usize[d>0:shp] a, usize[d>0:shp] b) -> usize[d>0:shp] { [@selVxA(iv, a) + @selVxA(iv, b) : iv < shp] }
fn g() -> usize[5] {
    let four = [0, 1, 2, 3];
    let five = [0, 1, 2, 3, 4];
    four + five
}";
        let diags = run_to(src, Phase::TI).unwrap_err();
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(
            diags[0].message,
            "no matching instance of `add` for (usize[4], usize[5]): \
             `add(usize a, usize b)` needs `dim(a) == 0` (1 != 0); \
             `add(usize[d>0:shp] a, usize[d>0:shp] b)` needs `shape(a) == shape(b)[0..dim(a)]` (axis 0: 4 != 5)"
        );
        assert_eq!(&src[diags[0].span.range()], "four + five");
    }

    /// Q13: `o = 3` but `dim(arr) = 2`, so no `sel` matches; the error names the failing test.
    #[test]
    fn proven_non_match_names_the_failing_test() {
        let src = "\
fn sel(usize[o] idx, i32[o:oshp,i:ishp] arr) -> i32[i:ishp] { arr }
fn g(i32[2,2] m) -> i32[_:_] { sel([0, 1, 0], m) }";
        assert_eq!(
            errors(src, Phase::TI),
            ["no matching instance of `sel` for (usize[3], i32[2,2]): \
                 `sel(usize[o] idx, i32[o:oshp,i:ishp] arr)` needs `dim(arr) >= shape(idx)[0]` (2 < 3)"]
        );
    }

    /// The bound on `a`'s occurrence of `d` applies to `d`, so scalars match no `bnd`.
    #[test]
    fn bound_rejects_scalars() {
        let src = "\
fn bnd(i32[d>0:s] a, i32[d:t] b) -> usize { 1 }
fn g(i32 x) -> usize { bnd(x, x) }";
        assert_eq!(
            errors(src, Phase::TI),
            ["no matching instance of `bnd` for (i32, i32): \
                 `bnd(i32[d>0:s] a, i32[d:t] b)` needs `dim(a) >= 1` (0 < 1)"]
        );
    }

    /// `same`'s lengths are not proven equal for AKD arguments, so the call goes through the
    /// wrapper, which aborts on lengths 3 and 4.
    #[test]
    fn unproven_shared_variable_is_checked_by_the_wrapper() {
        use imp_core::ImpArray;

        use crate::cg::llvm::test_jit::{assert_aborts, jit};

        let src = "
            fn same(i32[n] a, i32[n] b) -> usize { n }
            fn g(i32[m] x, i32[k] y) -> usize { same(x, y) }
        ";
        assert!(typed(src).contains("same@wrapper(x, y)"), "{}", typed(src));
        assert_aborts(
            concat!(
                module_path!(),
                "::unproven_shared_variable_is_checked_by_the_wrapper"
            ),
            "<input>:3: no UDF of `same` accepts these arguments",
            || {
                type Usize2 = unsafe extern "C" fn(
                    *const imp_core::ImpArrayRaw,
                    *const imp_core::ImpArrayRaw,
                ) -> usize;
                let j = jit(src);
                let g = unsafe { j.get::<Usize2>("IMP_g__i32_m__i32_k") };
                let a = ImpArray::vec(vec![1i32, 2, 3]).into_raw();
                let b = ImpArray::vec(vec![1i32, 2, 3, 4]).into_raw();
                unsafe { g.call(&a, &b) };
            },
        );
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
    let (res, b) = if c { (x, y) } else { (y, x) };
    res
}";
        let text = typed(src);
        assert!(text.contains("_9: (i32[_], i32[_]) = if c"), "{text}");
        assert!(text.contains("res: i32[_] = _9.0;"), "{text}");
    }

    #[test]
    fn wrong_name_count_is_reported_once_at_the_pattern() {
        let src = "\
fn f(i32 x) -> (i32, i32) { (x, x) }
fn g() -> i32 {
    let (a, b, c) = f(1i32);
    a
}";
        let diags = run_to(src, Phase::TI).unwrap_err();
        assert_eq!(diags.len(), 1);
        assert_eq!(
            diags[0].message,
            "the tuple pattern has 3 elements, but the value has 2 components"
        );
        assert_eq!(&src[diags[0].span.range()], "(a, b, c)");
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
            (
                "fn f(i32 x) -> i32 { x.0 }",
                "only a tuple can be projected",
            ),
            (
                "fn f(i32 x) -> i32[3] { [(x, x) : iv < [3]] }",
                "a tuple-valued comprehension body is not supported yet",
            ),
            (
                "fn pair(i32 a) -> (i32, i32) { (a, a) }\nfn f(i32 x) -> i32 { fold(x, add, pair(x)) }",
                "the folded value is a tuple",
            ),
            // The comprehension reports its tuple bound; the fold reports nothing more.
            (
                "fn f(i32 x) -> i32 { let t = ([3], [3]); fold(x, add, [x : iv < t]) }",
                operand,
            ),
        ];
        for (f, message) in cases {
            assert_eq!(
                errors(&format!("{prelude}{f}"), Phase::TI),
                [message],
                "{f}"
            );
        }
    }

    /// `debug_print` is a statement, not a call, so its variable may be a tuple.
    #[test]
    fn debug_print_of_a_tuple_is_accepted() {
        let mut ctx = crate::driver::Ctx::new("IMPtest");
        ctx.debug_print = true;
        let src = "fn f(i32 x, i32[n] y) -> i32 { let t = (x, y); debug_print(t); x }";
        let text = crate::test_util::run_to_with(src, Phase::TI, ctx)
            .unwrap_or_else(|d| panic!("unexpected errors: {d:?}"));
        assert!(text.contains("t: (i32, i32[n]) = "), "{text}");
        assert!(text.contains("debug_print(t);"), "{text}");
    }

    #[test]
    fn fold_fills_the_placeholders() {
        let src = "\
fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn mad(i32 k, i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn f(i32[n] x) -> i32 {
    let s = fold(0i32, add, [@selVxA(iv, x) : iv < [n]]);
    fold(s, |a, b| mad(s, a, b), [@selVxA(iv, x) : iv < [n]])
}";
        let text = typed(src);
        assert!(
            text.contains(
                "s: i32 = fold(_5, |__parse1: i32, __parse2: i32| {\n        _8: i32 = add@0(__parse1, __parse2);\n        _8\n    }, _12);"
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "_21: i32 = fold(s, |a: i32, b: i32| {\n        _16: i32 = mad@1(s, a, b);\n        _16\n    }, _20);"
            ),
            "{text}"
        );
    }

    #[test]
    fn fold_function_must_keep_the_accumulator_type() {
        // `foo@0` fits the first step, but its `i32[6]` result does not fit `foo@0` again.
        let src = "\
fn foo(i32[5] a, i32[5] b) -> i32[6] { [0i32 : iv < [6]] }
fn foo(i32[n] a, i32[n] b) -> i32[n] { a }
fn f(i32[5] x) -> i32[_] { fold(x, foo, [x : iv < [3]]) }";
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
fn f(i32[5] x) -> i32[_] { fold(x, foo, [x : iv < [3]]) }";
        let text = typed(src);
        assert!(
            // The cell parameter has the cell type, not the widened accumulator's.
            text.contains(
                "_8: i32[_] = fold(x, |__parse1: i32[_], __parse2: i32[5]| {\n        _3: i32[_] = foo@wrapper(__parse1, __parse2);\n        _3\n    }, _7);"
            ),
            "{text}"
        );
    }

    /// A parameter annotation is an ordinary annotation, proven against the parameter's type.
    #[test]
    fn closure_parameter_annotations_are_proven() {
        let f = |ann: &str| {
            format!("fn f(i32[d:shp] x) -> i32[d:shp] {{ fold(x, |{ann}| a, [x : iv < [3]]) }}")
        };
        let msg = "cannot prove the annotation `i32[_]`: the value has type `i32[d:shp]`";
        assert_eq!(errors(&f("i32[_] a, i32[_] b"), Phase::TI), [msg, msg]);
        let ok = "fn f(i32[5] x) -> i32[5] { fold(x, |i32[5] a, i32[5] b| a, [x : iv < [3]]) }";
        assert!(run_to(ok, Phase::TI).is_ok());
    }

    /// A body that provably changes the accumulator's type is an error.
    #[test]
    fn a_closure_that_changes_the_accumulator_type() {
        assert_eq!(
            errors(
                "fn f(i32[n] a) -> i32 { fold(0i32, |x, y| 1f64, a) }",
                Phase::TI
            ),
            ["the fold function changes the accumulator's type"]
        );
    }

    /// A bare local name is a call of that name: it is reported at the name.
    #[test]
    fn a_bare_local_is_a_call() {
        let src = "fn f(i32 x, i32[n] a) -> i32 { fold(0i32, x, a) }";
        let diags = run_to(src, Phase::TI).unwrap_err();
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].message, "no function `x` for (i32, i32)");
        assert_eq!(&src[diags[0].span.range()], "x");
    }

    /// An early error types the parameters `Error` and still walks the body once.
    #[test]
    fn a_fold_error_before_the_loop_walks_the_body() {
        let src = "\
fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn pair(i32 a) -> (i32, i32) { (a, a) }
fn f(i32 x) -> i32 { fold(x, |a, b| add(a, b), pair(x)) }";
        assert_eq!(errors(src, Phase::TI), ["the folded value is a tuple"]);
    }

    /// Typing the body again after a widening drops the first walk's diagnostics: the failing
    /// call is reported once, whatever the number of iterations.
    #[test]
    fn widening_leaves_one_set_of_diagnostics() {
        let src = "\
fn foo(i32[5] a, i32[5] b) -> i32[_] { a }
fn f(i32[5] x) -> i32[_] { fold(x, |a, b| { let c = foo(a, b); let d = nope(a); c }, [x : iv < [3]]) }";
        assert_eq!(errors(src, Phase::TI), ["no function `nope` for (i32)"]);
    }

    /// Scalar and vector `add`, for folds with `+` (tests have no stdlib).
    const ADD: &str = "\
fn add(i32 a, i32 b) -> i32 { @addSxS(a, b) }
fn add(i32[n] a, i32[n] b) -> i32[n] { [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < [n]] }
";

    /// The cells are the trailing `rank(neutral)` axes of the array, so the function is
    /// resolved on the neutral's and the cell's types.
    #[test]
    fn fold_splits_its_array_by_the_neutral_rank() {
        let src = format!(
            "{ADD}\
fn total(i32[d:shp] arr) -> i32 {{ fold(0i32, +, arr) }}
fn colsum(i32[m,n] arr) -> i32[n] {{ fold([0i32 : _ < [n]], +, arr) }}
fn sumlast(i32[d:shp,n] arr) -> i32[n] {{ fold([0i32 : _ < [n]], +, arr) }}
fn stacked() -> i32[2] {{ fold([0i32 : _ < [2]], +, [[[1i32, 2i32], [3i32, 4i32]] : iv < [3]]) }}"
        );
        let text = typed(&src);
        // total: scalar cells of an array of any rank.
        assert!(
            text.contains(
                "_7: i32 = fold(_3, |__parse1: i32, __parse2: i32| {\n        _6: i32 = add@0(__parse1, __parse2);\n        _6\n    }, arr);"
            ),
            "{text}"
        );
        // colsum: cells i32[n] of an i32[m,n].
        assert!(
            text.contains(
                "_16: i32[n] = fold(_12, |__parse3: i32[n], __parse4: i32[n]| {\n        _15: i32[n] = add@1(__parse3, __parse4);\n        _15\n    }, arr);"
            ),
            "{text}"
        );
        // sumlast: cells i32[n] of an i32[d:shp,n].
        assert!(
            text.contains(
                "_21: i32[n] = fold(_17, |__parse5: i32[n], __parse6: i32[n]| {\n        _20: i32[n] = add@1(__parse5, __parse6);\n        _20\n    }, arr);"
            ),
            "{text}"
        );
        // stacked: cells i32[2] of the comprehension's i32[3,2,2].
        assert!(text.contains("_18: i32[3,2,2] = ["), "{text}");
        assert!(
            text.contains(
                "_19: i32[2] = fold(_4, |__parse7: i32[2], __parse8: i32[2]| {\n        _7: i32[2] = add@1(__parse7, __parse8);\n        _7\n    }, _18);"
            ),
            "{text}"
        );
    }

    #[test]
    fn fold_split_errors() {
        let cases = [
            (
                "fn tooBig(i32[n] arr) -> i32[2,2] { fold([0i32 : _ < [2, 2]], +, arr) }",
                "the neutral element has rank 2, but the folded array only 1",
            ),
            (
                "fn f(i32[n] arr) -> f64 { fold(0f64, +, arr) }",
                "the folded array has base type i32, but the neutral element f64",
            ),
            (
                "fn f(i32[_,3] arr) -> i32[5] { fold([0i32 : _ < [5]], +, arr) }",
                "the folded array's cells (i32[3]) differ from the neutral element (i32[5])",
            ),
        ];
        for (f, message) in cases {
            assert_eq!(errors(&format!("{ADD}{f}"), Phase::TI), [message], "{f}");
        }
        // A less precise cell is met with the neutral and does not widen the accumulator
        // (Q15, Q94). `foo@1` is the `i32[5]` overload.
        let src = "\
fn foo(i32[n] a, i32[n] b) -> i32[n] { a }
fn foo(i32[5] a, i32[5] b) -> i32[5] { a }
fn f(i32[5] x, i32[m] y) -> i32[_] { fold(x, foo, [y : iv < [3]]) }";
        let text = typed(src);
        assert!(
            text.contains(
                "_13: i32[5] = fold(x, |__parse1: i32[5], __parse2: i32[5]| {\n        _8: i32[5] = foo@1(__parse1, __parse2);"
            ),
            "{text}"
        );
    }

    /// On a tie the cell parameter keeps the neutral's pattern names (Q15): `i32[n]` met with
    /// `i32[m]` is `i32[n]`, and `same(i32[k], i32[k])` is resolved for it.
    #[test]
    fn cell_parameter_keeps_the_neutral_names_on_a_tie() {
        let src = "\
fn same(i32[k] a, i32[k] b) -> i32[k] { a }
fn f(i32[n] x, i32[m] y) -> i32[n] { fold(x, same, [y : iv < [3]]) }";
        let text = typed(src);
        assert!(text.contains("|__parse1: i32[n], __parse2: i32[n]|"), "{text}");
        assert!(text.contains("same@0(__parse1, __parse2)"), "{text}");
    }

    #[test]
    fn return_type_mismatch_is_reported_at_the_return_type() {
        let src = "fn g(i32 x) -> bool { x }";
        let diags = run_to(src, Phase::TI).unwrap_err();
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(&src[diags[0].span.range()], "bool");
    }

    #[test]
    fn tuple_pattern_arity_is_proven() {
        let defs = "fn pair() -> (i32, i32) { (1i32, 2i32) }
            fn triple() -> (i32, i32, i32) { (1i32, 2i32, 3i32) }";
        let msg = |pat: &str, rhs: &str| {
            errors(
                &format!("{defs} fn f() -> i32 {{ let {pat} = {rhs}; 0i32 }}"),
                Phase::TI,
            )
        };
        assert_eq!(
            msg("(a, b)", "triple()"),
            ["the tuple pattern has 2 elements, but the value has 3 components"]
        );
        assert_eq!(
            msg("(a, b, c)", "pair()"),
            ["the tuple pattern has 3 elements, but the value has 2 components"]
        );
        assert_eq!(
            msg("(_, _)", "triple()"),
            ["the tuple pattern has 2 elements, but the value has 3 components"]
        );
        assert_eq!(
            msg("(a, b)", "5i32"),
            ["the tuple pattern has 2 elements, but the value is not a tuple"]
        );
        assert!(
            run_to(
                &format!("{defs} fn f() -> i32 {{ let (a, b) = pair(); a }}"),
                Phase::TI
            )
            .is_ok()
        );
    }

    #[test]
    fn annotation_on_a_tuple_or_a_failed_variable() {
        assert_eq!(
            errors("fn f(i32 x) -> i32 { let i32 t = (x, x); x }", Phase::TI),
            ["cannot prove the annotation `i32`: the value is a tuple"]
        );
        assert_eq!(
            errors("fn f(i32 x) -> i32 { let i32 a = h(x); x }", Phase::TI),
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
        typed(
            "fn f(i32 a, i32[d>0:shp] b) -> i32[d>0:shp] { [@addSxS(a, @selVxA(iv, b)) : iv < shp] }",
        );
    }

    #[test]
    fn bounds_of_provably_different_lengths_are_an_error() {
        let msg = "the lower bound has length 2, but the upper bound has length 3";
        assert_eq!(
            errors(
                "fn f(usize[2] lb) -> usize[4, 4, 4] { [1 : lb <= iv < [4, 4, 4]] }",
                Phase::TI
            ),
            [msg]
        );
        assert_eq!(
            errors(
                "fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn f(usize[2] lb, usize[3] ub) -> usize { fold(0, add, [1 : lb <= iv < ub]) }",
                Phase::TI
            ),
            [msg]
        );
        // Not provably different: left to the run-time check in `CGL`.
        typed("fn f(usize[k] lb, usize[3] ub) -> usize[_, _, _] { [1 : lb <= iv < ub] }");
    }

    #[test]
    fn comprehension_with_several_partitions() {
        // The stencil with a fallback: the shape is the max of the `ub`s.
        typed(
            "fn g(i32[3,3] a) -> i32[3,3] { [0i32 : [1,1] <= i < [2,2]; @selVxA(i, a) : i < [3,3]] }",
        );
        // Each `iv` is typed from its own `ub`, even when another partition fixes the rank.
        let text = typed("fn h(usize[_] t) -> i32[_] { [1i32 : i < [2]; 2i32 : j < t] }");
        assert!(text.contains(": (i: usize[1]) < _2;"), "{text}");
        assert!(text.contains(": (j: usize[_]) < t\n"), "{text}");
        assert_eq!(
            errors(
                "fn f() -> usize[_] { [1 : i < [2]; 2 : j < [2, 2]] }",
                Phase::TI
            ),
            [
                "the bounds of a comprehension must have equal lengths, but they have lengths 1 and 2"
            ]
        );
        assert_eq!(
            errors(
                "fn f(i32[n] x) -> i32[_] { [1i32 : i < [2]; x : j < [2]] }",
                Phase::TI
            ),
            ["the bodies of a comprehension differ in shape or base type: `i32` and `i32[n]`"]
        );
    }

    #[test]
    fn array_literal_elements_that_differ() {
        // The error names the meet of the earlier elements (`i32[2]`), not element 0's type.
        assert_eq!(
            errors(
                "fn f(i32[n] x, i32[2] y, i32[3] z) -> i32[_, _] { [x, y, z] }",
                Phase::TI
            ),
            [
                "array element 2 differs from the earlier elements in shape or base type: `i32[2]` and `i32[3]`"
            ]
        );
    }

    #[test]
    fn bounds_of_a_rank_other_than_1_are_an_error() {
        assert_eq!(
            errors(
                "fn f(usize lb) -> usize[_] { [1 : lb <= iv < [4]] }",
                Phase::TI
            ),
            ["the lower bound must be a vector, but its rank is 0"]
        );
        assert_eq!(
            errors(
                "fn f(usize[2, 2] lb) -> usize[_, _] { [1 : lb <= iv < [4, 4]] }",
                Phase::TI
            ),
            ["the lower bound must be a vector, but its rank is 2"]
        );
        assert_eq!(
            errors(
                "fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn f(usize[d>1:s] ub) -> usize { fold(0, add, [1 : iv < ub]) }",
                Phase::TI
            ),
            ["the upper bound must be a vector, but its rank is at least 2"]
        );
        // An unknown rank is not provably different from 1.
        typed("fn f(usize[d:s] ub) -> usize[d:s] { [1 : iv < ub] }");
    }

    #[test]
    fn return_type_pattern_variables_are_not_compared() {
        // A known gap (Q92): `n` is erased to `_`, so an `i32[m]` body passes.
        typed("fn f(i32[n] a, i32[m] b) -> i32[n] { b }");
    }

    /// Q17, D8: a parameter in the return type takes the argument's value when the caller
    /// knows it as a constant or as its own pattern variable, else `_`.
    #[test]
    fn return_type_parameter_takes_a_known_value() {
        let src = "
            fn iota(usize n) -> usize[n] { [0 : iv < [n]] }
            fn first(usize[k] shp) -> i32[k:shp] { [0i32 : iv < shp] }
            fn g(usize n) -> usize {
                let a = iota(5);
                let b = iota(n);
                let c = first([2, 3]);
                0
            }
        ";
        let text = typed(src);
        assert!(text.contains("a: usize[5] = iota@0(_1);"), "{text}");
        assert!(text.contains("b: usize[_] = iota@0(n);"), "{text}");
        assert!(text.contains("c: i32[2,3] = first@1(_6);"), "{text}");
        // A parameter that is the caller's pattern variable is known as that variable.
        let text = typed(
            "fn iota(usize n) -> usize[n] { [0 : iv < [n]] }
fn h(usize m, i32[m] a) -> usize { let b = iota(m); 0 }",
        );
        assert!(text.contains("b: usize[m] = iota@0(m);"), "{text}");
    }

    /// D8: a value occurrence evaluates on a constant argument, so the call resolves to the
    /// UDF, and a constant that provably differs matches no instance (Q13).
    #[test]
    fn value_occurrence_of_a_constant_resolves_statically() {
        let src = "
            fn r(usize n, i32[n] a) -> usize { n }
            fn t(usize[k] shp, i32[k:shp, _:_] a) -> usize { k }
            fn g(i32[3] a, i32[2,3,7] b) -> usize {
                let x = r(3, a);
                let y = t([2, 3], b);
                0
            }
        ";
        let text = typed(src);
        assert!(text.contains("x: usize = r@0(_2, a);"), "{text}");
        assert!(text.contains("y: usize = t@1(_6, b);"), "{text}");
        // A value may be the caller's own pattern variable (Q43): proven through `m`, but not
        // for an argument of unrelated shape.
        let src = "
            fn r(usize n, i32[n] a) -> usize { n }
            fn r(usize n, i32[_:_] a) -> usize { 0 }
            fn h(usize m, i32[m] z, i32[_:_] y) -> usize {
                let x = r(m, z);
                let w = r(m, y);
                0
            }
        ";
        let text = typed(src);
        assert!(text.contains("x: usize = r@0(m, z);"), "{text}");
        assert!(text.contains("w: usize = r@wrapper(m, y);"), "{text}");
        assert_eq!(
            errors(
                "fn r(usize n, i32[n] a) -> usize { n }
fn g(i32[3] a) -> usize { r(2, a) }",
                Phase::TI
            ),
            [
                "no matching instance of `r` for (usize, i32[3]): `r(usize n, i32[n] a)` needs \
                 `n == shape(a)[0]` (2 != 3)"
            ]
        );
        assert_eq!(
            errors(
                "fn t(usize[k] shp, i32[k:shp, _:_] a) -> usize { k }
fn g(i32[3,2] a) -> usize { t([2, 3], a) }",
                Phase::TI
            ),
            [
                "no matching instance of `t` for (usize[2], i32[3,2]): `t(usize[k] shp, \
                 i32[k:shp,_:_] a)` needs `shp == shape(a)[0..shape(shp)[0]]` (axis 0: 2 != 3)"
            ]
        );
    }

    #[test]
    fn value_sum_that_overflows_does_not_match() {
        // `usize::MAX + 2` wraps to 1 = dim(a); like CGL and CGRS (F7), an overflowing sum
        // matches no rank.
        assert_eq!(
            errors(
                "fn q(usize n, usize k, i32[n:s, k:t] a) -> usize { 1 }
fn g(i32[1] a) -> usize { q(18446744073709551615, 2, a) }",
                Phase::TI
            ),
            [
                "no matching instance of `q` for (usize, usize, i32[1]): `q(usize n, usize k, \
                 i32[n:s,k:t] a)` needs `dim(a) == n + k` (the sum overflows)"
            ]
        );
    }

    /// Local helpers: tests have no stdlib.
    const WHILE_PRELUDE: &str = "\
fn add(usize a, usize b) -> usize { @addSxS(a, b) }
fn lt(usize a, usize b) -> bool { @ltSxS(a, b) }
fn ne(usize a, usize b) -> bool { @neSxS(a, b) }
fn mod(usize a, usize b) -> usize { @modSxS(a, b) }
";

    fn while_errors(body: &str) -> Vec<String> {
        errors(&format!("{WHILE_PRELUDE}{body}"), Phase::TI)
    }

    /// D6: example 1, the `while` has the type of `init`, here a tuple.
    #[test]
    fn while_has_the_state_type() {
        let src = format!(
            "{WHILE_PRELUDE}fn and(bool a, bool b) -> bool {{ @andSxS(a, b) }}
fn le(f64 a, f64 b) -> bool {{ @leSxS(a, b) }}
fn norm_sq(f64[2] v) -> f64 {{ @addSxS(@mulSxS(@selVxA([0], v), @selVxA([0], v)), @mulSxS(@selVxA([1], v), @selVxA([1], v))) }}
fn mul(f64[2] a, f64[2] b) -> f64[2] {{ [@mulSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < [2]] }}
fn plus(f64[2] a, f64[2] b) -> f64[2] {{ [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < [2]] }}
fn f(f64[2] c, usize depth) -> (usize, f64[2]) {{
    while(
        (0usize, c),
        |(t, v)| and(lt(t, depth), le(norm_sq(v), 4f64)),
        |(t, v)| {{
            let t = add(t, 1);
            let v = plus(mul(v, v), c);
            (t, v)
        }}
    )
}}"
        );
        let text = typed(&src);
        assert!(text.contains(": (usize, f64[2]) = while("), "{text}");
    }

    /// Q18: an `init` computed by a call has no pattern variable, so its state is `i32[_]`.
    #[test]
    fn while_state_of_a_computed_init_is_all_wildcard() {
        let cat = "fn cat(i32[n] a, i32[m] b) -> i32[o] { a }
fn plus(i32[n] a, i32[n] b) -> i32[n] { [@addSxS(@selVxA(iv, a), @selVxA(iv, b)) : iv < [n]] }
";
        typed(&format!(
            "{cat}fn f(i32[n] a, bool c) -> i32[_] {{ while(cat(a, a), |x| c, |x| plus(x, x)) }}"
        ));
        typed(&format!(
            "{cat}fn f(i32[n] a, bool c) -> i32[_] {{ while(cat(a, a), |x| c, |x| a) }}"
        ));
    }

    /// An `i32[_>0:_]` state is not refined by a scalar.
    #[test]
    fn while_scalar_update_does_not_refine_a_nonscalar_state() {
        assert_eq!(
            errors(
                "fn f(i32[_>0:_] b, bool c) -> i32[_>0:_] { while(b, |x| c, |x| 5i32) }",
                Phase::TI
            ),
            ["the `while` update returns `i32`, which is not provably the state type `i32[_>0:_]`"]
        );
    }

    /// Known gap (Q92, TODO.md): the declared-return check drops minimum ranks.
    #[test]
    fn return_type_check_drops_its_minimum_rank() {
        typed("fn f() -> i32[_>0:_] { 5i32 }");
    }

    #[test]
    fn while_gcd_and_annotated_pattern_are_accepted() {
        typed(&format!(
            "{WHILE_PRELUDE}fn gcd(usize a, usize b) -> usize {{
    let (g, _) = while((a, b), |(_, b)| ne(b, 0), |(a, b)| (b, mod(a, b)));
    g
}}
fn count_up(usize n) -> usize {{
    let (k, _) = while((0usize, n), |(usize k, usize m)| lt(k, m), |(k, m)| (add(k, 1), m));
    k
}}"
        ));
    }

    /// Q8, Q18: `update` keeps every constant and pattern variable of the state type.
    #[test]
    fn while_update_must_refine_the_state_type() {
        let ok = format!(
            "{WHILE_PRELUDE}fn f(i32[n] a, i32[_] b, bool c) -> i32[_] {{
    let x = while(a, |x| c, |x| x);
    let y = while(b, |x| c, |x| [1i32, 2i32]);
    let z = while(b, |x| c, |x| a);
    z
}}"
        );
        typed(&ok);
        let f = |init: &str, update: &str| {
            while_errors(&format!(
                "fn f(i32[n] a, i32[_] b, bool c) -> i32[_] {{ while({init}, |x| c, |x| {update}) }}"
            ))
        };
        assert_eq!(
            f("a", "[1i32, 2i32]"),
            ["the `while` update returns `i32[2]`, which is not provably the state type `i32[n]`"]
        );
        assert_eq!(
            f("a", "b"),
            ["the `while` update returns `i32[_]`, which is not provably the state type `i32[n]`"]
        );
    }

    #[test]
    fn while_condition_must_be_a_bool_scalar() {
        let f = |cond: &str| {
            while_errors(&format!(
                "fn f(i32[n] a, bool c, usize k) -> i32[n] {{ while(a, |x| {cond}, |x| x) }}"
            ))
        };
        assert_eq!(
            f("[c, c]"),
            ["the `while` condition has type `bool[2]`, expected `bool`"]
        );
        assert_eq!(
            f("k"),
            ["the `while` condition has type `usize`, expected `bool`"]
        );
    }

    #[test]
    fn while_tuple_against_array_state() {
        assert_eq!(
            while_errors("fn f(i32[n] a, bool c) -> i32[n] { while(a, |x| c, |x| (x, x)) }"),
            [
                "the `while` update returns `(i32[n], i32[n])`, which is not provably the state type `i32[n]`"
            ]
        );
    }

    /// D4: a wrong pattern arity gives the annotation's message only.
    #[test]
    fn while_pattern_arity_mismatch_gives_one_diagnostic() {
        assert_eq!(
            while_errors(
                "fn f(i32[n] a, bool c) -> (usize, i32[n]) {
    while((0usize, a), |s| c, |(x, y, z)| (x, y))
}"
            ),
            ["the tuple pattern has 3 elements, but the value has 2 components"]
        );
        assert_eq!(
            while_errors("fn f(i32[n] a, bool c) -> i32[n] { while(a, |s| c, |(x, y)| x) }"),
            ["the tuple pattern has 2 elements, but the value is not a tuple"]
        );
    }

    /// A bare name on a tuple state is a call with a tuple argument, which is not an operand.
    #[test]
    fn while_bare_name_on_a_tuple_state() {
        let src = format!(
            "{WHILE_PRELUDE}fn g(usize a) -> bool {{ lt(a, 1) }}
fn f(usize k) -> (usize, usize) {{ while((k, k), g, |s| s) }}"
        );
        let Err(diags) = run_to(&src, Phase::TI) else {
            panic!("expected errors");
        };
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(
            diags[0].message,
            "a tuple cannot be an operand; take it apart first (`t.0`)"
        );
        assert_eq!(&src[diags[0].span.range()], "g");
    }

    /// `init` is `i32`, not `usize`, so `lt` has no instance: one diagnostic, and the `while`
    /// still has its state type.
    #[test]
    fn while_state_type_comes_from_init() {
        assert_eq!(
            while_errors(
                "fn f(f64[2] c, usize depth) -> (i32, f64[2]) {
    while((0i32, c), |(t, v)| lt(t, depth), |(t, v)| (t, v))
}"
            ),
            ["no function `lt` for (i32, usize)"]
        );
    }

    #[test]
    fn while_unknown_function_in_update_is_reported_once() {
        assert_eq!(
            while_errors("fn f(i32[n] a, bool c) -> i32[n] { while(a, |x| c, |x| nope(x)) }"),
            ["no function `nope` for (i32)"]
        );
    }

    #[test]
    fn while_with_a_failed_init_reports_once() {
        assert_eq!(
            while_errors("fn f(i32[n] a, bool c) -> i32[n] { while(nope(a), |x| c, |x| x) }"),
            ["no function `nope` for (i32)"]
        );
    }
}
