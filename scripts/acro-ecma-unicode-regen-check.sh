#!/usr/bin/env bash
# Regenerate Acro-ECMA's generated Unicode tables, check that each one reproduces the checked-in
# file after formatting, and that the crate still compiles. Local only; never triggers CI.
#
#   scripts/acro-ecma-unicode-regen-check.sh [UNICODE_PACKAGE_DIR]
#
# The property and case tables need a Node.js whose Unicode version matches their headers; the
# normalization tables need a Python ($PYTHON, default python3) whose unicodedata2 or unicodedata
# version matches theirs; see scripts/generate-normalization-data.py. The string
# property and segmentation tables are checked only when the extracted @unicode/unicode-17.0.0 package directory
# is given (see scripts/generate-unicode-sequences.mjs and scripts/generate-segmentation-data.mjs). Checked-in files are restored afterwards;
# regenerated copies that differ are kept under target/unicode-regen/.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
SRC=crates/acro-ecma/src
OUT=target/unicode-regen
PACKAGE="${1:-}"
PYTHON="${PYTHON:-python3}"

files=("$SRC/tables/unicode_property_data.rs" "$SRC/tables/unicode_case_data.rs" "$SRC/tables/normalization_data.rs")
if [[ -n "$PACKAGE" ]]; then
  files+=("$SRC/tables/unicode_sequence_data.rs" "$SRC/intl/segment_data.rs")
fi
if ! git diff --quiet -- "${files[@]}"; then
  printf 'Generated Unicode files have local changes; commit or stash them first.\n' >&2
  exit 2
fi

header_version() {
  sed -n '1,3p' "$1" | grep -Eo '[0-9]+\.[0-9]+(\.[0-9]+)?' | head -n 1
}
node_unicode="$(node -p 'process.versions.unicode')"
python_unicode="$("$PYTHON" -c 'try:
    import unicodedata2 as unicodedata
except ImportError:
    import unicodedata
print(unicodedata.unidata_version)')"
property_version="$(header_version "$SRC/tables/unicode_property_data.rs")"
case_version="$(header_version "$SRC/tables/unicode_case_data.rs")"
normalization_version="$(header_version "$SRC/tables/normalization_data.rs")"
printf 'Node.js Unicode %s (tables %s); Python Unicode %s (tables %s)\n' \
  "$node_unicode" "$property_version" "$python_unicode" "$normalization_version"
if [[ "$node_unicode" != "$property_version" || "$node_unicode" != "$case_version" \
  || "$python_unicode" != "$normalization_version" ]]; then
  printf 'Generator Unicode versions do not match the checked-in tables.\n' >&2
  exit 2
fi

restore() { git checkout -- "${files[@]}"; }
trap restore EXIT

node scripts/generate-unicode-properties.js
node scripts/generate-unicode-case.js
"$PYTHON" scripts/generate-normalization-data.py
if [[ -n "$PACKAGE" ]]; then
  node scripts/generate-unicode-sequences.mjs "$PACKAGE"
  node scripts/generate-segmentation-data.mjs "$PACKAGE"
fi
cargo fmt -p acro-ecma

status=0
mkdir -p "$OUT"
for file in "${files[@]}"; do
  if ! git diff --quiet -- "$file"; then
    cp "$file" "$OUT/"
    printf 'Regenerated %s differs from the checked-in file; copy in %s/\n' "$file" "$OUT" >&2
    status=1
  fi
done
cargo check -q -p acro-ecma
if (( status == 0 )); then
  printf 'Generated Unicode tables reproduce the checked-in files.\n'
fi
exit "$status"
