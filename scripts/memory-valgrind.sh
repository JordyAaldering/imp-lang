#!/usr/bin/env bash
# Usage: scripts/memory-valgrind.sh [-p <package>]... [<test filter>]...
# Runs the tests of the stdlib and the examples under Valgrind, with IMP's debug checks off.
# Without `-p`, all of them; a test runs if it matches any of the filters. Needs `valgrind`, on
# stable Rust. To see where an uninitialised value comes from, set
# `VALGRIND_OPTS=--track-origins=yes`; `VALGRIND_OPTS=--num-callers=30` gives deeper stacks.
# Build output and logs are below `target/memory/`.
source "$(dirname "$0")/lib.sh"

memory_native_packages
memory_args "$@"
memory_check_packages "${native[@]}"
command -v valgrind >/dev/null || die "no valgrind (put it on the PATH)"

package_args=()
for p in "${packages[@]}"; do
    package_args+=(-p "$p")
done
host=$(rustc -vV | sed -n 's/^host: //p')

export IMP_MEMORY_TOOL=valgrind IMP_MEMORY_LOGS="$MEMORY_LOGS/valgrind"
IMP_MEMORY_JOBS=$(nproc)
export IMP_MEMORY_JOBS
memory_reset_logs valgrind

valgrind --version
CARGO_TARGET_DIR=target/memory/valgrind CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false \
    cargo test --locked --no-fail-fast --tests \
    --config "target.$host.runner=[\"$ROOT/scripts/memory-runner.sh\"]" \
    "${package_args[@]}" -- "${filters[@]}" >"$IMP_MEMORY_LOGS/cargo.log" 2>&1 ||
    touch "$IMP_MEMORY_LOGS/failed"

# The start of a failed test's log, where Valgrind's first report is.
excerpt() { head -n 40 "$1"; }

memory_summary excerpt valgrind
exit $rc
