//! # Dead code removal (`DCR`)
//!
//! Removes `Let`s whose variable is never used, in function bodies and in every nested block
//! (conditionals, comprehensions and closure bodies of `fold` and `while`).
//!
//! **Runs:** after `CF`. **Input:** `Program<Typed>`.
//! **Establishes:** every remaining `Let` is live: its variable is used, its rhs contains a
//! `DebugPrint` (Q12), or it defines a pattern variable (Q28). Every `DebugPrint` is kept.
//!
//! ## Examples
//!
//! ```imp
//! a = 1u32;  b = 2u32;  c = 3u32;  return c;   // before
//! c = 3u32;  return c;                         // after
//! ```
//!
//! ## Edge cases
//!
//! - A dead `Let` whose comprehension or conditional contains a `debug_print` is kept, with
//!   the print; dead `Let`s inside it are still removed (Q12).
//! - A use inside a nested block keeps the outer definition alive: `VarId`s are unique per
//!   fundef, so one `used` table serves every block.
//! - A tuple is one value: it is live if any projection of it is live.
//! - Runtime failures are not roots: dead code that would fail is removed, as in SaC (Q22).
//! - A deleted `Let` keeps its `VarInfo` in `vars` (never compacted).
//!
//! ## Implementation
//!
//! Per fundef, a `Visit` (`HasPrint`) first records, per `Let`, whether its rhs contains a
//! `DebugPrint`, in one bottom-up pass. Then a `VisitMut` (`DeadCode`) walks each block
//! backwards from its result, keeping a statement if it is live and only then marking its
//! operands used. A kept `Let`'s nested blocks are walked in turn, so uses in them are marked
//! before the outer block continues backwards.
//!
//! ## Limitations
//!
//! - Unused variables stay in `vars`.
//!
//! TODO: rename to dead_let_elimination

use std::mem;

use crate::{
    ast::{Block, Let, Node, Program, Stmt, Typed, Visit, VisitMut, each_fundef_mut},
    common::index_vec::{VarId, VarMap},
    diag::Diagnostic,
    driver::Ctx,
};

pub fn dead_code_removal(p: &mut Program<Typed>, _: &Ctx) -> Result<(), Vec<Diagnostic>> {
    each_fundef_mut(p, |f| {
        let mut has_print = HasPrint::default();
        has_print.visit_block(f.body);
        DeadCode {
            used: VarMap::default(),
            has_print: has_print.lets,
            pattern: f.pattern_vars.values().map(|&v| (v, true)).collect(),
        }
        .visit_block_mut(f.body);
    });
    Ok(())
}

/// Which `Let`s have a `DebugPrint` somewhere in their rhs.
#[derive(Default)]
struct HasPrint {
    lets: VarMap<bool>,
    /// Whether a print was seen since the innermost enclosing `Let` started.
    seen: bool,
}

impl Visit<Typed> for HasPrint {
    /// Records `seen` for a `Let`'s rhs, then passes it on to the enclosing `Let`.
    fn visit_stmt(&mut self, s: &Stmt<Typed>) {
        match s {
            Stmt::Let(Let { lhs, .. }) => {
                let outer = mem::replace(&mut self.seen, false);
                s.walk(self);
                self.lets[*lhs] = self.seen;
                self.seen |= outer;
            }
            Stmt::DebugPrint(_) => {
                self.seen = true;
                s.walk(self);
            }
        }
    }
}

struct DeadCode {
    used: VarMap<bool>,
    has_print: VarMap<bool>,
    pattern: VarMap<bool>,
}

impl VisitMut<Typed> for DeadCode {
    /// Walks the statements backwards, after marking the result used, and drops each dead
    /// `Let`. A kept statement is walked, which marks its operands used.
    fn visit_block_mut(&mut self, b: &mut Block<Typed>) {
        self.used[b.ret] = true;
        let mut kept = Vec::with_capacity(b.stmts.len());
        for mut s in mem::take(&mut b.stmts).into_iter().rev() {
            let live = match &s {
                Stmt::Let(Let { lhs, .. }) => {
                    self.used[*lhs] || self.has_print[*lhs] || self.pattern[*lhs]
                }
                Stmt::DebugPrint(_) => true,
            };
            if live {
                s.walk_mut(self);
                kept.push(s);
            }
        }
        kept.reverse();
        b.stmts = kept;
    }

    /// Marks the operand used.
    fn visit_use_mut(&mut self, v: &mut VarId) {
        self.used[*v] = true;
    }
}
