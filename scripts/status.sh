#!/usr/bin/env bash
# Usage: scripts/status.sh
# Prints the stage and the number of open questions of every feature.
source "$(dirname "$0")/lib.sh"

any=0
for f in "$DESIGN"/[!_]*.md; do
    [[ -f "$f" ]] || continue
    any=1
    stage=$(sed -n 's/^\*\*Stage:\*\* *//p' "$f" | head -n1)
    open=$(grep -cE '^- Q[0-9]+ \[open\]' "$f" || true)
    printf '%-28s %-10s %s open question(s)\n' "$(basename "$f" .md)" "$stage" "$open"
done
[[ $any == 1 ]] || echo "no features yet (scripts/new-feature.sh <feature>)"
