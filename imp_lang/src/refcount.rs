//! # Reference counting (`refcount`)
//!
//! Makes reference counting explicit: decides which parameters each UDF owns, and inserts
//! `retain` and `release` statements, so that every reference to an array is given up exactly
//! once on every path.
//!
//! **Runs:** after `optimise::dead_code_removal`, before `codegen::llvm`. **Input:**
//! `Program<Typed>`.
//! **Establishes:** `Program<Counted>`: `Fundef::ownership` says per parameter whether the
//! callee gets the caller's reference (owned) or only reads the array (borrowed), and the counts
//! are balanced, which the validator checks. No optimisation may run afterwards.
//!
//! ## Examples
//!
//! ```imp
//! // before
//! fn both(i32[n] a) -> (i32[n], i32[n]) { b = set(0, a, 9); t = (a, b); return t; }
//! // after: `set` owns its array, and `a` is used again
//! fn both(own i32[n] a) -> (i32[n], i32[n]) {
//!     retain a;  b = set(0, a, 9);  t = (a, b);  return t;
//! }
//! ```
//!
//! ## Edge cases
//!
//! - References belong to places: an array variable or an array component of a tuple. A projection
//!   is another name for the component, and is not counted.
//! - A surely-scalar parameter is always borrowed. An array passed for one is consumed: the
//!   caller gives up the reference once it has loaded the scalar.
//! - A call consumes an argument if any UDF it may run owns the parameter or surely takes a
//!   scalar there. Through a dispatch wrapper, one such UDF of the family is enough.
//! - A comprehension body or closure borrows what it captures, which does not make a parameter
//!   owned. Consuming a capture retains it in every run.
//! - A comprehension reads the pattern variables that its cells' types name, since `codegen::llvm`
//!   computes the cell shape from them.
//! - A tail call in a recursive cycle makes a parameter owned if the caller would otherwise
//!   release the argument after the call, so that the number of live arrays does not grow with
//!   the depth. Two borrowed parameters that swap places stay borrowed.
//!
//! ## Implementation
//!
//! `ownership.rs`: a fixpoint over all fundefs, from all borrowed. `insert.rs`: a forward pass
//! that maps variables to places, then a `Rebuild<Typed, Counted>` that walks every block
//! backwards with the live places.
//!
//! ## Limitations
//!
//! - `@reshapeVxA`, comprehensions and row replacement always build a new array.
//! - A call whose tuple result is taken apart and rebuilt (`let (x, y) = f(i - 1, b); (x, y)`)
//!   is not a tail call, so arrays released after it stay alive at every level of the recursion.
//! - A call followed by the `let` of a body variable that reads its result is not a tail call
//!   in the generated code, although ownership inference still treats it as one.

mod insert;
mod ownership;

use crate::prelude::*;

pub fn refcount(p: Program<Typed>, _: &Ctx) -> Result<Program<Counted>, Vec<Diagnostic>> {
    let ownership = ownership::infer(&p);
    Ok(insert::insert(&p, ownership))
}
