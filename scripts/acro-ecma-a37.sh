#!/usr/bin/env bash
# Acro-ECMA PR #19 A37 source, all-target regression and parity gate.
# Run from a local Rust host on the existing PR branch; no production switch.
set -euo pipefail

ACRO_A37_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ACRO_A37_ROOT"
command -v cargo >/dev/null || { echo "cargo is required" >&2; exit 1; }
mkdir -p target

cargo fmt -p acro-ecma -- --check
cargo check -p acro-ecma --all-targets
# A36's shorter targeted gate missed two previously unexercised tests.
# Keep the explicit regressions next to the complete all-target gate.
cargo test -p acro-ecma --test async_generator_completion_atomicity
cargo test -p acro-ecma --test shape_family_named_reads
cargo test -p acro-ecma --all-targets

cargo run --release -p acro-ecma --example parity_bench -- \
    --samples 11 \
    --profile-phases \
    --no-open \
    --output target/acro-a37.html

echo "A37 gate completed. Report: target/acro-a37.html"
echo "Expected selection: 170 differential + 11 named workloads = 181."
echo "Attach the report and terminal output for source/performance follow-up."
