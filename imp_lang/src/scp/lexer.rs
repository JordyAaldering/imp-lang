use std::str::FromStr;

use ustr::Ustr;

use crate::common::span::Span;

#[derive(Clone, Debug, PartialEq)]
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
    Str(String),
    /// `@` is used as a prefix for primitive function calls
    Prf(String),
    Identifier(Ustr),
    // TODO: Kind of odd perhaps that we have errors as tokens.
    // If we were to have these as the error return type instead, the
    // token could become Copy now that we have Ustr.
    /// Error: natural number specifier on a real numbered value
    /// Example: `42.0i32`, `3.14usize`
    NotANaturalNumber(String),
    /// Error: integer literal that does not fit its type
    /// Example: `99999999999i32`
    IntegerOverflow(String),
    /// Error: a string literal without a closing `"` on its line
    UnterminatedString,
    /// Error: unexpected token during lexing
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

/// A natural-number literal of type `T`, or an error token when `digits` is real or does
/// not fit `T`. `literal` is the whole literal, suffix included, for the error.
fn natural<T: FromStr>(
    digits: &str,
    is_real: bool,
    literal: &str,
    make: impl FnOnce(T) -> Token,
) -> Token {
    if is_real {
        Token::NotANaturalNumber(digits.to_string())
    } else {
        digits
            .parse()
            .map_or_else(|_| Token::IntegerOverflow(literal.to_string()), make)
    }
}

impl<'source> Iterator for Lexer<'source> {
    type Item = (Token, Span);

    fn next(&mut self) -> Option<Self::Item> {
        use Token::*;

        self.skip_whitespace();

        let start_idx = self.current;

        let token = match self.next_char()? {
            // Symbols
            '→' | '-' if self.match_char('>') => Arrow,
            '{' => LBrace,
            '}' => RBrace,
            '(' => LParen,
            ')' => RParen,
            '[' => LSquare,
            ']' => RSquare,
            '.' => Dot,
            ',' => Comma,
            ':' => Colon,
            ';' => Semicolon,
            // Operators
            '+' => Add,
            '-' => Sub,
            '*' => Mul,
            '/' => Div,
            '%' => Mod,
            '&' if self.match_char('&') => And,
            '|' if self.match_char('|') => Or,
            '|' => Bar,
            '≤' | '<' if self.match_char('=') => Le,
            '<' => Lt,
            '≥' | '>' if self.match_char('=') => Ge,
            '>' => Gt,
            '=' if self.match_char('=') => Eq,
            '≠' | '!' if self.match_char('=') => Ne,
            '!' => Not,
            '=' => Assign,
            // Primitive function call
            '@' => {
                self.skip_while(|c| c.is_ascii_alphanumeric() || c == '_');
                Prf(self.src[start_idx + 1..self.current].to_string())
            }
            // String literal
            '"' => {
                self.skip_while(|c| c != '"' && c != '\n');
                if self.match_char('"') {
                    Str(self.src[start_idx + 1..self.current - 1].to_string())
                } else {
                    UnterminatedString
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
                    F32Value(digits.parse().unwrap())
                } else if self.match_str("f64") {
                    F64Value(digits.parse().unwrap())
                } else if is_real {
                    RealValue(digits.parse().unwrap())
                } else {
                    natural(digits, false, digits, NatValue)
                }
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                self.skip_while(|c| c.is_ascii_alphanumeric() || c == '_');
                keyword_or_identifier(&self.src[start_idx..self.current])
            }
            // Error
            c => UnexpectedCharacter(c),
        };

        let span = Span::new(start_idx as u32, self.current as u32);
        Some((token, span))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parameterized::parameterized;

    #[test]
    fn spans_are_byte_offsets() {
        let tokens: Vec<_> = Lexer::new("é x // c\n  @addSxS 3i32").collect();
        assert_eq!(
            tokens,
            vec![
                (Token::UnexpectedCharacter('é'), Span::new(0, 2)),
                (Token::Identifier(Ustr::from("x")), Span::new(3, 4)),
                (Token::Prf("addSxS".to_string()), Span::new(12, 19)),
                (Token::I32Value(3), Span::new(20, 24)),
            ]
        );
    }

    #[parameterized(src_and_expected = {
        ("iffy", Token::Identifier(Ustr::from("iffy"))),
        ("fnord", Token::Identifier(Ustr::from("fnord"))),
        ("fold_sum", Token::Identifier(Ustr::from("fold_sum"))),
        ("boolean", Token::Identifier(Ustr::from("boolean"))),
        ("letter", Token::Identifier(Ustr::from("letter"))),
        ("if", Token::If),
        ("let", Token::Let),
        ("fold", Token::Fold),
        ("while", Token::While),
        ("whilst", Token::Identifier(Ustr::from("whilst"))),
        ("bool", Token::BoolType),
    })]
    fn keywords_are_whole_words(src_and_expected: (&str, Token)) {
        let (src, expected) = src_and_expected;
        let tokens: Vec<_> = Lexer::new(src).map(|(token, _)| token).collect();
        assert_eq!(tokens, [expected]);
    }
}
