use std::{env, fs, path::PathBuf};

use imp_lang::driver::{Ctx, Driver, Stop, write_output};

fn main() {
    let infile = "src/simple.imp";
    let module_name = "IMPsimple";

    let outdir = env::var("OUT_DIR").unwrap();
    let outdir = PathBuf::from(&outdir);

    let src = fs::read_to_string(infile).unwrap();
    let mut ctx = Ctx::new(module_name);
    // Keep `debug_print` in debug builds of the host, like `debug_assertions` (Q16).
    ctx.debug_print = env::var("PROFILE").unwrap() == "debug";
    let mut d = Driver::new(ctx, None);

    let out = match imp_lang::compile(&mut d, &src) {
        Ok(out) => out,
        Err(Stop::Errors(diags)) => panic!("{}", imp_lang::diag::render(&diags, infile, &src)),
        Err(Stop::Breakpoint { .. }) => unreachable!("no breakpoint is set"),
    };
    write_output(&out, &outdir, module_name).unwrap();

    cc::Build::new()
        .file(outdir.join(format!("{module_name}.c")))
        .include(&outdir)
        .flag("-Wno-unused-but-set-variable")
        .flag("-Wno-unused-variable")
        .compile(module_name);

    println!("cargo:rerun-if-changed={infile}");
}
