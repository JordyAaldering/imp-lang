#!/usr/bin/env bash
# Usage: scripts/test-stdlib.sh
# Runs the tests of the stdlib and the examples, printing a summary and failures only.
source "$(dirname "$0")/lib.sh"

if out=$(cargo test -q --locked --no-fail-fast --workspace --exclude imp_lang --exclude imp 2>&1); then
    echo "tests: $(echo "$out" | grep -E '^test result' |
        awk '{p+=$4; f+=$6} END {print p" passed, "f" failed"}')"
    exit 0
fi

echo "tests: FAILED"
if grep -q '^test result: FAILED' <<<"$out"; then
    # The output of each failed test, without the list of names that follows it.
    awk '/^---- / { on = 1 } /^failures:/ { on = 0 } on' <<<"$out" | head -n 80
else
    # A build error, in Rust or in an IMP module.
    tail -n 40 <<<"$out"
fi
exit 1
