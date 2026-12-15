//! # Building a module from `build.rs`
//!
//! `build_module` compiles one `.imp` file of a host crate into `OUT_DIR` and tells Cargo to
//! link it, so a host's `build.rs` is a single call. Debug builds of the host keep
//! `debug_print` and the debug checks, like `debug_assertions`.
//!
//! The C backend compiles `<module>.c` with `cc`. The LLVM backend writes `<module>.ll`,
//! `<module>.o` and `lib<module>.a` (one member, `<module>.o`). Both write `<module>.rs` and
//! link `lib<module>.a` statically. Errors panic with the rendered diagnostics, which Cargo
//! shows as a build-script failure.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use crate::driver::{Backend, Ctx, Driver, Native, Stop, write_output};

/// Compiles `infile` (relative to the crate root) as `module_name`, with the backend that
/// `IMP_BACKEND` names: `c` (the default) or `llvm`.
pub fn build_module(infile: &str, module_name: &str) {
    let backend = match env::var("IMP_BACKEND").as_deref() {
        Err(_) | Ok("c") => Backend::C,
        Ok("llvm") => Backend::Llvm,
        Ok(other) => panic!("IMP_BACKEND must be `c` or `llvm`, not `{other}`"),
    };
    build(infile, module_name, backend);
}

/// Like `build_module`, but always with the LLVM backend, for crates that never use C.
pub fn build_module_llvm(infile: &str, module_name: &str) {
    build(infile, module_name, Backend::Llvm);
}

fn build(infile: &str, module_name: &str, backend: Backend) {
    let outdir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let debug = env::var("PROFILE").unwrap() == "debug";
    let src = fs::read_to_string(infile).unwrap_or_else(|e| panic!("cannot read {infile}: {e}"));

    let mut ctx = Ctx::new(module_name);
    ctx.debug_print = debug;
    ctx.checks = debug;
    ctx.file = infile.to_owned();
    ctx.target = Some(env::var("TARGET").unwrap());
    ctx.backend = backend;

    let out = match crate::compile(&mut Driver::new(ctx, None), &src) {
        Ok(out) => out,
        Err(Stop::Errors(diags)) => panic!("{}", crate::diag::render(&diags, infile, &src)),
        Err(Stop::Breakpoint { .. }) => unreachable!("no breakpoint is set"),
    };
    write_output(&out, &outdir, module_name).unwrap();

    match &out.native {
        Native::C { .. } => cc::Build::new()
            .file(outdir.join(format!("{module_name}.c")))
            .include(&outdir)
            .flag("-Wno-unused-but-set-variable")
            .flag("-Wno-unused-variable")
            .cargo_metadata(false)
            .compile(module_name),
        Native::Llvm { obj, .. } => write_archive(&outdir, module_name, obj).unwrap(),
    }

    println!("cargo:rustc-link-search=native={}", outdir.display());
    println!("cargo:rustc-link-lib=static={module_name}");
    println!("cargo:rerun-if-changed={infile}");
    println!("cargo:rerun-if-env-changed=IMP_BACKEND");
}

/// Writes `lib<module_name>.a` to `dir` with `obj` as its only member, `<module_name>.o`.
fn write_archive(dir: &Path, module_name: &str, obj: &[u8]) -> io::Result<()> {
    let file = fs::File::create(dir.join(format!("lib{module_name}.a")))?;
    let member = format!("{module_name}.o").into_bytes();
    let mut archive = ar::GnuBuilder::new(file, vec![member.clone()]);
    archive.append(&ar::Header::new(member, obj.len() as u64), obj)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    /// Reads back the one member of `lib<module_name>.a` in `dir`.
    fn read_member(dir: &Path, module_name: &str) -> (Vec<u8>, Vec<u8>) {
        let file = fs::File::open(dir.join(format!("lib{module_name}.a"))).unwrap();
        let mut archive = ar::Archive::new(file);
        let mut entry = archive.next_entry().unwrap().unwrap();
        let name = entry.header().identifier().to_vec();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        drop(entry);
        assert!(archive.next_entry().is_none(), "more than one member");
        (name, data)
    }

    #[test]
    fn archive_holds_the_object() {
        let dir = env::temp_dir().join(format!("imp_build_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // Longer than the 16 bytes of a plain `ar` name, so it needs the GNU name table.
        for module_name in ["m", "a_very_long_module_name"] {
            write_archive(&dir, module_name, b"\x7fELF odd length").unwrap();
            let (name, data) = read_member(&dir, module_name);
            assert_eq!(name, format!("{module_name}.o").into_bytes());
            assert_eq!(data, b"\x7fELF odd length");
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
