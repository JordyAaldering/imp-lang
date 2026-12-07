#!/usr/bin/env bash
# Usage: scripts/questions.sh [<feature>]
# Lists open questions of one feature, or of all features.
source "$(dirname "$0")/lib.sh"

if [[ $# -gt 0 ]]; then
    files=("$(doc_of "$1")")
else
    files=("$DESIGN"/[!_]*.md)
fi

for f in "${files[@]}"; do
    [[ -f "$f" ]] || continue
    grep -E '^- Q[0-9]+ \[open\]' "$f" | sed "s|^|$(basename "$f" .md): |" || true
done
