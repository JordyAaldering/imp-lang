//! The overloadable operators. An operator is overloaded by a function named after its symbol
//! (`fn + (i32 a, i32 b) -> i32`), and `a + b` is a call to `+`. A symbol is not an identifier in
//! Rust or in a link name, so there the operator has a word (`add`).

/// Symbol, operand count, and word of every operator. `-` is both binary and unary.
const OPERATORS: &[(&str, usize, &str)] = &[
    ("+", 2, "add"),
    ("-", 2, "sub"),
    ("*", 2, "mul"),
    ("/", 2, "div"),
    ("%", 2, "mod"),
    ("&&", 2, "and"),
    ("||", 2, "or"),
    ("&", 2, "bitand"),
    ("|", 2, "bitor"),
    ("^", 2, "bitxor"),
    ("<<", 2, "shl"),
    (">>", 2, "shr"),
    ("<", 2, "lt"),
    ("<=", 2, "le"),
    (">", 2, "gt"),
    (">=", 2, "ge"),
    ("==", 2, "eq"),
    ("!=", 2, "ne"),
    ("-", 1, "neg"),
    ("!", 1, "not"),
];

/// Whether `symbol` is an operator with `arity` operands.
pub fn is_operator(symbol: &str, arity: usize) -> bool {
    OPERATORS.iter().any(|&(s, n, _)| s == symbol && n == arity)
}

/// The function name `name` as an identifier: the word of an operator with `arity` operands
/// (`-` is `sub` or `neg`), and any other name itself.
pub fn identifier(name: &str, arity: usize) -> &str {
    (OPERATORS.iter())
        .find(|&&(s, n, _)| s == name && n == arity)
        .map_or(name, |&(_, _, word)| word)
}
