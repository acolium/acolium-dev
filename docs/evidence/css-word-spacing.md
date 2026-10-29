# CSS Text Level 3 `word-spacing` evidence

## Implemented contract

Acrolium supports an inherited subset of CSS Text Level 3 `word-spacing` for collapsed whitespace. `normal` and unitless zero add no spacing. Signed finite CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels from -4096px through 4096px are accepted. Unsupported or out-of-range declarations are ignored, allowing the inherited value to remain in effect.

The value is added to the measured width of a supported collapsed whitespace run. Negative used gaps are floored at zero so text flow does not reverse. The pending gap retains the width derived from the text run that produced it, including when the following text has a different style. Wrapping, inline boxes, inline images, controls and scene link hit regions consume the same adjusted width.

Preserved whitespace in `pre`, `pre-wrap` and `break-spaces` is unchanged. Other separators, relative units and calc forms outside the absolute-length sum/difference subset, writing-mode variations, and spacing inside editable input/textarea values or placeholders are not supported by this slice. These limits mean this is not full CSS Text conformance.

## Verification

- `acro-style` parser tests cover `normal`, positive and negative pixel values, absolute-length `calc()` sums/differences, unitless zero, both accepted bounds, and rejection of relative, percentage, unsupported calc forms, non-finite and out-of-range values.
- Cascade tests cover inheritance through nested elements, explicit `normal` reset, signed override and invalid-declaration omission.
- Layout tests cover default, positive, negative and zero-floored gaps, soft wrapping, `pre-line`, preserved whitespace, a styled inline boundary, and spacing before an inline box, image and input control. Plain-text copy remains unchanged.
- A scene test confirms a point in an expanded linked gap still resolves to the link and pointer cursor.
- `render-smoke.sh` matches the updated default traces and a dedicated explicit-spacing fixture containing positive and negative values. Before fixture updates, removing only `word_spacing: 0.0` from each new default trace reproduced its prior fixture exactly; no default layout trace geometry changed. No native pixel capture was run.

## Memory and performance observations

On the measured Apple arm64 target with Rust 1.87.0, `flex_layout` reports `ComputedStyle` at 328 bytes after this change, compared with the 324-byte pre-change observation. The 4-byte record increase amounts to at most 256 KiB across 65,536 style records, excluding vector spare capacity and allocator metadata. The pending collapsed gap is one `Option<f32>` in the existing flow state; this change adds no gap-specific heap buffer.

The post-change `flex_layout` benchmark was run, but no matched before/after layout timing comparison was recorded. It does not support a latency claim. Allocator/RSS, native pointer input, physical browser interoperability and cross-platform measurements were not performed.

## Specification reference

The current CSS Text Module Level 3 definition specifies `word-spacing` as `normal` or a length, with inherited behavior and additional spacing after word separators. Negative values are valid, with the implementation permitted to limit them. Acrolium implements only the bounded collapsed-whitespace subset above. See [CSS Text Module Level 3, `word-spacing`](https://www.w3.org/TR/css-text-3/#word-spacing-property).
