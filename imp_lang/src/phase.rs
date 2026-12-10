use std::sync::atomic::{AtomicU8, Ordering};

use clap::ValueEnum;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, clap::ValueEnum)]
pub enum Phase {
    /// Read input
    RD,
    /// Scanning/parsing
    SCP,
    /// Check type pattern
    CTP,
    /// Analyse type pattern
    ATP,
    /// Flatten
    FLT,
    /// Convert to SSA
    SSA,
    /// Lower the AST to the IR
    LOWER,
    /// Validate overloads
    VO,
    /// Sort overloads
    SO,
    /// Type inference
    TI,
    /// Function dispatch resolution
    DR,
    /// Constant folding
    CF,
    /// Dead code removal
    DCR,
    /// Rename fundefs
    RNF,
    /// C header code generation
    CGH,
    /// C code generation
    CGC,
    /// Rust FFI code generation
    CGRS,
    /// Print AST structure
    SHOW,
}

impl Phase {
    /// A unique string identifier for the phase.
    pub const fn name(self) -> &'static str {
        match self {
            Self::RD => "rd",
            Self::SCP => "scp",
            Self::CTP => "ctp",
            Self::ATP => "atp",
            Self::FLT => "flt",
            Self::SSA => "ssa",
            Self::LOWER => "lower",
            Self::VO => "vo",
            Self::SO => "so",
            Self::TI => "ti",
            Self::DR => "dr",
            Self::CF => "cf",
            Self::DCR => "dcr",
            Self::RNF => "rnf",
            Self::CGC => "cgc",
            Self::CGH => "cgh",
            Self::CGRS => "cgrs",
            Self::SHOW => "show",
        }
    }

    pub const fn log_target(self) -> &'static str {
        match self {
            Self::RD => "imp_lang::phase::rd",
            Self::SCP => "imp_lang::phase::scp",
            Self::CTP => "imp_lang::phase::ctp",
            Self::ATP => "imp_lang::phase::atp",
            Self::FLT => "imp_lang::phase::flt",
            Self::SSA => "imp_lang::phase::ssa",
            Self::LOWER => "imp_lang::phase::lower",
            Self::VO => "imp_lang::phase::vo",
            Self::SO => "imp_lang::phase::so",
            Self::TI => "imp_lang::phase::ti",
            Self::DR => "imp_lang::phase::dr",
            Self::CF => "imp_lang::phase::cf",
            Self::DCR => "imp_lang::phase::dcr",
            Self::RNF => "imp_lang::phase::rnf",
            Self::CGC => "imp_lang::phase::cgc",
            Self::CGH => "imp_lang::phase::cgh",
            Self::CGRS => "imp_lang::phase::cgrs",
            Self::SHOW => "imp_lang::phase::show",
        }
    }
}

/// The phase that runs now, as its index in `Phase::value_variants()`. Set by the driver.
static CURRENT_PHASE: AtomicU8 = AtomicU8::new(0);

pub(crate) fn set_current_phase(phase: Phase) {
    CURRENT_PHASE.store(phase as u8, Ordering::Relaxed);
}

pub(crate) fn current_phase() -> Phase {
    Phase::value_variants()[CURRENT_PHASE.load(Ordering::Relaxed) as usize]
}

/// Logs a trace message to the current phase's log target, so `-d <phase>` shows it.
macro_rules! phase_log {
    ($($arg:tt)*) => {
        log::trace!(target: $crate::phase::current_phase().log_target(), $($arg)*)
    };
}

pub(crate) use phase_log;

/// Fresh names for one run of a phase: the phase name plus a counter (`__scp1`, `__scp2`, ...).
/// Clashes with user names are not prevented yet (ast-refactor Q76).
pub struct PhaseId {
    phase: Phase,
    id: usize,
}

impl PhaseId {
    pub fn new(phase: Phase) -> Self {
        Self { phase, id: 0 }
    }

    pub fn next(&mut self) -> String {
        self.id += 1;
        format!("__{}{}", self.phase.name(), self.id)
    }

    pub fn next_s(&mut self, s: &str) -> String {
        self.id += 1;
        format!("__{}{}{}", self.phase.name(), self.id, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `current_phase` decodes `CURRENT_PHASE` through `value_variants`, so its order must match
    /// the discriminants that `set_current_phase` stores.
    #[test]
    fn value_variants_are_in_discriminant_order() {
        for (i, phase) in Phase::value_variants().iter().enumerate() {
            assert_eq!(*phase as usize, i, "{phase:?}");
        }
    }
}
