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

# Directive flags (`//@ flags: checks, debug_print`) in the header block of the file: the lines
# from line 1 that start with `//`. The golden runner validates them; this only maps them.
flags=()
# The `x` prefix marks that the directive is present, even with an empty value.
items=$(awk '!/^\/\// { exit }
    /^\/\/@ flags:/ { sub(/^\/\/@ flags:/, ""); print "x" $0; exit }' "$file")
if [ -n "$items" ]; then
    items="${items#x}"
    # The extra comma keeps a trailing empty item, which `read` would drop.
    IFS=',' read -ra parts <<< "$items,"
    for item in "${parts[@]}"; do
        item="${item#"${item%%[![:space:]]*}"}"
        item="${item%"${item##*[![:space:]]}"}"
        case "$item" in
            "") echo "run.sh: empty item in the flag list" >&2; exit 1 ;;
            checks) flags+=(--checks) ;;
            debug_print) flags+=(--debug-print) ;;
            *) echo "run.sh: unknown flag \`$item\`" >&2; exit 1 ;;
        esac
    done
    echo "run.sh: directive flags: ${items//[[:space:]]/}" >&2
fi
"$ROOT/target/debug/imp_lang" -b "${phase,,}" "${flags[@]}" "$file"
