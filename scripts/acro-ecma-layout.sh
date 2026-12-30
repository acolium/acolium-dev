#!/usr/bin/env bash
# Opt-in: links a program so that the engine functions that ordinary scripts run are next to each
# other. The kernel maps 64 KB of a program around each place that is first touched, so functions
# that are far apart keep most of the program in memory. The code itself does not change.
#
#   scripts/acro-ecma-layout.sh                     # builds the example cell_acro
#   scripts/acro-ecma-layout.sh -p CRATE --bin NAME # builds another program of the workspace
#
# The order comes from running examples/pgo_train under valgrind, never from the benchmarks. It
# names symbols of this compiler and these flags, so it is made anew for each build. Needs
# valgrind, and a linker that takes --symbol-ordering-file (LLD, the default of rustc on x86-64
# Linux).
set -euo pipefail

cd "$(dirname "$0")/.."
command -v valgrind >/dev/null || { echo "valgrind is required" >&2; exit 1; }
TARGET="${CARGO_TARGET_DIR:-target}/acro-layout"
mkdir -p "$TARGET"
WORK="$(mktemp -d "$TARGET/order.XXXXXX")"

# Symbols are kept in the training program only, to name what runs. The flag is for its last step
# alone: a profile setting would change the names of the engine's symbols.
CARGO_TARGET_DIR="$TARGET" cargo rustc --release -p acro-ecma --example pgo_train -- -C strip=none
TRAIN="$TARGET/release/examples/pgo_train"

"$TRAIN" 1 --list > "$WORK/workloads"
while read -r name; do
    valgrind --tool=callgrind --demangle=no --callgrind-out-file="$WORK/$name.cg" \
        "$TRAIN" 1 "$name" > /dev/null 2> "$WORK/$name.log" \
        || { cat "$WORK/$name.log" >&2; exit 1; }
    # A function is named where its number is first used, as `fn=(1) name` or `cfn=(1) name`.
    sed -n -E "s/^c?fn=\([0-9]+\) (_R[^']+).*/\1/p" "$WORK/$name.cg" | sort -u
done < "$WORK/workloads" | sort | uniq -c | sort -k1,1nr -k2 | awk '{print $2}' > "$WORK/order"
[[ -s "$WORK/order" ]] || { echo "no functions were recorded" >&2; exit 1; }
echo "$(wc -l < "$WORK/order") functions ordered: $WORK/order"

if [[ $# -eq 0 ]]; then
    set -- -p acro-ecma --example cell_acro
fi
CARGO_TARGET_DIR="$TARGET" cargo rustc --release "$@" -- \
    -C link-arg="-Wl,--symbol-ordering-file=$(realpath "$WORK/order")" \
    -C link-arg=-Wl,--no-warn-symbol-ordering
echo "Programs: $TARGET/release"
