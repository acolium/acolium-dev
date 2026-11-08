#!/usr/bin/env bash
# Acro-ECMA PR #19 A38 full source, semantic regression and parity gate.
# The production QuickJS-NG backend and default release profile stay unchanged.
set -euo pipefail

ACRO_A38_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ACRO_A38_ROOT"
command -v cargo >/dev/null || { echo "cargo is required" >&2; exit 1; }
mkdir -p target

cargo fmt -p acro-ecma -- --check
cargo check -p acro-ecma --all-targets
# A37's complete gate exposed four previously uncovered language cases.
cargo test -p acro-ecma --test language
cargo test -p acro-ecma --test async_generator_completion_atomicity
cargo test -p acro-ecma --test shape_family_named_reads
cargo test -p acro-ecma --all-targets

cargo run --release -p acro-ecma --example parity_bench -- \
    --samples 11 \
    --profile-phases \
    --no-open \
    --output target/acro-a38.html

echo "A38 gate completed. Report: target/acro-a38.html"
echo "Expected selection: 170 differential + 11 named workloads = 181."
echo "Attach the report and full terminal output for final review."
