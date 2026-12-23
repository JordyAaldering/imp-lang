#!/usr/bin/env bash
# Usage: scripts/phases.sh
# Lists the compiler passes in pipeline order (`Pass::name` in phase.rs), with the module that
# implements each and the first line of the purpose in its `//!` header.
source "$(dirname "$0")/lib.sh"

pass_names | while read -r p; do
    file=$(file_of_pass "$p")
    if [[ -n "$file" ]]; then
        first=$(header_of "$file" | grep -m1 -vE '^\s*$|^#' || true)
        printf '%-31s %-44s %s\n' "$p" "${file#"$ROOT"/}" "${first:-(no //! header)}"
    else
        printf '%-31s %-44s %s\n' "$p" "-" "(inline in lib.rs)"
    fi
done
