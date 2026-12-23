use std::{fmt, str::FromStr};

use thiserror::Error;
use ustr::Ustr;

use crate::common::span::Span;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Token {
    // Type names
    BoolType,
    I32Type,
    I64Type,
    U32Type,
    U64Type,
    UsizeType,
    F32Type,
    F64Type,
    // Symbols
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
    /// A single `|`, which opens and closes a closure's parameters. `||` is `Or`.
    Bar,
    // Keywords
    Fn,
    Intrinsic,
    Fold,
    While,
    If,
    Else,
    Let,
    DebugPrint,
    // Operators
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    And,
    Or,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    Not,
    // Literals
    BoolValue(bool),
    NatValue(usize),
    UsizeValue(usize),
    U32Value(u32),
    U64Value(u64),
    /// The magnitude of a signed literal. The parser checks the range once it knows the sign,
    /// so `-2147483648i32` fits.
    I32Value(u32),
    /// The magnitude of a signed literal, like `I32Value`.
    I64Value(u64),
    RealValue(f32),
    F32Value(f32),
    F64Value(f64),
    /// A string literal, without the quotes: `"` to `"`, no escapes, no newline.
    Str(Ustr),
    /// `@` is used as a prefix for primitive function calls
    Prf(Ustr),
    Identifier(Ustr),
}

/// Prints a token as it is written in the source, in backticks. A real literal prints its
/// value, so `1.0` prints as `` `1` ``.
impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Token::*;

        let symbol = match self {
            BoolType => "bool",
            I32Type => "i32",
            I64Type => "i64",
            U32Type => "u32",
            U64Type => "u64",
            UsizeType => "usize",
            F32Type => "f32",
            F64Type => "f64",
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
            Fn => "fn",
            Intrinsic => "intrinsic",
            Fold => "fold",
            While => "while",
            If => "if",
            Else => "else",
            Let => "let",
            DebugPrint => "debug_print",
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Mod => "%",
            And => "&&",
            Or => "||",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            Eq => "==",
            Ne => "!=",
            Not => "!",
            BoolValue(v) => return write!(f, "`{v}`"),
            NatValue(v) => return write!(f, "`{v}`"),
            UsizeValue(v) => return write!(f, "`{v}usize`"),
            U32Value(v) => return write!(f, "`{v}u32`"),
            U64Value(v) => return write!(f, "`{v}u64`"),
            I32Value(v) => return write!(f, "`{v}i32`"),
            I64Value(v) => return write!(f, "`{v}i64`"),
            RealValue(v) => return write!(f, "`{v}`"),
            F32Value(v) => return write!(f, "`{v}f32`"),
            F64Value(v) => return write!(f, "`{v}f64`"),
            Str(s) => return write!(f, "`\"{s}\"`"),
            Prf(name) => return write!(f, "`@{name}`"),
            Identifier(name) => return write!(f, "`{name}`"),
        };
        write!(f, "`{symbol}`")
    }
}

/// A malformed token. Lexing does not continue past one.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum LexError {
    /// A natural-number suffix on a real number, such as `42.0i32` or `3.14usize`.
    #[error("real number `{0}` cannot have an integer suffix")]
    NotANaturalNumber(String),
    /// An integer literal that does not fit its type, such as `99999999999i32`.
    #[error("integer literal `{0}` does not fit its type")]
    IntegerOverflow(String),
    /// A string literal without a closing `"` on its line.
    #[error("unterminated string literal")]
    UnterminatedString,
    /// A character that is not part of any token.
    #[error("unexpected character `{0}`")]
    UnexpectedCharacter(char),
}

#[derive(Clone)]
pub struct Lexer<'src> {
    /// The input program as a string.
    src: &'src str,
    /// Byte offset of the current character in the source string.
    current: usize,
}

impl<'src> Lexer<'src> {
    pub fn new(source: &'src str) -> Self {
        Self {
            src: source,
            current: 0,
        }
    }

    /// Get the next character without consuming it.
    fn peek_char(&self) -> Option<char> {
        self.src[self.current..].chars().next()
    }

    /// Get the character after the next one without consuming it.
    fn peek_next_char(&self) -> Option<char> {
        self.src[self.current..].chars().nth(1)
    }

    /// Get the next character and consume it.
    fn next_char(&mut self) -> Option<char> {
        let c = self.peek_char()?;
        self.current += c.len_utf8();
        Some(c)
    }

