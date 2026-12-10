//! The old compiler, moved here unchanged while the new pipeline is built next to it.
//!
//! `build.rs` of `example/` and `stdlib/` still compile through [`compile`] here. The switch to
//! the new pipeline deletes this module.

mod ast;
mod cg;
mod opt;
mod phase_id;
mod pre;
mod scp;
mod show;
mod tc;
mod tp;
mod trav;

use std::{fs, path::PathBuf};

use crate::Phase;
use phase_id::PhaseId;

macro_rules! legacy_phase_log {
    ($($arg:tt)*) => {
        log::trace!(target: Self::PHASE.log_target(), $($arg)*);
    };
}

pub(crate) use legacy_phase_log;

macro_rules! breakpoint {
    ($breakpoint:ident, $phase:expr, $ast:ident) => {
        if $breakpoint == Some($phase) {
            print!("{}", show::show(&mut $ast));
            return None;
        }
    };
}

macro_rules! breakpoint_str {
    ($breakpoint:ident, $phase:expr, $src:ident) => {
        if $breakpoint == Some($phase) {
            print!("{}", $src);
            return None;
        }
    };
}

pub fn compile(breakpoint: Option<Phase>, infile: &PathBuf, outdir: Option<&PathBuf>) -> Option<PathBuf> {
    let src = fs::read_to_string(&infile).unwrap();
    breakpoint_str!(breakpoint, Phase::RD, src);

    let parsed_scope = ast::Scope::<ast::ParsedAst>::new();
    let mut ast = scp::scanparse(&src, &parsed_scope).unwrap();
    breakpoint!(breakpoint, Phase::SCP, ast);

    let mut ast = tp::validate_tp(ast).unwrap();
    breakpoint!(breakpoint, Phase::CTP, ast);

    tp::analyse_tp(&mut ast, &parsed_scope);
    breakpoint!(breakpoint, Phase::ATP, ast);

    pre::flatten(&mut ast, &parsed_scope);
    breakpoint!(breakpoint, Phase::FLT, ast);

    let untyped_scope = ast::Scope::<ast::UntypedAst>::new();
    let mut ast = pre::to_ssa(ast, &untyped_scope);
    breakpoint!(breakpoint, Phase::SSA, ast);

    tc::validate_overloads(&mut ast).unwrap();
    breakpoint!(breakpoint, Phase::VO, ast);

    tc::sort_overloads(&mut ast).unwrap();
    breakpoint!(breakpoint, Phase::SO, ast);

    tc::type_infer(&mut ast).unwrap();
    breakpoint!(breakpoint, Phase::TI, ast);

    let typed_scope = ast::Scope::<ast::TypedAst>::new();
    let mut ast = tc::resolve_dispatch(ast, &typed_scope).unwrap();
    breakpoint!(breakpoint, Phase::DR, ast);

    opt::constant_fold(&mut ast);
    breakpoint!(breakpoint, Phase::CF, ast);

    opt::dead_code_removal(&mut ast);
    breakpoint!(breakpoint, Phase::DCR, ast);

    cg::rename_fundefs(&mut ast);
    breakpoint!(breakpoint, Phase::RNF, ast);

    let h_str = cg::emit_h(&mut ast);
    breakpoint_str!(breakpoint, Phase::CGH, h_str);

    let module_name = format!("IMP{}", infile.file_stem().unwrap().to_str().unwrap());
    let c_str = cg::emit_c(&mut ast, &module_name);
    breakpoint_str!(breakpoint, Phase::CGC, c_str);

    let rs_str = cg::emit_ffi(&mut ast);
    breakpoint_str!(breakpoint, Phase::CGRS, rs_str);

    if let Some(outdir) = outdir {
        let c_path = outdir.join(&module_name).with_extension("c");
        let h_path = outdir.join(&module_name).with_extension("h");
        let rs_path = outdir.join(&module_name).with_extension("rs");

        fs::write(&c_path, c_str).unwrap();
        fs::write(&h_path, h_str).unwrap();
        fs::write(&rs_path, rs_str).unwrap();

        Some(c_path)
    } else {
        None
    }
}
