#!/usr/bin/env bash
# Compare Acro-ECMA Test262 progress against an optional previous ledger.
# Read-only apart from target/ reports; never checks out a branch or triggers CI.
set -euo pipefail

ACRO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ACRO_ROOT"

EXPECTED_BRANCH="acro-ecma/engine-2026-11"
PINNED_TEST262="1ad4043dde692c50c4fe9da7501784ff1526f403"
TEST262_DIR="${ACRO_TEST262_DIR:-target/test262}"
REPORT_DIR="${ACRO_TEST262_REPORT_DIR:-target/acro-test262-progress}"
BASELINE=""
FULL=0
declare -a SUBSETS=()

usage() {
  printf '%s\n' \
    'Usage: bash scripts/acro-ecma-test262-progress.sh [options]' \
    '  --test262 DIR       Pinned Test262 checkout (default target/test262)' \
    '  --report-dir DIR    New output directory (default target/acro-test262-progress)' \
    '  --baseline FILE    Compare against an existing test262-ledger.tsv' \
    '  --subset DIR       Repeat to test only selected test/ subtrees' \
    '  --full             Run the entire test/ subtree' \
    '  --help             Show this help' \
    '' \
    'Always reports failures; fails only on malformed/missing input, runner' \
    'errors, incomplete required coverage or a regression from baseline.' \
    'The strict zero-failure release gate is scripts/acro-ecma-es2026.sh.'
}

while (( $# )); do
  case "$1" in
    --test262|--report-dir|--baseline|--subset)
      if (( $# < 2 )); then printf 'Missing value for %s\n' "$1" >&2; exit 2; fi
      case "$1" in
        --test262) TEST262_DIR="$2" ;;
        --report-dir) REPORT_DIR="$2" ;;
        --baseline) BASELINE="$2" ;;
        --subset) SUBSETS+=("$2") ;;
      esac
      shift 2 ;;
    --full) FULL=1; shift ;;
    --help|-h) usage; exit 0 ;;
    *) printf 'Unknown option: %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

for tool in git cargo awk; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    printf 'Required tool missing: %s\n' "$tool" >&2
    exit 2
  fi
done

actual_branch="$(git branch --show-current)"
if [[ "$actual_branch" != "$EXPECTED_BRANCH" ]]; then
  printf 'Refusing to run on branch %s; expected %s (no checkout performed).\n' \
    "$actual_branch" "$EXPECTED_BRANCH" >&2
  exit 2
