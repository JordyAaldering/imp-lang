//! `[body : lb <= iv < ub; ...]`: a tensor comprehension of one or more partitions. The first
//! partition (in source order) whose range contains an index gives its value.

use super::{Block, Node, ParseBlock, ParseExpr, ParseNode, RebuildExprNode, RebuildNode};
use crate::{
    ast::{
        Inv, Rebuild, Visit, VisitMut,
        clone::CloneFresh,
        show::{ParsePrinter, Printer, ShowInv},
        validate::{ValidateInv, Validator},
    },
    common::{index_vec::VarId, symbol::Symbol},
};

/// `[body : lb <= iv < ub; ...]`: one or more partitions, never none.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseTensor {
    pub parts: Vec<ParsePartition>,
}

/// `body : lb <= iv < ub`. Without `lb`, the lower bound is zero times the upper bound.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsePartition {
    pub iv: Symbol,
    pub lb: Option<Box<ParseExpr>>,
    pub ub: Box<ParseExpr>,
    pub body: ParseBlock,
}

/// `[body : lb <= iv < ub; ...]`: one or more partitions, never none.
#[derive(Clone, Debug)]
pub struct Tensor<I: Inv> {
    pub parts: Vec<Partition<I>>,
}

/// `body : lb <= iv < ub`. Without `lb`, the lower bound is zero times the upper bound.
#[derive(Clone, Debug)]
pub struct Partition<I: Inv> {
    pub iv: VarId,
    pub lb: Option<VarId>,
    pub ub: VarId,
    pub body: Block<I>,
}

impl ParseNode for ParseTensor {
    /// `[e : iv < n]` on one line for one partition without statements. Otherwise `[` and `]`
    /// on their own lines, with the partitions one level deeper, separated by `;`.
    fn show(&self, p: &mut ParsePrinter) {
        let ParseTensor { parts } = self;
        if let [part] = parts.as_slice()
            && part.body.stmts.is_empty()
        {
            p.write("[");
            part.show_line(p);
            p.write("]");
            return;
        }
        p.write("[\n");
        p.nested(|p| {
            for (i, part) in parts.iter().enumerate() {
                part.show(p);
                if i + 1 < parts.len() {
                    p.write(";");
                }
                p.write("\n");
            }
        });
        p.indent();
        p.write("]");
    }

    /// `parts` is not empty, then each partition.
    fn validate(&self) {
        let ParseTensor { parts } = self;
        assert!(!parts.is_empty(), "a comprehension has no partitions");
        parts.iter().for_each(ParseNode::validate);
    }
}

impl ParsePartition {
    /// `result : lb <= iv < ub`, without the statements and without an indent.
    fn show_line(&self, p: &mut ParsePrinter) {
        let ParsePartition { iv, lb, ub, body } = self;
        body.ret.show(p);
        p.write(" : ");
        if let Some(lb) = lb {
            lb.show(p);
            p.write(" <= ");
        }
        p.write(&format!("{iv} < "));
        ub.show(p);
    }
}

impl ParseNode for ParsePartition {
    /// The partition's lines in a block-layout comprehension: each statement on its own line,
    /// then the indent and `result : lb <= iv < ub`, with no newline after it.
    fn show(&self, p: &mut ParsePrinter) {
        for s in &self.body.stmts {
            s.show(p);
        }
        p.indent();
        self.show_line(p);
    }

    /// None of its own: `lb`, `ub`, `body`.
    fn validate(&self) {
        let ParsePartition {
            iv: _,
            lb,
            ub,
            body,
        } = self;
        if let Some(lb) = lb {
            lb.validate();
        }
        ub.validate();
        body.validate();
    }
}

impl<I: Inv> Node<I> for Tensor<I> {
    /// Each partition through `visit_partition`, in source order.
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Tensor { parts } = self;
        for p in parts {
            v.visit_partition(p);
        }
    }

    /// Each partition through `visit_partition_mut`, in source order.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Tensor { parts } = self;
        for p in parts {
            v.visit_partition_mut(p);
        }
    }

    /// Copies the partitions in walk order.
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Tensor { parts } = self;
        Tensor {
            parts: parts.iter().map(|p| p.clone_fresh(c)).collect(),
        }
    }

    /// `[ .. ]` around the partitions, separated by `;`, laid out as `ParseTensor::show`.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Tensor { parts } = self;
        if let [part] = parts.as_slice()
            && part.body.stmts.is_empty()
        {
            p.write("[");
            part.show_line(p);
            p.write("]");
            return;
        }
        p.write("[\n");
        p.nested(|p| {
            for (i, part) in parts.iter().enumerate() {
                part.show(p);
                if i + 1 < parts.len() {
                    p.write(";");
                }
                p.write("\n");
            }
        });
        p.indent();
        p.write("]");
    }

    /// `parts` is not empty. The `Validator` scopes each `iv` in `visit_partition`.
    fn validate(&self, v: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
        let Tensor { parts } = self;
        if parts.is_empty() {
            v.fail("comprehension has a partition", "no partitions".to_string());
        }
    }

    /// Each partition's `body`, in source order.
    fn blocks(&self) -> Vec<&Block<I>> {
        let Tensor { parts } = self;
        parts.iter().flat_map(Node::blocks).collect()
    }
}

