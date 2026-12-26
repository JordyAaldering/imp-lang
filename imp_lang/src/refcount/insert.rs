//! Insertion of `retain` and `release`, as a `Rebuild<Typed, Counted>`.
//!
//! Each block is walked backwards, with the places that are live after the current statement. A
//! block owns the places its `Let`s define and those it is given: the owned parameters of its
//! fundef or closure, or for a branch of a `Cond` the places that move into it. Every other place
//! is borrowed. A consuming use takes a reference of its own, so it gets a `retain` unless the
//! block owns the place and this is its last use. An owned place is released after its last use,
//! if that use only reads, and otherwise where it is defined or given, if it has no use.
//!
//! A projection `x = t.0` counts nothing: a forward pass first records that `x` is another name
//! for the place `t.0`.

use std::collections::HashSet;
use std::iter::repeat_n;

use indexmap::IndexMap;

use crate::common::ty::Never;
use crate::prelude::*;

/// `p` with its parameters' `ownership` and every `retain` and `release`.
pub(super) fn insert(
    p: &Program<Typed>,
    ownership: IndexVec<FundefId, Vec<Ownership>>,
) -> Program<Counted> {
    let mut counting = RefCounting {
        p,
        ownership,
        current: FundefId::new(0),
        alias: VarMap::default(),
        given: Vec::new(),
    };
    counting.rebuild_program(p.clone())
}

struct RefCounting<'a> {
    p: &'a Program<Typed>,
    ownership: IndexVec<FundefId, Vec<Ownership>>,
    /// The fundef being rebuilt.
    current: FundefId,
    /// The variables of the current fundef that are another name for a tuple component.
    alias: VarMap<Option<Place>>,
    /// The places that the next block owns from its start.
    given: Vec<Place>,
}

impl RefCounting<'_> {
    /// The places that `v` stands for.
    fn places(&self, v: VarId) -> Vec<Place> {
        match self.alias[v] {
            Some(place) => vec![place],
            None => Place::of(v, &self.p.fundefs[self.current].vars[v].ty),
        }
    }

    /// How `stmt` uses each place, in the order of first use.
    fn uses(&self, stmt: &Stmt<Typed>) -> IndexMap<Place, Count> {
        let mut uses = Uses {
            counting: self,
            nested: 0,
            counts: IndexMap::new(),
        };
        uses.visit_stmt(stmt);
        uses.counts
    }

    /// A closure, which owns its parameters or borrows them.
    fn closure(&mut self, n: Closure<Typed>, ownership: Ownership) -> Closure<Counted> {
        if ownership == Ownership::Owned {
            self.given = n.params.iter().flat_map(|&p| self.places(p)).collect();
        }
        RebuildNode::<Typed, Counted>::rebuild(n, self)
    }
}

fn retain(place: Place) -> Stmt<Counted> {
    Stmt::RefCount(RefCount {
        op: RefCountOp::Retain,
        place,
    })
}

fn release(place: Place) -> Stmt<Counted> {
    Stmt::RefCount(RefCount {
        op: RefCountOp::Release,
        place,
    })
}

