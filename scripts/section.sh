#!/usr/bin/env bash
# Usage: scripts/section.sh <feature> <section>
# Prints one `## <section>` of a design doc (Summary, Questions, Design, Plan,
# "Implementation log", "Check report"), so agents need not read the whole doc.
source "$(dirname "$0")/lib.sh"

f=$(doc_of "${1:?usage: section.sh <feature> <section>}")
name="${2:?usage: section.sh <feature> <section>}"

awk -v want="## $name" '
    $0 == want { on=1; print; next }
    on && /^## / { exit }
    on { print }' "$f"