    /// Check whether the next character is equal to the expected character.
    /// Consumes the next character iff it matches.
    fn match_char(&mut self, expected: char) -> bool {
        if self.peek_char() == Some(expected) {
            self.current += expected.len_utf8();
            true
        } else {
            false
        }
    }

    /// Check whether the next character is equal to the expected string.
    /// Consumes that many characters iff it matches.
    fn match_str(&mut self, expected: &str) -> bool {
        if self.src[self.current..].starts_with(expected) {
            self.current += expected.len();
            true
        } else {
            false
        }
    }

    /// Consumes characters while `pred` holds.
    fn skip_while(&mut self, pred: impl Fn(char) -> bool) {
        while self.peek_char().is_some_and(&pred) {
            self.next_char();
        }
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.peek_char() {
            match c {
                // Whitespace
                ' ' | '\t' | '\r' | '\n' => {
                    self.current += 1;
                }
                // Single-line comment
                '/' if self.peek_next_char() == Some('/') => {
                    self.skip_while(|c| c != '\n');
                }
                // Done
                _ => break,
            }
        }
    }
}

/// A whole word: a keyword, a type name, a boolean, or else an identifier.
/// Reading the word first keeps names such as `iffy` and `boolean` whole.
fn keyword_or_identifier(word: &str) -> Token {
    use Token::*;

    match word {
        "true" => BoolValue(true),
        "false" => BoolValue(false),
        "bool" => BoolType,
        "usize" => UsizeType,
        "u32" => U32Type,
        "u64" => U64Type,
        "i32" => I32Type,
        "i64" => I64Type,
        "f32" => F32Type,
        "f64" => F64Type,
        "fn" => Fn,
        "intrinsic" => Intrinsic,
        "fold" => Fold,
        "while" => While,
        "if" => If,
        "else" => Else,
        "let" => Let,
        "debug_print" => DebugPrint,
        _ => Identifier(Ustr::from(word)),
    }
}

/// A natural-number literal of type `T`, or an error when `digits` is real or does not fit
/// `T`. `literal` is the whole literal, suffix included, for the error.
fn natural<T: FromStr>(
    digits: &str,
    is_real: bool,
    literal: &str,
    make: impl FnOnce(T) -> Token,
) -> Result<Token, LexError> {
    if is_real {
        Err(LexError::NotANaturalNumber(digits.to_string()))
    } else {
        digits
            .parse()
            .map(make)
            .map_err(|_| LexError::IntegerOverflow(literal.to_string()))
    }
}

impl<'source> Iterator for Lexer<'source> {
    type Item = Result<(Token, Span), (LexError, Span)>;

