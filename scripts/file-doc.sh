#!/usr/bin/env bash
# Usage: scripts/file-doc.sh <file-or-directory>...
# Prints the `//!` module docs of the given Rust files. For a directory, prints them for every
# .rs file below it. Files without module docs are listed as such.
source "$(dirname "$0")/lib.sh"

[[ $# -gt 0 ]] || die "usage: file-doc.sh <file-or-directory>..."
for arg in "$@"; do
    arg="$(caller_path "$arg")"
    [[ -e "$arg" ]] || die "no such file or directory: $arg"
    while IFS= read -r f; do
        echo "== ${f#"$ROOT"/}"
        h=$(header_of "$f")
        echo "${h:-(no //! docs)}"
        echo
    done < <(find "$arg" -name '*.rs' -type f | sort)
done
