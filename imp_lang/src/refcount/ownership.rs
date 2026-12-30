//! Ownership inference: which parameters each UDF owns, as the least fixpoint over all fundefs,
//! starting from all borrowed.
//!
//! A parameter is owned if its fundef's body consumes it (`Visit::visit_consume`, and every
//! argument for an owned parameter), outside comprehension bodies and closures, which only
//! capture it. It is also owned if a tail call within a cycle of the call graph passes it
//! anything but a borrowed array parameter of the caller, since the caller could not release
//! that array after the call. A surely-scalar parameter is never owned, and passing an array
//! for one does not make the caller's parameter owned, although the call consumes it.
//!
//! Only the parameter's own variable is followed. A copy `let b = a;` is the same variable, and
//! the other ways to get at its array (a tuple, a conditional, a loop) consume it first.

use std::collections::HashSet;

use crate::prelude::*;

/// One `Ownership` per parameter of every fundef.
pub(super) fn infer(p: &Program<Typed>) -> IndexVec<FundefId, Vec<Ownership>> {
    let reachable = reachable(p);
    let mut owned: IndexVec<FundefId, Vec<Ownership>> = (p.fundefs.iter())
        .map(|f| vec![Ownership::Borrowed; f.params.len()])
        .collect();
    loop {
        let mut changed = false;
        for (caller, f) in p.fundefs.iter_enumerated() {
            let mut inference = Inference {
                p,
                reachable: &reachable,
                owned: &mut owned,
                caller,
                changed: false,
            };
            inference.visit_block(&f.body);
            inference.tail_calls(&f.body);
            changed |= inference.changed;
        }
        if !changed {
            return owned;
        }
    }
}

/// Per fundef, the fundefs it can reach through any number of calls, itself included.
fn reachable(p: &Program<Typed>) -> IndexVec<FundefId, HashSet<FundefId>> {
    let callees: IndexVec<FundefId, Vec<FundefId>> = (p.fundefs.iter())
        .map(|f| {
            let mut callees = Callees {
                p,
                found: Vec::new(),
            };
            callees.visit_block(&f.body);
            callees.found
        })
        .collect();

    (p.fundefs.iter_enumerated())
        .map(|(from, _)| {
            let mut seen = HashSet::from([from]);
            let mut todo = vec![from];
            while let Some(f) = todo.pop() {
                todo.extend(callees[f].iter().filter(|&&g| seen.insert(g)));
            }
            seen
        })
        .collect()
}

/// Collects the UDFs that a body calls, also inside comprehensions and closures.
struct Callees<'a> {
    p: &'a Program<Typed>,
    found: Vec<FundefId>,
}

impl Visit<Typed> for Callees<'_> {
    /// Adds every UDF the call may run.
    fn visit_call(&mut self, n: &Call<Typed>) {
        self.found.extend(self.p.callee_udfs(&n.callee));
    }
}

/// One round of the fixpoint over the body of `caller`.
struct Inference<'a> {
    p: &'a Program<Typed>,
    reachable: &'a IndexVec<FundefId, HashSet<FundefId>>,
    owned: &'a mut IndexVec<FundefId, Vec<Ownership>>,
    caller: FundefId,
    /// Whether this walk made another parameter owned.
    changed: bool,
}

impl Inference<'_> {
    /// Makes parameter `i` of `udf` owned, unless it is surely a scalar.
    fn own(&mut self, udf: FundefId, i: usize) {
        let scalar = self.p.fundefs[udf].params[i].ty.is_definitely_scalar();
        if !scalar && self.owned[udf][i] == Ownership::Borrowed {
            self.owned[udf][i] = Ownership::Owned;
            self.changed = true;
        }
    }

    /// The position of `v` among the caller's parameters, if it is one.
    fn param(&self, v: VarId) -> Option<usize> {
        match self.p.fundefs[self.caller].vars[v].kind {
            VarKind::Param(i) => Some(i),
            VarKind::Local | VarKind::IndexVar | VarKind::ClosureParam | VarKind::PatternVar => {
                None
            }
        }
    }

    /// Whether `v` is an array parameter that the caller borrows, as far as known. A scalar one
    /// does not count: passing it for an array makes a new array.
    fn is_borrowed_array(&self, v: VarId) -> bool {
        self.param(v).is_some_and(|i| {
            let scalar = self.p.fundefs[self.caller].params[i]
                .ty
                .is_definitely_scalar();
            !scalar && self.owned[self.caller][i] == Ownership::Borrowed
        })
    }

    /// Applies the tail-call rule to the call that defines the result of `block`, looking through
    /// conditionals.
    fn tail_calls(&mut self, block: &Block<Typed>) {
        let result = block.stmts.iter().find_map(|s| match s {
            Stmt::Let(l) if l.lhs == block.ret => Some(&l.rhs),
            _ => None,
        });
        match result {
            Some(Expr::Call(call)) => self.tail_call(call),
            Some(Expr::Cond(cond)) => {
                self.tail_calls(&cond.then);
                self.tail_calls(&cond.els);
            }
            _ => {}
        }
    }

    /// Every argument that is not a borrowed array of the caller makes the parameter owned, in
    /// each UDF the call may run that can call the caller again.
    fn tail_call(&mut self, call: &Call<Typed>) {
        let p = self.p;
        for (i, &arg) in call.args.iter().enumerate() {
            if self.is_borrowed_array(arg) {
                continue;
            }
            for &udf in p.callee_udfs(&call.callee) {
                if self.reachable[udf].contains(&self.caller) {
                    self.own(udf, i);
                }
            }
        }
    }
}

impl Visit<Typed> for Inference<'_> {
    /// A consumed parameter of the caller is owned.
    fn visit_consume(&mut self, v: VarId) {
        if let Some(i) = self.param(v) {
            self.own(self.caller, i);
        }
    }

    /// An argument is consumed if the callee owns it.
    fn visit_call(&mut self, n: &Call<Typed>) {
        for (i, &arg) in n.args.iter().enumerate() {
            let ownership = self.p.callee_ownership(&n.callee, |udf| self.owned[udf][i]);
            match ownership {
                Ownership::Owned => self.visit_consume(arg),
                Ownership::Borrowed => self.visit_use(arg),
            }
        }
    }

    /// Skipped: the body only captures what is outside it, and the bounds are only read.
    fn visit_partition(&mut self, _: &Partition<Typed>) {}

    /// Skipped: a closure only captures what is outside it.
    fn visit_closure(&mut self, _: &Closure<Typed>) {}
}
