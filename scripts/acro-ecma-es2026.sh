#!/usr/bin/env bash
# Source and conformance handover gate for Acro-ECMA PR #19.
# This script does not switch branches, push commits, or trigger hosted CI.
set -euo pipefail

ACRO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ACRO_ROOT"

EXPECTED_BRANCH="acro-ecma/engine-2026-11"
TEST262_DIR="${ACRO_TEST262_DIR:-target/test262}"
REPORT_DIR="${ACRO_ES2026_REPORT_DIR:-target/acro-es2026-gate}"
PINNED_TEST262="1ad4043dde692c50c4fe9da7501784ff1526f403"
DO_TEST262=1
FULL_TEST262=0
DO_BENCHMARK=0

usage() {
  printf '%s\n' \
    'Usage: bash scripts/acro-ecma-es2026.sh [options]' \
    '  --no-test262         Run formatting, compilation, tests and lint only.' \
    '  --test262 DIR         Use a pinned Test262 checkout (default target/test262).' \
    '  --full-test262        Examine the entire Test262 test/ tree.' \
    '  --with-benchmark      Generate the A39 comparison HTML after the gates.' \
    '  --report-dir DIR      Store machine-readable results in DIR.' \
    '  --help                Show this help.' \
    '' \
    'The Test262 gate intentionally fails on any ACRO failure or skip.' \
    'This is a release-readiness gate, not a claim that PR #19 already passes.'
}

while (( $# )); do
  case "$1" in
    --no-test262) DO_TEST262=0; shift ;;
    --test262|--report-dir)
      if (( $# < 2 )); then printf 'Missing value for %s\n' "$1" >&2; exit 2; fi
      if [[ "$1" == --test262 ]]; then TEST262_DIR="$2"; else REPORT_DIR="$2"; fi
      shift 2 ;;
    --full-test262) FULL_TEST262=1; shift ;;
    --with-benchmark) DO_BENCHMARK=1; shift ;;
    --help|-h) usage; exit 0 ;;
    *) printf 'Unknown option: %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

for tool in git cargo rustc; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    printf 'Required tool missing: %s\n' "$tool" >&2
    exit 2
  fi
done

actual_branch="$(git branch --show-current)"
if [[ "$actual_branch" != "$EXPECTED_BRANCH" ]]; then
  printf 'Refusing to run on branch %s (expected %s); no checkout performed.\n' \
    "$actual_branch" "$EXPECTED_BRANCH" >&2
  exit 2
fi

mkdir -p "$REPORT_DIR"
{
  printf 'branch=%s\n' "$actual_branch"
  printf 'head=%s\n' "$(git rev-parse HEAD)"
  printf 'time_utc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf 'rustc=%s\n' "$(rustc --version)"
  printf 'cargo=%s\n' "$(cargo --version)"
  printf 'test262=%s\n' "$TEST262_DIR"
  printf 'test262_full=%s\n' "$FULL_TEST262"
} > "$REPORT_DIR/provenance.txt"

run() { printf '\n>>> %s\n' "$*"; "$@"; }
run cargo fmt -p acro-ecma -- --check
run cargo check -p acro-ecma --all-targets

for test_name in uint8_coding float16 set_mutation reflect_get_receiver iterator_close_throw typed_array_resize_locale typed_array_resize_coercion typed_array_receiver_set typed_array_constructor_resizable typed_array_abstract_with typed_array_iterator_validation data_view_newtarget error_stack_accessor arguments_iterator numeric_bigint_early_error mapped_arguments_descriptors typed_array_custom_constructor strict_directive_prologue destructure_numeric_properties array_rest_memory default_parameter_arguments; do
  if [[ -f "crates/acro-ecma/tests/$test_name.rs" ]]; then
    run cargo test -p acro-ecma --test "$test_name"
  fi
done

run cargo test -p acro-ecma --all-targets
run cargo clippy -p acro-ecma --all-targets -- -D warnings
if [[ -f scripts/assert-no-ci.sh ]]; then run bash scripts/assert-no-ci.sh; fi

