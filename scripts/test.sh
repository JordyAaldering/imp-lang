#!/usr/bin/env bash
# Usage: scripts/test.sh
# Runs the tests of imp_lang and imp (unit tests and golden cases), printing a summary and
# failures only.
source "$(dirname "$0")/lib.sh"

rc=0
if out=$(cargo test -q --locked --no-fail-fast -p imp_lang -p imp --features imp/serde 2>&1); then
    echo "tests: $(echo "$out" | grep -E '^test result' |
        awk '{p+=$4; f+=$6} END {print p" passed, "f" failed"}')"
else
    rc=1
    echo "tests: FAILED"
    echo "$out" | grep -E '^(error|---- |thread .* panicked|  left|  right|test .* FAILED)' |
        grep -vE "^(---- golden stdout|thread 'golden' panicked)" | head -n 40
    # The golden report is the panic message of the `golden` test.
    echo "$out" | sed -n '/^---- golden stdout ----/,/^failures:/p' | head -n 80
fi

exit $rc
