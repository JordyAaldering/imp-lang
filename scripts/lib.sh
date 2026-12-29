# Shared helpers for the scripts in this directory. Source it; do not run it.
# Script output is kept short on purpose: it is mostly read by agents.
set -euo pipefail

# The directory the script was called from, before the `cd` below: relative path arguments are
# relative to it (see `caller_path`).
CALLER_PWD="$PWD"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DESIGN="$ROOT/docs/design"
SRC="$ROOT/imp_lang/src"
cd "$ROOT"

# A path argument as given by the caller, which is relative to `CALLER_PWD`, made usable from the
# repository root, where the scripts run: relative to the root when it lies below it (so output
# and diagnostics stay short), absolute otherwise.
caller_path() {
    local p="$1"
    [[ "$p" == /* ]] || p="$CALLER_PWD/$p"
    [[ "$p" == "$ROOT"/* ]] && p="${p#"$ROOT"/}"
    echo "$p"
}

die() { echo "$(basename "$0"): $*" >&2; exit 1; }

# Path of the design doc for a feature; fails if it does not exist.
doc_of() {
    local f="$DESIGN/$1.md"
    [[ -f "$f" ]] || die "no design doc '$1' (see: scripts/status.sh)"
    echo "$f"
}

# Module that implements a pass or a phase, given its name in any case (`typecheck::type_infer`,
# `typecheck`): the name with `::` as `/`, plus `.rs`. Empty if there is none (`read`).
file_of_pass() {
    local name="${1,,}"
    local f="$SRC/${name//:://}.rs"
    [[ -f "$f" ]] && echo "$f" || echo ""
}

# Every pass name, in pipeline order, from the arms of `Pass::name` in phase.rs.
pass_names() {
    awk '/pub const fn name/ { on=1; next } on && /^    }/ { exit }
         on && match($0, /=> "[a-z_:]+"/) { s = substr($0, RSTART + 4, RLENGTH - 5); print s }' \
        "$SRC/phase.rs"
}

# The leading `//!` block of a file, without the `//! ` prefix.
header_of() {
    awk '/^\/\/!/ { sub(/^\/\/! ?/, ""); print; seen=1; next } seen { exit }' "$1"
}
