#!/usr/bin/env bash
# Summarize the Test262 ledger without altering its strict pass/fail status.
set -euo pipefail

LEDGER="${1:-target/acro-es2026-gate/test262-ledger.tsv}"
if [[ ! -f "$LEDGER" ]]; then
  printf 'No Test262 ledger at %s\n' "$LEDGER" >&2
  exit 2
fi

awk -F '\t' '
  NR == 1 {
    if ($1 != "path" || $2 != "oracle" || $3 != "acro" || $4 != "modes" || $5 != "detail") exit 2
    next
  }
  {
    total++
    if ($3 == "pass") pass++
    else if ($3 == "fail") fail++
    else if ($3 == "skip") skip++
    else invalid++
    if ($2 == "pass" && $3 == "fail") parity++
    if ($2 == "fail" && $3 == "fail") both++
    if ($2 == "fail" && $3 == "pass") acro_only++
    if ($3 == "fail" && index($5, "$262") > 0) host_refs++
  }
  END {
    printf "total=%d pass=%d fail=%d skip=%d invalid=%d\n", total, pass, fail, skip, invalid
    printf "oracle_pass_acro_fail=%d both_fail=%d oracle_fail_acro_pass=%d\n", parity, both, acro_only
    printf "failed_cases_mentioning_$262=%d (a harness signal, not a blanket exclusion)\n", host_refs
    if (total == 0 || invalid) exit 1
  }
' "$LEDGER"

printf '\nacro_fail\toracle_pass_acro_fail\tboth_fail\tacro_skip\tarea\n'
awk -F '\t' '
  NR == 1 { next }
  {
    count = split($1, parts, "/")
    if (count < 4 || parts[1] != "test") next
    area = parts[2] "/" parts[3] "/" parts[4]
    if ($3 == "fail") {
      fails[area]++
      if ($2 == "pass") parity[area]++
      if ($2 == "fail") both[area]++
    }
    if ($3 == "skip") skips[area]++
    names[area] = 1
  }
  END {
    for (area in names)
      if (fails[area] || skips[area])
        printf "%d\t%d\t%d\t%d\t%s\n", fails[area], parity[area], both[area], skips[area], area
  }
' "$LEDGER" | LC_ALL=C sort -t $'\t' -k1,1nr -k2,2nr
