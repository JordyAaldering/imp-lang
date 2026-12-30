//! Phases and passes: the names of the pipeline steps in `compile`.
//!
//! A **phase** is one module of the pipeline (`typecheck`), and a **pass** is one call in
//! `compile` (`typecheck::type_infer`). A phase with one pass (`lower`) has no pass enum of its
//! own, and its pass has the phase's name. `-b` and `-d` take a `Selection`: a phase stands for
//! all its passes, so `-b typecheck` stops after its last pass and `-d typecheck` traces each.

use std::fmt;
use std::str::FromStr;
use std::sync::atomic::{AtomicU8, Ordering};

/// One pass, as its phase and, in a phase with several passes, the pass within it. Variants are
/// in pipeline order, so the derived `Ord` is pipeline order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pass {
    /// Read input
    Read,
    /// Scanning/parsing
    Parse,
    /// Lower the parse form to the flat form
    Lower,
    Typepattern(Typepattern),
    Typecheck(Typecheck),
    Optimise(Optimise),
    /// Reference counting
    Refcount,
    Codegen(Codegen),
}

/// The passes of the `typepattern` phase, on `Program<Untyped>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Typepattern {
    /// Validate type patterns
    Validate,
    /// Define the pattern variables at the start of the body
    Analyse,
}

/// The passes of the `typecheck` phase, on the flat form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Typecheck {
    /// Validate intrinsic declarations
    ValidateIntrinsics,
    /// Validate overloads
    ValidateOverloads,
    /// Sort overloads
    SortOverloads,
    /// Type inference
    TypeInfer,
    /// Function dispatch resolution
    ResolveDispatch,
}

/// The passes of the `optimise` phase, on `Program<Typed>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Optimise {
    /// Constant folding
    ConstantFold,
    /// Dead code removal
    DeadCodeRemoval,
}

/// The passes of the `codegen` phase, on `Program<Counted>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Codegen {
    /// LLVM IR code generation
    Llvm,
    /// Native object emission
    Object,
    /// Rust FFI code generation
    Ffi,
}

impl Pass {
    /// Every pass, in pipeline order.
    pub const ALL: [Pass; 16] = [
        Pass::Read,
        Pass::Parse,
        Pass::Lower,
        Pass::Typepattern(Typepattern::Validate),
        Pass::Typepattern(Typepattern::Analyse),
        Pass::Typecheck(Typecheck::ValidateIntrinsics),
        Pass::Typecheck(Typecheck::ValidateOverloads),
        Pass::Typecheck(Typecheck::SortOverloads),
        Pass::Typecheck(Typecheck::TypeInfer),
        Pass::Typecheck(Typecheck::ResolveDispatch),
        Pass::Optimise(Optimise::ConstantFold),
        Pass::Optimise(Optimise::DeadCodeRemoval),
        Pass::Refcount,
        Pass::Codegen(Codegen::Llvm),
        Pass::Codegen(Codegen::Object),
        Pass::Codegen(Codegen::Ffi),
    ];

    /// The name of the pass's phase, the first part of `name`.
    pub const fn phase(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Parse => "parse",
            Self::Lower => "lower",
            Self::Typepattern(_) => "typepattern",
            Self::Typecheck(_) => "typecheck",
            Self::Optimise(_) => "optimise",
            Self::Refcount => "refcount",
            Self::Codegen(_) => "codegen",
        }
    }

    /// The pass's unique name: `<phase>::<pass>`, or `<phase>` in a phase with one pass. This
    /// is what `-b` and `-d` accept, and what `Display` prints.
    pub const fn name(self) -> &'static str {
        use Codegen as C;
        use Optimise as O;
        use Typecheck as Tc;
        use Typepattern as Tp;
        match self {
            Self::Read => "read",
            Self::Parse => "parse",
            Self::Lower => "lower",
            Self::Typepattern(Tp::Validate) => "typepattern::validate",
            Self::Typepattern(Tp::Analyse) => "typepattern::analyse",
            Self::Typecheck(Tc::ValidateIntrinsics) => "typecheck::validate_intrinsics",
            Self::Typecheck(Tc::ValidateOverloads) => "typecheck::validate_overloads",
            Self::Typecheck(Tc::SortOverloads) => "typecheck::sort_overloads",
            Self::Typecheck(Tc::TypeInfer) => "typecheck::type_infer",
            Self::Typecheck(Tc::ResolveDispatch) => "typecheck::resolve_dispatch",
            Self::Optimise(O::ConstantFold) => "optimise::constant_fold",
            Self::Optimise(O::DeadCodeRemoval) => "optimise::dead_code_removal",
            Self::Refcount => "refcount",
            Self::Codegen(C::Llvm) => "codegen::llvm",
            Self::Codegen(C::Object) => "codegen::object",
            Self::Codegen(C::Ffi) => "codegen::ffi",
        }
    }

    /// The log target of the pass, `imp_lang::phase::<name>`. A phase's passes share the
    /// prefix `imp_lang::phase::<phase>`.
    pub fn log_target(self) -> String {
        format!("imp_lang::phase::{}", self.name())
    }

    /// The position of the pass in `ALL`.
    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|&p| p == self)
            .expect("Pass::ALL lists every pass")
    }
}

