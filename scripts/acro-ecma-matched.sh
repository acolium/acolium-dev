#!/usr/bin/env bash
# Builds the two programs that scripts/acro-ecma-cells.py compares, so that they are alike:
#
# - acro-ecma without Intl and Temporal, which QuickJS-NG does not have.
# - QuickJS-NG as its own release build is, without assertions, and compiled by Clang, which has
#   the same code generator as rustc. That is faster than with GCC, or with -O2.
#
# Both have the release profile of the workspace (optimization level 3) and use the allocator of
# the C library.
#
#   scripts/acro-ecma-matched.sh [EXAMPLE...]   # also builds these, e.g. parity_bench
#   scripts/acro-ecma-cells.py --acro DIR/cell_acro --base DIR/cell_quickjs   # DIR is printed
set -euo pipefail

cd "$(dirname "$0")/.."
command -v clang >/dev/null || { echo "clang is required" >&2; exit 1; }
CARGO_TARGET_DIR="$(realpath -m "${CARGO_TARGET_DIR:-target}/acro-matched")"
export CARGO_TARGET_DIR CC=clang
examples=(--example cell_acro --example cell_quickjs)
for name in "$@"; do
    examples+=(--example "$name")
done
cargo build --release -p acro-ecma --no-default-features \
    --features rquickjs/disable-assertions "${examples[@]}"
echo "$CARGO_TARGET_DIR/release/examples"
