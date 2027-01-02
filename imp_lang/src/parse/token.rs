use std::fmt;

use crate::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Token {
    //
    // Symbols
    //
    Arrow,
    Assign,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LSquare,
    RSquare,
    Dot,
    Comma,
    Colon,
    Semicolon,
    Bar,
    //
    // Keywords
    //
    Export,
    Intrinsic,
    Fn,
    Let,
    Fold,
    While,
    If,
    Else,
    DebugPrint,
    //
    // Operators
    //
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Mod,
    /// `&&`
    And,
    /// `||`
    Or,
    /// `&`
    BitAnd,
    /// `^`
    BitXor,
    /// `<<`
    Shl,
    /// `>>`
    Shr,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `==`
    Eq,
    /// `!=`
    Ne,
    /// `!`
    Not,
    //
    // Type names
    //
    BoolType,
    UsizeType,
    U8Type,
    U16Type,
    U32Type,
    U64Type,
    I8Type,
    I16Type,
    I32Type,
    I64Type,
    F32Type,
    F64Type,
    //
    // Literals
    //
    BoolValue(bool),
    NatValue(usize),
    UsizeValue(usize),
    U8Value(u8),
    U16Value(u16),
    U32Value(u32),
    U64Value(u64),
    I8Value(u8),
    I16Value(u16),
    I32Value(u32),
    I64Value(u64),
    RealValue(f32),
    F32Value(f32),
    F64Value(f64),
    /// A string literal, without the quotes: `"` to `"`, no escapes, no newline.
    Str(Ustr),
    /// `@` is used as a prefix for primitive function calls
    Prf(Ustr),
    /// A named variable, function, or type. Keywords are not identifiers.
    Identifier(Ustr),
}

/// Prints a token as it is written in the source, in backticks. A real literal prints its
/// value, so `1.0` prints as `` `1` ``.
impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Token::*;

        let symbol = match self {
            //
            // Symbols
            //
            Arrow => "->",
            Assign => "=",
            LBrace => "{",
            RBrace => "}",
            LParen => "(",
            RParen => ")",
            LSquare => "[",
            RSquare => "]",
            Dot => ".",
            Comma => ",",
            Colon => ":",
            Semicolon => ";",
            Bar => "|",
            //
            // Keywords
            //
            Export => "export",
            Intrinsic => "intrinsic",
            Fn => "fn",
            Let => "let",
            Fold => "fold",
            While => "while",
            If => "if",
            Else => "else",
            DebugPrint => "debug_print",
            //
            // Operators
            //
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Mod => "%",
            And => "&&",
            Or => "||",
            BitAnd => "&",
            BitXor => "^",
            Shl => "<<",
            Shr => ">>",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            Eq => "==",
            Ne => "!=",
            Not => "!",
            //
            // Type names
            //
            BoolType => "bool",
            UsizeType => "usize",
            U8Type => "u8",
            U16Type => "u16",
            U32Type => "u32",
            U64Type => "u64",
            I8Type => "i8",
            I16Type => "i16",
            I32Type => "i32",
            I64Type => "i64",
            F32Type => "f32",
            F64Type => "f64",
            //
            // Literals
            //
            BoolValue(v) => &v.to_string(),
            NatValue(v) => &v.to_string(),
            UsizeValue(v) => &format!("{v}usize"),
            U8Value(v) => &format!("{v}u8"),
            U16Value(v) => &format!("{v}u16"),
            U32Value(v) => &format!("{v}u32"),
            U64Value(v) => &format!("{v}u64"),
            I8Value(v) => &format!("{v}i8"),
            I16Value(v) => &format!("{v}i16"),
            I32Value(v) => &format!("{v}i32"),
            I64Value(v) => &format!("{v}i64"),
            RealValue(v) => &v.to_string(),
            F32Value(v) => &format!("{v}f32"),
            F64Value(v) => &format!("{v}f64"),
            Str(v) => &format!("\"{v}\""),
            Prf(name) => &format!("@{name}"),
            Identifier(name) => name,
        };
        write!(f, "`{symbol}`")
    }
}