impl Rebuild<Typed, Counted> for RefCounting<'_> {
    /// Finds the other names of tuple components, and gives the body the owned parameters.
    fn rebuild_fundef(&mut self, n: Fundef<Typed>) -> Fundef<Counted> {
        self.current = n.vars.owner();
        let mut aliases = Aliases {
            vars: &n.vars,
            alias: VarMap::default(),
        };
        aliases.visit_block(&n.body);
        self.alias = aliases.alias;
        self.given = (n.params.iter().zip(&self.ownership[self.current]))
            .filter(|&(_, &ownership)| ownership == Ownership::Owned)
            .flat_map(|(param, _)| self.places(param.var))
            .collect();
        n.rebuild(self)
    }

    /// Walks the statements backwards, and adds the counting around each.
    fn rebuild_block(&mut self, n: Block<Typed>) -> Block<Counted> {
        let given = std::mem::take(&mut self.given);
        let mut owned: HashSet<Place> = given.iter().copied().collect();
        for s in &n.stmts {
            if let Stmt::Let(l) = s
                && !matches!(l.rhs, Expr::Proj(_))
            {
                owned.extend(self.places(l.lhs));
            }
        }

        // The statements of the result, last first.
        let mut stmts = Vec::new();
        let mut live = HashSet::new();
        // The result is consumed at the end of the block.
        for place in self.places(n.ret) {
            if !owned.contains(&place) {
                stmts.push(retain(place));
            }
            live.insert(place);
        }

        for stmt in n.stmts.into_iter().rev() {
            let (mut defs, mut is_cond) = (Vec::new(), false);
            if let Stmt::Let(l) = &stmt {
                if let Expr::Proj(_) = l.rhs {
                    stmts.push(self.rebuild_stmt(stmt));
                    continue;
                }
                defs = self.places(l.lhs);
                is_cond = matches!(l.rhs, Expr::Cond(_));
            }

            let (mut before, mut after) = (Vec::new(), Vec::new());
            for place in defs {
                if !live.remove(&place) {
                    after.push(release(place));
                }
            }
            for (place, Count { consumed, read }) in self.uses(&stmt) {
                let later = !live.insert(place);
                let mine = owned.contains(&place);
                if is_cond {
                    // At its last use, an owned place moves into both branches.
                    if mine && !later {
                        self.given.push(place);
                    }
                    continue;
                }
                // Without a `retain` for it, one consuming use takes the block's reference.
                let keeps = !mine || later || read > 0;
                let retains = if keeps { consumed } else { consumed - 1 };
                before.extend(repeat_n(place, retains).map(retain));
                if mine && !later && read > 0 {
                    after.push(release(place));
                }
            }

            stmts.extend(after.into_iter().rev());
            stmts.push(self.rebuild_stmt(stmt));
            stmts.extend(before.into_iter().rev());
        }

        let unused = given.into_iter().filter(|place| !live.contains(place));
        stmts.extend(unused.rev().map(release));
        stmts.reverse();
        Block { stmts, ret: n.ret }
    }

    /// Gives both branches the places that move into them.
    fn rebuild_cond(&mut self, _: VarId, n: Cond<Typed>) -> Cond<Counted> {
        let Cond { cond, then, els } = n;
        let moved = std::mem::take(&mut self.given);
        self.given = moved.clone();
        let then = self.rebuild_block(then);
        self.given = moved;
        let els = self.rebuild_block(els);
        Cond { cond, then, els }
    }

    /// The closure owns the accumulator and the cell.
    fn rebuild_fold(&mut self, _: VarId, n: Fold<Typed>) -> Fold<Counted> {
        let Fold { neutral, fun, arr } = n;
        let fun = self.closure(fun, Ownership::Owned);
        Fold { neutral, fun, arr }
    }

    /// `cond` borrows the state, and `update` owns it.
    fn rebuild_while(&mut self, _: VarId, n: While<Typed>) -> While<Counted> {
        let While { init, cond, update } = n;
        let cond = self.closure(cond, Ownership::Borrowed);
        let update = self.closure(update, Ownership::Owned);
        While { init, cond, update }
    }

    fn rebuild_var_type(&mut self, _: VarId, ty: ValueType) -> ValueType {
        ty
    }

    fn rebuild_callee(&mut self, _: VarId, callee: Callee) -> Callee {
        callee
    }

    fn rebuild_annotations(&mut self, (): ()) {}

    /// The inferred ownership of the current fundef's parameters.
    fn rebuild_ownership(&mut self, (): ()) -> Vec<Ownership> {
        self.ownership[self.current].clone()
    }

    fn rebuild_ref_count(&mut self, n: Never) -> RefCount {
        match n {}
    }
}

/// Records every variable of a fundef that is another name for an array component of a tuple.
struct Aliases<'a> {
    vars: &'a Vars<Typed>,
    alias: VarMap<Option<Place>>,
}

impl Visit<Typed> for Aliases<'_> {
    /// The lhs of a projection of an array component.
    fn visit_let(&mut self, n: &Let<Typed>) {
        if let Expr::Proj(Proj { tuple, index }) = n.rhs
            && !Place::of(n.lhs, &self.vars[n.lhs].ty).is_empty()
        {
            self.alias[n.lhs] = Some(Place {
                var: tuple,
                elem: Some(index),
            });
        }
        n.walk(self);
    }
}

/// How often one statement uses a place.
#[derive(Default)]
struct Count {
    consumed: usize,
    read: usize,
}

/// Counts the uses of one statement. A use inside a branch, comprehension body or closure is a
/// read: that block takes references of its own.
struct Uses<'a> {
    counting: &'a RefCounting<'a>,
    /// The number of blocks around the current node, within the statement.
    nested: usize,
    counts: IndexMap<Place, Count>,
}

impl Visit<Typed> for Uses<'_> {
    fn visit_use(&mut self, v: VarId) {
        for place in self.counting.places(v) {
            self.counts.entry(place).or_default().read += 1;
        }
    }

    fn visit_consume(&mut self, v: VarId) {
        if self.nested > 0 {
            return self.visit_use(v);
        }
        for place in self.counting.places(v) {
            self.counts.entry(place).or_default().consumed += 1;
        }
    }

    fn visit_block(&mut self, n: &Block<Typed>) {
        self.nested += 1;
        n.walk(self);
        self.nested -= 1;
    }

    /// Consumes an argument if any UDF the call may run owns the parameter or surely takes a
    /// scalar there.
    fn visit_call(&mut self, n: &Call<Typed>) {
        let RefCounting { p, ownership, .. } = self.counting;
        for (i, &arg) in n.args.iter().enumerate() {
            if p.call_consumes(&n.callee, i, |udf| ownership[udf][i]) {
                self.visit_consume(arg);
            } else {
                self.visit_use(arg);
            }
        }
    }

    /// Also reads the pattern variables that the cells' type names, since `codegen::llvm`
    /// computes the cell shape from them.
    fn visit_partition(&mut self, n: &Partition<Typed>) {
        n.walk(self);
        let vars = &self.counting.p.fundefs[self.counting.current].vars;
        vars[n.body.ret].ty.map_vars(|&v| self.visit_use(v));
    }

    /// Nothing: a projection is another name for the component, whose uses are counted.
    fn visit_proj(&mut self, _: &Proj) {}
}
