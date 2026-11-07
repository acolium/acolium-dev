# CSS Media Queries Level 3 `aspect-ratio` evidence

## Implemented contract

Viewport-aware linked stylesheet media, embedded `<style media>` attributes and CSS `@media` groups accept `aspect-ratio`, `min-aspect-ratio` and `max-aspect-ratio`. The value compares the render viewport's CSS-pixel width divided by its CSS-pixel height. Exact and min/max comparisons are inclusive; existing query-list, `not`/`only`, `and`, nesting, source-order and 4,096-byte query limits still apply.

Finite nonnegative numeric components with decimal or exponent syntax are accepted. A missing denominator defaults to one. A zero denominator produces an infinite ratio; `0/0` is undefined and does not match. A value-less `(aspect-ratio)` condition matches a defined nonzero viewport ratio; min/max forms require a value. Unknown, negative, malformed and non-finite values do not match. Queries require a viewport, and `device-aspect-ratio` is unsupported because no device dimensions are supplied.

## Verification

- Media-query unit tests cover exact and equivalent ratios, decimal/exponent values, optional denominator, inclusive minimum/maximum comparisons, feature presence, degenerate ratios, missing viewport and invalid syntax.
- A style integration test verifies viewport changes reach linked stylesheet `media`, embedded `<style media>` and CSS `@media` conditions while preserving the existing cascade and no-viewport behavior.
- `CARGO_NET_OFFLINE=true cargo test --locked -p acro-style aspect_ratio` passed all four selected tests: three media-query unit tests and one style integration test.
- `LC_ALL=C RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed the full workspace, examples, strict Clippy, formatting and local policy gates.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed with “render traces match fixtures.” The existing traces remain unchanged; no ratio-conditioned render fixture or native capture was added.
- No Web Platform Test suite, external-browser comparison or native device-dimension behavior was run.

## Performance and memory

Ratio comparisons use the existing `MediaViewport` and add no persistent style, layout or scene data. The 4,096-byte media-query limit bounds input size; the new parse path uses string slices and numeric conversion without feature-specific heap buffers. Style-pass latency and allocator behavior were not benchmarked.

## Specification references

The [W3C Media Queries Level 3 `aspect-ratio` feature](https://www.w3.org/TR/mediaqueries-3/#aspect-ratio) defines the feature from the width/height media features and permits min/max prefixes. The [CSS Values and Units Level 4 `<ratio>` type](https://www.w3.org/TR/css-values-4/#ratio-value) defines the optional denominator and degenerate ratios. This implementation is limited to the viewport-backed finite numeric subset above.
