#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"

./scripts/assert-no-ci.sh

if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo is required for Rust verification" >&2
    exit 1
fi

cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo test --workspace
cargo test --workspace --examples
cargo clippy --workspace --all-targets -- -D warnings
