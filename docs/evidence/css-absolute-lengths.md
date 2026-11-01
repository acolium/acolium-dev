# CSS Values and Units Level 3 length evidence

The shared CSS length parser accepts `px`, `in`, `cm`, `mm`, `Q`, `pt` and `pc`, with ASCII-case-insensitive unit identifiers attached directly to the number. It converts each value to CSS pixels using the fixed relationships `1in = 96px`, `1cm = 96px / 2.54`, `1mm = 96px / 25.4`, `1Q = 96px / 101.6`, `1pt = 96px / 72`, and `1pc = 16px`. CSS pixels are the canonical unit for these compatible lengths. Unitless zero retains its property-specific behavior; nonzero unitless values remain invalid where a length is required. Negative-value rules, bounds, and percentage handling remain property-specific. Values that cannot be represented as finite `f32` geometry are rejected.

This applies to single-value length declarations whose full value reaches the shared parser. The bounded `calc()` subset accepts one to 20 terms combined with `+` or `-` and CSS whitespace on both sides of every operator. General length properties accept the seven absolute units in those terms; the viewport-aware sizing path additionally accepts `vw`, `vh`, `vmin` and `vmax` terms for `width`, `height` and their min/max constraints. Terms convert to CSS pixels before addition/subtraction; finite arithmetic is checked before conversion to layout's `f32` geometry. Existing caller-specific sign and range rules apply to the final value. A term must have a unit, so unitless zero inside `calc()` is rejected even where bare zero is allowed. This generic parser does not accept percentages or font-relative units; separate paths accept standalone `em` and `rem` for physical margin/padding longhands and shorthands, plus percentages/`em`/`rem` in the bounded `line-height` calculation path. Viewport units outside the six-property sizing path, multiplication/division, nested or parenthesized expressions, multi-term calculations in whitespace-splitting shorthands, computed-style serialization and full CSS Values conformance remain unsupported. A shorthand can still pass a single-term `calc()` to the parser when its grammar treats the whole expression as one component; object-position explicitly rejects calc values.

Parser tests verify all seven units convert to the same 96 CSS pixels, unit case handling, signed values, unitless zero, rejection of negative nonzero lengths that would underflow to `f64` or `f32` zero for nonnegative properties, and rejection of malformed, non-finite, unsupported and out-of-range values. The calc parser tests mixed units, operator spacing, one and 20 terms, rejection above 20 terms, unsupported types/operators/grouping and unrepresentable arithmetic. Style tests verify conversion through font size, width, margin, padding, line height, positioning, border/outline widths, tab size, text spacing, flex gaps and flex basis, including source-order and `!important` behavior when unsupported expressions are ignored; relative spacing coverage is summarized in [element-relative evidence](css-em-spacing.md) and [root-relative evidence](css-rem-spacing.md). Layout verifies `calc()` values reach block geometry and `12pt` reaches text shaping as a 16 CSS-pixel font size.

## Viewport-relative sizing

