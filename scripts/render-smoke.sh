#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
./scripts/assert-no-ci.sh

actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-render-smoke.XXXXXX")
gap_actual=$(mktemp "${TMPDIR:-/tmp}/acrolium-flex-gap-render-smoke.XXXXXX")
trap 'rm -f "$actual" "$gap_actual"' EXIT HUP INT TERM
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/basic.html --dump >"$actual"
diff -u tests/fixtures/basic.trace "$actual"
cargo run --quiet -p acro-engine --example trace_html -- tests/fixtures/flex-gap-percent.html --dump >"$gap_actual"
diff -u tests/fixtures/flex-gap-percent.trace "$gap_actual"
printf 'render traces match fixtures\n'
