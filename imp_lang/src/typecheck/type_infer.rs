//! # Type inference (`typecheck::type_infer`)
//!
//! Gives every variable a type, resolves every call to a UDF or to its family's dispatch
//! wrapper, and proves the body annotations. Uses the shared rules in `typecheck::rules`, so a
//! later phase can re-type on `Program<Typed>`.
//!
//! **Runs:** after `typecheck::sort_overloads`, before `typecheck::resolve_dispatch`. **Input:**
//! `Program<Untyped>`, families sorted by `typecheck::sort_overloads`.
//! **Establishes** (when it returns `Ok`): every `VarInfo::ty` is `Known`, every
//! `CallTarget::resolved` is `Some`, every annotation holds. `typecheck::resolve_dispatch` relies
//! on all three.
//!
//! ## Examples
//!
//! ```imp
//! // foo(i32[5]), foo(i32[n]), foo(i32[_:_]); x: i32[_]
//! let r = foo(x);     // Wrapper(foo), r: i32[_]  (join of i32[5] and i32[n])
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
//!   kept, only `_` refined. There is no widening, so each body is walked once.
//!   An `init` that failed types the parameters `Error` and walks both bodies. Otherwise the
//!   `while` has type `S` even when a check fails, and a body result that is `Error` is not
//!   checked, so one mistake gives one diagnostic.
//! - A tuple operand of anything but `Proj` is an error, and so is a tuple element
//!   that is itself a tuple. `Proj` of a non-tuple, or past the arity, is an error.
//! - A `Cond`'s type is the join of its branches; differing base types or tuple arity are an
//!   error.
//! - A call whose name and argument base types match no family is an error ("no function"),
//!   and so is a call that no UDF of the family can match ("no matching instance"). The
//!   message lists each UDF's signature with its first test proven false and the values that
//!   differ: `` `sel(usize[o] idx, ..)` needs `dim(arr) >= shape(idx)[0]` (2 < 3) ``.
//! - A fold splits its array by the neutral element's rank (`rules::fold_cells`): the cells
//!   are the trailing `rank(neutral)` axes, typed as far as the array's type shows them
//!   (`T[_:_]` when the neutral's rank is not known). A tuple
//!   is an error, and so are a base type other than the neutral's, a neutral rank above the
//!   array's known rank, and a cell extent that provably differs from the neutral's. Anything
//!   else is checked at run time by `codegen::llvm`.
//! - A fold's closure is typed in place: its first parameter has the accumulator type, its
//!   second the `meet_type` of the neutral's type and the cell type from `fold_cells`,
//!   which the split check guarantees at run time. A fold that fails before that types its
//!   parameters `Error` and walks the body once.
//! - A call argument carries what `defs` shows of its value: a `usize` constant, the
//!   caller's own pattern variable, or an array literal of them. So `r(3, a)` with
//!   `r(usize n, i32[n] a)` and `a: i32[3]` resolves to the UDF, and `iota(5)` with
//!   `iota(usize n) -> usize[n]` is `usize[5]`.
//! - A tuple-valued comprehension body is not supported yet.
//! - A comprehension's `lb` and `ub` whose lengths are two different constants are an
//!   error. Lengths not known equal are checked at run time by `codegen::llvm`.
//! - A bound whose rank provably differs from 1 (a known rank other than 1, or a minimum rank
//!   above 1) is an error, and so is one whose base type is not `usize`. After such an upper
//!   bound the index variable is `Error`. A bound whose rank is not known is checked at run
//!   time by `codegen::llvm`.
//! - An index vector of names `[i, j]` annotates its index variable with `usize[2]`, so an upper
//!   bound not provably of length 2 is an error, whatever the lower bound: "expected an index
//!   vector of length 2, but its upper bound gives it type `usize[d]`". A handwritten
//!   `usize[k]` annotation on an index variable gets the same message.
//! - The bounds of all partitions of a comprehension must have equal lengths: two different
//!   constants are an error, other lengths are checked at run time by `codegen::llvm`.
//! - The bodies of a comprehension's partitions must not provably differ in base type, rank or
//!   a constant extent; the cell is their `meet_type`: `i32[2]` and `i32[n]` give
//!   `i32[2]`, checked at run time by `codegen::llvm`.
//! - The elements of an array literal must not provably differ either; the element type is
//!   their `meet_type`, so `[a, b]` with `a: i32[2]`, `b: i32[n]` is `i32[2,2]`. The error
//!   names the meet of the earlier elements and the offending element's type.
//! - A comprehension's leading extent on axis `d` is the max of the partitions' `ub` elements
//!   when all are constants, the pattern variable when all are the same one, else `_`.
//! - The accumulator starts as the neutral element's type. The cells (`fold_cells`) and each
//!   function result are checked against the neutral's type, not against the possibly widened
//!   accumulator: a result that provably differs from the neutral's type (base type, rank, a
//!   constant extent) is an error. The cell is met with the neutral and never widens the
//!   accumulator; a less precise result widens the accumulator to the join and the body is
//!   typed again, until stable. Only the last iteration's diagnostics are kept.
//! - An `Intrinsic` (the body of an intrinsic declaration) has the scalar type of its `ret`;
//!   its parameters already have their declared scalar types (`rules::type_of`).
//! - A declared return type is proven when the body's type has a known rank: its rank and
//!   constants must be shown. When the body's rank is unknown, a rank that the body's type may
//!   have is trusted (`rules::may_have_rank`): a body `i32[_:_]` may be declared `i32[5]` or
//!   `i32[n]`. A named segment such as `d:s` never proves a known rank, so a body `i32[d:s]` may
//!   be declared neither. A constant is trusted where the body's type shows `_` or an anonymous
//!   segment, and is an error where it shows something else (`rules::contradicts`): a body
//!   `i32[2,d:s]` may not be declared `i32[3,d:s]`. A scalar must always be proven, because the
//!   result is unboxed.
//! - The return type's pattern variables and minimum ranks are only rejected when the body's type
//!   shows something else (`rules::contradicts`): for `-> i32[n]`, a body `i32[m]` or `i32[5]`
//!   is an error ("contradicts"), and a body `i32[_]` is trusted. Body variables are not
//!   compared, so each accepts any extent, rank or shape.
//! - A body variable must fit its use in the return type (`rules::body_var_misuse`): a `usize`
//!   scalar as an extent or a rank, a `usize` vector as a shape. An unknown rank is accepted.
//! - A message names a copy by what it copies: after `let o = n;`, `-> i32[o]` is shown as
//!   `i32[n]`.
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
//! Types are not kept between iterations. `typecheck::type_infer` records the definition in a
//! `VarMap` (`rules::Defs`), from which a comprehension's leading axes are read. After the body,
//! each annotation is checked with `rules::satisfies`, and the body's result against the
//! declared return type with `satisfies` or `may_have_rank`, then `contradicts`, reported at
//! that type (`Fundef::ret_span`), where `check_body_vars` reports too. In debug builds, a
//! fundef that typed a variable `Error` without a diagnostic panics.
//!
//! ## Limitations
//!
//! - `refines` proves a named segment of `S` only by an identical type.
//! - Proofs are syntactic, and segments are not tracked symbolically: calls on
//!   values of unknown rank usually go through a dispatch wrapper.
//! - A declared return type's pattern variables and minimum ranks are trusted where
//!   `rules::contradicts` finds no difference. That is mostly `_` and `_:_`, as after calls on
//!   values of unknown rank, but also: a named segment for a minimum rank (`i32[d:s]` for
//!   `i32[_>0:_]`), and a repeated body variable (`i32[o,o]`), which is not compared.
//! - A constant or a known rank in the return type is trusted when the body's rank is unknown;
//!   if it is wrong, callers have undefined behaviour.
//! - Equalities that a call checks at run time are not remembered: with `i32[n] a`, `i32[5] b`
//!   and a `+` that needs equal lengths, `a + b` is `i32[5]`, which does not prove `i32[n]`.
//!   Array literals and comprehensions that combine `i32[n] a` and `i32[m] b` are accepted, and
//!   keep only the first name: `[a, b]` is `i32[2,n]`, so it proves `i32[2,n]` but not `i32[2,m]`.
//! - A fold's function result is only rejected when its type provably differs from the
//!   neutral's (`rules::provably_differs`). A pattern variable differs from nothing, so a
//!   neutral `i32[n]` accepts a result `i32[6]` or `i32[m]`, which `rules::contradicts` rejects
//!   for a declared return type `i32[n]`. A call through a dispatch wrapper has the join of the
//!   selectable UDFs' results as its type, so with neutral `i32[5]`, a UDF that returns `i32[6]`
//!   is hidden behind another that returns `i32[_]`. Sound for dispatch, but looser than the
//!   intended `foldfun :: (T[d:shp], T[d:shp]) -> T[d:shp]`.
//! - Inherits `typecheck::sort_overloads`'s ordering limits.

