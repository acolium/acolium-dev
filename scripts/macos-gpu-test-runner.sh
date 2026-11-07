#!/bin/sh

# AppKit scans the executable directory while initializing the main bundle.
case ${1##*/} in
    acro_gpu_wgpu-*) ;;
    *) exec "$@" ;;
esac

test_binary=$1
shift
test_dir=$(mktemp -d "${TMPDIR:-/tmp}/acro-gpu-test.XXXXXXXX") || exec "$test_binary" "$@"
trap 'rm -rf "$test_dir"' EXIT
test_copy=$test_dir/${test_binary##*/}
if ln "$test_binary" "$test_copy" 2>/dev/null || cp "$test_binary" "$test_copy"; then
    "$test_copy" "$@"
else
    "$test_binary" "$@"
fi
status=$?
exit "$status"
