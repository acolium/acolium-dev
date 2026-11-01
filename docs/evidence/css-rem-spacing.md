# CSS Values and Units Level 3 root-relative spacing evidence

Physical `margin-top`, `margin-right`, `margin-bottom`, `margin-left`, `padding-top`, `padding-right`, `padding-bottom` and `padding-left` accept standalone ASCII-case-insensitive `rem` lengths. The `margin` and `padding` shorthands accept these lengths in the existing one-to-four-value expansion grammar. Descendants resolve against the document element's computed font size. Root-element spacing resolves against its computed font size, independent of declaration order; `rem` in the root element's own `font-size` continues to use the 16px initial font-size basis.

The parser retains a finite `rem` multiplier in the transient cascade property until style computation. Margins preserve signed values; padding rejects negative nonzero values. A result outside the finite `f32` geometry range leaves an earlier valid declaration in place. Font-size candidates are ordered before spacing candidates; root `font-size:rem` still uses the 16px initial basis, and descendant `rem` spacing uses the pass-local computed root font-size scalar. The `ComputedStyle` representation remains unchanged.

## Verification

- Before implementation, `rem_margin_and_padding_resolve_from_the_computed_root_font_size` failed because the root margin remained `0px` instead of resolving to `32px`.
- Parser tests cover all eight physical longhands, ASCII case handling, one-to-four-value expansion for both shorthands, negative margin, rejected negative padding, malformed values and coefficient overflow.
- Style tests cover root and descendant font-size bases, declaration-order independence on the root, child font-size independence, source order, `!important`, and retaining an earlier margin when `rem` resolution overflows.
- `rem_spacing_reaches_root_and_descendant_box_geometry` verifies root margin/padding and descendant margin/padding affect layout positions and outer dimensions.
- The deterministic `rem-spacing.html` trace records the target at `(60, 60)` with a `204×84` CSS-pixel outer box, including its fill and border paint commands. This is trace evidence, not native pixel output.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout rem_ -- --nocapture` passed four style tests and two layout tests.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` completed successfully: workspace all-target checks, unit/doc/example tests and strict Clippy passed; the live HTTPS acceptance test was ignored because network access is disabled.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched all trace fixtures. `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

## Limits

This slice excludes `em`, percentages, logical spacing properties, `rem` inside `calc()`, other length properties, CSSOM mutation and broader CSS Values conformance. No native pixel comparison, external-browser comparison, physical keyboard/IME check or parser/style benchmark was performed for this change.

The unit definition and root-element exception follow [CSS Values and Units Level 3 §5.1.1](https://www.w3.org/TR/css-values-3/#font-relative-lengths).
