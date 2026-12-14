#!/usr/bin/env bash
# PostToolUse hook for Edit/Write on .rs files:
#  1. rustfmt the file, but only if its committed version is already rustfmt-clean (or it is
#     new). This keeps unformatted files from turning into whole-file reformats in review.
#     Formatting goes through stdin so rustfmt does not touch child modules.
#  2. cargo check the compiler crates and report errors only. Exit 2 shows them to Claude.
# The examples/stdlib crates are skipped: their build.rs runs the compiler itself.
set -uo pipefail

input=$(cat)
file=$(jq -r '.tool_input.file_path // ""' <<<"$input")
[[ "$file" == *.rs && -f "$file" ]] || exit 0

root="${CLAUDE_PROJECT_DIR:-$(git -C "$(dirname "$file")" rev-parse --show-toplevel)}"
cd "$root" || exit 0
rel="${file#"$root"/}"
fmt=(rustfmt --edition 2024 --config-path "$root/rustfmt.toml")

if git cat-file -e "HEAD:$rel" 2>/dev/null; then
    # Compare output with input: `rustfmt --check` exits 0 on stdin even when it would change it.
    head_src=$(git show "HEAD:$rel")
    [[ "$("${fmt[@]}" <<<"$head_src" 2>/dev/null)" == "$head_src" ]] && clean=1 || clean=0
else
    clean=1
fi
if [[ $clean == 1 ]]; then
    tmp=$(mktemp)
    if "${fmt[@]}" <"$file" >"$tmp" 2>/dev/null && ! cmp -s "$tmp" "$file"; then
        cat "$tmp" >"$file"
    fi
    rm -f "$tmp"
fi

if ! out=$("$root/scripts/check.sh" 2>&1); then
    echo "cargo check failed after editing $rel:" >&2
    echo "$out" >&2
    exit 2
fi
exit 0
