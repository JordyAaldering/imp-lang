#!/usr/bin/env bash
# Usage: scripts/snapshot.sh <dir>
# Writes, for every program in stdlib/, examples/ and the golden cases with an `.out` file
# (imp_lang/tests/<phase>/<case>.imp) and every
# phase, the `-b` output, stderr and exit code into <dir>/<program path with / as __>.<phase>,
# and the same with `--debug-print` into <...>.dp.<phase>. <dir> must be empty or missing.
# Compare two snapshots with `diff -r <dir1> <dir2>` to check that a change keeps the compiler's
# output identical.
source "$(dirname "$0")/lib.sh"

dir="${1:?usage: snapshot.sh <dir>}"
mkdir -p "$dir"
dir="$(cd "$dir" && pwd)"
[[ -z "$(ls -A "$dir")" ]] || die "'$dir' is not empty"

if ! out=$(cargo build -q -p imp_lang 2>&1); then
    echo "$out" | grep -E -A5 '^error' | head -n 30
    exit 1
fi

# Phase names in enum order, from `Phase::name` in phase.rs.
phases=$(grep -oE 'Self::[A-Z]+ => "[a-z]+"' "$SRC/phase.rs" | sed -E 's/.*"([a-z]+)"/\1/' |
         awk '!seen[$0]++')
[[ -n "$phases" ]] || die "no phases found in phase.rs"

n=0
while read -r prog; do
    for phase in $phases; do
        for mode in "" dp; do
            f="$dir/${prog//\//__}${mode:+.$mode}.$phase"
            flags=(-b "$phase")
            [[ -z "$mode" ]] || flags+=(--debug-print)
            rc=0
            "$ROOT/target/debug/imp_lang" "${flags[@]}" "$prog" >"$f.out" 2>"$f.err" || rc=$?
            { cat "$f.out"; echo "--- stderr"; cat "$f.err"; echo "--- exit $rc"; } >"$f"
            rm "$f.out" "$f.err"
            n=$((n + 1))
        done
    done
done < <({
    find stdlib examples -name '*.imp'
    find imp_lang/tests -mindepth 2 -maxdepth 2 -name '*.imp' | while read -r f; do
        [[ ! -e "${f%.imp}.out" ]] || echo "$f"
    done
} | sort)
((n > 0)) || die "no files written"
echo "snapshot: $n files in ${dir#"$ROOT"/}"
