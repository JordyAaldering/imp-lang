#!/usr/bin/env bash
# Usage: scripts/allocs.sh [<file.imp>...]
# Counts the allocations that remain after optimisation: the `malloc` and `calloc` calls per
# function in the `opt -O2` IR of each program (default: the matmul and stencil examples). Calls
# of `imp.alloc` and `imp.desc` that were not inlined count too. Functions without one are not listed.
source "$(dirname "$0")/lib.sh"

files=()
for f in "$@"; do files+=("$(caller_path "$f")"); done
((${#files[@]})) || files=(examples/matmul/src/matmul.imp examples/stencil/src/stencil.imp)

command -v opt >/dev/null || die "LLVM's \`opt\` is not on the PATH"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

for f in "${files[@]}"; do
    scripts/run.sh "$f" codegen::llvm >"$tmp/in.ll" || die "cannot compile $f"
    opt -O2 -S "$tmp/in.ll" -o "$tmp/out.ll"
    echo "== $f"
    awk '/^define/ { match($0, /@[^(]+\(/); fn = substr($0, RSTART + 1, RLENGTH - 2) }
         !/^declare/ && /call .*@(malloc|calloc|imp\.alloc|imp\.desc)\(/ {
             if (!(fn in n)) order[++k] = fn
             n[fn]++; total++
         }
         END {
             for (i = 1; i <= k; i++) printf "%4d %s\n", n[order[i]], order[i]
             printf "%4d total\n", total
         }' "$tmp/out.ll"
done