use std::collections::HashSet;

use indexmap::IndexMap;

use super::{
    rules::{
        Arg, Def, Defs, TypeError, array, bind, body_var_misuse, contradicts, erase_pattern_vars,
        fold_cells, iv_type, join_type, may_have_rank, meet_type, normal_form, provably_differs,
        refines, resolve, satisfies, type_of, type_of_call,
    },
    signatures::{Signatures, signatures},
};
use crate::common::derivation::pattern_uses;
use crate::prelude::*;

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
                    panic!("typecheck::type_infer: an annotated variable is typed with its body")
                }
                (AnnotationKind::Type(want), TypeState::Known(ValueType::Array(ty))) => {
                    if satisfies(ty, &normal_form(want)) {
                        continue;
                    }
                    let ty = show_type(f.vars, ty);
                    match want.shape.0.as_slice() {
                        [AxisPattern::Extent(Extent::Const(len))]
                            if want.base == BaseType::Usize
                                && matches!(f.vars[ann.var].kind, VarKind::IndexVar) =>
                        {
                            format!(
                                "expected an index vector of length {len}, but its upper bound gives it type `{ty}`"
                            )
                        }
                        _ => format!(
                            "cannot prove the annotation `{want}`: the value has type `{ty}`"
                        ),
                    }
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
            && let Some(message) = check_return(f.vars, f.pattern_vars, body, f.ret)
        {
            diags.push(Diagnostic::error(f.ret_span, message));
        }
        for message in check_body_vars(f.vars, f.pattern_vars, f.ret) {
            diags.push(Diagnostic::error(f.ret_span, message));
        }
        debug_assert!(
            diags.len() > before
                || f.vars
                    .iter_enumerated()
                    .all(|(_, v)| !matches!(v.ty, TypeState::Error)),
            "typecheck::type_infer: `{}` has an `Error` type without a diagnostic",
            f.name
        );
    });
    if diags.is_empty() { Ok(()) } else { Err(diags) }
}

