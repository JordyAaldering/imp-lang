mod ast;
pub mod build;
mod codegen;
mod common;
pub mod diag;
pub mod driver;
mod lower;
mod optimise;
mod parse;
mod phase;
mod prelude;
mod refcount;
#[cfg(test)]
mod test_util;
mod typecheck;
mod typepattern;

use driver::{Driver, Output, Stop};
use phase::{Codegen as C, Optimise as O, Typecheck as Tc, Typepattern as Tp};

pub use phase::{Codegen, Optimise, Pass, Selection, Typecheck, Typepattern};

/// Compiles `src` to LLVM IR, a native object and the Rust FFI wrapper, one pass per line, in
/// order. Not formatted, so that every pass stays on one line.
#[rustfmt::skip]
pub fn compile(d: &mut Driver, src: &str) -> Result<Output, Stop> {
    use Pass::*;
    let mut ir = typed(d, src)?;
    d.run(Optimise(O::ConstantFold), &mut ir, optimise::constant_fold)?;
    d.run(Optimise(O::DeadCodeRemoval), &mut ir, optimise::dead_code_removal)?;
    let ir = d.run_into(Refcount, ir, refcount::refcount)?;
    let ll = d.emit(Codegen(C::Llvm), &ir, codegen::llvm::codegen)?;
    let obj = d.run_into(Codegen(C::Object), ll.as_str(), codegen::object::emit)?;
    let rs = d.emit(Codegen(C::Ffi), &ir, codegen::ffi::codegen)?;
    Ok(Output { ir: ll, obj: obj.0, rs })
}

/// The first half of `compile`: reads `src` and runs every pass up to and including
/// `typecheck::resolve_dispatch`, returning the typed `Program`. Tests use it to get a typed
/// `Program` from the real pipeline.
#[rustfmt::skip]
fn typed(d: &mut Driver, src: &str) -> Result<ast::Program<ast::Typed>, Stop> {
    use Pass::*;
    let src = d.run_into(Read, src, |src: &str, _| Ok(src.to_owned()))?;
    d.ctx.line_starts = driver::line_starts(&src);
    let mut ast = d.run_into(Parse, src.as_str(), parse::scanparse)?;
    d.run(Typepattern(Tp::Validate), &mut ast, typepattern::validate)?;
    d.run(Typepattern(Tp::Analyse), &mut ast, typepattern::analyse)?;
    let mut ir = d.run_into(Lower, ast, lower::lower)?;
    d.run(Typecheck(Tc::ValidateIntrinsics), &mut ir, typecheck::validate_intrinsics)?;
    d.run(Typecheck(Tc::ValidateOverloads), &mut ir, typecheck::validate_overloads)?;
    d.run(Typecheck(Tc::SortOverloads), &mut ir, typecheck::sort_overloads)?;
    d.run(Typecheck(Tc::TypeInfer), &mut ir, typecheck::type_infer)?;
    d.run_into(Typecheck(Tc::ResolveDispatch), ir, typecheck::resolve_dispatch)
}
