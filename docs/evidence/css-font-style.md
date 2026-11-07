# CSS font-style evidence

## Supported subset

The trusted style path accepts the case-insensitive values `normal`, `italic` and `oblique`, plus the exact CSS-wide values `initial`, `inherit` and `unset`. CSS Fonts Level 3 defines `normal` as the initial value and `font-style` as inherited ([font-style property](https://www.w3.org/TR/css-fonts-3/#font-style-prop)). CSS Cascade Level 3 defines explicit initialization/inheritance; for an inherited property, `unset` behaves as `inherit` ([CSS-wide defaulting](https://www.w3.org/TR/css-cascade-3/#defaulting)).

`initial` selects the existing normal state. `inherit` and `unset` select the parent element's computed state; the root falls back to normal. The computed-style boolean maps `italic` and `oblique` to the same state. Separate oblique face selection and angle-valued oblique are unsupported.

## Implementation and coverage

The parser represents explicit inheritance as a dedicated candidate. Cascade application reads the parent boolean from the existing per-element `FontValueBasis`, so no retained `ComputedStyle` field, node sidecar or cache is added. Normal cascade source order and `!important` ordering remain authoritative.

`parses_font_style_css_wide_values_as_exact_case_insensitive_keywords` checks parsing and atomic rejection. `font_style_css_wide_values_follow_inheritance_source_order_and_importance` covers root fallback, default inheritance, explicit reset/inherit/unset, source order and stylesheet/inline importance. `font_style_css_wide_values_reach_text_measurement_and_fragments` verifies normal and inherited italic states reach the existing text-measurement API and layout fragments.

The placeholder path does not retain font-metric overrides. This change does not implement the `font` shorthand or full CSS Fonts conformance.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout font_style_css_wide -- --nocapture` passed: 2 style tests and 1 layout test.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed, including workspace tests and all-target checks.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; all seven recorded layout traces matched their fixtures.
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- The native preview displayed the fixture. A native click reached a button as `pointerup`, but the fixture's expected click-action status did not appear. CUA text and paste injection also did not visibly change the text field, so native click activation, keyboard entry and pixel-level typography are not claimed as verified here; the interaction findings are handed over separately.
- No performance benchmark was run; this change makes no performance claim.
