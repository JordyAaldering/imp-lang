#!/usr/bin/env bash
# Usage: scripts/phase-docs.sh <PHASE>...      e.g. scripts/phase-docs.sh TI DR
# Prints the full `//!` header of each given phase.
source "$(dirname "$0")/lib.sh"

[[ $# -gt 0 ]] || die "give one or more phases (see: scripts/phases.sh)"
for p in "$@"; do
    file=$(file_of_phase "$p")
    if [[ -z "$file" ]]; then echo "== ${p^^}: no module found"; continue; fi
    echo "== ${p^^} (${file#"$ROOT"/})"
    h=$(header_of "$file")
    echo "${h:-(no //! header)}"
    echo
done
