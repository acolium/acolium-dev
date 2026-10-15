#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
if [ -d "$root/.github/workflows" ]; then
    echo "error: hosted CI is intentionally disabled; remove .github/workflows" >&2
    exit 1
fi

echo "no hosted CI configuration present"
