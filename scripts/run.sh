#!/usr/bin/env bash
# Usage: scripts/run.sh [--next] <file.imp> [<PHASE>]
# Compiles a program and prints the AST (or generated code) after the given phase.
# Defaults to CGC, the generated C. `--next` uses the new pipeline (until ast-refactor S21).
source "$(dirname "$0")/lib.sh"

next=()
if [[ "${1:-}" == --next ]]; then next=(--next); shift; fi
file="${1:?usage: run.sh [--next] <file.imp> [<PHASE>]}"
phase="${2:-cgc}"
# Build separately so that compiler warnings do not drown the output; show errors only.
if ! out=$(cargo build -q -p imp_lang 2>&1); then
    echo "$out" | grep -E -A5 '^error' | head -n 30
    exit 1
fi
"$ROOT/target/debug/imp_lang" "${next[@]}" -b "${phase,,}" "$file"
