#!/usr/bin/env bash
# Usage: scripts/changes.sh
# Uncommitted changes relative to HEAD: changed and untracked files, and line counts.
source "$(dirname "$0")/lib.sh"

git status --short
echo "--"
git diff --stat HEAD | tail -n 25
