#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
./scripts/assert-no-ci.sh

actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-render-smoke.XXXXXX")
trap 'rm -f "$actual"' EXIT HUP INT TERM
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/basic.html --dump >"$actual"
diff -u tests/fixtures/basic.trace "$actual"
printf 'render trace matches fixture\n'
