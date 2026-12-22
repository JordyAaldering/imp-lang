use std::iter::Peekable;

use ustr::Ustr;

use super::{lexer::*, operator::*};

use crate::{
    ast::*,
    common::{
        llvm_op::LlvmOp,
        span::Span,
        ty::{AxisPattern, BaseType, Extent, Rank, ValueType},
    },
    diag::Diagnostic,
    phase::{Phase, PhaseId, phase_log},
};

pub struct Parser<'src> {
    src: &'src str,
    lexer: Peekable<Lexer<'src>>,
    /// The empty span at the end of the source, for errors at the end of the input.
    eof: Span,
    /// Names for the parameters of bare `fold` and `while` functions.
    fresh: PhaseId,
}

type ParseResult<T> = Result<T, Diagnostic>;

fn unexpected(expected: &str, token: &Token, span: Span) -> Diagnostic {
    // TODO: once the error cases have been split from token, this should just print {token}
    // Anyway, we should probably convert to ThisError
    let found = match token {
        Token::Identifier(s) => format!("Identifier(\"{s}\")"),
        token => format!("{token:?}"),
    };
    Diagnostic::error(span, format!("expected {expected}, found {found}"))
}

fn expr(kind: ParseExprKind, span: Span) -> ParseExpr {
    ParseExpr { kind, span }
}

/// For the index vector `[i, j, ..]` of a partition with index variable `iv`, the statements
/// `let i = @selVxA([0], iv); let j = @selVxA([1], iv); ..`, each with the span of its name.
fn index_lets(iv: Ustr, names: Vec<ParseExpr>) -> ParseResult<Vec<ParseStmt>> {
    let mut seen = Vec::with_capacity(names.len());
    let mut stmts = Vec::with_capacity(names.len());
    for (axis, name) in names.into_iter().enumerate() {
        let ParseExprKind::Var(lhs) = name.kind else {
            return Err(Diagnostic::error(name.span, "expected an index variable"));
        };
        if lhs != "_" && seen.contains(&lhs) {
            let msg = format!("index variable `{lhs}` appears twice in the index vector");
            return Err(Diagnostic::error(name.span, msg));
        }
        seen.push(lhs);

        let span = name.span;
        let idx = ParseArray {
            elems: vec![expr(ParseExprKind::Const(Const::Usize(axis)), span)],
        };
        let sel = Prf::SelVxA(
            Box::new(expr(ParseExprKind::Array(idx), span)),
            Box::new(expr(ParseExprKind::Var(iv), span)),
        );
        stmts.push(ParseStmt::Let(ParseLet {
            pat: ParsePattern::Binder(ParseBinder {
                name: lhs,
                ty: None,
                span,
            }),
            rhs: expr(ParseExprKind::Prf(sel), span),
            span,
        }));
    }
    Ok(stmts)
}

/// A literal that may be negative: a signed integer or a real number. `-` directly before one
/// is part of the constant, not a negation call (Q73).
fn is_signed_literal(token: &Token) -> bool {
    use Token::*;
    matches!(
        token,
        I32Value(_) | I64Value(_) | RealValue(_) | F32Value(_) | F64Value(_)
    )
}

/// An unsigned literal: `usize` (including a bare integer), `u32` or `u64`. `-` directly before
/// one is a parse error (Q73).
fn is_unsigned_literal(token: &Token) -> bool {
    use Token::*;
    matches!(
        token,
        NatValue(_) | UsizeValue(_) | U32Value(_) | U64Value(_)
    )
}

/// The base type of a base-type keyword.
fn base_type_keyword(token: &Token) -> Option<BaseType> {
    use Token::*;
    let base = match token {
        BoolType => BaseType::Bool,
        I32Type => BaseType::I32,
        I64Type => BaseType::I64,
        U32Type => BaseType::U32,
        U64Type => BaseType::U64,
        UsizeType => BaseType::Usize,
        F32Type => BaseType::F32,
        F64Type => BaseType::F64,
        _ => return None,
    };
    Some(base)
}

/// A pattern variable, or `None` for the wildcard `_`.
fn pattern_var(id: Ustr) -> Option<Ustr> {
    (id.as_str() != "_").then_some(id)
}

impl<'src> Parser<'src> {
    pub fn new(src: &'src str) -> Self {
        Self {
            src,
            lexer: Lexer::new(src).peekable(),
            eof: Span::new(src.len() as u32, src.len() as u32),
            fresh: PhaseId::new(Phase::PARSE),
        }
    }

    fn matches(&mut self, expected: &Token) -> Option<Span> {
        self.lexer
            .next_if(|(token, _)| token == expected)
            .map(|(_, span)| span)
    }

    fn expect(&mut self, expected: Token) -> ParseResult<Span> {
        let (token, span) = self.next()?;
        if token == expected {
            Ok(span)
        } else {
            Err(unexpected(&format!("{expected:?}"), &token, span))
        }
    }

    fn next(&mut self) -> ParseResult<(Token, Span)> {
        let eof = self.eof;
        self.lexer
            .next()
            .ok_or_else(|| Diagnostic::error(eof, "unexpected end of input"))
    }

