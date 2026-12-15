#!/usr/bin/env bash
# Usage: scripts/test.sh
# Runs the unit tests and the examples/basics and examples/cells programs, printing a summary
# and failures only.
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

# The build.rs compiles .imp files; compiler errors arrive as a build.rs panic, or for C as
# cc warnings.
for example in basics cells; do
    if out=$(cargo run -q -p "$example" 2>&1); then
        echo "$example: ok"
    else
        rc=1
        echo "$example: FAILED"
        # Compiler/C errors from build.rs, or a failed assert in main.rs.
        echo "$out" | sed 's/^ *cargo:warning=//' | grep -E 'error|panicked|^ *(left|right):|assertion' |
            grep -v '^error occurred in cc-rs' |
            sed 's|^.*/out/||' | awk '!seen[$0]++' | head -n 15
    fi
done
exit $rc
