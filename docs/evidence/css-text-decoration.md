# CSS text-decoration evidence

## Target and limits

Support `text-decoration` and `text-decoration-line` with one `none|underline|line-through` value, `text-decoration-style` with `solid|double`, and `text-decoration-color` with the existing CSS color subset plus `currentColor`. Preserve the user-agent underline for anchors with `href` and line-through for `del`, `s` and `strike`; allow author declarations to override those defaults, propagate the outermost decoration line/color/style through descendant text, and keep link hit regions independent of decoration.

This is not full CSS Text Decoration Level 3 support. The `text-decoration` shorthand accepts at most one `none|underline|line-through` line keyword and one `solid|double` style keyword, in either order, and resets omitted color/style to `currentColor`/`solid`; shorthand color components are unsupported. `overline`, multiple line keywords, `dotted|dashed|wavy` styles, thickness, offset, skip-ink and animation are unsupported. Unsupported declaration values are omitted from the cascade.

## Before and after

Author declarations can remove an href link's default underline, underline ordinary text, or strike through text. `<del>`, `<s>` and `<strike>` receive a default line-through. The origin line's color and style remain independent of descendant text color/style. `currentColor` resolves against the final computed text color regardless of declaration order; the shorthand resets omitted color/style to `currentColor`/`solid`. An ancestor decoration remains visible through descendants, even when a descendant specifies `none`. Double lines paint two parallel one-pixel strips with a one-pixel gap; line-through is painted over the text at the fragment midpoint. The bounded representation coalesces nested origins to one line per text fragment, preserving the outermost active origin; simultaneous different line types, colors or styles are unsupported.

CSS Text Decoration Level 3 defines `text-decoration-line`, `text-decoration-style` and `text-decoration-color` as non-inherited; style initially computes to `solid`, and color to `currentcolor`. A decoration's originating style and color remain constant across descendant boxes. See [the W3C specification](https://www.w3.org/TR/css-text-decor-3/#text-decoration-style-property).

## Deterministic coverage

- `acro-style` parser coverage accepts one `none|underline|line-through` value, `solid|double` and CSS-color/`currentColor` longhand values; shorthand tests cover optional line/style components in either order, omitted-value resets, duplicate rejection and unsupported multiple-line/dotted values.
- `acro-style` cascade coverage checks the link underline and `del`/`s`/`strike` line-through defaults, author overrides, descendant propagation/non-cancellation, `!important` priority, explicit decoration color, `currentColor` resolution after text-color cascade, shorthand resets and preservation of the origin line/style/color.
- `acro-paint` coverage checks that removing a link underline leaves its `/target` hit region available, origin color reaches paint, adjacent double underlines merge to two strips, and double line-through merges across an intervening space into two over-text strips without changing link or text hits.

## Resource and performance observations

The originating line, color and style are carried in computed style and each retained text fragment. Replacing the prior boolean underline with a one-byte line enum does not change the measured record sizes: `ComputedStyle` remains 284 bytes and `TextFragment` 104 bytes on macOS arm64 with Rust 1.95.0. `TextFragment` capacity accounting includes the line/style fields. A double decoration reserves at most one extra display command per fragment. Line-through uses two scalar rectangles to merge adjacent matching fragments, then emits them after the contiguous text run to preserve decoration paint order without a scratch vector. The shorthand expands to three declarations; stylesheet rules retain all three, while each matching rule and inline style contributes three per-element cascade candidates. The `flex_layout` benchmark reports computed-style/text-fragment sizes, but its layout timings do not exercise text decoration, so no style or paint latency claim is made. High-fragment memory and RSS were not measured.

## Verification

For the line-through addition, the focused style-decoration tests (4) and dedicated line-through paint test passed. The final `./scripts/check-local.sh` run passed workspace and example tests, strict Clippy, formatting, the no-hosted-CI guard and all 121 interactive-demo tests. Two earlier full-gate attempts hit worker-queue timing tests; each isolated test passed, and the subsequent full run passed. `./scripts/render-smoke.sh` matched the updated trace fixture; normalized before/after trace comparison found no non-decoration changes. `./scripts/native-render-smoke.sh` matched all nine RGB baselines, with tracked evidence unchanged. A later rerun after adding cascade-only assertions could not launch: `/usr/bin/open` received LaunchServices error `-10822`; direct binary invocation did not refresh captures, so that rerun produced no new native result. `cargo bench -p acro-layout --bench flex_layout --locked` reported `ComputedStyle` at 284 bytes and `TextFragment` at 104 bytes; its timings do not exercise text decoration, so no style or paint latency claim is made. `git diff --check`, `cargo fmt --all -- --check` and `./scripts/assert-no-ci.sh` passed. RSS was not measured.

Earlier explicit-color verification remains recorded in the preceding commit history; this slice does not repeat its parser/cascade benchmark claims.
