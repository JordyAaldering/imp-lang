use thiserror::Error;
use ustr::Ustr;

use super::lexer::{LexError, Token};
use crate::common::{llvm_op::LlvmOpParseError, span::Span};

/// Why the source does not parse. `scanparse` turns it into a diagnostic at its span.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum ParseError {
    #[error(transparent)]
    Lex(LexError),
    /// The string of an intrinsic declaration is not an LLVM operation.
    #[error(transparent)]
    LlvmOp(LlvmOpParseError),
    /// `expected` describes what may come here, such as "an expression" or "`;`".
    #[error("expected {expected}, found {found}")]
    Unexpected { expected: String, found: Token },
    #[error("unexpected end of input")]
    UnexpectedEof,
    /// An element of an index vector `[i, j] < ub` that is not a name.
    #[error("expected an index variable")]
    NotAnIndexVar,
    #[error("index variable `{0}` appears twice in the index vector")]
    IndexVarTwice(Ustr),
    /// The index of a partition is neither a name nor a vector of names.
    #[error("expected an index variable or a vector of index variables")]
    NotAnIndex,
    #[error("an intrinsic's parameters and result are scalars of a base type")]
    IntrinsicNotScalar,
    #[error("a tuple type has at least two elements")]
    TupleTypeArity,
    #[error("a tuple pattern needs at least two elements")]
    TuplePatternArity,
    /// A result followed by `=` or `:`.
    #[error("an assignment starts with `let`")]
    AssignWithoutLet,
    /// A result followed by `,`: an assignment without `let`, or a tuple result `{ a, b }`.
    #[error("an assignment starts with `let`; a tuple result needs parentheses, `(a, b)`")]
    AssignOrTupleWithoutParens,
    /// The old form `let a, b = e;`.
    #[error("write `let (a, b) = e;`: a tuple pattern needs parentheses")]
    TuplePatternWithoutParens,
    /// The old form `let y: T = e;`.
    #[error("write `let T y = e;`: the type comes before the name")]
    TypeAfterName,
    /// The source text of the negated literal.
    #[error("an unsigned literal cannot be negative: `{0}`")]
    NegativeUnsigned(String),
    /// The source text of a signed literal, with its sign, that does not fit its type.
    #[error("integer literal `{0}` does not fit its type")]
    SignedOverflow(String),
    #[error("a closure is only allowed as the function argument of `fold` or `while`")]
    MisplacedClosure,
    /// The source text of the index.
    #[error("a tuple index has no leading zeros: `{0}`")]
    TupleIndexLeadingZero(String),
    #[error("unknown primitive `@{name}` with {arity} argument(s)")]
    UnknownPrimitive { name: Ustr, arity: usize },
    /// A closure argument of `what` (`fold` or `while`) with `found` parameters, not `arity`.
    #[error("a {what} closure takes exactly {}, found {found}", parameters(*.arity))]
    ClosureArity {
        what: &'static str,
        arity: usize,
        found: usize,
    },
    /// A function argument of `what` that is no closure, name, primitive or operator of
    /// `arity` operands.
    #[error(
        "a {what} function must be a closure, a function name, a primitive or a {} operator",
        operator_kind(*.arity)
    )]
    BadFunArg { what: &'static str, arity: usize },
    /// A `(` after a bare function argument of `arity` operands.
    #[error("the hole syntax `f(.., _, ..)` was removed: write `{}`", hole_hint(*.arity))]
    HoleSyntax { arity: usize },
    #[error("`while` takes three arguments: `while(init, cond, update)`")]
    WhileArity,
    #[error("comparison operators do not chain; add parentheses")]
    ChainedComparison,
    #[error("a rank bound is written `d>k` (at least k+1 axes); `>=` is not allowed")]
    RankBoundGe,
}

impl ParseError {
    /// This error at `span`, as the parser returns it.
    pub fn at(self, span: Span) -> (ParseError, Span) {
        (self, span)
    }
}

fn parameters(arity: usize) -> &'static str {
    if arity == 1 {
        "one parameter"
    } else {
        "two parameters"
    }
}

fn operator_kind(arity: usize) -> &'static str {
    if arity == 1 { "unary" } else { "binary" }
}

fn hole_hint(arity: usize) -> &'static str {
    if arity == 1 {
        "|a| f(.., a, ..)"
    } else {
        "|a, b| f(.., a, .., b)"
    }
}
