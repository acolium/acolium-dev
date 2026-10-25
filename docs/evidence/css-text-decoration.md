# CSS text-decoration evidence

## Target and limits

Support `text-decoration` and `text-decoration-line` with the bounded `none|underline` value subset, and support the `text-decoration-color` longhand with the existing CSS color subset plus `currentColor`. Preserve the existing user-agent underline for anchors with `href`, allow author declarations to override it, propagate ancestor underlines through descendant text, and keep link hit regions independent of decoration.

This is not full CSS Text Decoration Level 3 support. The `text-decoration` shorthand accepts only the single `none|underline` line keyword and resets omitted color to `currentColor`; color/style components are not accepted in the shorthand. `overline`, `line-through`, multiple lines, decoration style, thickness, offset, skip-ink and animation are unsupported. Unsupported declaration values are omitted from the cascade.

## Before and after

Before, CSS could not change the built-in link underline and could not add an underline to a non-link element. After, author declarations can remove an href link's default underline or underline ordinary text, and can set the originating underline's color independently of text color. `currentColor` resolves against the final computed text color regardless of declaration order; the supported line-only shorthand resets an earlier explicit decoration color to `currentColor`. An ancestor underline remains visible through descendants, even when a descendant specifies `none`, and its origin color stays with the decoration when descendants change text color. The bounded representation coalesces nested underline origins to one line per text fragment, preserving the outermost active origin; simultaneous differently colored lines are unsupported.

CSS Text Decoration Level 3 defines `text-decoration-line` and `text-decoration-color` as non-inherited; `text-decoration-color` has the initial value `currentcolor`. Decorations propagate through the box tree, and their originating color remains constant across descendant boxes. See [the W3C specification](https://www.w3.org/TR/css-text-decor-3/#text-decoration-color-property).

## Deterministic coverage

- `acro-style` parser coverage accepts `none` and `underline` for the two line properties, and CSS-color/`currentColor` values for `text-decoration-color`; the supported line-only shorthand also expands its color reset, while unsupported line and shorthand values are ignored.
- `acro-style` cascade coverage checks the user-agent link default, author override, ordinary-element underline, descendant propagation and non-cancellation, `!important` priority, explicit decoration color, `currentColor` resolution after text-color cascade, and shorthand reset after an earlier color declaration.
- `acro-paint` coverage checks that removing a link underline leaves its `/target` hit region available, default-color lines retain the origin color, and an explicit green color reaches the existing fill-rectangle paint command.

## Resource and performance observations

The originating color remains one four-byte `Color` in each computed style and text fragment. `text-decoration-color` adds no retained per-node or per-fragment field: the cascade keeps the winning declaration in local per-element scratch and writes the resolved color to the existing underline-color field. On macOS 14.7.1 arm64 with Rust 1.95.0, `ComputedStyle` measured 284 bytes and `TextFragment` 104 bytes after the origin-color feature; this longhand leaves those record types unchanged. The existing fragment capacity accounting includes its color. No style-cascade timing, high-fragment memory or RSS benchmark was added for the new property. The prior `flex_layout` paired timings are recorded above only as the origin-color change's mixed workload observation; they do not measure this declaration's parser or cascade cost.

## Verification

For the explicit-color addition, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-style --locked` passed all 188 tests and the focused paint test passed. The full offline local gate passed on retry after an unrelated worker-queue timing test first returned `Contended`; that isolated test passed on its own, and the rerun passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard, including all 121 interactive-demo tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its trace fixture. The flex-layout bench continued to report `ComputedStyle` at 284 bytes; it does not exercise the new declaration, so no style-cascade latency claim is made. The native pixel smoke was attempted, but `/usr/bin/open` failed before launch with LaunchServices `NSOSStatusErrorDomain -10822`; no native pixel result is claimed for this run. `git diff --check`, `cargo fmt --all -- --check` and `./scripts/assert-no-ci.sh` passed. RSS was not measured.
