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

# functions_of NAME PROGRAM ARGS...: the symbols of the functions that a run enters.
functions_of() {
    local name="$1"
    shift
    valgrind --tool=callgrind --demangle=no --callgrind-out-file="$WORK/$name.cg" \
        "$@" > /dev/null 2> "$WORK/$name.log" || { cat "$WORK/$name.log" >&2; exit 1; }
    # A function is named where its number is first used, as `fn=(1) name` or `cfn=(1) name`.
    sed -n -E "s/^c?fn=\([0-9]+\) (_R[^']+).*/\1/p" "$WORK/$name.cg" | sort -u
}

link() {
    cargo rustc --release "$@" \
        -C link-arg="-Wl,--symbol-ordering-file=$ORDER" -C link-arg=-Wl,--no-warn-symbol-ordering
}

# Symbols are kept in the training program only, to name what runs. The flag is for its last step
# alone: a profile setting would change the names of the engine's symbols.
cargo rustc --release -p acro-ecma --example pgo_train -- -C strip=none
TRAIN="$TARGET/release/examples/pgo_train"

"$TRAIN" 1 --list > "$WORK/workloads"
while read -r name; do
    functions_of "$name" "$TRAIN" 1 "$name"
done < "$WORK/workloads" | sort | uniq -c | sort -k1,1nr -k2 | awk '{print $2}' > "$ORDER"
[[ -s "$ORDER" ]] || { echo "no functions were recorded" >&2; exit 1; }

RUN="${ACRO_LAYOUT_RUN:-}"
if [[ $# -eq 0 ]]; then
    set -- -p acro-ecma --example cell_acro
    echo undefined > "$WORK/idle.js"
    RUN="examples/cell_acro $WORK/idle.js 0"
fi
if [[ -n "$RUN" ]]; then
    link "$@" -- -C strip=none
    read -r -a RUN <<< "$RUN"
    functions_of start "$TARGET/release/${RUN[0]}" "${RUN[@]:1}" > "$WORK/start"
    grep -vxFf "$ORDER" "$WORK/start" >> "$ORDER" || true
fi
echo "$(wc -l < "$ORDER") functions ordered: $ORDER"
link "$@" --
echo "Programs: $TARGET/release"
