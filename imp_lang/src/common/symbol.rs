//! Interned names.
//!
//! A thin wrapper around `ustr::Ustr`: a global interner, so any thread can turn a `Symbol` into
//! text without a context argument. Only interning takes a lock; reading a symbol's text does not.
//! Interned strings are leaked and live for the whole process.

use std::fmt;

use ustr::Ustr;

/// An interned name. Equal strings give equal symbols.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Symbol(Ustr);

impl Symbol {
    pub fn intern(s: &str) -> Symbol {
        Symbol(Ustr::from(s))
    }

    pub fn as_str(self) -> &'static str {
        self.0.as_str()
    }

    /// Whether this is `_`, which binds nothing (D3).
    pub fn is_wildcard(self) -> bool {
        self.0 == "_"
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}
