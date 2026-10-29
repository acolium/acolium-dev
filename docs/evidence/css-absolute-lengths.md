# CSS Values and Units Level 3 absolute length evidence

The shared CSS length parser accepts `px`, `in`, `cm`, `mm`, `Q`, `pt` and `pc`, with ASCII-case-insensitive unit identifiers attached directly to the number. It converts each value to CSS pixels using the fixed relationships `1in = 96px`, `1cm = 96px / 2.54`, `1mm = 96px / 25.4`, `1Q = 96px / 101.6`, `1pt = 96px / 72`, and `1pc = 16px`. CSS pixels are the canonical unit for these compatible lengths. Unitless zero retains its property-specific behavior; nonzero unitless values remain invalid where a length is required. Negative-value rules, bounds, and percentage handling remain property-specific. Values that cannot be represented as finite `f32` geometry are rejected.

This applies to the existing supported length-valued declarations that use the shared parser, including sizing, margins, padding, outline offsets, text spacing, object positioning, flex gaps/basis, `font-size`, `line-height` and `tab-size`. It does not add `calc()`, viewport or other relative units, new properties, computed-style serialization, or full CSS Values conformance.

Parser tests verify all seven units convert to the same 96 CSS pixels, unit case handling, signed values, unitless zero, rejection of negative nonzero lengths that would underflow to `f64` or `f32` zero for nonnegative properties, and rejection of malformed, non-finite, unsupported and out-of-range values. Finite values that round to `f32::MAX` remain accepted; values that become non-finite geometry are rejected. Style tests verify conversion through font size, width, margin, padding and line height. Layout verifies `12pt` reaches text shaping as a 16 CSS-pixel font size and preserves the expected text geometry.

## Verification

- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style absolute_length_units` passed both focused parser/style tests.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-layout absolute_font_size_length_unit` passed the focused layout test.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style relative_font_size_keywords_round_to_the_nearest_entry_and_extrapolate_at_bounds` passed the existing finite-range regression.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` passed workspace checks, unit/example/doc tests, strict Clippy, formatting and the no-hosted-CI guard. The live HTTPS test remains ignored because it requires network access.

The unit relationships follow [CSS Values and Units Module Level 3, §5.2](https://www.w3.org/TR/css-values-3/#absolute-lengths).
