//! `intrinsic "llvm.sqrt"(arg0) -> f64`: the body of an intrinsic declaration (P1, P2). One
//! type for both forms, like `Prf`: `Intrinsic<ParseExpr>` in the parse form and
//! `Intrinsic<VarId>` in the flat form.

use super::{Block, Node, ParseExpr, ParseNode, RebuildExprNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::{index_vec::VarId, llvm_op::LlvmOp, ty::BaseType},
};

/// The LLVM operation `op` applied to `args`, with the scalar result type `ret`. Only the
/// whole body of a fundef produced from an intrinsic declaration (P3).
#[derive(Clone, Debug, PartialEq)]
pub struct Intrinsic<Op> {
    pub op: LlvmOp,
    pub args: Vec<Op>,
    pub ret: BaseType,
}

impl ParseNode for Intrinsic<ParseExpr> {
    /// `intrinsic "llvm.sqrt"(arg0, arg1) -> f64`.
    fn show(&self, p: &mut ParsePrinter) {
        p.write(&format!("intrinsic \"{}\"(", self.op));
        p.exprs(&self.args);
        p.write(&format!(") -> {}", self.ret));
    }

    /// Always panics: an `Intrinsic` outside the body of a fundef is a bug.
    /// `ParseFundef::validate` checks the one place it may appear (P3) and never reaches this.
    fn validate(&self) {
        panic!("an intrinsic is only the whole body of a fundef");
    }
}

impl<I: Inv> Node<I> for Intrinsic<VarId> {
    /// Uses each argument, in order.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Intrinsic {
            op: _,
            args,
            ret: _,
        } = self;
        for a in args {
            v.visit_use(*a);
        }
    }

    /// Uses each argument, in order.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Intrinsic {
            op: _,
            args,
            ret: _,
        } = self;
        for a in args {
            v.visit_use_mut(a);
        }
    }

    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Intrinsic { op, args, ret } = self;
        Intrinsic {
            op: op.clone(),
            args: args.iter().map(|a| c.use_(*a)).collect(),
            ret: ret.clone(),
        }
    }

    /// `intrinsic "llvm.sqrt"(a, b) -> f64`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        p.write(&format!(
            "intrinsic \"{}\"({}) -> {}",
            self.op,
            p.vars(&self.args),
            self.ret
        ));
    }

    /// P3: it is the whole body of its fundef (`Fundef::intrinsic` finds this very node), which
    /// the validator then checks against the signature.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        v.check_intrinsic(self);
    }

    fn blocks(&self) -> Vec<&Block<I>> {
        Vec::new()
    }
}

/// Unchanged: no invariant slot.
impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Intrinsic<VarId> {
    type Out = Intrinsic<VarId>;

    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, _: &mut R, _: VarId) -> Intrinsic<VarId> {
        self
    }
}
