#!/usr/bin/env bash
# Usage: scripts/set-stage.sh <feature> <design|refine|implement|check|done>
source "$(dirname "$0")/lib.sh"

f=$(doc_of "${1:?usage: set-stage.sh <feature> <stage>}")
stage="${2:?usage: set-stage.sh <feature> <stage>}"
[[ "$stage" =~ ^(design|refine|implement|check|done)$ ]] || die "unknown stage '$stage'"

sed -i "s/^\*\*Stage:\*\*.*/**Stage:** $stage/" "$f"
echo "$1: stage = $stage"
