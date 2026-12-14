#!/usr/bin/env bash
# Usage: scripts/check.sh
# cargo check of the compiler crates, printing errors only. Skips examples/ and stdlib/, whose
# build.rs runs the compiler itself.
source "$(dirname "$0")/lib.sh"

if out=$(cargo check -q -p imp_lang -p imp_core --message-format short 2>&1); then
    echo "cargo check: ok"
else
    echo "$out" | grep -E '^[^ ]+: error|^error' | head -n 30
    exit 1
fi
