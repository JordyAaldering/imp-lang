mod ast;
#[allow(unused_imports)] // `DispatchPlan` and `TupleField` are used only by tests
mod cg;
#[allow(dead_code, unused_imports)] // used by the new pipeline from S3 on
mod common;
pub mod diag;
pub mod driver;
#[allow(dead_code, unused_imports)] // used by the new pipeline from S12 on
mod ir;
mod legacy;
mod lower;
mod opt;
mod phase;
mod scp;
#[allow(dead_code)] // `Match::binding` and `Signature::param_vars` are not used outside tests yet
mod tc;
#[cfg(test)]
mod test_util;
mod tp;

use driver::{Driver, Output, Stop};

pub use legacy::compile;
pub use phase::Phase;

/// The new pipeline, run by `--next` until it replaces [`compile`] (ast-refactor S21).
pub fn compile_next(d: &mut Driver, src: &str) -> Result<Output, Stop> {
    let src = d.run_into(Phase::RD, src, |src: &str, _| Ok(src.to_owned()))?;
    let mut ast = d.run_into(Phase::SCP, src.as_str(), scp::scanparse)?;
    d.run(Phase::CTP, &mut ast, tp::validate_tp)?;
    d.run(Phase::ATP, &mut ast, tp::analyse_tp)?;
    let mut ir = d.run_into(Phase::LOWER, ast, lower::lower)?;
    d.run(Phase::VO, &mut ir, tc::validate_overloads)?;
    d.run(Phase::SO, &mut ir, tc::sort_overloads)?;
    d.run(Phase::TI, &mut ir, tc::type_infer)?;
    let mut ir = d.run_into(Phase::DR, ir, tc::resolve_dispatch)?;
    d.run(Phase::CF, &mut ir, opt::constant_fold)?;
    d.run(Phase::DCR, &mut ir, opt::dead_code_removal)?;
    let h = d.emit(Phase::CGH, &ir, cg::codegen_h)?;
    let c = d.emit(Phase::CGC, &ir, cg::codegen_c)?;
    let rs = d.emit(Phase::CGRS, &ir, cg::codegen_ffi)?;
    Ok(Output { h, c, rs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use driver::Ctx;

    #[test]
    fn compile_next_stops_at_rd_with_source() {
        let mut d = Driver::new(Ctx::new("IMPtest"), Some(Phase::RD));
        match compile_next(&mut d, "fn f() {}\n") {
            Err(Stop::Breakpoint { text, validator_failed }) => {
                assert_eq!(text, "fn f() {}\n");
                assert_eq!(validator_failed, None);
            }
            Err(Stop::Errors(diags)) => panic!("expected a breakpoint, got {diags:?}"),
            Ok(_) => panic!("expected a breakpoint"),
        }
    }
}
