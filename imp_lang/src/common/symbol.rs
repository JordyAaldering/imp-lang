//! Interned names.
//!
//! The interner is a global table behind a `Mutex`, so any thread can turn a `Symbol` into text
//! without a context argument. Interned strings are leaked and live for the whole process.

use std::collections::HashMap;
use std::fmt;
use std::sync::{LazyLock, Mutex};

/// An interned name. Equal strings give equal symbols.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Symbol(u32);

struct Interner {
    strings: Vec<&'static str>,
    ids: HashMap<&'static str, u32>,
}

static INTERNER: LazyLock<Mutex<Interner>> = LazyLock::new(|| {
    Mutex::new(Interner {
        strings: Vec::new(),
        ids: HashMap::new(),
    })
});

impl Symbol {
    pub fn intern(s: &str) -> Symbol {
        let mut table = INTERNER.lock().unwrap();
        if let Some(&id) = table.ids.get(s) {
            return Symbol(id);
        }
        let s: &'static str = Box::leak(s.into());
        let id =
            u32::try_from(table.strings.len()).expect("interner holds more than u32::MAX symbols");
        table.strings.push(s);
        table.ids.insert(s, id);
        Symbol(id)
    }

    pub fn as_str(self) -> &'static str {
        INTERNER.lock().unwrap().strings[self.0 as usize]
    }

    /// Whether this is `_`, which binds nothing (D3).
    pub fn is_wildcard(self) -> bool {
        self.as_str() == "_"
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn equal_strings_give_equal_symbols() {
        let a = Symbol::intern("a");
        assert_eq!(a, Symbol::intern("a"));
        assert_ne!(a, Symbol::intern("b"));
        assert_eq!(a.as_str(), "a");
        assert_eq!(a.to_string(), "a");
    }

    #[test]
    fn equal_across_threads() {
        let names = ["x", "y", "z"];
        let per_thread: Vec<Vec<Symbol>> = (0..8)
            .map(|_| thread::spawn(move || names.map(Symbol::intern).to_vec()))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        for syms in &per_thread {
            assert_eq!(syms, &per_thread[0]);
        }
        let main: Vec<String> = per_thread[0].iter().map(|s| s.to_string()).collect();
        assert_eq!(main, names);
    }
}
