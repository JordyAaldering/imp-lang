#!/usr/bin/env bash
# Usage: scripts/fn-doc.sh <function-name> [<file-or-directory>]
# Prints the `///` docs and the signature line of every function with this name, with its
# location. Searches imp_lang/src by default. Useful for the per-node details of a phase,
# e.g. `scripts/fn-doc.sh rebuild_callee imp_lang/src/typecheck`.
source "$(dirname "$0")/lib.sh"

name="${1:?usage: fn-doc.sh <function-name> [<file-or-directory>]}"
path="$(caller_path "${2:-$SRC}")"
[[ -e "$path" ]] || die "no such file or directory: $path"

found=0
while IFS= read -r f; do
    out=$(awk -v name="$name" -v file="${f#"$ROOT"/}" '
        /^[[:space:]]*\/\/\// { doc = doc $0 "\n"; next }
        /^[[:space:]]*#\[/    { next }   # attributes between docs and fn
        $0 ~ "^[[:space:]]*(pub(\\([a-z]+\\))? )?(const )?(unsafe )?(async )?(extern \"C\" )?fn " name "[<(]" {
            printf "== %s:%d\n%s%s\n\n", file, NR, (doc == "" ? "(no /// docs)\n" : doc), $0
        }
        { doc = "" }' "$f")
    if [[ -n "$out" ]]; then found=1; echo "$out"; echo; fi
done < <(find "$path" -name '*.rs' -type f | sort)
[[ $found == 1 ]] || echo "no function named '$name' in ${path#"$ROOT"/}"
