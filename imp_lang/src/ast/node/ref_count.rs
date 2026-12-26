//! `retain p;` and `release p;`: takes or gives up a reference to an array. Only in
//! `Program<Counted>`: the other invariants use `Never` as `Stmt::RefCount`'s payload.

use super::prelude::*;
use crate::common::ty::Never;

/// What holds a reference: an array variable, or one array component of a tuple variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub var: VarId,
    /// The component of a tuple variable.
    pub elem: Option<usize>,
}

impl Place {
    /// The places of `var`, of type `ty`: itself if it is an array, its array components if it
    /// is a tuple. A surely-scalar value has none.
    pub fn of(var: VarId, ty: &ValueType) -> Vec<Place> {
        let is_array = |ty: &Type<VarId>| !ty.is_definitely_scalar();
        match ty {
            ValueType::Array(ty) if is_array(ty) => vec![Place { var, elem: None }],
            ValueType::Array(_) => Vec::new(),
            ValueType::Tuple(tys) => (tys.iter().enumerate())
                .filter(|(_, ty)| is_array(ty))
                .map(|(i, _)| Place { var, elem: Some(i) })
                .collect(),
        }
    }
}

/// Whether a `RefCount` takes a reference or gives one up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefCountOp {
    Retain,
    Release,
}

/// `retain place;` or `release place;`.
#[derive(Clone, Copy, Debug)]
pub struct RefCount {
    pub op: RefCountOp,
    pub place: Place,
}

impl Node<Counted> for RefCount {
    /// Uses the place's variable.
    fn walk<V: Visit<Counted> + ?Sized>(&self, v: &mut V) {
        let RefCount {
            op: _,
            place: Place { var, elem: _ },
        } = self;
        v.visit_use(*var);
    }

    /// Uses the place's variable.
    fn walk_mut<V: VisitMut<Counted> + ?Sized>(&mut self, v: &mut V) {
        let RefCount {
            op: _,
            place: Place { var, elem: _ },
        } = self;
        v.visit_use_mut(var);
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, Counted>) -> Self {
        let RefCount {
            op,
            place: Place { var, elem },
        } = *self;
        let var = c.use_(var);
        RefCount {
            op,
            place: Place { var, elem },
        }
    }

    /// `retain a;` or `release t.0;` on its own line.
    fn show(&self, p: &mut Printer<'_, Counted>) {
        let RefCount {
            op,
            place: Place { var, elem },
        } = *self;
        let op = match op {
            RefCountOp::Retain => "retain",
            RefCountOp::Release => "release",
        };
        let elem = elem.map_or(String::new(), |i| format!(".{i}"));
        p.indent();
        p.write(&format!("{op} {}{elem};\n", p.var(var)));
    }

    /// The place is an array variable or an existing component of a tuple variable, and is not
    /// surely a scalar.
    fn validate(&self, v: &mut Validator<'_, Counted>) {
        let Place { var, elem } = self.place;
        let ty = match (v.var_type(var), elem) {
            (ValueType::Array(ty), None) => Some(ty),
            (ValueType::Tuple(tys), Some(i)) => tys.get(i),
            _ => None,
        };
        if ty.is_none_or(Type::is_definitely_scalar) {
            v.fail(
                "counted place",
                format!("v{} with component {elem:?} is not an array", var.index()),
            );
        }
    }

    fn blocks(&self) -> Vec<&Block<Counted>> {
        Vec::new()
    }
}

