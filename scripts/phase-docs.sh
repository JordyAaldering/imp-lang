#!/usr/bin/env bash
# Usage: scripts/phase-docs.sh <name>...   e.g. scripts/phase-docs.sh typecheck::type_infer typecheck
# Prints the full `//!` header of each given pass or phase.
source "$(dirname "$0")/lib.sh"

[[ $# -gt 0 ]] || die "give one or more passes or phases (see: scripts/phases.sh)"
for p in "$@"; do
    file=$(file_of_pass "$p")
    if [[ -z "$file" ]]; then echo "== ${p,,}: no module found"; continue; fi
    echo "== ${p,,} (${file#"$ROOT"/})"
    h=$(header_of "$file")
    echo "${h:-(no //! header)}"
    echo
done
