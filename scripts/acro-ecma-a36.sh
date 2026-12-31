#!/usr/bin/env bash
# Final Acro-ECMA PR #19 source/benchmark gate (macOS or Linux Rust host).
# Keeps failures visible and never modifies the production QuickJS-NG default.
set -euo pipefail

ACRO_A36_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ACRO_A36_ROOT"
command -v cargo >/dev/null || { echo "cargo is required" >&2; exit 1; }
mkdir -p target

cargo fmt -p acro-ecma -- --check
cargo check -p acro-ecma --all-targets
cargo test -p acro-ecma --lib
cargo test -p acro-ecma --test simple_frame_fastpath
cargo test -p acro-ecma --test quickening_superinstructions
cargo test -p acro-ecma --test closure_environment_retention
cargo test -p acro-ecma --test weak_gc
cargo test -p acro-ecma --test regexp_cache_reuse
cargo test -p acro-ecma --test workloads
cargo test -p acro-ecma --example parity_bench

cargo run --release -p acro-ecma --example parity_bench -- \
    --samples 11 \
    --profile-phases \
    --no-open \
    --output target/acro-a36.html

echo "A36 gate completed. Report: target/acro-a36.html"
echo "Expected selection: 170 differential + 11 named workloads = 181."
echo "Attach the report and terminal output for source/performance follow-up."
