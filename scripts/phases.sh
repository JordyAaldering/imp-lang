#!/usr/bin/env bash
# Usage: scripts/phases.sh
# Lists the compiler phases in pipeline order (as called in lib.rs::compile), with the module
# that implements each and the first line of the purpose in its `//!` header.
source "$(dirname "$0")/lib.sh"

grep -oE 'Phase::[A-Z]+' "$SRC/lib.rs" | sed 's/Phase:://' | awk '!seen[$0]++' |
while read -r p; do
    file=$(file_of_phase "$p")
    if [[ -n "$file" ]]; then
        first=$(header_of "$file" | grep -m1 -vE '^\s*$|^#' || true)
        printf '%-5s %-38s %s\n' "$p" "${file#"$ROOT"/}" "${first:-(no //! header)}"
    else
        printf '%-5s %-38s %s\n' "$p" "-" "(inline in lib.rs)"
    fi
done