/// The payload of `Stmt::RefCount` where the statement cannot occur.
impl<I: Inv> Node<I> for Never {
    fn walk<V: Visit<I> + ?Sized>(&self, _: &mut V) {
        match *self {}
    }

    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, _: &mut V) {
        match *self {}
    }

    fn clone_fresh(&self, _: &mut CloneFresh<'_, I>) -> Self {
        match *self {}
    }

    fn show(&self, _: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        match *self {}
    }

    fn validate(&self, _: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        match *self {}
    }

    fn blocks(&self) -> Vec<&Block<I>> {
        match *self {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ast::{clone::clone_block_fresh, show::show, validate::validate},
        test_util::counted,
    };

    /// `release` of `elem` of `var`, the last statement of `f`, which has the tuple `t` and
    /// the scalar `x`.
    fn with_release(var: &str, elem: Option<usize>) -> Program<Counted> {
        let mut p = counted("fn f(i32 x) -> i32 { let t = ([x, x], x); x }");
        let f = &mut p.fundefs[FundefId::new(0)];
        let var = named(f, var);
        f.body.stmts.push(Stmt::RefCount(RefCount {
            op: RefCountOp::Release,
            place: Place { var, elem },
        }));
        p
    }

    fn named(f: &Fundef<Counted>, name: &str) -> VarId {
        let (var, _) = (f.vars.iter_enumerated())
            .find(|(_, info)| info.name.is_some_and(|n| n.as_str() == name))
            .unwrap();
        var
    }

    fn last_ref_count(b: &Block<Counted>) -> RefCount {
        let Some(&Stmt::RefCount(last)) = b.stmts.last() else {
            panic!("the last statement is a `RefCount`");
        };
        last
    }

    #[test]
    fn a_tuple_component_prints_and_validates() {
        let mut p = counted("fn f(i32 x) -> (i32[2], i32) { let t = ([x, x], x); t }");
        let f = &mut p.fundefs[FundefId::new(0)];
        let place = Place {
            var: named(f, "t"),
            elem: Some(0),
        };
        for op in [RefCountOp::Retain, RefCountOp::Release] {
            f.body.stmts.push(Stmt::RefCount(RefCount { op, place }));
        }
        validate(&p);
        let text = show(&p);
        assert!(
            text.contains("\n    retain t.0;\n    release t.0;\n"),
            "{text}"
        );
    }

    /// A `VisitMut` that renames the variable reaches the place.
    #[test]
    fn walk_mut_substitutes_the_variable() {
        struct Rename(VarId, VarId);

        impl VisitMut<Counted> for Rename {
            fn visit_use_mut(&mut self, v: &mut VarId) {
                if *v == self.0 {
                    *v = self.1;
                }
            }
        }

        let mut p = with_release("t", Some(0));
        let f = &mut p.fundefs[FundefId::new(0)];
        let (t, x) = (named(f, "t"), named(f, "x"));
        Rename(t, x).visit_block_mut(&mut f.body);
        let place = last_ref_count(&f.body).place;
        assert_eq!((place.var, place.elem), (x, Some(0)));
    }

    /// The copy of `release t.0;` names the copy of `t`.
    #[test]
    fn a_fresh_copy_renames_the_place() {
        let p = with_release("t", Some(0));
        let f = &p.fundefs[FundefId::new(0)];
        let mut vars = f.vars.clone();
        let (copy, map) = clone_block_fresh(&f.body, &f.vars, &mut vars, VarMap::default());
        let RefCount { op, place } = last_ref_count(&copy);
        let t = map[named(f, "t")].unwrap();
        assert_eq!(
            (op, place),
            (
                RefCountOp::Release,
                Place {
                    var: t,
                    elem: Some(0)
                }
            )
        );
    }

    #[test]
    #[should_panic(expected = "rule `counted place`")]
    fn a_scalar_component_is_no_place() {
        validate(&with_release("t", Some(1)));
    }

    #[test]
    #[should_panic(expected = "rule `counted place`")]
    fn a_missing_component_is_no_place() {
        validate(&with_release("t", Some(2)));
    }

    #[test]
    #[should_panic(expected = "rule `counted place`")]
    fn a_whole_tuple_is_no_place() {
        validate(&with_release("t", None));
    }

    #[test]
    #[should_panic(expected = "rule `counted place`")]
    fn a_scalar_variable_is_no_place() {
        validate(&with_release("x", None));
    }
}
