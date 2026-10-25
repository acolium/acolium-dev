# CSS text-decoration evidence

## Target and limits

Support `text-decoration` and `text-decoration-line` with the bounded `none|underline` value subset, `text-decoration-style` with `solid|double`, and `text-decoration-color` with the existing CSS color subset plus `currentColor`. Preserve the existing user-agent underline for anchors with `href`, allow author declarations to override it, propagate ancestor underline color and style through descendant text, and keep link hit regions independent of decoration.

This is not full CSS Text Decoration Level 3 support. The `text-decoration` shorthand accepts at most one `none|underline` line keyword and one `solid|double` style keyword, in either order, and resets omitted color/style to `currentColor`/`solid`; shorthand color components are unsupported. `overline`, `line-through`, multiple lines, `dotted|dashed|wavy` styles, thickness, offset, skip-ink and animation are unsupported. Unsupported declaration values are omitted from the cascade.

## Before and after

Before, CSS could not change the built-in link underline and could not add an underline to a non-link element. After, author declarations can remove an href link's default underline or underline ordinary text, and can set the originating underline's color and style independently of text color. `currentColor` resolves against the final computed text color regardless of declaration order; the shorthand resets omitted color/style to `currentColor`/`solid`. An ancestor underline remains visible through descendants, even when a descendant specifies `none`, and its origin color/style stay with the decoration when descendants change text color or specify a different style. Double underlines paint two parallel one-pixel strips with a one-pixel gap. The bounded representation coalesces nested underline origins to one line per text fragment, preserving the outermost active origin; simultaneous differently colored or styled lines are unsupported.

CSS Text Decoration Level 3 defines `text-decoration-line`, `text-decoration-style` and `text-decoration-color` as non-inherited; style initially computes to `solid`, and color to `currentcolor`. A decoration's originating style and color remain constant across descendant boxes. See [the W3C specification](https://www.w3.org/TR/css-text-decor-3/#text-decoration-style-property).

## Deterministic coverage

- `acro-style` parser coverage accepts `none|underline`, `solid|double` and CSS-color/`currentColor` longhand values; shorthand tests cover optional line/style components in either order, omitted-value resets, duplicate rejection and unsupported dotted values.
- `acro-style` cascade coverage checks the user-agent link default, author override, ordinary-element underline, descendant propagation and non-cancellation, `!important` priority, explicit decoration color, `currentColor` resolution after text-color cascade, shorthand color/style resets, style non-inheritance and preservation of an ancestor decoration's style.
- `acro-paint` coverage checks that removing a link underline leaves its `/target` hit region available, origin color reaches paint, and adjacent double-underlined fragments merge to two parallel green strips without changing link or text hits.

## Resource and performance observations

The originating color and style are carried in computed style and each retained text fragment. The style enum fits within existing record padding on the measured target: `ComputedStyle` remains 284 bytes and `TextFragment` remains 104 bytes on macOS arm64 with Rust 1.95.0. `TextFragment` capacity accounting includes the style field. Each double-underlined fragment can add one display command; paint pre-reserves one extra command per double-underlined fragment. The shorthand expands to three declarations; stylesheet rules retain all three, while each matching rule and inline style contributes three per-element cascade candidates. The `flex_layout` benchmark reports computed-style/text-fragment sizes, but its layout timings do not exercise text decoration, so no style or paint latency claim is made. High-fragment memory and RSS were not measured.

## Verification

For the explicit-color addition, `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test -p acro-style --locked` passed all 188 tests and the focused paint test passed. The full offline local gate passed on retry after an unrelated worker-queue timing test first returned `Contended`; that isolated test passed on its own, and the rerun passed workspace/example tests, strict Clippy, formatting and the no-hosted-CI guard, including all 121 interactive-demo tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its trace fixture. The flex-layout bench continued to report `ComputedStyle` at 284 bytes; it does not exercise the new declaration, so no style-cascade latency claim is made. The native pixel smoke was attempted, but `/usr/bin/open` failed before launch with LaunchServices `NSOSStatusErrorDomain -10822`; no native pixel result is claimed for this run. `git diff --check`, `cargo fmt --all -- --check` and `./scripts/assert-no-ci.sh` passed. RSS was not measured.
