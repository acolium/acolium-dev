#!/usr/bin/env bash
# Runs the robustness checks of acro-ecma: scripts made at random from others, with overflow checks
# and debug assertions, while collections are forced or allocations are refused. A panic, an abort,
# an `EvalError::Internal` or a script that outlives its limits is a finding, and is saved.
#
#   scripts/acro-ecma-stress.sh plain  SEED CASES   ordinary limits
#   scripts/acro-ecma-stress.sh gc     SEED CASES   a collection at every safepoint after an allocation
#   scripts/acro-ecma-stress.sh memory SEED CASES   every allocation of 512 KiB or more is refused above
#                                                   ALLOC_FAIL_ABOVE bytes (10 MB) in the script's thread
#
# CORPUS names a folder of scripts to take parts from (the Test262 checkout). `gc` takes
# ACRO_GC_EVERY=N for a collection at every Nth safepoint only.
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:?plain, gc or memory}
seed=${2:-1}
cases=${3:-3000}
corpus=${CORPUS:-target/test262}
target=${CARGO_TARGET_DIR:-target}
out=$target/acro-ecma-stress
mkdir -p "$out"

environment=()
if [[ $mode == gc ]]; then
    # Its own folder, since the flag changes every crate.
    export RUSTFLAGS="${RUSTFLAGS:-} --cfg acro_gc_stress" CARGO_TARGET_DIR=$target/acro-gc-stress
    target=$CARGO_TARGET_DIR
elif [[ $mode == memory ]]; then
    "${CC:-cc}" -O2 -shared -fPIC -o "$out/fail.so" scripts/acro-ecma-alloc-fail.c -ldl
    environment=(
        LD_PRELOAD="$out/fail.so"
        ALLOC_FAIL_THREAD=script
        ALLOC_FAIL_BYTES="${ALLOC_FAIL_BYTES:-524288}"
        ALLOC_FAIL_ABOVE="${ALLOC_FAIL_ABOVE:-10000000}"
        ALLOC_THREAD_BYTES="${ALLOC_THREAD_BYTES:-250000000}"
    )
elif [[ $mode != plain ]]; then
    echo "unknown mode: $mode" >&2
    exit 2
fi

cargo build --quiet --profile audit -p acro-ecma --example stress
env "${environment[@]}" "$target/audit/examples/stress" \
    --corpus "$corpus/test" --corpus "$corpus/harness" \
    --save "$out" --seed "$seed" --cases "$cases"
