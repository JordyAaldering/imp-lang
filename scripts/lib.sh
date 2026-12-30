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
# Colour codes would stop the scripts' `error` patterns from matching Cargo's output, and CI's Rust
# toolchain action turns them on.
export CARGO_TERM_COLOR=never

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

# What the memory checking scripts share. Below `MEMORY_LOGS`, each part of a run has a directory
# with `results` (created by `memory_reset_logs`, filled by `memory-runner.sh`), `cargo.log`
# (Cargo's output) and, if Cargo failed, `failed`.
MEMORY_LOGS="$ROOT/target/memory/logs"

# Sets the array `native` to the packages whose tests run as native code: the stdlib and the
# examples.
memory_native_packages() {
    local manifest
    native=(stdlib)
    for manifest in examples/*/Cargo.toml; do
        native+=("$(basename "$(dirname "$manifest")")")
    done
}

# Sets the arrays `packages` and `filters` from the arguments `[-p <package>]... [<filter>]...`.
memory_args() {
    packages=() filters=()
    while (($#)); do
        case "$1" in
            -p) (($# > 1)) || die "-p needs a package"
                packages+=("$2")
                shift 2 ;;
            -*) die "unknown option '$1' (usage: [-p <package>]... [<test filter>]...)" ;;
            '') die "empty argument" ;;
            *) filters+=("$1")
                shift ;;
        esac
    done
}

# memory_check_packages <allowed package>...
# Fails on a package in `packages` that is not allowed. Selects all of them if `packages` is empty.
memory_check_packages() {
    local p allowed
    for p in "${packages[@]}"; do
        for allowed in "$@"; do
            [[ "$p" == "$allowed" ]] && continue 2
        done
        die "unknown package '$p' (one of: $*)"
    done
    ((${#packages[@]})) || packages=("$@")
}

# memory_reset_logs <part>...
# Gives each part an empty log directory with an empty `results`, so that the summary counts only
# the coming run.
memory_reset_logs() {
    local part
    for part in "$@"; do
        rm -rf "${MEMORY_LOGS:?}/$part"
        mkdir -p "$MEMORY_LOGS/$part"
        touch "$MEMORY_LOGS/$part/results"
    done
}

# memory_summary <excerpt function> <part>...
# Prints the number of tests that passed and failed per part, and each failed test with what the
# excerpt function prints of its log. Sets `rc` to 1 if a test or a part failed, and to 0
# otherwise. Fails if no test ran.
memory_summary() {
    local excerpt="$1" part passed failed status test log dir ran=0
    shift
    rc=0
    for part in "$@"; do
        dir="$MEMORY_LOGS/$part"
        passed=$(grep -c '^pass ' "$dir/results" || true)
        failed=$(grep -c '^fail ' "$dir/results" || true)
        ran=$((ran + passed + failed))
        echo "$part: $passed passed, $failed failed"
        while read -r status _ test log; do
            [[ "$status" == fail ]] || continue
            rc=1
            echo "---- $test (${log#"$ROOT"/})"
            "$excerpt" "$log"
        done <"$dir/results"
        if [[ -e "$dir/failed" ]]; then
            rc=1
            # Such as a build error.
            if ((failed == 0)); then
                if grep -q '^error' "$dir/cargo.log"; then
                    # Each `error` line and its location, not the locations of warnings.
                    awk '/^error/ { print; location = 1 }
                        /^(warning|$)/ { location = 0 }
                        location && /^ *--> / { print; location = 0 }' "$dir/cargo.log"
                else
                    tail -n 20 "$dir/cargo.log"
                fi
            fi
        fi
    done
    # A part that failed has already said why.
    ((ran || rc)) || die "no test ran"
}
