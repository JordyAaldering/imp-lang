use thiserror::Error;

use super::{lexer::LexError, token::Token};
use crate::{
    common::{llvm_op::LlvmOpParseError, operator::is_operator},
    prelude::*,
};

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
    #[error("a module has at most one `export`")]
    SecondExport,
    #[error("an `export` list names at least one function")]
    EmptyExport,
    #[error("an intrinsic's parameters and result are scalars of a base type")]
    IntrinsicNotScalar,
    /// A definition of the operator `symbol` with `found` parameters.
    #[error("operator `{symbol}` takes {}, found {found}", operator_parameters(.symbol))]
    OperatorArity { symbol: Ustr, found: usize },
    #[error("a tuple type has at least two elements")]
    TupleTypeArity,
    #[error("a tuple pattern needs at least two elements")]
    TuplePatternArity,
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
    /// A `(` after a bare function argument of `what` with `arity` operands.
    #[error("a {what} function cannot be a call: write a closure, `{}`", call_hint(*.arity))]
    CallAsFunArg { what: &'static str, arity: usize },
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

fn operator_parameters(symbol: &str) -> &'static str {
    match (is_operator(symbol, 1), is_operator(symbol, 2)) {
        (true, true) => "one or two parameters",
        (true, false) => parameters(1),
        _ => parameters(2),
    }
}

fn operator_kind(arity: usize) -> &'static str {
    if arity == 1 { "unary" } else { "binary" }
}

fn call_hint(arity: usize) -> &'static str {
    if arity == 1 {
        "|a| f(.., a, ..)"
    } else {
        "|a, b| f(.., a, .., b)"
    }
}
