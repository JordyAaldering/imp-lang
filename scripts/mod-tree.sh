#!/usr/bin/env bash
# Generates a dotfile of the module dependency graph.
# Usage: scripts/mod-tree.sh > mods.dot
# Usage: scripts/mod-tree.sh | dot -Tsvg -o mods.svg
# Usage: scripts/mod-tree.sh | dot -Tpng -o mods.png
# Requires cargo-modules: cargo install cargo-modules
source "$(dirname "$0")/lib.sh"

cargo modules dependencies --package imp_lang --lib --no-externs --no-fns --no-sysroot --no-uses --no-traits
