use std::iter::Peekable;

use super::{error::ParseError, lexer::*, operator::*, token::Token};
use crate::{
    ast::*,
    common::{llvm_op::LlvmOp, operator::is_operator},
    phase::PassId,
    prelude::*,
};

pub struct Parser<'src> {
    src: &'src str,
    lexer: Peekable<Lexer<'src>>,
    /// The empty span at the end of the source, for errors at the end of the input.
    eof: Span,
    /// Names for the parameters of bare `fold` and `while` functions.
    fresh: PassId,
}

type ParseResult<T> = Result<T, (ParseError, Span)>;

fn unexpected(expected: impl ToString, found: Token, span: Span) -> (ParseError, Span) {
    let expected = expected.to_string();
    ParseError::Unexpected { expected, found }.at(span)
}

fn expr(kind: ParseExprKind, span: Span) -> ParseExpr {
    ParseExpr { kind, span }
}

fn block(stmts: Vec<ParseStmt>, ret: ParseExpr) -> ParseBlock {
    ParseBlock {
        stmts,
        ret: Box::new(ret),
    }
}

/// `v`, negated if `negative`.
fn negate_if<T: std::ops::Neg<Output = T>>(negative: bool, v: T) -> T {
    if negative { -v } else { v }
}

/// For the index vector `[i, j, ..]` of a partition with index variable `iv`, the statements
/// `let usize[k] _ = iv; let i = @selVxA([0], iv); let j = @selVxA([1], iv); ..`. The first has
/// the number of names `k` and the span of the whole index vector, the others that of their name.
fn index_lets(iv: Ustr, names: Vec<ParseExpr>, span: Span) -> ParseResult<Vec<ParseStmt>> {
    let mut seen = Vec::with_capacity(names.len());
    let mut stmts = Vec::with_capacity(names.len() + 1);
    let len = AxisPattern::Extent(Extent::Const(names.len()));
    stmts.push(ParseStmt::Let(ParseLet {
        pat: ParsePattern::Binder(ParseBinder {
            name: Ustr::from("_"),
            ty: Some(ParseType::new(BaseType::Usize, vec![len])),
            span,
        }),
        rhs: expr(ParseExprKind::Var(iv), span),
        span,
    }));
    for (axis, name) in names.into_iter().enumerate() {
        let ParseExprKind::Var(lhs) = name.kind else {
            return Err(ParseError::NotAnIndexVar.at(name.span));
        };
        if lhs != "_" && seen.contains(&lhs) {
            return Err(ParseError::IndexVarTwice(lhs).at(name.span));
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
/// is part of the constant, not a negation call.
fn is_signed_literal(token: Token) -> bool {
    use Token::*;
    matches!(
        token,
        I8Value(_)
            | I16Value(_)
            | I32Value(_)
            | I64Value(_)
            | RealValue(_)
            | F32Value(_)
            | F64Value(_)
    )
}

/// An unsigned literal: `usize` (including a bare integer), `u8`, `u16`, `u32` or `u64`. `-` directly before
/// one is a parse error.
fn is_unsigned_literal(token: Token) -> bool {
    use Token::*;
    matches!(
        token,
        NatValue(_) | UsizeValue(_) | U8Value(_) | U16Value(_) | U32Value(_) | U64Value(_)
    )
}

/// The base type of a base-type keyword.
fn base_type_keyword(token: Token) -> Option<BaseType> {
    use Token::*;
    let base = match token {
        BoolType => BaseType::Bool,
        I8Type => BaseType::I8,
        I16Type => BaseType::I16,
        I32Type => BaseType::I32,
        I64Type => BaseType::I64,
        U8Type => BaseType::U8,
        U16Type => BaseType::U16,
        U32Type => BaseType::U32,
        U64Type => BaseType::U64,
        UsizeType => BaseType::Usize,
        F32Type => BaseType::F32,
        F64Type => BaseType::F64,
        _ => return None,
    };
    Some(base)
}

/// Checks that a function that overloads an operator has as many parameters as the operator has
/// operands. `span` is that of the name.
fn check_operator_arity(name: Ustr, found: usize, span: Span) -> ParseResult<()> {
    let overloads = is_operator(&name, 1) || is_operator(&name, 2);
    if overloads && !is_operator(&name, found) {
        return Err(ParseError::OperatorArity {
            symbol: name,
            found,
        }
        .at(span));
    }
    Ok(())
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
            fresh: PassId::new(Pass::Parse),
        }
    }

    /// The next token, without consuming it. `None` at the end of the input and before a lex
    /// error, which the next `next` reports.
    fn peek(&mut self) -> Option<(Token, Span)> {
        self.lexer.peek().and_then(|t| t.as_ref().ok()).copied()
    }

    fn matches(&mut self, expected: Token) -> Option<Span> {
        self.lexer
            .next_if(|t| matches!(t, Ok((token, _)) if *token == expected))
            .map(|t| t.unwrap().1)
    }

    fn expect(&mut self, expected: Token) -> ParseResult<Span> {
        let (token, span) = self.next()?;
        if token == expected {
            Ok(span)
        } else {
            Err(unexpected(expected, token, span))
        }
    }

    /// Consumes the next token, or reports a lex error or the end of the input.
    fn next(&mut self) -> ParseResult<(Token, Span)> {
        let eof = self.eof;
        self.next_or_eof()?
            .ok_or_else(|| ParseError::UnexpectedEof.at(eof))
    }

    /// Consumes the next token, `None` at the end of the input, or reports a lex error.
    fn next_or_eof(&mut self) -> ParseResult<Option<(Token, Span)>> {
        self.lexer
            .next()
            .transpose()
            .map_err(|(e, span)| ParseError::Lex(e).at(span))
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
        while self.matches(sep).is_some() {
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

        if let Some(span_to) = self.matches(close) {
            Ok((Vec::new(), span_from.to(span_to)))
        } else {
            let items = self.parse_items(sep, parse_item)?;
            let span_to = self.expect(close)?;
            Ok((items, span_from.to(span_to)))
        }
    }

    /// ```bnf
    /// <program> = (<fundef> | <intrinsic> | <export>)*
    /// ```
    ///
    /// With at most one `<export>`. Without one, everything is exported.
    pub fn parse_program(&mut self) -> ParseResult<ParseProgram> {
        let mut fundefs = Vec::new();
        let mut export = None;

        // Not `self.peek()`, which would take a lex error for the end of the input.
        while self.lexer.peek().is_some() {
            match self.peek() {
                Some((Token::Fn, _)) => fundefs.push(self.parse_fundef()?),
                Some((Token::Intrinsic, _)) => fundefs.push(self.parse_intrinsic()?),
                Some((Token::Export, _)) => {
                    let (parsed, span) = self.parse_export()?;
                    if export.replace(parsed).is_some() {
                        return Err(ParseError::SecondExport.at(span));
                    }
                }
                // A lex error is reported by `next`.
                _ => {
                    let (token, span) = self.next()?;
                    return Err(unexpected("a function definition", token, span));
                }
            }
        }

        Ok(ParseProgram {
            export: export.unwrap_or_default(),
            fundefs,
        })
    }

    /// ```bnf
    /// <export> = "export" ("all" ("except" <export_names>)? | <export_names>) ";"
    /// ```
    ///
    /// `all` and `except` are keywords only here; elsewhere they are ordinary names.
    fn parse_export(&mut self) -> ParseResult<(ParseExport, Span)> {
        let span_from = self.expect(Token::Export)?;
        let export = if matches!(self.peek(), Some((Token::LBrace, _))) {
            ParseExport::Only(self.parse_export_names()?)
        } else {
            let (token, span) = self.next()?;
            if token != Token::Identifier(Ustr::from("all")) {
                return Err(unexpected("`all` or `{`", token, span));
            }
            let except = Token::Identifier(Ustr::from("except"));
            if self.matches(except).is_some() {
                ParseExport::AllExcept(self.parse_export_names()?)
            } else {
                ParseExport::All
            }
        };
        let span_to = self.expect(Token::Semicolon)?;
        Ok((export, span_from.to(span_to)))
    }

    /// ```bnf
    /// <export_names> = "{" <funname> ("," <funname>)* "}"
    /// ```
    fn parse_export_names(&mut self) -> ParseResult<Vec<(Ustr, Span)>> {
        let (names, span) = self.parse_items_enclosed(
            Token::LBrace,
            Token::RBrace,
            Token::Comma,
            Self::parse_fun_name,
        )?;
        if names.is_empty() {
            return Err(ParseError::EmptyExport.at(span));
        }
        Ok(names)
    }

    /// ```bnf
    /// <fundef> = "fn" <funname> "(" <params>? ")" "->" <ret> "{" <body> "}"
    /// ```
    fn parse_fundef(&mut self) -> ParseResult<ParseFundef> {
        let span_from = self.expect(Token::Fn)?;
        let (name, name_span) = self.parse_fun_name()?;

        let (params, _) = self.parse_items_enclosed(
            Token::LParen,
            Token::RParen,
            Token::Comma,
            Self::parse_param,
        )?;
        check_operator_arity(name, params.len(), name_span)?;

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
            body,
            span: span_from.to(span_to),
        })
    }

    /// ```bnf
    /// <funname> = <id> | <binop> | <unop>
    /// ```
    ///
    /// The name of a function, where it is defined or exported. An operator is named by its
    /// symbol, so `fn + (..)` overloads `a + b`.
    fn parse_fun_name(&mut self) -> ParseResult<(Ustr, Span)> {
        let (token, span) = self.next()?;
        if let Token::Identifier(id) = token {
            return Ok((id, span));
        }
        let symbol = TryInto::<Bop>::try_into(token)
            .map(Bop::symbol)
            .or_else(|()| TryInto::<Uop>::try_into(token).map(Uop::symbol))
            .map_err(|()| unexpected("a function name or an operator", token, span))?;
        Ok((Ustr::from(symbol), span))
    }

    /// ```bnf
    /// <intrinsic> = "intrinsic" "fn" <funname> "(" (<scalar> ("," <scalar>)*)? ")" "->" <scalar>
    ///               "=" <string> ";"
    /// ```
    ///
    /// Desugars to `fn f(T arg0, ..) -> R { intrinsic "op"(arg0, ..) -> R }`. Each
    /// parameter gets the span of its type, the fundef and its body the span of the whole
    /// declaration. The string is parsed by `LlvmOp::parse`, with its error at the string.
    fn parse_intrinsic(&mut self) -> ParseResult<ParseFundef> {
        let span_from = self.expect(Token::Intrinsic)?;
        self.expect(Token::Fn)?;
        let (name, name_span) = self.parse_fun_name()?;

        let (tys, _) = self.parse_items_enclosed(
            Token::LParen,
            Token::RParen,
            Token::Comma,
            Self::parse_scalar,
        )?;
        check_operator_arity(name, tys.len(), name_span)?;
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
            return Err(unexpected("a string", token, str_span));
        };
        let op = LlvmOp::parse(&op).map_err(|e| ParseError::LlvmOp(e).at(str_span))?;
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
            body: block(Vec::new(), expr(ParseExprKind::Intrinsic(body), span)),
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
        if let Some((Token::LParen, span)) = self.peek() {
            return Err(ParseError::IntrinsicNotScalar.at(span));
        }
        let (ty, span) = self.parse_type()?;
        if ty.shape.0.is_empty() {
            Ok((ty, span))
        } else {
            Err(ParseError::IntrinsicNotScalar.at(span))
        }
    }

    /// ```bnf
    /// <ret> = <type> | "(" <type> ("," <type>)+ ")"
    /// ```
    fn parse_ret(&mut self) -> ParseResult<(ValueType<Ustr>, Span)> {
        if !matches!(self.peek(), Some((Token::LParen, _))) {
            let (ty, span) = self.parse_type()?;
            return Ok((ValueType::Array(ty), span));
        }

        let (types, span) =
            self.parse_items_enclosed(Token::LParen, Token::RParen, Token::Comma, |p| {
                Ok(p.parse_type()?.0)
            })?;
        if types.len() < 2 {
            return Err(ParseError::TupleTypeArity.at(span));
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
    fn parse_body(&mut self) -> ParseResult<ParseBlock> {
        let stmts = self.parse_stmts()?;
        Ok(block(stmts, self.parse_expr(Floor::NONE)?))
    }

    /// ```bnf
    /// <stmts> = <stmt>*
    /// ```
    ///
    /// Stops, without consuming anything, at the first item that is not a statement.
    fn parse_stmts(&mut self) -> ParseResult<Vec<ParseStmt>> {
        let mut stmts = Vec::new();
        while let Some(stmt) = self.parse_stmt()? {
            stmts.push(stmt);
        }
        Ok(stmts)
    }

    /// ```bnf
    /// <exprs> = <expr> ("," <expr>)*
    /// ```
    fn parse_exprs(&mut self) -> ParseResult<Vec<ParseExpr>> {
        self.parse_items(Token::Comma, |p| p.parse_expr(Floor::NONE))
    }

    /// ```bnf
    /// <args> = "(" <exprs>? ")"
    /// ```
    fn parse_args(&mut self) -> ParseResult<(Vec<ParseExpr>, Span)> {
        self.parse_items_enclosed(Token::LParen, Token::RParen, Token::Comma, |p| {
            p.parse_expr(Floor::NONE)
        })
    }

    /// ```bnf
    /// <paren> = "(" <expr> ")" | "(" <expr> ("," <expr>)+ ")"
    /// ```
    ///
    /// Called after the `(`, whose span is `span_from`. After the first expression, a `,`
    /// makes a `Tuple` and a `)` a grouping, so nothing is parsed twice. The span of either
    /// covers the parentheses, so operators built on `(e)` start at `(`.
    fn parse_paren(&mut self, span_from: Span) -> ParseResult<ParseExpr> {
        let mut first = self.parse_expr(Floor::NONE)?;
        if self.matches(Token::Comma).is_some() {
            let mut elems = vec![first];
            elems.extend(self.parse_exprs()?);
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
    /// <stmt> = "let" <pattern> "=" <expr> ";"
    ///        | "let" <id> "[" <expr> "]" "=" <expr> ";"
    ///        | "debug_print" "(" <id> ")" ";"
    /// ```
    ///
    /// Returns `None`, without consuming anything, if the input does not start with a statement.
    /// `let (a, b) = e;` is one `ParseLet` with a tuple pattern. `let arr[iv] = s;` is sugar for
    /// `let arr = set(iv, arr, s);`, where the call has the span of `arr[iv] = s` and both uses
    /// of `arr` that of the name.
    fn parse_stmt(&mut self) -> ParseResult<Option<ParseStmt>> {
        if let Some(span_from) = self.matches(Token::DebugPrint) {
            self.expect(Token::LParen)?;
            let (var, _) = self.parse_id()?;
            self.expect(Token::RParen)?;
            let span_to = self.expect(Token::Semicolon)?;
            let span = span_from.to(span_to);
            return Ok(Some(ParseStmt::DebugPrint(ParseDebugPrint { var, span })));
        }

        let Some(span_from) = self.matches(Token::Let) else {
            return Ok(None);
        };

        let pat = self.parse_pattern()?;
        let set = match &pat {
            ParsePattern::Binder(ParseBinder {
                name,
                ty: None,
                span,
            }) if self.matches(Token::LSquare).is_some() => {
                let idx = self.parse_expr(Floor::NONE)?;
                self.expect(Token::RSquare)?;
                Some((idx, expr(ParseExprKind::Var(*name), *span)))
            }
            _ => None,
        };
        self.expect(Token::Assign)?;
        let mut rhs = self.parse_expr(Floor::NONE)?;
        if let Some((idx, arr)) = set {
            let span = arr.span.to(rhs.span);
            let kind = ParseExprKind::Call(ParseCall {
                name: Ustr::from("set"),
                args: vec![idx, arr, rhs],
            });
            rhs = expr(kind, span);
        }
        let span_to = self.expect(Token::Semicolon)?;
        let span = span_from.to(span_to);
        Ok(Some(ParseStmt::Let(ParseLet { pat, rhs, span })))
    }

    /// ```bnf
    /// <pattern> = <binder> | "(" <binder> ("," <binder>)+ ")"
    /// ```
    ///
    /// A tuple pattern has at least two elements.
    fn parse_pattern(&mut self) -> ParseResult<ParsePattern> {
        let Some(span_from) = self.matches(Token::LParen) else {
            return Ok(ParsePattern::Binder(self.parse_binder()?));
        };
        let elems = self.parse_items(Token::Comma, Self::parse_binder)?;
        let span = span_from.to(self.expect(Token::RParen)?);
        if elems.len() < 2 {
            return Err(ParseError::TuplePatternArity.at(span));
        }
        Ok(ParsePattern::Tuple { elems, span })
    }

    /// ```bnf
    /// <binder> = <type>? <id>
    /// ```
    ///
    /// A binder has a type iff it starts with a base type keyword. The name may be `_`, which
    /// `lower` treats as binding nothing. The span covers the type and the name.
    fn parse_binder(&mut self) -> ParseResult<ParseBinder> {
        let ty = match self.peek() {
            Some((token, _)) if base_type_keyword(token).is_some() => Some(self.parse_type()?),
            _ => None,
        };
        let (name, name_span) = self.parse_id()?;
        let span = ty
            .as_ref()
            .map_or(name_span, |(_, ty_span)| ty_span.to(name_span));
        Ok(ParseBinder {
            name,
            ty: ty.map(|(ty, _)| ty),
            span,
        })
    }

    /// A conditional, array literal or comprehension is a primary like any other: selections,
    /// projections and the binary operators after `floor` continue it, so `[x][0]`, `[n] + 1`
    /// and `if c { a } else { b } + 1` (which is `(if c { a } else { b }) + 1`, as in a Rust
    /// expression) parse.
    fn parse_expr(&mut self, floor: Floor) -> ParseResult<ParseExpr> {
        let left = match self.peek() {
            Some((Token::If, _)) => self.parse_cond()?,
            Some((Token::LSquare, _)) => self.parse_bracket()?,
            _ => return self.parse_binary(floor),
        };
        self.parse_operators(left, floor)
    }

    /// ```bnf
    /// <cond> = "if" <expr> "{" <body> "}" "else" "{" <body> "}"
    /// ```
    fn parse_cond(&mut self) -> ParseResult<ParseExpr> {
        let span_from = self.expect(Token::If)?;

        let cond = self.parse_expr(Floor::NONE)?;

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
    /// trailing `;`. A comprehension body does not get `parse_body`'s missing-`let`
    /// diagnostic, since `:` legitimately ends it.
    fn parse_bracket(&mut self) -> ParseResult<ParseExpr> {
        let span_from = self.expect(Token::LSquare)?;
        if let Some(span_to) = self.matches(Token::RSquare) {
            let kind = ParseExprKind::Array(ParseArray { elems: Vec::new() });
            return Ok(expr(kind, span_from.to(span_to)));
        }

        let stmts = self.parse_stmts()?;
        let first = self.parse_expr(Floor::NONE)?;

        if stmts.is_empty() && !matches!(self.peek(), Some((Token::Colon, _))) {
            let mut elems = vec![first];
            if self.matches(Token::Comma).is_some() {
                elems.extend(self.parse_exprs()?);
            }
            let span_to = self.expect(Token::RSquare)?;
            let kind = ParseExprKind::Array(ParseArray { elems });
            return Ok(expr(kind, span_from.to(span_to)));
        }

        self.expect(Token::Colon)?;
        let mut parts = vec![self.parse_range(block(stmts, first))?];
        while self.matches(Token::Semicolon).is_some() {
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
        let ret = self.parse_expr(Floor::NONE)?;
        self.expect(Token::Colon)?;
        self.parse_range(block(stmts, ret))
    }

    /// ```bnf
    /// <range> = (<expr> "<=")? <index> "<" <expr>
    /// <index> = <id> | "[" (<id> ("," <id>)*)? "]"
    /// ```
    ///
    /// Called after the separator, with the partition's already parsed `body`. An index vector
    /// of names `[i, j]` is sugar: the index variable is a fresh `parse'N`, and the body starts
    /// with `let usize[2] _ = parse'N; let i = @selVxA([0], parse'N); let j = @selVxA([1], parse'N);`.
    /// The annotation makes `typecheck::type_infer` prove that the upper bound has one element per
    /// name. It has the span of the index vector, and each selection that of its name. A repeated
    /// name is an error.
    fn parse_range(&mut self, mut body: ParseBlock) -> ParseResult<ParsePartition> {
        let lb = self.parse_expr(Floor::BOUND)?;

        let (token, span) = self.next()?;
        let (lb, index) = match token {
            Token::Le => {
                let index = self.parse_expr(Floor::BOUND)?;
                self.expect(Token::Lt)?;
                (Some(Box::new(lb)), index)
            }
            Token::Lt => (None, lb),
            _ => {
                return Err(unexpected("`<` or `<=`", token, span));
            }
        };
        let ub = self.parse_expr(Floor::BOUND)?;

        let iv = match index.kind {
            ParseExprKind::Var(iv) => iv,
            ParseExprKind::Array(ParseArray { elems }) => {
                let iv = Ustr::from(&self.fresh.next());
                let lets = index_lets(iv, elems, index.span)?;
                body.stmts.splice(0..0, lets);
                iv
            }
            _ => {
                return Err(ParseError::NotAnIndex.at(index.span));
            }
        };

        Ok(ParsePartition {
            iv,
            lb,
            ub: Box::new(ub),
            body,
        })
    }

    fn parse_binary(&mut self, floor: Floor) -> ParseResult<ParseExpr> {
        let (token, span_from) = self.next()?;

        let left = match token {
            Token::Fold => self.parse_fold(span_from)?,
            Token::While => self.parse_while(span_from)?,
            Token::Prf(name) => self.parse_prf_call(&name, span_from)?,
            Token::Identifier(name) => {
                if let Some((Token::LParen, _)) = self.peek() {
                    self.parse_call(name, span_from)?
                } else {
                    expr(ParseExprKind::Var(name), span_from)
                }
            }
            Token::Sub
                if self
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
                    .peek()
                    .is_some_and(|(token, _)| is_unsigned_literal(token)) =>
            {
                let (_, span_to) = self.next()?;
                let span = span_from.to(span_to);
                let text = self.src[span.range()].to_string();
                return Err(ParseError::NegativeUnsigned(text).at(span));
            }
            token if is_signed_literal(token) => expr(
                ParseExprKind::Const(self.signed_const(token, false, span_from)?),
                span_from,
            ),
            Token::NatValue(v) | Token::UsizeValue(v) => {
                expr(ParseExprKind::Const(Const::Usize(v)), span_from)
            }
            Token::BoolValue(v) => expr(ParseExprKind::Const(Const::Bool(v)), span_from),
            Token::U8Value(v) => expr(ParseExprKind::Const(Const::U8(v)), span_from),
            Token::U16Value(v) => expr(ParseExprKind::Const(Const::U16(v)), span_from),
            Token::U32Value(v) => expr(ParseExprKind::Const(Const::U32(v)), span_from),
            Token::U64Value(v) => expr(ParseExprKind::Const(Const::U64(v)), span_from),
            Token::LParen => self.parse_paren(span_from)?,
            Token::Bar => {
                return Err(ParseError::MisplacedClosure.at(span_from));
            }
            token => {
                let op = token
                    .try_into()
                    .map_err(|_| unexpected("an expression", token, span_from))?;
                self.parse_unary(op, span_from)?
            }
        };

        self.parse_operators(left, floor)
    }

    /// Continues an expression whose first operand `left` is already parsed: selections on it,
    /// then the binary operators that bind to it after `floor`.
    fn parse_operators(&mut self, left: ParseExpr, floor: Floor) -> ParseResult<ParseExpr> {
        let mut left = self.parse_postfix(left)?;

        while let Some(op) = self.parse_binary_operator(floor)? {
            let right = self.parse_expr(Floor::after(op))?;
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
            let text = self.src[span.range()].to_string();
            ParseError::SignedOverflow(text).at(span)
        };
        let constant = match literal {
            Token::I8Value(m) => {
                let v = negate_if(negative, i16::from(m));
                Const::I8(i8::try_from(v).map_err(|_| overflow())?)
            }
            Token::I16Value(m) => {
                let v = negate_if(negative, i32::from(m));
                Const::I16(i16::try_from(v).map_err(|_| overflow())?)
            }
            Token::I32Value(m) => {
                let v = negate_if(negative, i64::from(m));
                Const::I32(i32::try_from(v).map_err(|_| overflow())?)
            }
            Token::I64Value(m) => {
                let v = negate_if(negative, i128::from(m));
                Const::I64(i64::try_from(v).map_err(|_| overflow())?)
            }
            Token::RealValue(v) | Token::F32Value(v) => Const::F32(negate_if(negative, v)),
            Token::F64Value(v) => Const::F64(negate_if(negative, v)),
            token => unreachable!("not a signed literal: {token:?}"),
        };
        Ok(constant)
    }

    /// Selections `a[i]` and projections `t.0`, which bind equally tightly, left to right.
    fn parse_postfix(&mut self, operand: ParseExpr) -> ParseResult<ParseExpr> {
        let mut operand = operand;

        loop {
            match self.peek() {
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
            (token, span) => return Err(unexpected("a tuple index", token, span)),
        };
        let text = &self.src[span_to.range()];
        if text.len() > 1 && text.starts_with('0') {
            let text = text.to_string();
            return Err(ParseError::TupleIndexLeadingZero(text).at(span_to));
        }
        let span = tuple.span.to(span_to);
        let kind = ParseExprKind::Proj(ParseProj {
            tuple: Box::new(tuple),
            index,
        });
        Ok(expr(kind, span))
    }

    fn parse_unary(&mut self, op: Uop, span_from: Span) -> ParseResult<ParseExpr> {
        let operand = self.parse_expr(Floor::UNARY)?;
        let span = span_from.to(operand.span);
        let kind = ParseExprKind::Call(ParseCall {
            name: Ustr::from(op.symbol()),
            args: vec![operand],
        });
        Ok(expr(kind, span))
    }

    fn parse_call(&mut self, name: Ustr, span_from: Span) -> ParseResult<ParseExpr> {
        let (args, span_to) = self.parse_args()?;
        Ok(expr(
            ParseExprKind::Call(ParseCall { name, args }),
            span_from.to(span_to),
        ))
    }

    fn parse_prf_call(&mut self, name: &str, span_from: Span) -> ParseResult<ParseExpr> {
        let (args, span_to) = self.parse_args()?;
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
            ("setVxAxS", 3) => SetVxAxS(arg(), arg(), arg()),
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
                return Err(ParseError::UnknownPrimitive {
                    name: Ustr::from(name),
                    arity,
                }
                .at(span));
            }
        };

        Ok(prf)
    }

    /// ```bnf
    /// <funarg> = <closure> | <id> | <prf> | <binop> | <unop>
    /// ```
    ///
    /// A function argument of `fold` (`arity` 2) or `while` (`arity` 1). `arity` is always 1 or
    /// 2, and `what` names the construct (`"fold"` or `"while"`) in errors. A closure must take
    /// exactly `arity` parameters. A bare function `g` becomes the closure
    /// `|parse'1, .., parse'N| g(parse'1, .., parse'N)` with `arity` fresh parameters, a
    /// primitive `@p` the same with `@p(..)`. A bare operator is read with `arity` operands: a
    /// binary operator when `arity` is 2 (`-` subtracts), a unary one when it is 1 (`-`
    /// negates). A `|` is an operator iff a `,` follows it; otherwise it opens a closure. Every
    /// part has the span of the name. A `(` after it is an error: the function is not a call.
    fn parse_fun_arg(&mut self, arity: usize, what: &'static str) -> ParseResult<ParseClosure> {
        debug_assert!(
            arity == 1 || arity == 2,
            "fold and while functions take 1 or 2 operands"
        );
        let (token, span) = self.next()?;
        // Both a closure and the bare operator `|` start with a `|` here: `fold(x, |a, b| .., arr)`
        // and `fold(x, |, arr)`. Only the operator is directly followed by the `,` that ends the
        // argument, because a closure has at least one parameter.
        let is_bare_bitor = matches!(self.peek(), Some((Token::Comma, _)));
        if token == Token::Bar && !is_bare_bitor {
            let closure = self.parse_closure(span)?;
            if closure.params.len() != arity {
                let found = closure.params.len();
                let error = ParseError::ClosureArity { what, arity, found };
                return Err(error.at(closure.span));
            }
            return Ok(closure);
        }

        enum Bare {
            Call(Ustr),
            Prf(Ustr),
        }
        let bare = match token {
            Token::Identifier(name) => Bare::Call(name),
            Token::Prf(name) => Bare::Prf(name),
            token => {
                let op = if arity == 1 {
                    TryInto::<Uop>::try_into(token).map(Uop::symbol)
                } else {
                    TryInto::<Bop>::try_into(token).map(Bop::symbol)
                };
                let op = op.map_err(|_| ParseError::BadFunArg { what, arity }.at(span))?;
                Bare::Call(Ustr::from(op))
            }
        };

        if let Some((Token::LParen, paren)) = self.peek() {
            return Err(ParseError::CallAsFunArg { what, arity }.at(paren));
        }

        let names: Vec<Ustr> = (0..arity).map(|_| Ustr::from(&self.fresh.next())).collect();
        let params = names
            .iter()
            .map(|&name| {
                ParsePattern::Binder(ParseBinder {
                    name,
                    ty: None,
                    span,
                })
            })
            .collect();
        let args = names
            .iter()
            .map(|&name| expr(ParseExprKind::Var(name), span))
            .collect();
        let body = match bare {
            Bare::Call(name) => ParseExprKind::Call(ParseCall { name, args }),
            Bare::Prf(name) => ParseExprKind::Prf(Self::prf(&name, args, span)?),
        };
        Ok(ParseClosure {
            params,
            body: block(Vec::new(), expr(body, span)),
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

        let (body, span_to) = if self.matches(Token::LBrace).is_some() {
            let body = self.parse_body()?;
            let span_to = self.expect(Token::RBrace)?;
            (body, span_to)
        } else {
            let ret = self.parse_expr(Floor::NONE)?;
            let span_to = ret.span;
            (block(Vec::new(), ret), span_to)
        };
        Ok(ParseClosure {
            params,
            body,
            span: span_from.to(span_to),
        })
    }

    /// ```bnf
    /// <fold> = "fold" "(" <expr> "," <funarg> "," <expr> ")"
    /// ```
    fn parse_fold(&mut self, span_from: Span) -> ParseResult<ParseExpr> {
        self.expect(Token::LParen)?;

        let neutral = self.parse_expr(Floor::NONE)?;
        self.expect(Token::Comma)?;

        let fun = self.parse_fun_arg(2, "fold")?;
        self.expect(Token::Comma)?;

        let arr = self.parse_expr(Floor::NONE)?;

        let span_to = self.expect(Token::RParen)?;

        let fold = ParseFold {
            neutral: Box::new(neutral),
            fun,
            arr: Box::new(arr),
        };
        Ok(expr(ParseExprKind::Fold(fold), span_from.to(span_to)))
    }

    /// ```bnf
    /// <while> = "while" "(" <expr> "," <funarg> "," <funarg> ")"
    /// ```
    ///
    /// Exactly three arguments.
    fn parse_while(&mut self, span_from: Span) -> ParseResult<ParseExpr> {
        // A token other than `expected` there means a wrong number of arguments.
        let arity = |p: &mut Self, expected: Token| match p.next_or_eof()? {
            Some((token, span)) if token == expected => Ok(span),
            Some((_, span)) => Err(ParseError::WhileArity.at(span)),
            None => Err(ParseError::WhileArity.at(p.eof)),
        };
        self.expect(Token::LParen)?;
        let init = self.parse_expr(Floor::NONE)?;
        arity(self, Token::Comma)?;
        let cond = self.parse_fun_arg(1, "while")?;
        arity(self, Token::Comma)?;
        let update = self.parse_fun_arg(1, "while")?;
        let span_to = arity(self, Token::RParen)?;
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
        let idx = self.parse_expr(Floor::NONE)?;
        let span_to = self.expect(Token::RSquare)?;

        let span = arr.span.to(span_to);
        let kind = ParseExprKind::Call(ParseCall {
            name: Ustr::from("sel"),
            args: vec![idx, arr],
        });
        Ok(expr(kind, span))
    }

    /// Consumes the next token if it is a binary operator that binds after `floor`.
    fn parse_binary_operator(&mut self, floor: Floor) -> ParseResult<Option<Bop>> {
        let Some((token, span)) = self.peek() else {
            return Ok(None);
        };
        let Ok(op) = token.try_into() else {
            return Ok(None);
        };

        let binds =
            (floor.binds(op)).map_err(|NonAssociative| ParseError::ChainedComparison.at(span))?;
        if binds {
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
    /// `i32[]` is the same as `i32`.
    fn parse_type(&mut self) -> ParseResult<(ParseType, Span)> {
        let (base, span_from) = self.parse_basetype()?;

        if self.matches(Token::LSquare).is_none() {
            return Ok((ParseType::scalar(base), span_from));
        }
        if let Some(span_to) = self.matches(Token::RSquare) {
            return Ok((ParseType::scalar(base), span_from.to(span_to)));
        }

        let axes = self.parse_items(Token::Comma, Self::parse_axis)?;
        let span_to = self.expect(Token::RSquare)?;

        Ok((ParseType::new(base, axes), span_from.to(span_to)))
    }

    fn parse_basetype(&mut self) -> ParseResult<(BaseType, Span)> {
        let (token, span) = self.next()?;
        let base =
            base_type_keyword(token).ok_or_else(|| unexpected("a base type", token, span))?;

        Ok((base, span))
    }

    /// ```bnf
    /// <axis> = <nat> | <nat> ":" <var> | <var> | <var> (">" <nat>)? ":" <var>
    /// <var>  = <id> | "_"
    /// ```
    ///
    /// `d>k:shp` has at least k+1 axes, so it is stored as `Rank::Var { min: k + 1 }`; `>=` is
    /// rejected.
    fn parse_axis(&mut self) -> ParseResult<AxisPattern<Ustr>> {
        let (token, span) = self.next()?;
        let pattern = match token {
            Token::NatValue(len) => {
                if self.matches(Token::Colon).is_some() {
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
                if let Some(ge) = self.matches(Token::Ge) {
                    return Err(ParseError::RankBoundGe.at(ge));
                }
                let min = if self.matches(Token::Gt).is_some() {
                    let k = match self.next()? {
                        (Token::NatValue(k), _) => k,
                        (token, span) => {
                            return Err(unexpected("a natural number bound", token, span));
                        }
                    };
                    self.expect(Token::Colon)?;
                    k + 1
                } else if self.matches(Token::Colon).is_some() {
                    0
                } else {
                    return Ok(AxisPattern::Extent(name.map_or(Extent::Any, Extent::Var)));
                };
                let shp = self.parse_pattern_var()?;
                AxisPattern::Segment {
                    rank: Rank::Var { name, min },
                    shp,
                }
            }
            _ => {
                return Err(unexpected("an axis pattern", token, span));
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
            _ => Err(unexpected("an identifier", token, span)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Parser, Span};
    use crate::parse::{error::ParseError, lexer::LexError};
    use crate::prelude::*;
    use rstest::*;

    /// The error of parsing `fn f(i32 x) -> i32 { body }`, with its span relative to `body`.
    fn body_error(body: &str) -> (ParseError, Span) {
        const PREFIX: &str = "fn f(i32 x) -> i32 { ";
        let src = format!("{PREFIX}{body} }}");
        let (error, span) = Parser::new(&src).parse_program().unwrap_err();
        let start = PREFIX.len() as u32;
        (error, Span::new(span.lo - start, span.hi - start))
    }

    #[rstest]
    #[case("@foo(x)", ParseError::UnknownPrimitive { name: "foo".into(), arity: 1 }, (0, 7))]
    #[case("x < x < x", ParseError::ChainedComparison, (6, 7))]
    #[case("fold(x, |a| a)", ParseError::ClosureArity { what: "fold", arity: 2, found: 1 }, (8, 13))]
    #[case("x $", ParseError::Lex(LexError::UnexpectedCharacter('$')), (2, 3))]
    fn errors_have_their_variant_and_span(
        #[case] body: &str,
        #[case] expected: ParseError,
        #[case] (start, end): (u32, u32),
    ) {
        assert_eq!(body_error(body), (expected, Span::new(start, end)));
    }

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

    /// The `set` call of `let a[i] = s;` spans the statement without `let` and `;`, and its
    /// array argument the name.
    #[test]
    fn indexed_let_spans() {
        let src = "fn f(i32[n] arr) -> i32[n] { let arr[[0]] = 1i32; arr }";
        let program = parse(src);
        let ParseStmt::Let(l) = &program.fundefs[0].body.stmts[0] else {
            panic!("expected an assignment")
        };
        assert_eq!(&src[l.span.range()], "let arr[[0]] = 1i32;");
        assert_eq!(&src[l.rhs.span.range()], "arr[[0]] = 1i32");
        let args = call_args(&l.rhs, "set");
        let args: Vec<&str> = args.iter().map(|a| &src[a.span.range()]).collect();
        assert_eq!(args, ["[0]", "arr", "1i32"]);
    }

    /// In an index-vector expansion, the length annotation has the span of the index vector, and
    /// every selection, with its parts, that of its name.
    #[test]
    fn index_vector_spans() {
        let ret = parse_body("[0 : [ii, j] < [x, x]]");
        let src = "fn f(i32 x) -> i32 { [0 : [ii, j] < [x, x]] }";
        let ParseExprKind::Tensor(t) = ret.kind else {
            panic!("expected a comprehension, got {ret:?}")
        };
        let stmts = &t.parts[0].body.stmts;
        assert_eq!(stmts.len(), 3);
        for (stmt, name) in stmts.iter().zip(["[ii, j]", "ii", "j"]) {
            let ParseStmt::Let(l) = stmt else {
                panic!("expected an assignment, got {stmt:?}")
            };
            assert_eq!(&src[l.span.range()], name);
            assert_eq!(&src[l.rhs.span.range()], name);
        }
    }

    /// A result starting with `(` is parsed once, so deep nesting of grouped conditionals
    /// (exponential if each group were re-parsed) stays fast.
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
