#!/usr/bin/env bash
# Opt-in: links a program so that the engine functions that ordinary scripts run are next to each
# other. The kernel maps 64 KB of a program around each place that is first touched, so functions
# that are far apart keep most of the program in memory. The code itself does not change.
#
#   scripts/acro-ecma-layout.sh                     # builds the example cell_acro
#   scripts/acro-ecma-layout.sh -p CRATE --bin NAME # builds another program of the workspace
#
# The order comes from running examples/pgo_train under valgrind, never from the benchmarks. With
# ACRO_LAYOUT_RUN="PROGRAM ARGS..." (the path below the release directory), the program that was
# built is run once too, and what only it needs to start comes after the engine's functions.
#
# The order names symbols of this compiler and these flags, so it is made anew for each build.
# Needs valgrind, and a linker that takes --symbol-ordering-file (LLD, the default of rustc on
# x86-64 Linux).
set -euo pipefail

cd "$(dirname "$0")/.."
command -v valgrind >/dev/null || { echo "valgrind is required" >&2; exit 1; }
TARGET="$(realpath -m "${CARGO_TARGET_DIR:-target}/acro-layout")"
mkdir -p "$TARGET"
WORK="$(mktemp -d "$TARGET/order.XXXXXX")"
ORDER="$WORK/order"
export CARGO_TARGET_DIR="$TARGET"

link() {
    cargo rustc --release "$@" \
        -C link-arg="-Wl,--symbol-ordering-file=$ORDER" -C link-arg=-Wl,--no-warn-symbol-ordering
}

# Symbols are kept in the training program only, to name what runs. The flag is for its last step
# alone: a profile setting would change the names of the engine's symbols.
cargo rustc --release -p acro-ecma --example pgo_train -- -C strip=none
TRAIN="$TARGET/release/examples/pgo_train"

mapfile -t RUNS < <("$TRAIN" 1 --list | sed "s/^/1 /")
scripts/acro-ecma-order.py "$TRAIN" "${RUNS[@]}" > "$ORDER"

RUN="${ACRO_LAYOUT_RUN:-}"
if [[ $# -eq 0 ]]; then
    set -- -p acro-ecma --example cell_acro
    echo undefined > "$WORK/idle.js"
    RUN="examples/cell_acro $WORK/idle.js 0"
fi
if [[ -n "$RUN" ]]; then
    link "$@" -- -C strip=none
    read -r -a RUN <<< "$RUN"
    scripts/acro-ecma-order.py "$TARGET/release/${RUN[0]}" "${RUN[*]:1}" > "$WORK/start"
    grep -vxFf "$ORDER" "$WORK/start" >> "$ORDER" || true
fi
echo "$(wc -l < "$ORDER") functions ordered: $ORDER"
link "$@" --
echo "Programs: $TARGET/release"