The viewport-aware style path accepts ASCII-case-insensitive `vw`, `vh`, `vmin` and `vmax` lengths in `width`, `height`, `min-width`, `max-width`, `min-height` and `max-height`. They resolve to CSS-pixel lengths from the supplied `MediaViewport`, which represents the initial containing block dimensions for this screen renderer: `1vw` and `1vh` are one percent of its width and height, while `1vmin` and `1vmax` are one percent of the smaller and larger dimension. The values resolve in style computation, so rebuilding styles for a resized viewport recomputes the dimensions. The W3C defines viewport-percentage lengths against the initial containing block and these axis relationships ([CSS Values and Units Level 3 §5.1.2](https://www.w3.org/TR/css-values-3/#viewport-relative-lengths)).

The viewport units remain limited to those six properties and viewport-aware style entry points; newer small/large/dynamic viewport units remain unsupported. Within sizing `calc()`, they can be combined with absolute-length terms under the same one-to-20-term sum/difference grammar. `vw` and `vh` require their respective finite nonnegative axis; `vmin` and `vmax` require both. Malformed expressions and negative final values in nonnegative sizing properties reject that declaration without discarding an earlier valid declaration. Tests cover linked and embedded stylesheets, inline declarations, cascade importance/order, case-insensitive units, invalid and negative declarations, absent viewport, independent and paired axis validation, and block geometry across landscape/portrait viewport rebuilds. The `viewport-sizing.html` trace fixture captures a 200×60 `vw`/`vh` box and a 60×80 `vmin`/`vmax` box plus their fills at 800×600; `viewport-calc-sizing.html` captures mixed absolute/viewport calculations at the same viewport.

The optimized `viewport_sizing` benchmark runs seven-sample medians for repeated inline width/height declarations over 128, 512, 2,048 and 4,096 elements, separately for absolute pixels, `vw`/`vh`, and `vmin`/`vmax`. Three post-change runs produced these ranges in microseconds per style pass:

| Elements | Absolute pixels | `vw`/`vh` | `vmin`/`vmax` |
| ---: | ---: | ---: | ---: |
| 128 | 55.9–105.5 | 57.4–82.8 | 58.0–235.1 |
| 512 | 294.1–392.6 | 304.4–358.8 | 275.9–330.4 |
| 2,048 | 1,138.0–1,546.2 | 1,013.0–1,492.4 | 1,393.8–1,495.7 |
| 4,096 | 2,546.0–3,065.6 | 2,786.8–3,126.9 | 2,582.4–3,105.7 |

The broad spread, including one 128-element `vmin`/`vmax` outlier, makes these workload timings noisy. A separate three-run characterization of the new two-term viewport `calc()` case on Darwin arm64 with Rust 1.95.0 measured these ranges in microseconds per style pass:

| Elements | Viewport `calc()` |
| ---: | ---: |
| 128 | 55.8–57.4 |
| 512 | 221.6–1,096.4 |
| 2,048 | 886.5–925.0 |
| 4,096 | 1,779.6–1,802.2 |

One 512-element sample was a clear outlier; this post-change characterization has no comparable unsupported-path baseline and establishes no latency improvement or regression. The parser path adds scalar math only; it adds no `ComputedStyle` field or retained buffer.

## Verification

### Viewport-relative `calc()` sizing

- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout viewport_ -- --nocapture` passed 9 style and 5 layout tests.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout absolute_length_calc -- --nocapture` passed 2 style/parser and 1 layout test.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 bench --locked -p acro-style --bench viewport_sizing` passed; the compiled executable was run twice more for the three-run characterization above.
- The new `viewport-calc-sizing.html` trace records 100×70 and 80×90 CSS-pixel boxes and matching paint commands at 800×600.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0 with workspace/all-target checks, unit/doc/example tests and strict Clippy. The network-dependent HTTPS acceptance test remained ignored.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/render-smoke.sh`, `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The implementation is limited to the existing one-to-20-term sum/difference grammar and six viewport-aware sizing properties; no native CSS pixel capture or external-browser comparison is claimed.

- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style absolute_length_units` passed both focused parser/style tests.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-layout absolute_font_size_length_unit` passed the focused layout test.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style absolute_length_calc` passed the focused parser and style tests.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-layout absolute_length_calc` passed the focused block geometry test.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style relative_font_size_keywords_round_to_the_nearest_entry_and_extrapolate_at_bounds` passed the existing finite-range regression.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout viewport_percentage -- --nocapture` passed the two viewport-relative sizing regressions.
- After adding linked-stylesheet coverage, `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style viewport_percentage_units_resolve_in_sizing_declarations -- --nocapture` passed the final style integration regression.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-style -p acro-layout viewport_ -- --nocapture` passed 7 style and 4 layout tests, including the final `vmin`/`vmax` orientation and paired-axis regressions.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.87.0 bench --locked -p acro-style --bench viewport_sizing` passed and emitted seven-sample timing medians; its executable was then run twice more for characterization.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the workspace/all-target check, workspace unit/doc tests, example tests, strict Clippy, format and no-hosted-CI guard. It ran before the final linked-stylesheet test-only extension; that exact final test then passed separately as listed above. One live HTTPS test remains ignored by design.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/render-smoke.sh` matched all checked traces, including the new 800×600 viewport-sizing fixture.
- The first full `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` run timed out in `enter_submits_keydown_before_its_default_click`; that test passed alone and the full 292-test `interactive_demo` suite passed on rerun. A second full gate exited 0 across all-target checks, unit/doc/example tests, strict Clippy, formatting and the no-hosted-CI guard. One live HTTPS test remains ignored by design.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed after the bounded `calc()` implementation, including workspace and example tests, doc tests, strict Clippy, formatting and the no-hosted-CI guard. The live HTTPS test remains ignored because it requires network access.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` passed; all deterministic traces matched their fixtures.
- The native interactive demo was visually inspected; no native pixel baseline comparison was run. CUA-driven checkbox click, text paste, reload reset and in-page JavaScript-fixture navigation worked. CUA `typeText` did not insert characters, and the app logged invalid macOS HIServices connections, so direct and physical keyboard text entry remain unverified.

The unit relationships follow [CSS Values and Units Module Level 3, §5.2](https://www.w3.org/TR/css-values-3/#absolute-lengths) and [§5.1.2](https://www.w3.org/TR/css-values-3/#viewport-relative-lengths). The bounded grammar follows the `+`/`-` whitespace and 20-term minimum in [§8.1](https://www.w3.org/TR/css-values-3/#calc-notation); it is not full `calc()` support.
