//! Binding patterns of the parse form: the left side of a `let` and the parameters of a
//! closure. The flat form has no patterns: `LOWER` expands them (`bind_pattern`), so every
//! `Let` defines one variable.

use super::ParseType;
use crate::common::{span::Span, symbol::Symbol};

/// One name with an optional type annotation.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseBinder {
    pub name: Symbol,
    pub ty: Option<ParseType>,
    pub span: Span,
}

/// A binder, or a tuple pattern `(a, b)` that destructures a tuple into its components.
#[derive(Clone, Debug, PartialEq)]
pub enum ParsePattern {
    Binder(ParseBinder),
    Tuple { elems: Vec<ParseBinder>, span: Span },
}
