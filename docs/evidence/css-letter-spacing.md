# CSS Text Level 3 `letter-spacing` evidence

## Implemented contract

Acrolium supports an inherited subset of CSS Text Level 3 `letter-spacing`. `normal` and unitless zero compute to no extra spacing. Finite signed CSS absolute lengths, standalone `em`/`rem`, and bounded `calc()` sums/differences containing absolute, `em` and `rem` terms are accepted. Calculations contain at most 20 terms. `em` resolves against the declaration element's final font size and `rem` against the root's final computed font size; values resolve to pixels before inheritance. Resolved values from -4096px through 4096px are accepted. Unsupported and out-of-range values are ignored, preserving the inherited value.

For supported text segments, tracking is applied between adjacent shaped cluster groups with matching direction. Zero-width format characters are ignored when finding adjacent groups. The macOS shaping path disables optional ligatures for nonzero tracking while preserving required shaping clusters and separates tracked shaping cache entries. Where shaped output is unavailable, the fallback path adjusts the measured width and painting carries that spacing. Negative spacing is clamped against the preceding group's carrier advance so it cannot make that advance negative. There is no additional gap at a planned line's start or end. Adjusted advances are used by line planning and paint/hit/caret/selection geometry; plain-text copy remains the source text.

The CSS Text Module defines tracking between typographic character units and includes requirements beyond this implementation. Acrolium's shaped cluster groups are a bounded approximation. Across adjacent LTR inline/style runs, Acrolium applies the average of the adjacent computed values when no whitespace, atomic inline or line break intervenes. RTL cross-inline boundaries are suppressed because current inline flow placement is left-to-right and does not expose a visually ordered RTL run boundary; within-run RTL tracking remains supported. Opposite-direction boundaries, shaping across element edges, script-specific typographic tailoring, cursive elongation/compression, percentages and calc forms outside the bounded absolute/`em`/`rem` sum/difference subset, vertical writing, and tracking in editable input/textarea values and placeholders remain unsupported. Broader font-feature interactions and external-browser interoperability are also unverified. This is not full CSS Text conformance.

## Verification

- Style tests cover initial `normal`, inheritance, unitless zero, signed absolute/`em`/`rem` lengths, bounded mixed-unit `calc()` sums/differences, final font-size and root-font resolution, computed-pixel inheritance, both resolved bounds, explicit reset, cascade importance, and invalid/overflow fallback.
- Shaping/layout tests cover positive and negative tracking, optional-ligature suppression/cache separation, required-cluster preservation, zero-width format controls, zero-advance carriers, line-edge suppression, wrapping, fallback and shaped advances, and suppression of RTL cross-inline spacing. Scene coverage checks link activation in a relative-spacing gap.
- Paint and interaction tests confirm tracked spacing reaches text and link hit regions, pointer-to-caret mapping inside a shaped gap, and selection source-range geometry on both sides of that gap. Copy text remains unchanged.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matches the relative `em`, `rem` and mixed-unit `calc()` fixture trace and all existing render fixtures.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passes workspace checks, workspace and example unit/doc tests, strict Clippy and local policy gates. The live-network HTTPS test remains ignored by design.
- The focused `letter_spacing` tests pass in style, layout, scene and interaction. `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and the no-hosted-CI guard pass.
- A native demo launch was attempted, but the CUA app-accessibility bridge timed out; no native pointer/caret capture or physical input was observed. Browser interoperability was not tested.

## Memory and performance observations

The earlier measured Apple arm64 `flex_layout` report gave `ComputedStyle` as 332 bytes and `TextFragment` as 112 bytes before inline-boundary metadata. The boundary adds one `f32` to `TextFragment` and `TextHitRegion`; current record sizes have not been remeasured. Each field adds four bytes of payload, up to 256 KiB per collection at 65,536 records, excluding vector spare capacity and allocator metadata. The flow carries one optional tail record and adds no per-character retained state.

The reused-scratch `line_planner` benchmark's 64 KiB synthetic Latin case compared no tracking with 0.1 tracking. It reported 2.715 ms and 1.585 MB retained planner scratch without tracking, and 3.551 ms and 1.847 MB with tracking; the respective runs emitted 735 and 902 lines. This is different output work in a synthetic fixture, not a matched before/after or real-page latency comparison.

For 65,535 gaps, the benchmark's lower-bound workspace grows by 1,048,560 bytes: 12 bytes per pass-scoped `LetterSpacingMetric` plus a four-byte planner prefix entry per gap. The prefix is reusable, trimmable planner scratch; it is not retained per-character document or scene state. The values do not measure allocator overhead, process RSS, cross-platform behavior or general browsing performance.

## Specification reference

The [W3C CSS Text Module Level 3 `letter-spacing` property](https://www.w3.org/TR/css-text-3/#letter-spacing-property) defines inherited `normal | <length>` tracking between typographic character units, with no spacing at line edges and additional handling for invisible formatting characters, optional ligatures, bidirectional text and cursive scripts. Acrolium implements only the bounded subset described above.
