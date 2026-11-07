# Author-style `:indeterminate` evidence

The author-style selector subset implements [Selectors Level 4 input-state matching](https://www.w3.org/TR/selectors-4/#checked). An `input[type=checkbox]` matches when its live `indeterminate` property is true, even when checked; in that state it does not match `:checked`. An unchecked radio matches when its group has no checked member, including a standalone unnamed radio. A `progress` element matches only when it has no `value` content attribute. Other input types do not match. Input type names and pseudo-class names use ASCII-insensitive comparison.

The matcher reads the document's existing checkbox sidecar and radio-group index. It adds no selector cache, retained per-node allocation or pass scratch buffer. State and `value`-attribute changes are read on each style computation. `:indeterminate` contributes one pseudo-class specificity point and is supported as the existing single-simple-selector argument to `:not()`.

The style test `indeterminate_matches_live_checkbox_radio_and_progress_state` covers checked and unchecked checkbox states, checkbox `:checked` exclusivity, checked and unchecked named radios, an unnamed radio, a normal text input, case-insensitive type changes, and live progress `value` changes. Parser test `checked_selector_parser_preserves_specificity_and_negation` covers case-insensitive parsing, specificity and `:not()`. Engine test `indeterminate_checkbox_style_change_reaches_rendered_label_text` verifies that setting the property makes the style-changed render path return a new output with the authored label color in a `DrawText` command.

## Style-pass characterization

`CARGO_NET_OFFLINE=true cargo bench --locked -p acro-style --bench style_matching -- --indeterminate-only` compares a simple `input` rule with `input:indeterminate` over generated checkbox documents. Each reported value is the median of nine samples. Two optimized runs on Darwin 23.6.0 arm64 with Rust 1.95.0 produced:

| Inputs | `input` (µs/pass) | `input:indeterminate` (µs/pass) |
|---:|---:|---:|
| 128 | 30.230–35.630 | 32.596–34.981 |
| 512 | 117.030–117.242 | 126.473–127.253 |
| 2,048 | 462.150–462.691 | 500.182–501.388 |
| 4,096 | 920.918–921.521 | 1,001.850–1,001.856 |

At 4,096 inputs, the pseudo-class added about 80.3–80.9 µs per style pass (8.7–8.8%) relative to the simple input selector in this synthetic workload. This measures style computation only; it is not a real-page latency estimate and excludes layout, paint, input activation, allocator metadata and process RSS.

This evidence covers author selector matching and authored text color propagation. Native checkbox appearance, accessibility behavior, physical GUI input and cross-browser conformance are not established.