    fn next(&mut self) -> Option<Self::Item> {
        use Token::*;

        self.skip_whitespace();

        let start_idx = self.current;

        let token: Result<Token, LexError> = match self.next_char()? {
            // Symbols
            '→' | '-' if self.match_char('>') => Ok(Arrow),
            '{' => Ok(LBrace),
            '}' => Ok(RBrace),
            '(' => Ok(LParen),
            ')' => Ok(RParen),
            '[' => Ok(LSquare),
            ']' => Ok(RSquare),
            '.' => Ok(Dot),
            ',' => Ok(Comma),
            ':' => Ok(Colon),
            ';' => Ok(Semicolon),
            // Operators
            '+' => Ok(Add),
            '-' => Ok(Sub),
            '*' => Ok(Mul),
            '/' => Ok(Div),
            '%' => Ok(Mod),
            '&' if self.match_char('&') => Ok(And),
            '|' if self.match_char('|') => Ok(Or),
            '|' => Ok(Bar),
            '≤' | '<' if self.match_char('=') => Ok(Le),
            '<' => Ok(Lt),
            '≥' | '>' if self.match_char('=') => Ok(Ge),
            '>' => Ok(Gt),
            '=' if self.match_char('=') => Ok(Eq),
            '≠' | '!' if self.match_char('=') => Ok(Ne),
            '!' => Ok(Not),
            '=' => Ok(Assign),
            // Primitive function call
            '@' => {
                self.skip_while(|c| c.is_ascii_alphanumeric() || c == '_');
                Ok(Prf(Ustr::from(&self.src[start_idx + 1..self.current])))
            }
            // String literal
            '"' => {
                self.skip_while(|c| c != '"' && c != '\n');
                if self.match_char('"') {
                    Ok(Str(Ustr::from(&self.src[start_idx + 1..self.current - 1])))
                } else {
                    Err(LexError::UnterminatedString)
                }
            }
            // Literals
            c if c.is_ascii_digit() => {
                self.skip_while(|c| c.is_ascii_digit());

                let mut is_real = false;
                if self.match_char('.') {
                    self.skip_while(|c| c.is_ascii_digit());
                    is_real = true
                };

                let src = self.src;
                let digits = &src[start_idx..self.current];
                let literal = |lexer: &Self| &src[start_idx..lexer.current];

                if self.match_str("usize") {
                    natural(digits, is_real, literal(self), UsizeValue)
                } else if self.match_str("u32") {
                    natural(digits, is_real, literal(self), U32Value)
                } else if self.match_str("u64") {
                    natural(digits, is_real, literal(self), U64Value)
                } else if self.match_str("i32") {
                    natural(digits, is_real, literal(self), I32Value)
                } else if self.match_str("i64") {
                    natural(digits, is_real, literal(self), I64Value)
                } else if self.match_str("f32") {
                    Ok(F32Value(digits.parse().unwrap()))
                } else if self.match_str("f64") {
                    Ok(F64Value(digits.parse().unwrap()))
                } else if is_real {
                    Ok(RealValue(digits.parse().unwrap()))
                } else {
                    natural(digits, false, digits, NatValue)
                }
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                self.skip_while(|c| c.is_ascii_alphanumeric() || c == '_');
                Ok(keyword_or_identifier(&self.src[start_idx..self.current]))
            }
            // Error
            c => Err(LexError::UnexpectedCharacter(c)),
        };

        let span = Span::new(start_idx as u32, self.current as u32);
        // Lexing stops after an error.
        if token.is_err() {
            self.current = self.src.len();
        }
        Some(token.map(|t| (t, span)).map_err(|e| (e, span)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::*;

    #[test]
    fn spans_are_byte_offsets() {
        let tokens: Vec<_> = Lexer::new("x // c\n  @addSxS 3i32 é y").collect();
        assert_eq!(
            tokens,
            vec![
                Ok((Token::Identifier(Ustr::from("x")), Span::new(0, 1))),
                Ok((Token::Prf(Ustr::from("addSxS")), Span::new(9, 16))),
                Ok((Token::I32Value(3), Span::new(17, 21))),
                Err((LexError::UnexpectedCharacter('é'), Span::new(22, 24))),
            ]
        );
    }

    #[rstest]
    #[case("42.0i32", LexError::NotANaturalNumber("42.0".to_string()))]
    #[case("99999999999i32", LexError::IntegerOverflow("99999999999i32".to_string()))]
    #[case("\"abc\nx", LexError::UnterminatedString)]
    #[case("$", LexError::UnexpectedCharacter('$'))]
    fn malformed_tokens_are_errors(#[case] src: &str, #[case] expected: LexError) {
        let tokens: Vec<_> = Lexer::new(src).collect();
        assert!(
            matches!(&tokens[..], [Err((e, _))] if *e == expected),
            "{tokens:?}"
        );
    }

    #[rstest]
    #[case(Token::RParen, "`)`")]
    #[case(Token::Le, "`<=`")]
    #[case(Token::Identifier(Ustr::from("x")), "`x`")]
    #[case(Token::Prf(Ustr::from("addSxS")), "`@addSxS`")]
    #[case(Token::Str(Ustr::from("add")), "`\"add\"`")]
    #[case(Token::I32Value(3), "`3i32`")]
    fn tokens_display_as_source(#[case] token: Token, #[case] expected: &str) {
        assert_eq!(token.to_string(), expected);
    }

    #[rstest]
    #[case("iffy", Token::Identifier(Ustr::from("iffy")))]
    #[case("fnord", Token::Identifier(Ustr::from("fnord")))]
    #[case("fold_sum", Token::Identifier(Ustr::from("fold_sum")))]
    #[case("boolean", Token::Identifier(Ustr::from("boolean")))]
    #[case("letter", Token::Identifier(Ustr::from("letter")))]
    #[case("if", Token::If)]
    #[case("let", Token::Let)]
    #[case("fold", Token::Fold)]
    #[case("while", Token::While)]
    #[case("whilst", Token::Identifier(Ustr::from("whilst")))]
    #[case("bool", Token::BoolType)]
    fn keywords_are_whole_words(#[case] src: &str, #[case] expected: Token) {
        let tokens: Vec<_> = Lexer::new(src).map(|t| t.unwrap().0).collect();
        assert_eq!(tokens, [expected]);
    }
}