if (( DO_TEST262 )); then
  if [[ ! -f "$TEST262_DIR/harness/assert.js" ]]; then
    printf 'No Test262 checkout at %s (pass --test262 DIR or --no-test262).\n' \
      "$TEST262_DIR" >&2
    exit 2
  fi
  if [[ -e "$TEST262_DIR/.git" ]]; then
    actual_rev="$(git -C "$TEST262_DIR" rev-parse HEAD)"
    printf 'test262_sha=%s\n' "$actual_rev" >> "$REPORT_DIR/provenance.txt"
    if [[ "$actual_rev" != "$PINNED_TEST262" ]]; then
      printf 'Test262 revision mismatch: %s, expected %s\n' \
        "$actual_rev" "$PINNED_TEST262" >&2
      exit 2
    fi
    if [[ -n "$(git -C "$TEST262_DIR" status --porcelain -- harness test)" ]]; then
      printf 'Test262 checkout %s has local changes under harness/ or test/.\n' "$TEST262_DIR" >&2
      exit 2
    fi
  else
    printf 'Test262 checkout needs a .git directory to verify its pinned revision.\n' >&2
    exit 2
  fi

  if (( FULL_TEST262 )); then
    subsets=(test)
  else
    subsets=(
      test/built-ins/Uint8Array
      # Float16Array is covered by the generic typed-array constructor suites,
      # plus DataView/Math below; Test262 has no Float16Array root directory.
      test/built-ins/TypedArray
      test/built-ins/TypedArrayConstructors
      test/built-ins/DataView
      test/built-ins/Array/fromAsync
      test/built-ins/Error
      test/built-ins/Math
      test/built-ins/Iterator
      test/built-ins/JSON
      test/built-ins/Map
      test/built-ins/WeakMap
      test/built-ins/Atomics
      test/built-ins/RegExp
      test/language
    )
  fi
  test262_args=(--test262 "$TEST262_DIR")
  missing_subsets="$REPORT_DIR/test262-missing-subsets.txt"
  : > "$missing_subsets"
  found_subsets=0
  for subset in "${subsets[@]}"; do
    if [[ ! -d "$TEST262_DIR/$subset" ]]; then
      printf '%s\n' "$subset" >> "$missing_subsets"
      printf 'Missing Test262 subset (recording coverage gap): %s\n' "$subset" >&2
      continue
    fi
    test262_args+=(--subset "$subset")
    found_subsets=$((found_subsets + 1))
  done
  if (( found_subsets == 0 )); then
    printf 'No Test262 subsets available; see %s\n' "$missing_subsets" >&2
    exit 2
  fi
  test262_args+=(--ledger "$REPORT_DIR/test262-ledger.tsv")
  run cargo run --release -p acro-ecma --example test262 -- "${test262_args[@]}"

  # An oracle may itself fail cases. Count any ACRO non-pass independently.
  test262_gate_ok=1
  if ! awk -F '\t' '
    NR == 1 { if ($1 != "path" || $3 != "acro") exit 2; next }
    { total++; if ($3 == "pass") pass++; else if ($3 == "fail") fail++; else if ($3 == "skip") skip++; else invalid++ }
    END {
      printf "total=%d pass=%d fail=%d skip=%d invalid=%d\n", total, pass, fail, skip, invalid
      if (total == 0 || fail || skip || invalid) exit 1
    }
  ' "$REPORT_DIR/test262-ledger.tsv" | tee "$REPORT_DIR/test262-summary.txt"; then
    test262_gate_ok=0
  fi
  if [[ -s "$missing_subsets" ]]; then
    printf 'Test262 coverage incomplete: unavailable subsets listed in %s\n' "$missing_subsets" >&2
    test262_gate_ok=0
  fi
  if (( ! test262_gate_ok )); then
    printf 'Test262 release gate failed; ledger and coverage reports are retained.\n' >&2
    exit 1
  fi
fi

if (( DO_BENCHMARK )); then
  run cargo run --release -p acro-ecma --example parity_bench -- \
    --samples 11 --profile-phases --no-open \
    --output "$REPORT_DIR/acro-a39-es2026.html"
fi

printf '\nES2026 gate passed. Evidence: %s\n' "$REPORT_DIR"
