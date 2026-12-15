mod ast;
pub mod build;
#[allow(unused_imports)] // `DispatchPlan` and `TupleField` are used only by tests
mod cg;
mod common;
pub mod diag;
pub mod driver;
mod lower;
mod opt;
mod phase;
mod scp;
#[allow(dead_code)] // `Match::binding` and `Signature::param_vars` are not used outside tests yet
mod tc;
#[cfg(test)]
mod test_util;
mod tp;

use driver::{Backend, Driver, Native, Output, Stop};

pub use phase::Phase;

/// Compiles `src` to native code (C and its header, or LLVM IR and an object, per
/// `Ctx::backend`) and the Rust FFI wrapper, one phase per line, in order.
pub fn compile(d: &mut Driver, src: &str) -> Result<Output, Stop> {
    let src = d.run_into(Phase::RD, src, |src: &str, _| Ok(src.to_owned()))?;
    d.ctx.line_starts = driver::line_starts(&src);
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
    let native = match d.ctx.backend {
        Backend::C => {
            let h = d.emit(Phase::CGH, &ir, cg::codegen_h)?;
            let c = d.emit(Phase::CGC, &ir, cg::codegen_c)?;
            Native::C { h, c }
        }
        Backend::Llvm => {
            let ll = d.emit(Phase::CGL, &ir, cg::llvm::codegen_llvm)?;
            let obj = d.run_into(Phase::OBJ, ll.as_str(), cg::object::emit_object)?;
            Native::Llvm { ir: ll, obj: obj.0 }
        }
    };
    let rs = d.emit(Phase::CGRS, &ir, cg::codegen_ffi)?;
    Ok(Output { native, rs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use driver::Ctx;

    #[test]
    fn compile_stops_at_rd_with_source() {
        let mut d = Driver::new(Ctx::new("IMPtest"), Some(Phase::RD));
        match compile(&mut d, "fn f() {}\n") {
            Err(Stop::Breakpoint {
                text,
                validator_failed,
            }) => {
                assert_eq!(text, "fn f() {}\n");
                assert_eq!(validator_failed, None);
            }
            Err(Stop::Errors(diags)) => panic!("expected a breakpoint, got {diags:?}"),
            Ok(_) => panic!("expected a breakpoint"),
        }
    }

    #[test]
    fn llvm_backend_produces_ir_and_object() {
        let mut ctx = Ctx::new("IMPtest");
        ctx.backend = Backend::Llvm;
        let out = compile(&mut Driver::new(ctx, None), "").unwrap_or_else(|_| panic!("stopped"));
        match out.native {
            Native::Llvm { ir, obj } => {
                assert!(ir.contains("declare void @imp_rt_fail("), "{ir}");
                assert!(!obj.is_empty());
            }
            Native::C { .. } => panic!("expected LLVM output"),
        }
    }
}
