//! End-to-end tests of the `imp_lang` binary.

use std::process::Command;

/// `--validate -b LOWER` on `stdlib.imp` exits 0, prints the `show` text on stdout and
/// nothing on stderr. The malformed path is covered by `breakpoint_reports_the_broken_rule`
/// (ir/validate.rs, the driver reports the broken rule at the breakpoint) together with the
/// `report_breakpoint` exit-1 test (main.rs); this test covers the wiring between them in the
/// binary (Q88).
#[test]
#[ignore]
fn lower_breakpoint_on_stdlib_shows_the_ir() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../stdlib/src/stdlib.imp");
    let out = Command::new(env!("CARGO_BIN_EXE_imp_lang"))
        .args(["--validate", "-b", "LOWER", file])
        .env_remove("RUST_LOG")
        .output()
        .expect("run imp_lang");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "exit {:?}, stderr:\n{stderr}",
        out.status
    );
    assert!(stdout.starts_with("fn "), "{stdout}");
    assert!(stderr.is_empty(), "{stderr}");
}
