#!/usr/bin/env bash
# Usage: scripts/new-feature.sh <feature>
# Creates docs/design/<feature>.md from the template. Feature names are kebab-case.
source "$(dirname "$0")/lib.sh"

name="${1:?usage: new-feature.sh <feature>}"
[[ "$name" =~ ^[a-z0-9][a-z0-9-]*$ ]] || die "use kebab-case for feature names"
f="$DESIGN/$name.md"
[[ -e "$f" ]] && die "$f already exists"

sed "s/<feature>/$name/" "$DESIGN/_template.md" > "$f"
echo "created docs/design/$name.md"