impl fmt::Display for Pass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What `-b` and `-d` name: one pass by its name, or a whole phase by the phase's name. Names
/// are matched ignoring case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection(Vec<Pass>);

impl Selection {
    /// The selected passes, in pipeline order; never empty.
    pub fn passes(&self) -> &[Pass] {
        &self.0
    }

    /// The last selected pass: where `-b` stops.
    pub fn last(&self) -> Pass {
        *self.0.last().expect("a selection is never empty")
    }
}

impl FromStr for Selection {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.to_ascii_lowercase();
        let passes: Vec<Pass> = (Pass::ALL.into_iter())
            .filter(|p| p.name() == s || p.phase() == s)
            .collect();
        if passes.is_empty() {
            let mut names: Vec<&str> = Pass::ALL.iter().map(|p| p.phase()).collect();
            names.dedup();
            let passes = Pass::ALL.iter().filter(|p| p.name() != p.phase());
            names.extend(passes.map(|p| p.name()));
            return Err(format!("expected one of: {}", names.join(", ")));
        }
        Ok(Selection(passes))
    }
}

/// The pass that runs now, as its index in `Pass::ALL`. Set by the driver.
static CURRENT_PASS: AtomicU8 = AtomicU8::new(0);

pub fn set_current_pass(pass: Pass) {
    CURRENT_PASS.store(pass.index() as u8, Ordering::Relaxed);
}

pub fn current_pass() -> Pass {
    Pass::ALL[CURRENT_PASS.load(Ordering::Relaxed) as usize]
}

/// Logs a trace message to the current pass's log target, so `-d <pass>` and `-d <phase>` show
/// it.
macro_rules! phase_log {
    ($($arg:tt)*) => {
        log::trace!(target: &$crate::phase::current_pass().log_target(), $($arg)*)
    };
}

pub(crate) use phase_log;

/// Fresh names for one run of a pass: the pass name, with `::` as `_`, then `'` and a counter
/// (`parse'1`, `parse'2`, ...). The lexer never accepts `'` in an identifier, so a fresh name
/// cannot clash with a user name. Such names reach only printed output and LLVM value names
/// (which may hold any character), never a mangled symbol or a Rust identifier.
pub struct PassId {
    pass: Pass,
    id: usize,
}

impl PassId {
    pub fn new(pass: Pass) -> Self {
        Self { pass, id: 0 }
    }

    pub fn next(&mut self) -> String {
        self.id += 1;
        format!("{}'{}", self.pass.name().replace("::", "_"), self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ALL` is in pipeline order (the derived `Ord`), lists each pass once, and every name
    /// starts with its phase.
    #[test]
    fn all_is_in_order_and_names_are_unique() {
        assert!(Pass::ALL.is_sorted_by(|a, b| a < b));
        for p in Pass::ALL {
            assert!(p.name().starts_with(p.phase()), "{p}");
            assert_eq!(
                Pass::ALL.iter().filter(|q| q.name() == p.name()).count(),
                1,
                "{p}"
            );
        }
    }
}
