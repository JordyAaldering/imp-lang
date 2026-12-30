//! # Building a module from `build.rs`
//!
//! `build_module` compiles one `.imp` file of a host crate into `OUT_DIR` and tells Cargo to
//! link it, so a host's `build.rs` is a single call. A host with `debug_assertions` keeps
//! `debug_print`, the debug checks and the counters of `imp::stats`, also when its profile is not
//! the dev profile. A host compiled with AddressSanitizer gets an instrumented object.
//!
//! It writes `<module>.ll`, `<module>.o`, `<module>.rs` and `lib<module>.a` (one member,
//! `<module>.o`), and links `lib<module>.a` statically. Errors panic with the rendered
//! diagnostics, which Cargo shows as a build-script failure.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use crate::driver::{Driver, Stop, write_output};
use crate::prelude::*;

/// Compiles `infile` (relative to the crate root) as `module_name`.
pub fn build_module(infile: &str, module_name: &str) {
    let outdir = PathBuf::from(env::var("OUT_DIR").unwrap());
    // Set exactly when the host has `debug_assertions`, to an empty string.
    let debug = env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_some();
    let src = fs::read_to_string(infile).unwrap_or_else(|e| panic!("cannot read {infile}: {e}"));

    let mut ctx = Ctx::new(module_name);
    ctx.debug_print = debug;
    ctx.checks = debug;
    ctx.stats = debug;
    ctx.address_sanitizer =
        env::var("CARGO_CFG_SANITIZE").is_ok_and(|sanitizers| has_address(&sanitizers));
    ctx.file = infile.to_owned();
    ctx.target = Some(env::var("TARGET").unwrap());

    let out = match crate::compile(&mut Driver::new(ctx, None), &src) {
        Ok(out) => out,
        Err(Stop::Errors(diags)) => panic!("{}", crate::diag::render(&diags, infile, &src)),
        Err(Stop::Breakpoint { .. }) => unreachable!("no breakpoint is set"),
    };
    write_output(&out, &outdir, module_name).unwrap();
    write_archive(&outdir, module_name, &out.obj).unwrap();

    println!("cargo:rustc-link-search=native={}", outdir.display());
    println!("cargo:rustc-link-lib=static={module_name}");
    println!("cargo:rerun-if-changed={infile}");
}

/// Whether the comma-separated list of sanitizers contains `address`.
fn has_address(list: &str) -> bool {
    list.split(',').any(|sanitizer| sanitizer == "address")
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
    fn has_address_looks_for_the_exact_name() {
        assert!(has_address("address"));
        assert!(has_address("address,leak"));
        assert!(!has_address("leak"));
        assert!(!has_address("hwaddress"));
        assert!(!has_address(""));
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
