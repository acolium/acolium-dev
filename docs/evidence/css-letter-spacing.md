# CSS Text Level 3 `letter-spacing` evidence

## Implemented contract

Acrolium supports an inherited subset of CSS Text Level 3 `letter-spacing`. `normal` and unitless zero compute to no extra spacing. Finite signed pixel lengths from -4096px through 4096px are accepted; unsupported and out-of-range values are ignored, preserving the inherited value.

For supported text segments, tracking is applied between adjacent shaped cluster groups with matching direction. Zero-width format characters are ignored when finding adjacent groups. The macOS shaping path disables optional ligatures for nonzero tracking while preserving required shaping clusters and separates tracked shaping cache entries. Where shaped output is unavailable, the fallback path adjusts the measured width and painting carries that spacing. Negative spacing is clamped against the preceding group's carrier advance so it cannot make that advance negative. There is no additional gap at a planned line's start or end. Adjusted advances are used by line planning and paint/hit/caret/selection geometry; plain-text copy remains the source text.

The CSS Text Module defines tracking between typographic character units and includes requirements beyond this implementation. Acrolium's shaped cluster groups are a bounded approximation, and the supported behavior does not implement spacing across inline/style or opposite-direction boundaries, script-specific typographic tailoring, cursive elongation/compression, relative or functional lengths, vertical writing, or tracking in editable input/textarea values and placeholders. Broader font-feature interactions and external-browser interoperability are also unverified. This is not full CSS Text conformance.

## Verification

- Style tests cover initial `normal`, inheritance, unitless zero, positive and negative pixel lengths, both accepted bounds, explicit reset, override, and rejection of percentage, relative, functional, non-finite and out-of-range values.
- Shaping/layout tests cover positive and negative tracking, optional-ligature suppression/cache separation, required-cluster preservation, zero-width format controls, zero-advance carriers, line-edge suppression, wrapping, and fallback and shaped advances.
- Interaction tests confirm the adjusted geometry reaches pointer hits, caret positions and selection ranges for fallback and shaped text. Copy text remains unchanged.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the default and explicit-spacing trace fixtures at implementation commit `cd035c7739503bc244d5da258d2a8dbdb9bb3d26`. Removing only the newly serialized `letter_spacing: 0.0` style fields from the default traces reproduced their prior fixtures; default trace geometry did not change.
- `LC_ALL=C RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed the full workspace, examples, strict Clippy and local policy gates at the implementation commit.
- Native pixel capture and physical pointer/caret interaction were not verified. The native smoke could not complete because the macOS desktop was locked. Browser interoperability was not tested.

## Memory and performance observations

On the measured Apple arm64 target, `flex_layout` reports `ComputedStyle` at 332 bytes and `TextFragment` at 112 bytes. Each carries one additional four-byte tracking field; across 65,536 records that is up to 256 KiB of record payload per collection, excluding vector spare capacity and allocator metadata.

The reused-scratch `line_planner` benchmark's 64 KiB synthetic Latin case compared no tracking with 0.1 tracking. It reported 2.715 ms and 1.585 MB retained planner scratch without tracking, and 3.551 ms and 1.847 MB with tracking; the respective runs emitted 735 and 902 lines. This is different output work in a synthetic fixture, not a matched before/after or real-page latency comparison.

For 65,535 gaps, the benchmark's lower-bound workspace grows by 1,048,560 bytes: 12 bytes per pass-scoped `LetterSpacingMetric` plus a four-byte planner prefix entry per gap. The prefix is reusable, trimmable planner scratch; it is not retained per-character document or scene state. The values do not measure allocator overhead, process RSS, cross-platform behavior or general browsing performance.

## Specification reference

The [W3C CSS Text Module Level 3 `letter-spacing` property](https://www.w3.org/TR/css-text-3/#letter-spacing-property) defines inherited `normal | <length>` tracking between typographic character units, with no spacing at line edges and additional handling for invisible formatting characters, optional ligatures, bidirectional text and cursive scripts. Acrolium implements only the bounded subset described above.
