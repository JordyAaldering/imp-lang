#!/usr/bin/env bash
# Usage: scripts/run.sh <file.imp> [<PHASE>]
# Compiles a program and prints the AST (or generated code) after the given phase.
# Defaults to CGL, the generated LLVM IR.
source "$(dirname "$0")/lib.sh"

file="${1:?usage: run.sh <file.imp> [<PHASE>]}"
phase="${2:-cgl}"
# Build separately so that compiler warnings do not drown the output; show errors only.
if ! out=$(cargo build -q -p imp_lang 2>&1); then
    echo "$out" | grep -E -A5 '^error' | head -n 30
    exit 1
fi
"$ROOT/target/debug/imp_lang" -b "${phase,,}" "$file"
