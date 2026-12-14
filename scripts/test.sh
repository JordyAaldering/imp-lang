#!/usr/bin/env bash
# Usage: scripts/test.sh
# Runs the unit tests and the examples/basics program, printing a summary and failures only.
source "$(dirname "$0")/lib.sh"

rc=0
if out=$(cargo test -q -p imp_lang -p imp_core 2>&1); then
    echo "unit tests: $(echo "$out" | grep -E '^test result' |
        awk '{p+=$4; f+=$6} END {print p" passed, "f" failed"}')"
else
    rc=1
    echo "unit tests: FAILED"
    echo "$out" | grep -E '^(error|---- |thread .* panicked|  left|  right|test .* FAILED)' | head -n 40
fi

# The basics build.rs compiles .imp files; C compiler errors arrive as cargo warnings.
if out=$(cargo run -q -p basics 2>&1); then
    echo "basics: ok"
else
    rc=1
    echo "basics: FAILED"
    # Compiler/C errors from build.rs, or a failed assert in main.rs.
    echo "$out" | sed 's/^ *cargo:warning=//' | grep -E 'error|panicked|^ *(left|right):|assertion' |
        grep -v '^error occurred in cc-rs' |
        sed 's|^.*/out/||' | awk '!seen[$0]++' | head -n 15
fi
exit $rc
