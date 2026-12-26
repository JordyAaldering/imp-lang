use super::lexer::Token;

/// Two comparisons in a row, such as `a < b < c`.
pub(super) struct NonAssociative;

/// What an operand is parsed after, which decides whether a binary operator that follows binds
/// to it: one does if it binds tighter than the operator before the operand. Comparisons are
/// non-associative, so one cannot follow another.
#[derive(Clone, Copy)]
pub(super) struct Floor {
    precedence: usize,
    comparison: bool,
}

impl Floor {
    /// The start of an expression: every binary operator binds.
    pub(super) const NONE: Floor = Floor {
        precedence: 0,
        comparison: false,
    };
    /// The operand of a prefix operator: no binary operator binds.
    pub(super) const UNARY: Floor = Floor {
        precedence: usize::MAX,
        comparison: false,
    };
    /// A comprehension bound: `<` and `<=` end it, arithmetic and bitwise operators bind.
    pub(super) const BOUND: Floor = Floor {
        precedence: Bop::Lt.precedence(),
        comparison: false,
    };

    /// The right operand of `op`.
    pub(super) fn after(op: Bop) -> Floor {
        Floor {
            precedence: op.precedence(),
            comparison: op.is_comparison(),
        }
    }

    /// Whether `op` binds to an operand parsed after `self`.
    pub(super) fn binds(self, op: Bop) -> Result<bool, NonAssociative> {
        if self.comparison && op.is_comparison() {
            return Err(NonAssociative);
        }
        Ok(self.precedence < op.precedence())
    }
}

#[derive(Clone, Copy)]
pub(super) enum Bop {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

#[derive(Clone, Copy)]
pub(super) enum Uop {
    Neg,
    Not,
}

impl Bop {
    const fn precedence(self) -> usize {
        use Bop::*;
        match self {
            Or => 1,
            And => 2,
            Lt | Le | Gt | Ge | Eq | Ne => 3,
            BitOr => 4,
            BitXor => 5,
            BitAnd => 6,
            Shl | Shr => 7,
            Add | Sub => 8,
            Mul | Div | Mod => 9,
        }
    }

    fn is_comparison(self) -> bool {
        use Bop::*;
        matches!(self, Lt | Le | Gt | Ge | Eq | Ne)
    }

    /// The operator as written, which is also the name of the functions that overload it.
    pub(super) fn symbol(self) -> &'static str {
        match self {
            Bop::Add => "+",
            Bop::Sub => "-",
            Bop::Mul => "*",
            Bop::Div => "/",
            Bop::Mod => "%",
            Bop::And => "&&",
            Bop::Or => "||",
            Bop::BitAnd => "&",
            Bop::BitOr => "|",
            Bop::BitXor => "^",
            Bop::Shl => "<<",
            Bop::Shr => ">>",
            Bop::Lt => "<",
            Bop::Le => "<=",
            Bop::Gt => ">",
            Bop::Ge => ">=",
            Bop::Eq => "==",
            Bop::Ne => "!=",
        }
    }
}

impl Uop {
    /// The operator as written, which is also the name of the functions that overload it.
    pub(super) fn symbol(self) -> &'static str {
        match self {
            Uop::Neg => "-",
            Uop::Not => "!",
        }
    }
}

impl TryInto<Bop> for Token {
    type Error = ();

    fn try_into(self) -> Result<Bop, Self::Error> {
        match self {
            Token::Add => Ok(Bop::Add),
            Token::Sub => Ok(Bop::Sub),
            Token::Mul => Ok(Bop::Mul),
            Token::Div => Ok(Bop::Div),
            Token::Mod => Ok(Bop::Mod),
            Token::And => Ok(Bop::And),
            Token::Or => Ok(Bop::Or),
            Token::BitAnd => Ok(Bop::BitAnd),
            Token::Bar => Ok(Bop::BitOr),
            Token::BitXor => Ok(Bop::BitXor),
            Token::Shl => Ok(Bop::Shl),
            Token::Shr => Ok(Bop::Shr),
            Token::Lt => Ok(Bop::Lt),
            Token::Le => Ok(Bop::Le),
            Token::Gt => Ok(Bop::Gt),
            Token::Ge => Ok(Bop::Ge),
            Token::Eq => Ok(Bop::Eq),
            Token::Ne => Ok(Bop::Ne),
            _ => Err(()),
        }
    }
}

impl TryInto<Uop> for Token {
    type Error = ();

    fn try_into(self) -> Result<Uop, Self::Error> {
        match self {
            Token::Sub => Ok(Uop::Neg),
            Token::Not => Ok(Uop::Not),
            _ => Err(()),
        }
    }
}