    /// ```bnf
    /// <items> = <item> ("sep" <item>)*
    /// ```
    fn parse_items<T>(
        &mut self,
        sep: Token,
        parse_item: impl Fn(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<Vec<T>> {
        let mut items = vec![parse_item(self)?];
        while self.matches(&sep).is_some() {
            items.push(parse_item(self)?);
        }
        Ok(items)
    }

    /// ```bnf
    /// <enclosed> = "open" <items>? "close"
    /// ```
    fn parse_items_enclosed<T>(
        &mut self,
        open: Token,
        close: Token,
        sep: Token,
        parse_item: impl Fn(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<(Vec<T>, Span)> {
        let span_from = self.expect(open)?;

        if let Some(span_to) = self.matches(&close) {
            Ok((Vec::new(), span_from.to(span_to)))
        } else {
            let items = self.parse_items(sep, parse_item)?;
            let span_to = self.expect(close)?;
            Ok((items, span_from.to(span_to)))
        }
    }

    /// ```bnf
    /// <program> = (<fundef> | <intrinsic>)*
    /// ```
    pub fn parse_program(&mut self) -> ParseResult<ParseProgram> {
        let mut fundefs = Vec::new();

        while let Some((token, _)) = self.lexer.peek() {
            if *token == Token::Fn {
                fundefs.push(self.parse_fundef()?);
            } else if *token == Token::Intrinsic {
                fundefs.push(self.parse_intrinsic()?);
            } else {
                let (token, span) = self.next()?;
                return Err(unexpected("a function definition", &token, span));
            }
        }

        Ok(ParseProgram { fundefs })
    }

    /// ```bnf
    /// <fundef> = "fn" <id> "(" <params>? ")" "->" <ret> "{" <body> "}"
    /// ```
    fn parse_fundef(&mut self) -> ParseResult<ParseFundef> {
        let span_from = self.expect(Token::Fn)?;
        let (name, _) = self.parse_id()?;

        let (params, _) = self.parse_items_enclosed(
            Token::LParen,
            Token::RParen,
            Token::Comma,
            Self::parse_param,
        )?;

        self.expect(Token::Arrow)?;

        let (ret, ret_span) = self.parse_ret()?;

        self.expect(Token::LBrace)?;
        let body = self.parse_body()?;
        let span_to = self.expect(Token::RBrace)?;

        phase_log!("parsed fn {name}");
        Ok(ParseFundef {
            name,
            params,
            ret,
            ret_span,
            shape_prelude: Vec::new(),
            body,
            span: span_from.to(span_to),
        })
    }

    /// ```bnf
    /// <intrinsic> = "intrinsic" "fn" <id> "(" (<scalar> ("," <scalar>)*)? ")" "->" <scalar>
    ///               "=" <string> ";"
    /// ```
    ///
    /// Desugars to `fn f(T arg0, ..) -> R { intrinsic "op"(arg0, ..) -> R }` (P1). Each
    /// parameter gets the span of its type, the fundef and its body the span of the whole
    /// declaration. The string is parsed by `LlvmOp::parse`, with its error at the string.
    fn parse_intrinsic(&mut self) -> ParseResult<ParseFundef> {
        let span_from = self.expect(Token::Intrinsic)?;
        self.expect(Token::Fn)?;
        let (name, _) = self.parse_id()?;

        let (tys, _) = self.parse_items_enclosed(
            Token::LParen,
            Token::RParen,
            Token::Comma,
            Self::parse_scalar,
        )?;
        let params: Vec<ParseParam> = tys
            .into_iter()
            .enumerate()
            .map(|(i, (ty, span))| ParseParam {
                name: Ustr::from(&format!("arg{i}")),
                ty,
                span,
            })
            .collect();

        self.expect(Token::Arrow)?;
        let (ret, ret_span) = self.parse_scalar()?;
        self.expect(Token::Assign)?;
        let (token, str_span) = self.next()?;
        let Token::Str(op) = token else {
            return Err(unexpected("a string", &token, str_span));
        };
        let op = LlvmOp::parse(&op).map_err(|msg| Diagnostic::error(str_span, msg))?;
        let span_to = self.expect(Token::Semicolon)?;
        let span = span_from.to(span_to);

        let args = params
            .iter()
            .map(|p| expr(ParseExprKind::Var(p.name), p.span))
            .collect();
        let body = Intrinsic {
            op,
            args,
            ret: ret.base.clone(),
        };

        phase_log!("parsed intrinsic fn {name}");
        Ok(ParseFundef {
            name,
            params,
            ret: ValueType::Array(ret),
            ret_span,
            shape_prelude: Vec::new(),
            body: ParseBlock {
                stmts: Vec::new(),
                ret: Box::new(expr(ParseExprKind::Intrinsic(body), span)),
            },
            span,
        })
    }

    /// ```bnf
    /// <scalar> = <type>
    /// ```
    ///
    /// A type of an intrinsic declaration: a rank-0 scalar of a base type (`i32[]` counts).
    /// Anything else, a `(` included, is an error at that type.
    fn parse_scalar(&mut self) -> ParseResult<(ParseType, Span)> {
        const MSG: &str = "an intrinsic's parameters and result are scalars of a base type";
        if let Some((Token::LParen, span)) = self.lexer.peek() {
            return Err(Diagnostic::error(*span, MSG));
        }
        let (ty, span) = self.parse_type()?;
        if ty.shape.0.is_empty() {
            Ok((ty, span))
        } else {
            Err(Diagnostic::error(span, MSG))
        }
    }

    /// ```bnf
    /// <ret> = <type> | "(" <type> ("," <type>)+ ")"
    /// ```
    fn parse_ret(&mut self) -> ParseResult<(ValueType<Ustr>, Span)> {
        if !matches!(self.lexer.peek(), Some((Token::LParen, _))) {
            let (ty, span) = self.parse_type()?;
            return Ok((ValueType::Array(ty), span));
        }

        let (types, span) =
            self.parse_items_enclosed(Token::LParen, Token::RParen, Token::Comma, |p| {
                Ok(p.parse_type()?.0)
            })?;
        if types.len() < 2 {
            return Err(Diagnostic::error(
                span,
                "a tuple type has at least two elements",
            ));
        }
        Ok((ValueType::Tuple(types), span))
    }

    /// ```bnf
    /// <param> = <type> <id>
    /// ```
    fn parse_param(&mut self) -> ParseResult<ParseParam> {
        let (ty, ty_span) = self.parse_type()?;
        let (name, name_span) = self.parse_id()?;
        Ok(ParseParam {
            name,
            ty,
            span: ty_span.to(name_span),
        })
    }

    /// ```bnf
    /// <body> = <stmt>* <result>
    /// ```
    ///
    /// A result followed by `=`, `,` or `:` is an assignment without `let`, reported at the
    /// result. Before `,` the message also hints at a tuple result without parentheses
    /// (`{ a, b }`).
    fn parse_body(&mut self) -> ParseResult<ParseBlock> {
        let stmts = self.parse_stmts()?;
        let ret = self.parse_expr(None::<Bop>)?;
        let msg = match self.lexer.peek() {
            Some((Token::Assign | Token::Colon, _)) => "an assignment starts with `let`",
            Some((Token::Comma, _)) => {
                "an assignment starts with `let`; a tuple result needs parentheses, `(a, b)`"
            }
            _ => {
                return Ok(ParseBlock {
                    stmts,
                    ret: Box::new(ret),
                });
            }
        };
        Err(Diagnostic::error(ret.span, msg))
    }

    /// ```bnf
    /// <stmts> = <stmt>*
    /// ```
    ///
    /// Stops, without consuming anything, at the first item that is not a statement.
    fn parse_stmts(&mut self) -> ParseResult<Vec<ParseStmt>> {
        let mut stmts = Vec::new();
        while let Some(stmt) = self.parse_stmt()? {
            stmts.extend(stmt);
        }
        Ok(stmts)
    }

    /// ```bnf
    /// <paren> = "(" <expr> ")" | "(" <expr> ("," <expr>)+ ")"
    /// ```
    ///
    /// Called after the `(`, whose span is `span_from`. After the first expression, a `,`
    /// makes a `Tuple` and a `)` a grouping, so nothing is parsed twice. The span of either
    /// covers the parentheses, so operators built on `(e)` start at `(`.
    fn parse_paren(&mut self, span_from: Span) -> ParseResult<ParseExpr> {
        let mut first = self.parse_expr(None::<Bop>)?;
        if self.matches(&Token::Comma).is_some() {
            let mut elems = vec![first];
            elems.extend(self.parse_items(Token::Comma, |p| p.parse_expr(None::<Bop>))?);
            let span_to = self.expect(Token::RParen)?;
            return Ok(expr(
                ParseExprKind::Tuple(ParseTuple { elems }),
                span_from.to(span_to),
            ));
        }
        let span_to = self.expect(Token::RParen)?;
        first.span = span_from.to(span_to);
        Ok(first)
    }

    /// ```bnf
    /// <stmt> = "let" <pattern> "=" <expr> ";" | "debug_print" "(" <id> ")" ";"
    /// ```
    ///
    /// Returns `None`, without consuming anything, if the input does not start with a statement.
    /// `let (a, b) = e;` is one `ParseLet` with a tuple pattern. The old forms `let a, b = e;`
    /// and `let y: T = e;` are errors that name the new form.
    fn parse_stmt(&mut self) -> ParseResult<Option<Vec<ParseStmt>>> {
        if let Some(span_from) = self.matches(&Token::DebugPrint) {
            self.expect(Token::LParen)?;
            let (var, _) = self.parse_id()?;
            self.expect(Token::RParen)?;
            let span_to = self.expect(Token::Semicolon)?;
            let span = span_from.to(span_to);
            return Ok(Some(vec![ParseStmt::DebugPrint(ParseDebugPrint {
                var,
                span,
            })]));
        }

        let Some(span_from) = self.matches(&Token::Let) else {
            return Ok(None);
        };

        let pat = self.parse_pattern()?;
        match self.lexer.peek() {
            Some((Token::Comma, span)) => {
                return Err(Diagnostic::error(
                    *span,
                    "write `let (a, b) = e;`: a tuple pattern needs parentheses",
                ));
            }
            Some((Token::Colon, span)) => {
                return Err(Diagnostic::error(
                    *span,
                    "write `let T y = e;`: the type comes before the name",
                ));
            }
            _ => {}
        }
        self.expect(Token::Assign)?;
        let rhs = self.parse_expr(None::<Bop>)?;
        let span_to = self.expect(Token::Semicolon)?;
        let span = span_from.to(span_to);
        Ok(Some(vec![ParseStmt::Let(ParseLet { pat, rhs, span })]))
    }

    /// ```bnf
    /// <pattern> = <binder> | "(" <binder> ("," <binder>)+ ")"
    /// ```
    ///
    /// A tuple pattern has at least two elements.
    fn parse_pattern(&mut self) -> ParseResult<ParsePattern> {
        let Some(span_from) = self.matches(&Token::LParen) else {
            return Ok(ParsePattern::Binder(self.parse_binder()?));
        };
        let elems = self.parse_items(Token::Comma, Self::parse_binder)?;
        let span = span_from.to(self.expect(Token::RParen)?);
        if elems.len() < 2 {
            return Err(Diagnostic::error(
                span,
                "a tuple pattern needs at least two elements",
            ));
        }
        Ok(ParsePattern::Tuple { elems, span })
    }

    /// ```bnf
    /// <binder> = <type>? <id>
    /// ```
    ///
    /// A binder has a type iff it starts with a base type keyword. The name may be `_`, which
    /// `LOWER` treats as binding nothing. The span covers the type and the name.
    fn parse_binder(&mut self) -> ParseResult<ParseBinder> {
        let ty = match self.lexer.peek() {
            Some((token, _)) if base_type_keyword(token).is_some() => Some(self.parse_type()?),
            _ => None,
        };
        let (name, name_span) = self.parse_id()?;
        Ok(match ty {
            Some((ty, ty_span)) => ParseBinder {
                name,
                ty: Some(ty),
                span: ty_span.to(name_span),
            },
            None => ParseBinder {
                name,
                ty: None,
                span: name_span,
            },
        })
    }

    fn parse_expr(&mut self, prev_op: Option<impl Operator>) -> ParseResult<ParseExpr> {
        if let Some((Token::If, _)) = self.lexer.peek() {
            self.parse_cond()
        } else if let Some((Token::LSquare, _)) = self.lexer.peek() {
            self.parse_bracket()
        } else {
            self.parse_binary(prev_op)
        }
    }

    /// ```bnf
    /// <cond> = "if" <expr> "{" <body> "}" "else" "{" <body> "}"
    /// ```
    fn parse_cond(&mut self) -> ParseResult<ParseExpr> {
        let span_from = self.expect(Token::If)?;

        let cond = self.parse_expr(None::<Bop>)?;

        self.expect(Token::LBrace)?;
        let then = self.parse_body()?;
        self.expect(Token::RBrace)?;

        self.expect(Token::Else)?;

        self.expect(Token::LBrace)?;
        let els = self.parse_body()?;
        let span_to = self.expect(Token::RBrace)?;

        let kind = ParseExprKind::Cond(ParseCond {
            cond: Box::new(cond),
            then,
            els,
        });
        Ok(expr(kind, span_from.to(span_to)))
    }

    /// ```bnf
    /// <bracket> = "[" "]"
    ///           | "[" <expr> ("," <expr>)* "]"
    ///           | "[" <stmt>* <expr> ":" <range> (";" <partition>)* "]"
    /// ```
    ///
    /// An array literal or a comprehension. The choice is made once, after the first
    /// expression: statements before it, or a `:` after it, make a comprehension, so
    /// `[a, b : i < n]` is an error at `:`. A `;` always separates two partitions: there is no
    /// trailing `;` (Q10). A comprehension body does not get `parse_body`'s missing-`let`
    /// diagnostic, since `:` legitimately ends it.
    fn parse_bracket(&mut self) -> ParseResult<ParseExpr> {
        let span_from = self.expect(Token::LSquare)?;
        if let Some(span_to) = self.matches(&Token::RSquare) {
            let kind = ParseExprKind::Array(ParseArray { elems: Vec::new() });
            return Ok(expr(kind, span_from.to(span_to)));
        }

        let stmts = self.parse_stmts()?;
        let first = self.parse_expr(None::<Bop>)?;

        if stmts.is_empty() && !matches!(self.lexer.peek(), Some((Token::Colon, _))) {
            let mut elems = vec![first];
            if self.matches(&Token::Comma).is_some() {
                elems.extend(self.parse_items(Token::Comma, |p| p.parse_expr(None::<Bop>))?);
            }
            let span_to = self.expect(Token::RSquare)?;
            let kind = ParseExprKind::Array(ParseArray { elems });
            return Ok(expr(kind, span_from.to(span_to)));
        }

        self.expect(Token::Colon)?;
        let body = ParseBlock {
            stmts,
            ret: Box::new(first),
        };
        let mut parts = vec![self.parse_range(body)?];
        while self.matches(&Token::Semicolon).is_some() {
            parts.push(self.parse_partition()?);
        }

        let span_to = self.expect(Token::RSquare)?;

        let tensor = ParseTensor { parts };
        Ok(expr(ParseExprKind::Tensor(tensor), span_from.to(span_to)))
    }

    /// ```bnf
    /// <partition> = <stmt>* <expr> ":" <range>
    /// ```
    ///
    /// The second and later partitions of a comprehension.
    fn parse_partition(&mut self) -> ParseResult<ParsePartition> {
        let stmts = self.parse_stmts()?;
        let ret = self.parse_expr(None::<Bop>)?;
        self.expect(Token::Colon)?;
        let body = ParseBlock {
            stmts,
            ret: Box::new(ret),
        };
        self.parse_range(body)
    }

    /// ```bnf
    /// <range> = (<expr> "<=")? <index> "<" <expr>
    /// <index> = <id> | "[" (<id> ("," <id>)*)? "]"
    /// ```
    ///
    /// Called after the separator, with the partition's already parsed `body`. An index vector
    /// of names `[i, j]` is sugar: the index variable is a fresh `__parseN`, and the body starts
    /// with `let i = @selVxA([0], __parseN); let j = @selVxA([1], __parseN);`, each statement and its
    /// parts having the span of its name. A repeated name is an error.
    fn parse_range(&mut self, mut body: ParseBlock) -> ParseResult<ParsePartition> {
        let lb = self.parse_expr(Some(PrecedenceFloor(Bop::Lt.precedence())))?;

        let (token, span) = self.next()?;
        let (lb, index) = match token {
            Token::Le => {
                let index = self.parse_expr(Some(PrecedenceFloor(Bop::Lt.precedence())))?;
                self.expect(Token::Lt)?;
                (Some(Box::new(lb)), index)
            }
            Token::Lt => (None, lb),
            _ => {
                return Err(unexpected("`<` or `<=`", &token, span));
            }
        };
        let ub = self.parse_expr(Some(PrecedenceFloor(Bop::Lt.precedence())))?;

        let iv = match index.kind {
            ParseExprKind::Var(iv) => iv,
            ParseExprKind::Array(ParseArray { elems }) => {
                let iv = Ustr::from(&self.fresh.next());
                let lets = index_lets(iv, elems)?;
                body.stmts.splice(0..0, lets);
                iv
            }
            _ => {
                return Err(Diagnostic::error(
                    index.span,
                    "expected an index variable or a vector of index variables",
                ));
            }
        };

        Ok(ParsePartition {
            iv,
            lb,
            ub: Box::new(ub),
            body,
        })
    }

    fn parse_binary(&mut self, prev_op: Option<impl Operator>) -> ParseResult<ParseExpr> {
        let (token, span_from) = self.next()?;

        let left = match token {
            Token::Fold => self.parse_fold(span_from)?,
            Token::While => self.parse_while(span_from)?,
            Token::Prf(name) => self.parse_prf_call(&name, span_from)?,
            Token::Identifier(name) => {
                if let Some((Token::LParen, _)) = self.lexer.peek() {
                    self.parse_call(name, span_from)?
                } else {
                    expr(ParseExprKind::Var(name), span_from)
                }
            }
            Token::Sub
                if self
                    .lexer
                    .peek()
                    .is_some_and(|(token, _)| is_signed_literal(token)) =>
            {
                let (literal, span_to) = self.next()?;
                let span = span_from.to(span_to);
                expr(
                    ParseExprKind::Const(self.signed_const(literal, true, span)?),
                    span,
                )
            }
            Token::Sub
                if self
                    .lexer
                    .peek()
                    .is_some_and(|(token, _)| is_unsigned_literal(token)) =>
            {
                let (_, span_to) = self.next()?;
                let span = span_from.to(span_to);
                let msg = format!(
                    "an unsigned literal cannot be negative: `{}`",
                    &self.src[span.range()]
                );
                return Err(Diagnostic::error(span, msg));
            }
            token if is_signed_literal(&token) => expr(
                ParseExprKind::Const(self.signed_const(token, false, span_from)?),
                span_from,
            ),
            Token::NatValue(v) => expr(ParseExprKind::Const(Const::Usize(v)), span_from),
            Token::BoolValue(v) => expr(ParseExprKind::Const(Const::Bool(v)), span_from),
            Token::UsizeValue(v) => expr(ParseExprKind::Const(Const::Usize(v)), span_from),
            Token::U32Value(v) => expr(ParseExprKind::Const(Const::U32(v)), span_from),
            Token::U64Value(v) => expr(ParseExprKind::Const(Const::U64(v)), span_from),
            Token::IntegerOverflow(literal) => {
                return Err(Diagnostic::error(
                    span_from,
                    format!("integer literal `{literal}` does not fit its type"),
                ));
            }
            Token::LParen => self.parse_paren(span_from)?,
            Token::Bar => {
                return Err(Diagnostic::error(
                    span_from,
                    "a closure is only allowed as the function argument of `fold` or `while`",
                ));
            }
            token => {
                let op = (&token)
                    .try_into()
                    .map_err(|_| unexpected("an expression", &token, span_from))?;
                self.parse_unary(op, span_from)?
            }
        };

        self.parse_operators(left, prev_op)
    }

    /// Continues an expression whose first operand `left` is already parsed: selections on it,
    /// then binary operators that bind tighter than `prev_op`.
    fn parse_operators(
        &mut self,
        left: ParseExpr,
        prev_op: Option<impl Operator>,
    ) -> ParseResult<ParseExpr> {
        let mut left = self.parse_postfix(left)?;

        while let Some(op) = self.parse_binary_operator(prev_op)? {
            let right = self.parse_expr(Some(op))?;
            let span = left.span.to(right.span);
            let kind = ParseExprKind::Call(ParseCall {
                name: Ustr::from(op.symbol()),
                args: vec![left, right],
            });
            left = self.parse_postfix(expr(kind, span))?;
        }

        Ok(left)
    }

    /// The constant of a signed literal, negated if `negative`. Integers are range-checked here,
    /// after the sign is known, so `-2147483648i32` fits and `2147483648i32` does not.
    fn signed_const(&self, literal: Token, negative: bool, span: Span) -> ParseResult<Const> {
        let overflow = || {
            let msg = format!(
                "integer literal `{}` does not fit its type",
                &self.src[span.range()]
            );
            Diagnostic::error(span, msg)
        };
        let constant = match literal {
            Token::I32Value(m) => {
                let v = if negative {
                    -i64::from(m)
                } else {
                    i64::from(m)
                };
                Const::I32(i32::try_from(v).map_err(|_| overflow())?)
            }
            Token::I64Value(m) => {
                let v = if negative {
                    -i128::from(m)
                } else {
                    i128::from(m)
                };
                Const::I64(i64::try_from(v).map_err(|_| overflow())?)
            }
            Token::RealValue(v) | Token::F32Value(v) => Const::F32(if negative { -v } else { v }),
            Token::F64Value(v) => Const::F64(if negative { -v } else { v }),
            token => unreachable!("not a signed literal: {token:?}"),
        };
        Ok(constant)
    }

    /// Selections `a[i]` and projections `t.0`, which bind equally tightly, left to right.
    fn parse_postfix(&mut self, operand: ParseExpr) -> ParseResult<ParseExpr> {
        let mut operand = operand;

        loop {
            match self.lexer.peek() {
                Some((Token::LSquare, _)) => operand = self.parse_sel(operand)?,
                Some((Token::Dot, _)) => operand = self.parse_proj(operand)?,
                _ => return Ok(operand),
            }
        }
    }

    /// ```bnf
    /// <proj> = <expr> "." <nat>
    /// ```
    ///
    /// The index is an unsuffixed integer literal without leading zeros (`t.01` is an error, as
    /// in Rust). `t.0.1` lexes `0.1` as a real, so it is an error; `(t.0).1` is not.
    fn parse_proj(&mut self, tuple: ParseExpr) -> ParseResult<ParseExpr> {
        self.expect(Token::Dot)?;
        let (index, span_to) = match self.next()? {
            (Token::NatValue(index), span) => (index, span),
            (token, span) => return Err(unexpected("a tuple index", &token, span)),
        };
        let text = &self.src[span_to.range()];
        if text.len() > 1 && text.starts_with('0') {
            let msg = format!("a tuple index has no leading zeros: `{text}`");
            return Err(Diagnostic::error(span_to, msg));
        }
        let span = tuple.span.to(span_to);
        let kind = ParseExprKind::Proj(ParseProj {
            tuple: Box::new(tuple),
            index,
        });
        Ok(expr(kind, span))
    }

    fn parse_unary(&mut self, op: Uop, span_from: Span) -> ParseResult<ParseExpr> {
        let operand = self.parse_expr(Some(op))?;
        let span = span_from.to(operand.span);
        let kind = ParseExprKind::Call(ParseCall {
            name: Ustr::from(op.symbol()),
            args: vec![operand],
        });
        Ok(expr(kind, span))
    }

    fn parse_call(&mut self, name: Ustr, span_from: Span) -> ParseResult<ParseExpr> {
        let (args, span_to) =
            self.parse_items_enclosed(Token::LParen, Token::RParen, Token::Comma, |p| {
                p.parse_expr(None::<Bop>)
            })?;
        Ok(expr(
            ParseExprKind::Call(ParseCall { name, args }),
            span_from.to(span_to),
        ))
    }

    fn parse_prf_call(&mut self, name: &str, span_from: Span) -> ParseResult<ParseExpr> {
        let (args, span_to) =
            self.parse_items_enclosed(Token::LParen, Token::RParen, Token::Comma, |p| {
                p.parse_expr(None::<Bop>)
            })?;
        let span = span_from.to(span_to);
        let prf = Self::prf(name, args, span)?;
        Ok(expr(ParseExprKind::Prf(prf), span))
    }

    /// The primitive `@name` applied to `args`, or an error if there is none with that name and
    /// arity.
    fn prf(name: &str, args: Vec<ParseExpr>, span: Span) -> ParseResult<Prf<Box<ParseExpr>>> {
        let arity = args.len();
        let mut args = args.into_iter().map(Box::new);
        let mut arg = || args.next().expect("arity matched below");

        use Prf::*;
        let prf = match (name, arity) {
            ("dimA", 1) => DimA(arg()),
            ("shapeA", 1) => ShapeA(arg()),
            ("selVxA", 2) => SelVxA(arg(), arg()),
            ("reshapeVxA", 2) => ReshapeVxA(arg(), arg()),
            ("takeSxV", 2) => TakeSxV(arg(), arg()),
            ("dropSxV", 2) => DropSxV(arg(), arg()),
            ("addSxS", 2) => AddSxS(arg(), arg()),
            ("subSxS", 2) => SubSxS(arg(), arg()),
            ("mulSxS", 2) => MulSxS(arg(), arg()),
            ("divSxS", 2) => DivSxS(arg(), arg()),
            ("modSxS", 2) => ModSxS(arg(), arg()),
            ("andSxS", 2) => AndSxS(arg(), arg()),
            ("orSxS", 2) => OrSxS(arg(), arg()),
            ("ltSxS", 2) => LtSxS(arg(), arg()),
            ("leSxS", 2) => LeSxS(arg(), arg()),
            ("gtSxS", 2) => GtSxS(arg(), arg()),
            ("geSxS", 2) => GeSxS(arg(), arg()),
            ("eqSxS", 2) => EqSxS(arg(), arg()),
            ("neSxS", 2) => NeSxS(arg(), arg()),
            ("negS", 1) => NegS(arg()),
            ("notS", 1) => NotS(arg()),
            _ => {
                let msg = format!("unknown primitive `@{name}` with {arity} argument(s)");
                return Err(Diagnostic::error(span, msg));
            }
        };

        Ok(prf)
    }

    /// ```bnf
    /// <foldfun> = <closure> | <id> | <binop> | <prf>
    /// ```
    ///
    /// A bare function `g` becomes the closure `|__parse1, __parse2| g(__parse1, __parse2)` (Q13), a
    /// primitive `@p` the same with `@p(..)` (Q14). Every part has the span of the name. A `(`
    /// after it is an error: the hole syntax `f(.., _, ..)` was removed. A closure must take
    /// exactly two parameters.
    fn parse_fold_fun(&mut self) -> ParseResult<ParseClosure> {
        let (token, span) = self.next()?;
        if token == Token::Bar {
            let closure = self.parse_closure(span)?;
            if let Some(ParsePattern::Tuple { span, .. }) = closure
                .params
                .iter()
                .find(|p| matches!(p, ParsePattern::Tuple { .. }))
            {
                return Err(Diagnostic::error(
                    *span,
                    "a fold closure parameter cannot be a tuple pattern",
                ));
            }
            if closure.params.len() != 2 {
                let msg = format!(
                    "a fold closure takes exactly two parameters, found {}",
                    closure.params.len()
                );
                return Err(Diagnostic::error(closure.span, msg));
            }
            return Ok(closure);
        }

        enum Bare {
            Call(Ustr),
            Prf(String),
        }
        let bare = match token {
            Token::Identifier(name) => Bare::Call(name),
            Token::Prf(name) => Bare::Prf(name),
            token => {
                let op: Bop = (&token)
                    .try_into()
                    .map_err(|_| unexpected("a fold function", &token, span))?;
                Bare::Call(Ustr::from(op.symbol()))
            }
        };

        if let Some((Token::LParen, paren)) = self.lexer.peek() {
            return Err(Diagnostic::error(
                *paren,
                "the hole syntax `f(.., _, ..)` was removed: write `|a, b| f(.., a, .., b)`",
            ));
        }

        let a = Ustr::from(&self.fresh.next());
        let b = Ustr::from(&self.fresh.next());
        let params = [a, b].map(|name| {
            ParsePattern::Binder(ParseBinder {
                name,
                ty: None,
                span,
            })
        });
        let args: Vec<ParseExpr> = [a, b]
            .map(|name| expr(ParseExprKind::Var(name), span))
            .into();
        let body = match bare {
            Bare::Call(name) => ParseExprKind::Call(ParseCall { name, args }),
            Bare::Prf(name) => ParseExprKind::Prf(Self::prf(&name, args, span)?),
        };
        Ok(ParseClosure {
            params: params.into(),
            body: ParseBlock {
                stmts: Vec::new(),
                ret: Box::new(expr(body, span)),
            },
            span,
        })
    }

    /// ```bnf
    /// <closure> = "|" <pattern> ("," <pattern>)* "|" (<expr> | "{" <body> "}")
    /// ```
    ///
    /// Called after the opening `|`, whose span is `span_from`. A parameter is a binder or a
    /// tuple pattern (`parse_pattern`). A `{` starts a block body, parsed like a branch of an `if`; anything else is an expression that ends
    /// at the `,` or `)` that ends the argument.
    fn parse_closure(&mut self, span_from: Span) -> ParseResult<ParseClosure> {
        let params = self.parse_items(Token::Comma, Self::parse_pattern)?;
        self.expect(Token::Bar)?;

        let (body, span_to) = if self.matches(&Token::LBrace).is_some() {
            let body = self.parse_body()?;
            let span_to = self.expect(Token::RBrace)?;
            (body, span_to)
        } else {
            let ret = self.parse_expr(None::<Bop>)?;
            let span_to = ret.span;
            let body = ParseBlock {
                stmts: Vec::new(),
                ret: Box::new(ret),
            };
            (body, span_to)
        };
        Ok(ParseClosure {
            params,
            body,
            span: span_from.to(span_to),
        })
    }

    /// ```bnf
    /// <fold> = "fold" "(" <expr> "," <foldfun> "," <expr> ")"
    /// ```
    fn parse_fold(&mut self, span_from: Span) -> ParseResult<ParseExpr> {
        self.expect(Token::LParen)?;

        let neutral = self.parse_expr(None::<Bop>)?;
        self.expect(Token::Comma)?;

        let fun = self.parse_fold_fun()?;
        self.expect(Token::Comma)?;

        let arr = self.parse_expr(None::<Bop>)?;

        let span_to = self.expect(Token::RParen)?;

        let fold = ParseFold {
            neutral: Box::new(neutral),
            fun,
            arr: Box::new(arr),
        };
        Ok(expr(ParseExprKind::Fold(fold), span_from.to(span_to)))
    }

    /// ```bnf
    /// <whilefun> = <closure> | <id>
    /// ```
    ///
    /// A bare function `g` becomes the closure `|__parseN| g(__parseN)`, at the span of the name.
    /// A closure must take exactly one parameter, a binder or a tuple pattern.
    fn parse_while_fun(&mut self) -> ParseResult<ParseClosure> {
        let (token, span) = self.next()?;
        match token {
            Token::Bar => {
                let closure = self.parse_closure(span)?;
                if closure.params.len() != 1 {
                    let msg = format!(
                        "a while closure takes exactly one parameter, found {}",
                        closure.params.len()
                    );
                    return Err(Diagnostic::error(closure.span, msg));
                }
                Ok(closure)
            }
            Token::Identifier(name) => {
                let param = Ustr::from(&self.fresh.next());
                let params = vec![ParsePattern::Binder(ParseBinder {
                    name: param,
                    ty: None,
                    span,
                })];
                let call = ParseExprKind::Call(ParseCall {
                    name,
                    args: vec![expr(ParseExprKind::Var(param), span)],
                });
                Ok(ParseClosure {
                    params,
                    body: ParseBlock {
                        stmts: Vec::new(),
                        ret: Box::new(expr(call, span)),
                    },
                    span,
                })
            }
            _ => Err(Diagnostic::error(
                span,
                "a `while` function must be a closure or a function name: write `|x| -x`",
            )),
        }
    }

    /// ```bnf
    /// <while> = "while" "(" <expr> "," <whilefun> "," <whilefun> ")"
    /// ```
    ///
    /// Exactly three arguments.
    fn parse_while(&mut self, span_from: Span) -> ParseResult<ParseExpr> {
        let arity = |span| {
            Diagnostic::error(
                span,
                "`while` takes three arguments: `while(init, cond, update)`",
            )
        };
        self.expect(Token::LParen)?;
        let init = self.parse_expr(None::<Bop>)?;
        let comma = |p: &mut Self| match p.lexer.peek() {
            Some((Token::Comma, _)) => Ok(p.next()?.1),
            Some((_, span)) => Err(arity(*span)),
            None => Err(arity(p.eof)),
        };
        comma(self)?;
        let cond = self.parse_while_fun()?;
        comma(self)?;
        let update = self.parse_while_fun()?;
        let span_to = match self.lexer.peek() {
            Some((Token::RParen, _)) => self.next()?.1,
            Some((_, span)) => return Err(arity(*span)),
            None => return Err(arity(self.eof)),
        };
        let while_ = ParseWhile {
            init: Box::new(init),
            cond,
            update,
        };
        Ok(expr(ParseExprKind::While(while_), span_from.to(span_to)))
    }

    /// `arr[idx]` is `sel(idx, arr)`.
    fn parse_sel(&mut self, arr: ParseExpr) -> ParseResult<ParseExpr> {
        self.expect(Token::LSquare)?;
        let idx = self.parse_expr(None::<Bop>)?;
        let span_to = self.expect(Token::RSquare)?;

        let span = arr.span.to(span_to);
        let kind = ParseExprKind::Call(ParseCall {
            name: Ustr::from("sel"),
            args: vec![idx, arr],
        });
        Ok(expr(kind, span))
    }

    /// Consumes the next token if it is a binary operator that binds tighter than `previous`.
    fn parse_binary_operator(
        &mut self,
        previous: Option<impl Operator>,
    ) -> ParseResult<Option<Bop>> {
        let Some((token, span)) = self.lexer.peek() else {
            return Ok(None);
        };
        let Ok(op) = token.try_into() else {
            return Ok(None);
        };
        let span = *span;

        let binds_tighter = match previous {
            None => true,
            Some(previous) => previous.precedes(op).map_err(|NonAssociative| {
                Diagnostic::error(span, "comparison operators do not chain; add parentheses")
            })?,
        };

        if binds_tighter {
            self.lexer.next();
            Ok(Some(op))
        } else {
            Ok(None)
        }
    }

    /// ```bnf
    /// <type> = <basetype> ("[" (<axis> ("," <axis>)*)? "]")?
    /// ```
    ///
    /// `i32[]` is the same as `i32` (Q18).
    fn parse_type(&mut self) -> ParseResult<(ParseType, Span)> {
        let (base, span_from) = self.parse_basetype()?;

        if self.matches(&Token::LSquare).is_none() {
            return Ok((ParseType::scalar(base), span_from));
        }
        if let Some(span_to) = self.matches(&Token::RSquare) {
            return Ok((ParseType::scalar(base), span_from.to(span_to)));
        }

        let axes = self.parse_items(Token::Comma, Self::parse_axis)?;
        let span_to = self.expect(Token::RSquare)?;

        Ok((ParseType::new(base, axes), span_from.to(span_to)))
    }

    fn parse_basetype(&mut self) -> ParseResult<(BaseType, Span)> {
        let (token, span) = self.next()?;
        let base =
            base_type_keyword(&token).ok_or_else(|| unexpected("a base type", &token, span))?;

        Ok((base, span))
    }

    /// ```bnf
    /// <axis> = <nat> | <nat> ":" <var> | <var> | <var> (">" <nat>)? ":" <var>
    /// <var>  = <id> | "_"
    /// ```
    ///
    /// `d>k:shp` has at least k+1 axes, so it is stored as `Rank::Var { min: k + 1 }`; `>=` is
    /// rejected (Q68).
    fn parse_axis(&mut self) -> ParseResult<AxisPattern<Ustr>> {
        let (token, span) = self.next()?;
        let pattern = match token {
            Token::NatValue(len) => {
                if self.matches(&Token::Colon).is_some() {
                    let shp = self.parse_pattern_var()?;
                    AxisPattern::Segment {
                        rank: Rank::Const(len),
                        shp,
                    }
                } else {
                    AxisPattern::Extent(Extent::Const(len))
                }
            }
            Token::Identifier(id) => {
                let name = pattern_var(id);
                if let Some(ge) = self.matches(&Token::Ge) {
                    let msg =
                        "a rank bound is written `d>k` (at least k+1 axes); `>=` is not allowed";
                    return Err(Diagnostic::error(ge, msg));
                } else if self.matches(&Token::Gt).is_some() {
                    let k = match self.next()? {
                        (Token::NatValue(k), _) => k,
                        (token, span) => {
                            return Err(unexpected("a natural number bound", &token, span));
                        }
                    };

                    self.expect(Token::Colon)?;
                    let shp = self.parse_pattern_var()?;
                    AxisPattern::Segment {
                        rank: Rank::Var { name, min: k + 1 },
                        shp,
                    }
                } else if self.matches(&Token::Colon).is_some() {
                    let shp = self.parse_pattern_var()?;
                    AxisPattern::Segment {
                        rank: Rank::Var { name, min: 0 },
                        shp,
                    }
                } else {
                    AxisPattern::Extent(name.map_or(Extent::Any, Extent::Var))
                }
            }
            _ => {
                return Err(unexpected("an axis pattern", &token, span));
            }
        };
        Ok(pattern)
    }

    fn parse_pattern_var(&mut self) -> ParseResult<Option<Ustr>> {
        let (id, _) = self.parse_id()?;
        Ok(pattern_var(id))
    }

    fn parse_id(&mut self) -> ParseResult<(Ustr, Span)> {
        let (token, span) = self.next()?;
        match token {
            Token::Identifier(id) => Ok((id, span)),
            _ => Err(unexpected("an identifier", &token, span)),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        ast::{
            ParseCall, ParseExpr, ParseExprKind, ParsePattern, ParseProgram, ParseStmt, ParseTuple,
        },
        common::ty::{AxisPattern, Rank},
        driver::Ctx,
    };
    use rstest::*;

    fn parse(src: &str) -> ParseProgram {
        crate::parse::scanparse(src, &Ctx::new("IMPtest")).unwrap()
    }

    /// The result expression of `fn f(i32 x) -> i32 { body }`.
    fn parse_body(body: &str) -> ParseExpr {
        let mut program = parse(&format!("fn f(i32 x) -> i32 {{ {body} }}"));
        *program.fundefs.remove(0).body.ret
    }

    /// A call to `name` and its arguments.
    fn call_args<'a>(e: &'a ParseExpr, name: &str) -> &'a [ParseExpr] {
        match &e.kind {
            ParseExprKind::Call(ParseCall { name: n, args }) if n.as_str() == name => args,
            other => panic!("expected a call to {name}, got {other:?}"),
        }
    }

    #[test]
    fn rank_bound_is_minimum_axis_count() {
        let program = parse("fn f(i32[d>2:shp] a, i32[_>0:_] b) -> i32 { 1i32 }");
        let params = &program.fundefs[0].params;
        let rank = |i: usize| match &params[i].ty.shape.0[..] {
            [AxisPattern::Segment { rank, .. }] => rank.clone(),
            other => panic!("expected one segment, got {other:?}"),
        };
        assert!(matches!(rank(0), Rank::Var { name: Some(d), min: 3 } if d.as_str() == "d"));
        assert!(matches!(rank(1), Rank::Var { name: None, min: 1 }));
        assert_eq!(params[0].ty.to_string(), "i32[d>2:shp]");
        assert_eq!(params[1].ty.to_string(), "i32[_>0:_]");
    }

    #[test]
    fn expression_spans_cover_the_source() {
        let src = "fn f(i32 a) -> i32 { g(a) + 1i32 }";
        let program = parse(src);
        let fundef = &program.fundefs[0];
        let ret = &fundef.body.ret;
        assert_eq!(&src[ret.span.range()], "g(a) + 1i32");
        let ParseExprKind::Call(ParseCall { args, .. }) = &ret.kind else {
            panic!("expected a call")
        };
        assert_eq!(&src[args[0].span.range()], "g(a)");
        assert_eq!(&src[fundef.params[0].span.range()], "i32 a");
        assert_eq!(&src[fundef.span.range()], src);
    }

    /// A parenthesised operand's span includes its `(`, so the operator's span starts there.
    #[rstest]
    #[case("(a)")]
    #[case("(x)[0]")]
    #[case("(a + b) * c")]
    fn grouped_spans_start_at_the_paren(#[case] body: &str) {
        let src = format!("fn f() -> i32 {{ {body} }}");
        let ret = &parse(&src).fundefs[0].body.ret;
        assert_eq!(&src[ret.span.range()], body);
    }

    #[test]
    fn tuple_span_covers_the_parentheses() {
        let src = "fn f() -> i32 { g((x, y)) }";
        let ret = &parse(src).fundefs[0].body.ret;
        let args = call_args(ret, "g");
        assert!(
            matches!(&args[0].kind, ParseExprKind::Tuple(ParseTuple { elems }) if elems.len() == 2)
        );
        assert_eq!(&src[args[0].span.range()], "(x, y)");
    }

    #[test]
    fn ret_span_covers_the_return_type() {
        let src = "fn f(i32 x) -> (i32, i32[_]) { (x, [x]) } fn g() -> i32[5] { [1i32] }";
        let program = parse(src);
        assert_eq!(&src[program.fundefs[0].ret_span.range()], "(i32, i32[_])");
        assert_eq!(&src[program.fundefs[1].ret_span.range()], "i32[5]");
    }

    /// The `let` has the span of the whole statement; each binder that of its type and name.
    #[test]
    fn tuple_pattern_spans() {
        let src = "fn f(i32 x) -> i32 { let (a, i32 bb) = f(x); a }";
        let stmts = &parse(src).fundefs[0].body.stmts;
        assert_eq!(stmts.len(), 1);
        let ParseStmt::Let(l) = &stmts[0] else {
            panic!("expected an assignment, got {:?}", stmts[0])
        };
        assert_eq!(&src[l.span.range()], "let (a, i32 bb) = f(x);");
        assert_eq!(&src[l.rhs.span.range()], "f(x)");
        let ParsePattern::Tuple { elems, span } = &l.pat else {
            panic!("expected a tuple pattern, got {:?}", l.pat)
        };
        assert_eq!(&src[span.range()], "(a, i32 bb)");
        assert_eq!(&src[elems[0].span.range()], "a");
        assert_eq!(&src[elems[1].span.range()], "i32 bb");
    }

    /// Every statement of an index-vector expansion, and its parts, has the span of its name.
    #[test]
    fn index_vector_spans() {
        let ret = parse_body("[0 : [ii, j] < [x, x]]");
        let src = "fn f(i32 x) -> i32 { [0 : [ii, j] < [x, x]] }";
        let ParseExprKind::Tensor(t) = ret.kind else {
            panic!("expected a comprehension, got {ret:?}")
        };
        let stmts = &t.parts[0].body.stmts;
        assert_eq!(stmts.len(), 2);
        for (stmt, name) in stmts.iter().zip(["ii", "j"]) {
            let ParseStmt::Let(l) = stmt else {
                panic!("expected an assignment, got {stmt:?}")
            };
            assert_eq!(&src[l.span.range()], name);
            assert_eq!(&src[l.rhs.span.range()], name);
        }
    }

    /// A result starting with `(` is parsed once, so deep nesting of grouped conditionals
    /// (exponential when the S7 parser re-parsed each group) stays fast.
    #[test]
    fn nested_parentheses_parse_in_one_pass() {
        let depth = 30;
        let mut body = "c".to_string();
        for _ in 0..depth {
            body = format!("(if c {{ ({body}) }} else {{ c }})");
        }
        let src = format!("fn f(bool c) -> bool {{ {body} }}");
        let start = std::time::Instant::now();
        parse(&src);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(1),
            "took {:?}",
            start.elapsed()
        );
    }
}