fi
if (( FULL && ${#SUBSETS[@]} )); then
  printf '%s\n' '--full and --subset cannot be used together.' >&2
  exit 2
fi
if [[ ! -f "$TEST262_DIR/harness/assert.js" ]] ||
   [[ ! -e "$TEST262_DIR/.git" ]]; then
  printf 'Pinned Test262 checkout not found at %s\n' "$TEST262_DIR" >&2
  exit 2
fi
actual_rev="$(git -C "$TEST262_DIR" rev-parse HEAD)"
if [[ "$actual_rev" != "$PINNED_TEST262" ]]; then
  printf 'Test262 revision %s does not match pinned %s\n' \
    "$actual_rev" "$PINNED_TEST262" >&2
  exit 2
fi
if [[ -n "$(git -C "$TEST262_DIR" status --porcelain -- harness test)" ]]; then
  printf 'Test262 checkout %s has local changes under harness/ or test/.\n' "$TEST262_DIR" >&2
  exit 2
fi
if [[ -n "$BASELINE" && ! -f "$BASELINE" ]]; then
  printf 'Baseline ledger missing: %s\n' "$BASELINE" >&2
  exit 2
fi
if [[ -n "$BASELINE" && "$BASELINE" == "$REPORT_DIR/test262-ledger.tsv" ]]; then
  printf 'Baseline must not be overwritten by the new report.\n' >&2
  exit 2
fi

if (( FULL )); then
  SUBSETS=(test)
elif (( ${#SUBSETS[@]} == 0 )); then
  # Match the ES2026 handover gate's scope for comparable historical counts.
  SUBSETS=(
    test/built-ins/Uint8Array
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

mkdir -p "$REPORT_DIR"
ledger="$REPORT_DIR/test262-ledger.tsv"
missing="$REPORT_DIR/test262-missing-subsets.txt"
: > "$missing"
args=(--test262 "$TEST262_DIR")
for subset in "${SUBSETS[@]}"; do
  if [[ ! -d "$TEST262_DIR/$subset" ]]; then
    printf '%s\n' "$subset" >> "$missing"
    printf 'Missing required Test262 subset: %s\n' "$subset" >&2
  else
    args+=(--subset "$subset")
  fi
done
if [[ -s "$missing" ]]; then
  printf 'Coverage incomplete. See %s\n' "$missing" >&2
  exit 2
fi
args+=(--ledger "$ledger")
{
  printf 'branch=%s\n' "$actual_branch"
  printf 'head=%s\n' "$(git rev-parse HEAD)"
  printf 'test262_sha=%s\n' "$actual_rev"
  printf 'time_utc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf 'cargo=%s\n' "$(cargo --version)"
  printf 'scope=%s\n' "${SUBSETS[*]}"
} > "$REPORT_DIR/provenance.txt"

printf 'Running pinned Test262; ledger: %s\n' "$ledger"
cargo run --release -p acro-ecma --example test262 -- "${args[@]}"

awk -F '\t' '
  NR == 1 { if ($1 != "path" || $2 != "oracle" || $3 != "acro" || $4 != "modes") exit 2; next }
  {
    total++
    if ($3 == "pass") pass++
    else if ($3 == "fail") fail++
    else if ($3 == "skip") skip++
    else invalid++
    if ($2 == "pass" && $3 == "fail") oracle_parity_gaps++
    # Each mode is "name=oracle/acro" with an optional "+retry"; a file-level verdict can hide
    # a mode where the oracle passes and acro-ecma fails.
    count = split($4, modes, ";")
    for (i = 1; i <= count; i++) {
      split(modes[i], sides, "=")
      split(sides[2], verdicts, "/")
      sub(/\+retry$/, "", verdicts[2])
      if (verdicts[1] == "pass" && verdicts[2] != "pass") mode_parity_gaps++
      if (index(modes[i], "+retry")) retried++
    }
  }
  END {
    printf "total=%d pass=%d fail=%d skip=%d invalid=%d oracle_pass_acro_fail=%d\n", \
      total, pass, fail, skip, invalid, oracle_parity_gaps
    printf "mode_oracle_pass_acro_fail=%d modes_retried_with_large_limits=%d\n", \
      mode_parity_gaps, retried
    if (total == 0 || invalid) exit 2
  }
' "$ledger" | tee "$REPORT_DIR/test262-summary.txt"

if [[ -n "$BASELINE" ]]; then
  delta="$REPORT_DIR/test262-delta.tsv"
  awk -F '\t' '
    NR == FNR {
      if (FNR == 1) {
        if ($1 != "path" || $3 != "acro") exit 2
        next
      }
      previous[$1] = $3
      next
    }
    FNR == 1 {
      if ($1 != "path" || $3 != "acro") exit 2
      print "path\tbaseline\tcurrent"
      next
    }
    {
      seen[$1] = 1
      if (!($1 in previous)) { added++; next }
      compared++
      if (previous[$1] == "pass" && $3 != "pass") regressions++
      if (previous[$1] != "pass" && $3 == "pass") improvements++
      if (previous[$1] != $3) print $1 "\t" previous[$1] "\t" $3
    }
    END {
      # A baseline row missing from this run is a lost test, not a neutral omission.
      for (path in previous) {
        if (path in seen) continue
        removed++
        if (previous[path] == "pass") regressions++
        print path "\t" previous[path] "\tmissing"
      }
      printf "compared=%d improvements=%d regressions=%d new_paths=%d removed_paths=%d\n", \
        compared, improvements, regressions, added, removed > "/dev/stderr"
      if (regressions > 0 || removed > 0) exit 1
    }
  ' "$BASELINE" "$ledger" > "$delta"
  printf 'Delta ledger: %s\n' "$delta"
fi
printf 'Test262 progress report complete: %s\n' "$REPORT_DIR"
