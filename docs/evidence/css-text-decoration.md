# CSS text-decoration evidence

## Target and limits

Support `text-decoration` and `text-decoration-line` with the bounded `none|underline` value subset. Preserve the existing user-agent underline for anchors with `href`, allow author declarations to override it, propagate ancestor underlines through descendant text, and keep link hit regions independent of decoration.

This is not full CSS Text Decoration Level 3 support. `overline`, `line-through`, multiple lines, decoration style, color, thickness, offset, skip-ink, animation and additional shorthand components are unsupported. Unsupported declaration values are omitted from the cascade.

## Before and after

Before, CSS could not change the built-in link underline and could not add an underline to a non-link element. After, author declarations can remove an href link's default underline or underline ordinary text. An ancestor underline remains visible through descendants, even when a descendant specifies `none`, and its origin element's computed text color stays with the decoration when descendants change text color. The bounded representation coalesces nested underline origins to one line per text fragment, preserving the outermost active origin; simultaneous differently colored lines are unsupported.

CSS Text Decoration Level 3 defines `text-decoration-line` as non-inherited with an initial value of `none`, and decorations propagate through the box tree; descendants cannot cancel decorations produced by an ancestor. See [the W3C specification](https://www.w3.org/TR/css-text-decor-3/#text-decoration-line-property).

## Deterministic coverage

- `acro-style` parser coverage accepts `none` and `underline` for the two supported properties, and ignores `overline` and shorthand values with additional components.
- `acro-style` cascade coverage checks the user-agent link default, author override, ordinary-element underline, descendant propagation, descendant non-cancellation, and `!important` priority.
- `acro-paint` coverage checks that removing a link underline leaves its `/target` hit region available and adding a non-link underline emits the existing black underline command.

## Resource and performance observations

The origin color is stored as one four-byte `Color` in each computed style and text fragment. On macOS 14.7.1 arm64 with Rust 1.95.0, `ComputedStyle` measured 284 bytes versus 280 before, and `TextFragment` measured 104 bytes versus 96 before; the fragment's eight-byte increase includes alignment. The extra style payload is at most 256 KiB at the 65,536-node cap. Text-fragment vector accounting already multiplies capacity by `size_of::<TextFragment>()`, so it includes the increase; no explicit high-fragment memory cap or RSS measurement was added. The `flex_layout` benchmark reported 280 versus 284 style bytes. Block-layout medians at 8/32/128 items were 1.812/4.239/12.917 µs before and 1.787/4.323/12.812 µs after; `flex-auto` medians were 2.347/6.156/19.604 µs before and 2.364/6.323/20.021 µs after. The small changes are mixed and support no latency claim.

## Verification

The focused `acro-style` text-decoration cascade test passed with the red-origin/blue-descendant case; the focused `acro-paint` test passed for the same color split and preserved link hit region. The full offline local gate passed, including workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard; all 121 interactive-demo tests passed. `render-smoke.sh` matched after updating the trace fixture with the new debug fields. Removing only those `underline_color` fields from the generated trace produced a byte-for-byte match with commit `1101d2e`'s fixture, confirming no other trace output changed. `git diff --check`, `cargo fmt --all -- --check` and `./scripts/assert-no-ci.sh` passed. No native render capture or RSS measurement was run.