/// Why the body's type `body` does not prove the declared return type `ret`, checked per tuple
/// element. A scalar, or a body of known rank, is proven like an annotation after
/// `erase_pattern_vars`; a body of unknown rank must only be able to have the rank of `ret`. Then
/// `ret` must not be contradicted by `body`. Body variables, those not in `pattern_vars`, are
/// erased from `ret` for the comparison, but not from the message.
fn check_return(
    vars: &Vars<Untyped>,
    pattern_vars: &IndexMap<Ustr, VarId>,
    body: &ValueType,
    ret: &ValueType,
) -> Option<String> {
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
    pairs.into_iter().find_map(|(b, r)| {
        let (body, ret) = (show_type(vars, b), show_type(vars, r));
        let r = &r.filter_map_vars(|v| pattern_vars.values().any(|p| p == v).then_some(*v));
        let proven = if b.rank().is_some() || r.is_definitely_scalar() {
            satisfies(b, &normal_form(&erase_pattern_vars(r)))
        } else {
            b.base == r.base && may_have_rank(b, r)
        };
        if !proven {
            Some(format!(
                "cannot prove the return type `{ret}`: the body has type `{body}`"
            ))
        } else if contradicts(b, r) {
            Some(format!(
                "the body's type `{body}` contradicts the return type `{ret}`"
            ))
        } else {
            None
        }
    })
}

/// Why body variables of the return type `ret`, those not in `pattern_vars`, do not fit their
/// uses in it: one message per variable. A variable whose typing failed is skipped.
fn check_body_vars(
    vars: &Vars<Untyped>,
    pattern_vars: &IndexMap<Ustr, VarId>,
    ret: &ValueType,
) -> Vec<String> {
    let types = match ret {
        ValueType::Array(ty) => std::slice::from_ref(ty),
        ValueType::Tuple(types) => types.as_slice(),
    };
    let mut reported = HashSet::new();
    (types.iter().flat_map(pattern_uses))
        .filter(|(v, _)| !pattern_vars.values().any(|p| p == v))
        .filter_map(|(v, used)| {
            let TypeState::Known(ty) = &vars[v].ty else {
                return None;
            };
            let misuse = body_var_misuse(ty, used)?;
            reported
                .insert(v)
                .then(|| format!("body variable `{}` is used as {misuse}", var_name(vars, &v)))
        })
        .collect()
}

