//! # Scanning-parsing (`scp`)
mod lexer;
mod operator;
mod parser;
mod span;

use crate::ast::*;

pub fn scanparse<'ast>(
    src: &str,
    scope: &'ast Scope<'ast, ParsedAst>,
) -> Result<Program<'ast, ParsedAst>, String> {
    let lexer = lexer::Lexer::new(src);
    let mut parser = parser::Parser::new(lexer, scope);
    parser.parse_program().map_err(|e| format!("{:?}", e))
}