impl<I: Inv> Node<I> for Partition<I> {
    /// Uses `lb` (if any) and `ub`, defines `iv`, then `body` through `visit_block` (Q85).
    fn walk<V: Visit<I> + ?Sized>(&self, v: &mut V) {
        let Partition { iv, lb, ub, body } = self;
        if let Some(lb) = lb {
            v.visit_use(*lb);
        }
        v.visit_use(*ub);
        v.visit_def(*iv);
        v.visit_block(body);
    }

    /// Uses `lb` (if any) and `ub`, defines `iv`, then `body` through `visit_block_mut`.
    fn walk_mut<V: VisitMut<I> + ?Sized>(&mut self, v: &mut V) {
        let Partition { iv, lb, ub, body } = self;
        if let Some(lb) = lb {
            v.visit_use_mut(lb);
        }
        v.visit_use_mut(ub);
        v.visit_def_mut(*iv);
        v.visit_block_mut(body);
    }

    /// Copies the fields in walk order (Q85): `lb`, `ub`, then the def `iv`, then `body`.
    fn clone_fresh(&self, c: &mut CloneFresh<'_, I>) -> Self {
        let Partition { iv, lb, ub, body } = self;
        Partition {
            lb: lb.map(|v| c.use_(v)),
            ub: c.use_(*ub),
            iv: c.def(*iv),
            body: body.clone_fresh(c),
        }
    }

    /// As `ParsePartition::show`: each statement, then the indent and
    /// `result : lb <= (iv: type) < ub`. `iv` is bare while it has no type.
    fn show(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        for s in &self.body.stmts {
            s.show(p);
        }
        p.indent();
        self.show_line(p);
    }

    /// None: no checks of its own (Q13). The `Validator` scopes `iv` in `visit_partition`.
    fn validate(&self, _: &mut Validator<'_, I>)
    where
        I: ValidateInv,
    {
    }

    /// `body`.
    fn blocks(&self) -> Vec<&Block<I>> {
        let Partition {
            iv: _,
            lb: _,
            ub: _,
            body,
        } = self;
        vec![body]
    }
}

impl<I: Inv> Partition<I> {
    /// `result : lb <= (iv: type) < ub`, without the statements and without an indent.
    fn show_line(&self, p: &mut Printer<'_, I>)
    where
        I: ShowInv,
    {
        let Partition { iv, lb, ub, body } = self;
        p.write(&p.var(body.ret));
        p.write(" : ");
        if let Some(lb) = lb {
            p.write(&format!("{} <= ", p.var(*lb)));
        }
        let name = p.var(*iv);
        let typed = p.typed_var(*iv);
        if typed == name {
            p.write(&name);
        } else {
            p.write(&format!("({typed})"));
        }
        p.write(&format!(" < {}", p.var(*ub)));
    }
}

impl<F: Inv, T: Inv> RebuildExprNode<F, T> for Tensor<F> {
    type Out = Tensor<T>;

    /// Each partition, in source order.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R, _: VarId) -> Tensor<T> {
        let Tensor { parts } = self;
        Tensor {
            parts: parts.into_iter().map(|p| p.rebuild(r)).collect(),
        }
    }
}

impl<F: Inv, T: Inv> RebuildNode<F, T> for Partition<F> {
    type Out = Partition<T>;

    /// `body` through `rebuild_block`. There is no `rebuild_partition` hook: `iv`, `lb` and
    /// `ub` pass through unchanged.
    fn rebuild<R: Rebuild<F, T> + ?Sized>(self, r: &mut R) -> Partition<T> {
        let Partition { iv, lb, ub, body } = self;
        Partition {
            iv,
            lb,
            ub,
            body: r.rebuild_block(body),
        }
    }
}