/// The fundef's name of variable `v`.
fn var_name(vars: &Vars<Untyped>, v: &VarId) -> String {
    vars[*v]
        .name
        .map_or_else(|| "?".to_owned(), |s| s.to_string())
}

/// `ty` with the fundef's names for its pattern variables.
fn show_type(vars: &Vars<Untyped>, ty: &Type<VarId>) -> String {
    ty.map_vars(|v| var_name(vars, v)).to_string()
}

/// `ty` as written, a tuple as `(usize, f64[2])`.
fn show_value_type(vars: &Vars<Untyped>, ty: &ValueType) -> String {
    ty.map_vars(|v| var_name(vars, v)).to_string()
}

/// A UDF's parameter names and its signature as written, for "no matching instance".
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
    /// walk order rules out.
    fn ty(&self, v: VarId) -> Result<&ValueType, ()> {
        match &self.vars[v].ty {
            TypeState::Known(ty) => Ok(ty),
            TypeState::Error => Err(()),
            TypeState::Unknown => panic!(
                "typecheck::type_infer: variable {} is used before it is typed",
                v.index()
            ),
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
            rhs => type_of(rhs, |v| self.ty(v), Some(&self.defs)),
        }
    }

    /// A `while` types its closures in place. With `S` the type of `init`, both parameters
    /// get `S`, `cond`'s body must be a `bool` scalar and `update`'s body must refine `S`
    /// (`rules::refines`). Each body is walked once. The `while` has type `S` even when a check
    /// fails, and a body result that is `Error` is not checked, so one mistake gives one
    /// diagnostic. A `while` whose `init` failed types its parameters `Error` and walks the
    /// bodies once.
    fn while_(&mut self, w: &mut While<Untyped>, span: Span) -> Result<ValueType, TypeError> {
        let (&[cond_var], &[update_var]) = (&w.cond.params[..], &w.update.params[..]) else {
            unreachable!("validate: a while closure takes one parameter");
        };
        let bool_scalar = Type::scalar(BaseType::Bool);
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
            return Err(TypeError::Invalid(format!(
                "no function `{name}` for ({})",
                BaseType::join(&bases)
            )));
        };
        let Some(callee) = resolve(family, self.sigs, args) else {
            let types: Vec<String> = args.iter().map(|a| show_type(self.vars, a.ty)).collect();
            // Each UDF with its first test that the argument types prove false.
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

    /// A fold types its closure in place. The first parameter is the accumulator, which
    /// starts as the neutral element's type; the second is the meet of the cell from
    /// `fold_cells` and the neutral, where `fold_cells` also rejects a split that
    /// provably fails (so the cells are checked against the neutral's type). The body is
    /// walked, and its result is checked against the neutral's type: a result that provably
    /// differs from it is an error, a less precise one widens the accumulator to the join of
    /// both and the body is walked again until stable. This is still looser than the intended
    /// `foldfun` type (see Limitations). Only the last walk's diagnostics are kept. The cell
    /// never widens the accumulator. A fold that fails before the loop types its parameters
    /// `Error` and walks the body once.
    fn fold(&mut self, fold: &mut Fold<Untyped>) -> Result<ValueType, TypeError> {
        let &[acc_var, cell_var] = &fold.fun.params[..] else {
            unreachable!("parse: a fold closure takes two parameters");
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
        let cells = fold_cells(neutral, arr)?;
        let cell = meet_type(neutral, &cells.ty).expect("`fold_cells` rejected a mismatch");
        Ok((neutral.clone(), cell))
    }

    /// Walks the body with the accumulator `acc_var` typed `neutral`, widening it until the
    /// body's result joins to it. A result that provably differs from `neutral` is an error; the
    /// accumulator shows no rank or constant that `neutral` does not, so it needs no check of
    /// its own. Each walk overwrites the types, `defs` and resolved callees of the body; nothing
    /// is kept between walks.
    fn fold_loop(
        &mut self,
        fun: &mut Closure<Untyped>,
        acc_var: VarId,
        neutral: Type<VarId>,
    ) -> Result<ValueType, TypeError> {
        let changes =
            || TypeError::Invalid("the fold function changes the accumulator's type".to_owned());
        let mut acc = neutral.clone();
        loop {
            self.vars[acc_var].ty = TypeState::Known(ValueType::Array(acc.clone()));
            let mark = self.diags.len();
            self.visit_block_mut(&mut fun.body);
            let result = match self.ty(fun.body.ret) {
                Err(()) => return Err(TypeError::FromErrorOperand),
                Ok(ValueType::Tuple(_)) => return Err(changes()),
                Ok(ValueType::Array(result)) => result,
            };
            if provably_differs(&neutral, result) {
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
            Err(e) => {
                if let Some(message) = e.message(|ty| show_type(self.vars, ty)) {
                    self.diags.push(Diagnostic::error(*span, message));
                }
                TypeState::Error
            }
        };
        self.vars[*lhs].ty = ty;
    }

    /// Does nothing: `fold` types the closure itself, after typing its parameters, so the
    /// generic walk must not enter the body first.
    fn visit_closure_mut(&mut self, _: &mut Closure<Untyped>) {}

    /// Types the partition's `iv` from its own `ub` before its body (`iv_type`). A `ub` that
    /// failed, is a tuple or cannot be a bound makes the `iv` `Error`; the comprehension's `Let`
    /// reports the last two.
    fn visit_partition_mut(&mut self, p: &mut Partition<Untyped>) {
        self.vars[p.iv].ty = match self.ty(p.ub) {
            Ok(ValueType::Array(ub)) => match iv_type(ub) {
                Some(ty) => TypeState::Known(ValueType::Array(ty)),
                None => TypeState::Error,
            },
            Ok(ValueType::Tuple(_)) | Err(()) => TypeState::Error,
        };
        p.walk_mut(self);
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::test_util::run_to;

    /// The `show` text after `typecheck::type_infer`; panics on errors.
    fn typed(src: &str) -> String {
        match run_to(src, Pass::Typecheck(Typecheck::TypeInfer)) {
            Ok(text) => text,
            Err(diags) => panic!("unexpected errors: {diags:?}"),
        }
    }

    /// `same`'s lengths are not proven equal for AKD arguments, so the call goes through the
    /// wrapper, which aborts on lengths 3 and 4.
    #[test]
    fn unproven_shared_variable_is_checked_by_the_wrapper() {
        use imp::ImpArray;

        use crate::codegen::llvm::test_jit::{assert_aborts, call, jit};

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
                let j = jit(src);
                let a = ImpArray::vec(vec![1i32, 2, 3]);
                let b = ImpArray::vec(vec![1i32, 2, 3, 4]);
                call!(j, "IMP_g__i32_m__i32_k"(arr a, arr b) -> usize);
            },
        );
    }

    #[test]
    fn return_type_rejects_what_the_body_contradicts() {
        for (src, ret, body) in [
            (
                "fn f(i32[n] a, i32[m] b) -> i32[n] { b }",
                "i32[n]",
                "i32[m]",
            ),
            (
                "fn f(i32[n] a, i32[5] b) -> i32[n] { b }",
                "i32[n]",
                "i32[5]",
            ),
            (
                "fn f(i32[n] a, i32[m] b) -> (i32[n], i32[n]) { (a, b) }",
                "i32[n]",
                "i32[m]",
            ),
            (
                "fn f(i32[d:s] a, i32[e:t] b) -> i32[d:s] { b }",
                "i32[d:s]",
                "i32[e:t]",
            ),
            (
                "fn f(i32[d:s] a, i32[n] b) -> i32[d:s] { b }",
                "i32[d:s]",
                "i32[n]",
            ),
            (
                "fn f(i32[2:s] a, i32[2:t] b) -> i32[2:s] { b }",
                "i32[2:s]",
                "i32[2:t]",
            ),
            (
                "fn f(i32[n,d:s] a, i32[n,e:t] b) -> i32[n,d:s] { b }",
                "i32[n,d:s]",
                "i32[n,e:t]",
            ),
            (
                "fn f() -> i32[d>0:s] { let d = 1; let s = [1]; 5i32 }",
                "i32[d>0:s]",
                "i32",
            ),
            // `n` is the value of a parameter.
            (
                "fn f(usize n, i32[5] a) -> i32[n] { a }",
                "i32[n]",
                "i32[5]",
            ),
            // Read from the back, after a segment of variable rank.
            (
                "fn f(i32[d:s,n] a, i32[d:s,m] b) -> i32[d:s,n] { b }",
                "i32[d:s,n]",
                "i32[d:s,m]",
            ),
            (
                "fn f(i32[d:s,n] a, i32[e:t,n] b) -> i32[d:s,n] { b }",
                "i32[d:s,n]",
                "i32[e:t,n]",
            ),
            // The same segments in another order.
            (
                "fn f(i32[a:s] x, i32[b:t] y, i32[b:t,a:s] z) -> i32[a:s,b:t] { z }",
                "i32[a:s,b:t]",
                "i32[b:t,a:s]",
            ),
            (
                "fn f(i32[2:s] x, i32[3:t] y, i32[2:s,3:t] z) -> i32[3:t,2:s] { z }",
                "i32[3:t,2:s]",
                "i32[2:s,3:t]",
            ),
            // One segment against several, and the reverse.
            (
                "fn f(i32[5:s] x, i32[2:t,3:u] y) -> i32[5:s] { y }",
                "i32[5:s]",
                "i32[2:t,3:u]",
            ),
            (
                "fn f(i32[5:s] x, i32[2:t,3:u] y) -> i32[2:t,3:u] { x }",
                "i32[2:t,3:u]",
                "i32[5:s]",
            ),
            (
                "fn f(i32[n,m] x, i32[2:s] y) -> i32[n,m] { y }",
                "i32[n,m]",
                "i32[2:s]",
            ),
            // A named rank whose shape is a body variable.
            (
                "fn f(i32[d:_] a, i32[_,_] b) -> i32[d:s] { let s = @shapeA(a); b }",
                "i32[d:s]",
                "i32[_,_]",
            ),
        ] {
            let diags = run_to(src, Pass::Typecheck(Typecheck::TypeInfer)).expect_err(src);
            let want = format!("the body's type `{body}` contradicts the return type `{ret}`");
            assert_eq!(diags.len(), 1, "{src}: {diags:?}");
            assert!(diags[0].message.contains(&want), "{src}: {diags:?}");
        }
    }

    /// Known gap: `[a, b]` needs `n` and `m` to be equal, but only the first name is kept, so
    /// one of the two return types is accepted.
    #[test]
    fn literal_of_differently_named_extents_keeps_the_first() {
        typed("fn f(i32[n] a, i32[m] b) -> i32[2,n] { [a, b] }");
        let src = "fn f(i32[n] a, i32[m] b) -> i32[2,m] { [a, b] }";
        let diags = run_to(src, Pass::Typecheck(Typecheck::TypeInfer)).expect_err(src);
        assert!(
            diags[0]
                .message
                .contains("the body's type `i32[2,n]` contradicts")
        );
    }

    #[test]
    fn return_type_trusts_what_the_body_does_not_show() {
        for src in [
            "fn f(i32[n] a) -> i32[n] { a }",
            "fn f(i32[n] a, i32[_] b) -> i32[n] { b }",
            "fn f(i32[d:s] a, i32[_:_] b) -> i32[d:s] { b }",
            "fn f(i32[d:s] a) -> i32[e:t] { let e = @dimA(a); let t = @shapeA(a); a }",
            "fn f(i32[2:s] a, i32[_,_] b) -> i32[2:s] { b }",
            "fn f(i32[_:_] a) -> i32[d>0:s] { let d = @dimA(a); let s = @shapeA(a); a }",
            "fn f(i32[2:s,3:t] a) -> i32[2:s,3:t] { a }",
            "fn f(i32[2:s] a, i32[3:t] b, i32[_,_,_,_,_] c) -> i32[2:s,3:t] { c }",
            "fn f(i32[2:s] a) -> i32[m,n] { let m = @selVxA([0], s); let n = @selVxA([1], s); a }",
            // `o` is a body variable.
            "fn f(i32[n] a) -> i32[o] { let o = 2; a }",
        ] {
            typed(src);
        }
    }
}
