# CSS text-decoration evidence

## Target and limits

Support `text-decoration` and `text-decoration-line` with the bounded `none|underline` value subset. Preserve the existing user-agent underline for anchors with `href`, allow author declarations to override it, propagate ancestor underlines through descendant text, and keep link hit regions independent of decoration.

This is not full CSS Text Decoration Level 3 support. `overline`, `line-through`, multiple lines, decoration style, color, thickness, offset, skip-ink, animation and additional shorthand components are unsupported. Unsupported declaration values are omitted from the cascade.

## Before and after

Before, CSS could not change the built-in link underline and could not add an underline to a non-link element. After, author declarations can remove an href link's default underline or underline ordinary text. Underline state uses the existing computed-style boolean and paint path. An ancestor underline remains visible through descendants, even when a descendant specifies `none`, matching the decoration propagation model.

CSS Text Decoration Level 3 defines `text-decoration-line` as non-inherited with an initial value of `none`, and decorations propagate through the box tree; descendants cannot cancel decorations produced by an ancestor. See [the W3C specification](https://www.w3.org/TR/css-text-decor-3/#text-decoration-line-property).

## Deterministic coverage

- `acro-style` parser coverage accepts `none` and `underline` for the two supported properties, and ignores `overline` and shorthand values with additional components.
- `acro-style` cascade coverage checks the user-agent link default, author override, ordinary-element underline, descendant propagation, descendant non-cancellation, and `!important` priority.
- `acro-paint` coverage checks that removing a link underline leaves its `/target` hit region available and adding a non-link underline emits the existing black underline command.

## Resource and performance observations

The change reuses `ComputedStyle::underline` and the existing text-fragment paint code. It adds no per-node field, retained cache or layout allocation. No dedicated latency or memory benchmark was run; no performance improvement is claimed.

## Verification

The focused `acro-style` text-decoration parser/cascade tests passed (2/2), and the focused `acro-paint` text-decoration hit-region test passed (1/1). `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0, including all workspace tests, example tests (121 interactive-demo tests), strict Clippy, formatting, and the no-hosted-CI guard. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` reported that the render trace matches its fixture. `git diff --check` and `./scripts/assert-no-ci.sh` passed. No native render capture or performance benchmark was run.
