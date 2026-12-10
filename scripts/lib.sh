# Shared helpers for the scripts in this directory. Source it; do not run it.
# Script output is kept short on purpose: it is mostly read by agents.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESIGN="$ROOT/doc/design"
SRC="$ROOT/imp_lang/src"
cd "$ROOT"

die() { echo "$(basename "$0"): $*" >&2; exit 1; }

# Path of the design doc for a feature; fails if it does not exist.
doc_of() {
    local f="$DESIGN/$1.md"
    [[ -f "$f" ]] || die "no design doc '$1' (see: scripts/status.sh)"
    echo "$f"
}

# Module that implements a phase, given its abbreviation in any case (e.g. ti, DR).
# Looks for `const PHASE: Phase = Phase::X;` first, then for the new pipeline's
# `d.run*(Phase::X, …, module::function)` or `d.emit(…)` statement in lib.rs. Legacy phases
# without a Traverse impl are found through the `group::function(` call just before their
# breakpoint.
file_of_phase() {
    local abbr="${1^^}" f call
    f=$(grep -rl --include='*.rs' "const PHASE: Phase = Phase::${abbr};" "$SRC" | head -n1 || true)
    if [[ -z "$f" ]]; then
        # One awk record per statement, so a call that rustfmt wrapped over several lines is
        # still found. The text before `.run*(`/`.emit(` is cut off before taking the path.
        call=$(awk -v RS=';' -v p="Phase::${abbr}," \
                   'index($0, p) && sub(/.*\.(run[_a-z]*|emit)\(/, "")' "$SRC/lib.rs" |
               grep -oE '[a-z_]+::[a-z_]+' | head -n1 || true)
        if [[ -n "$call" ]]; then
            if [[ -f "$SRC/${call/:://}.rs" ]]; then f="$SRC/${call/:://}.rs"
            elif [[ -f "$SRC/${call%%::*}.rs" ]]; then f="$SRC/${call%%::*}.rs"; fi
        fi
    fi
    if [[ -z "$f" ]]; then
        # legacy.rs holds the old pipeline, with its modules in legacy/, until ast-refactor S21.
        local pipe dir
        for pipe in lib legacy; do
            dir="$SRC"; [[ "$pipe" == lib ]] || dir="$SRC/$pipe"
            call=$(grep -B3 "breakpoint[_a-z]*!(breakpoint, Phase::${abbr}," "$SRC/$pipe.rs" |
                   grep -oE '[a-z_]+::[a-z_]+\(' | tail -n1 | tr -d '(' || true)
            if [[ -n "$call" ]]; then
                if [[ -f "$dir/${call/:://}.rs" ]]; then f="$dir/${call/:://}.rs"
                elif [[ -f "$dir/${call%%::*}.rs" ]]; then f="$dir/${call%%::*}.rs"; fi
                break
            fi
        done
    fi
    echo "$f"
}

# The leading `//!` block of a file, without the `//! ` prefix.
header_of() {
    awk '/^\/\/!/ { sub(/^\/\/! ?/, ""); print; seen=1; next } seen { exit }' "$1"
}
