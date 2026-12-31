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
#   ACRO_MATCHED_ORDER=1 scripts/acro-ecma-matched.sh   # see below
#   scripts/acro-ecma-cells.py --acro DIR/cell_acro --base DIR/cell_quickjs   # DIR is printed
#
# With ACRO_MATCHED_ORDER=1, both programs are also linked with their functions in an order made by
# scripts/acro-ecma-order.py, from the same training scripts: the workloads of examples/pgo_train,
# which are not among those that are measured. It needs valgrind and LLD.
set -euo pipefail

cd "$(dirname "$0")/.."
command -v clang >/dev/null || { echo "clang is required" >&2; exit 1; }
CARGO_TARGET_DIR="$(realpath -m "${CARGO_TARGET_DIR:-target}/acro-matched")"
export CARGO_TARGET_DIR CC=clang
examples=(--example cell_acro --example cell_quickjs)
for name in "$@"; do
    examples+=(--example "$name")
done
options=(--release -p acro-ecma --no-default-features --features rquickjs/disable-assertions)
cargo build "${options[@]}" "${examples[@]}"
if [[ "${ACRO_MATCHED_ORDER:-0}" == 1 ]]; then
    # Cargo does not notice a change inside the order file, so each link gets a new one.
    work="$(mktemp -d "$CARGO_TARGET_DIR/order.XXXXXX")"
    mkdir "$work/scripts"
    cargo run --quiet "${options[@]}" --example pgo_train -- 1 --sources "$work/scripts"
    echo undefined > "$work/scripts/start.js"
    runs=()
    for script in "$work"/scripts/*.js; do
        runs+=("$script 0")
    done
    for engine in acro quickjs; do
        cargo rustc "${options[@]}" --example "cell_$engine" -- -C strip=none
        scripts/acro-ecma-order.py "$CARGO_TARGET_DIR/release/examples/cell_$engine" \
            "${runs[@]}" > "$work/$engine"
        cargo rustc "${options[@]}" --example "cell_$engine" -- \
            -C link-arg="-Wl,--symbol-ordering-file=$work/$engine" \
            -C link-arg=-Wl,--no-warn-symbol-ordering
    done
fi
echo "$CARGO_TARGET_DIR/release/examples"
