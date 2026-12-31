#!/usr/bin/env bash
# Opt-in Rust/LLVM PGO experiment for the staged Acro-ECMA crate.
# This leaves the normal release profile, source files, and shipping runtime untouched.
set -euo pipefail

ACRO_PGO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ACRO_PGO_ROOT"
command -v cargo >/dev/null || { echo "cargo is required" >&2; exit 1; }
command -v rustc >/dev/null || { echo "rustc is required" >&2; exit 1; }

ACRO_PGO_TRIPLE="$(rustc -vV | awk '$1 == "host:" { print $2 }')"
if [[ -z "$ACRO_PGO_TRIPLE" ]]; then
    echo "Cannot determine rustc host target triple" >&2
    exit 1
fi
ACRO_PGO_LLVM="$(command -v llvm-profdata || true)"
if [[ -z "$ACRO_PGO_LLVM" ]]; then
    ACRO_PGO_LLVM="$(rustc --print sysroot)/lib/rustlib/$ACRO_PGO_TRIPLE/bin/llvm-profdata"
fi
if [[ ! -x "$ACRO_PGO_LLVM" ]]; then
    echo "llvm-profdata not found; run: rustup component add llvm-tools-preview" >&2
    exit 1
fi

# Create a new experiment directory for each run; never delete earlier data.
mkdir -p target
ACRO_PGO_RUN="$(mktemp -d "$ACRO_PGO_ROOT/target/acro-pgo.XXXXXX")"
ACRO_PGO_RAW="$ACRO_PGO_RUN/raw"
ACRO_PGO_DATA="$ACRO_PGO_RUN/merged.profdata"
ACRO_PGO_BASE_FLAGS="$(printenv RUSTFLAGS || true)"
mkdir -p "$ACRO_PGO_RAW"

echo "Acro PGO experiment: $ACRO_PGO_RUN"
echo "Toolchain target: $ACRO_PGO_TRIPLE"

# Baseline and trained binaries use the same source, target and ordinary flags.
CARGO_TARGET_DIR="$ACRO_PGO_RUN/baseline" \
  RUSTFLAGS="$ACRO_PGO_BASE_FLAGS" \
  cargo build --release --target "$ACRO_PGO_TRIPLE" \
    -p acro-ecma --example parity_bench

# Cargo's explicit --target isolates host build scripts from PGO RUSTFLAGS.
CARGO_TARGET_DIR="$ACRO_PGO_RUN/instrumented" \
  RUSTFLAGS="$ACRO_PGO_BASE_FLAGS -Cprofile-generate=$ACRO_PGO_RAW" \
  cargo build --release --target "$ACRO_PGO_TRIPLE" \
    -p acro-ecma --example pgo_train

"$ACRO_PGO_RUN/instrumented/$ACRO_PGO_TRIPLE/release/examples/pgo_train" 2

# A missing profile is a hard error: never silently build an untrained variant.
ACRO_PGO_FOUND="$(find "$ACRO_PGO_RAW" -type f -name '*.profraw' -print)"
if [[ -z "$ACRO_PGO_FOUND" ]]; then
    echo "PGO training produced no .profraw files" >&2
    exit 1
fi
"$ACRO_PGO_LLVM" merge -o "$ACRO_PGO_DATA" "$ACRO_PGO_RAW"

CARGO_TARGET_DIR="$ACRO_PGO_RUN/optimized" \
  RUSTFLAGS="$ACRO_PGO_BASE_FLAGS -Cprofile-use=$ACRO_PGO_DATA -Cllvm-args=-pgo-warn-missing-function" \
  cargo build --release --target "$ACRO_PGO_TRIPLE" \
    -p acro-ecma --example parity_bench

echo "PGO compilation complete. Keep results as separate A/B evidence."
echo "Baseline executable: $ACRO_PGO_RUN/baseline/$ACRO_PGO_TRIPLE/release/examples/parity_bench"
echo "PGO executable:      $ACRO_PGO_RUN/optimized/$ACRO_PGO_TRIPLE/release/examples/parity_bench"
echo "Profile:             $ACRO_PGO_DATA"
echo "Compare alternating runs with identical --samples, --profile-phases and limits."
