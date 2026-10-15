#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
./scripts/assert-no-ci.sh
cargo run -p acro-engine --example trace_html -- tests/fixtures/basic.html
