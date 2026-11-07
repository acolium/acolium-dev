# CSS Display `order` CSS-wide values evidence

## Supported behavior

The existing `order` subset accepts signed 32-bit integers in addition to exact case-insensitive CSS-wide `initial`, `unset` and `inherit`. CSS Display Level 3 defines the initial value as `0` and marks `order` non-inherited ([`order`](https://www.w3.org/TR/css-display-3/#order-property)). CSS Cascading and Inheritance Level 3 makes `unset` equivalent to `initial` for this non-inherited property and defines explicit `inherit` as the parent's computed value, with initial fallback when no parent element exists ([CSS-wide defaulting](https://www.w3.org/TR/css3-cascade/#defaulting)).

Exact `initial|unset` therefore set `0`; exact `inherit` copies the parent element's computed order and uses `0` on the root element. Default child order remains non-inherited. Malformed values, `revert` and `revert-layer` remain ignored. Existing signed 32-bit bounds and cascade behavior are unchanged.

In eligible horizontal flex rows, an inherited or reset value reaches the existing order-modified item sequence before line formation and positioning. Visual order changes do not change DOM traversal or copy-source order; sequential focus continues to use the existing DOM order. Grid and other unsupported layout contexts remain unchanged.

## Deterministic coverage

The parser test `parses_signed_bounded_order_values_and_ignores_invalid_values` retains integer boundary coverage and checks exact keyword case and rejection of malformed/unsupported values. The cascade test `order_css_wide_values_follow_initial_unset_inherit_and_cascade` covers root fallback, parent-computed inheritance, initial/unset, non-inherited defaults, source order, stylesheet and inline `!important`, and invalid-declaration omission. The layout test `inherited_flex_order_changes_visual_positions_without_reordering_copy_sources` checks inherited and reset values in item positions while copy sources remain in DOM order.

## Performance and limits

The existing `ComputedStyle.order` scalar is reused. Together, CSS-wide `display`, `flex-direction`, `flex-wrap` and `order` carry four existing values through a style-pass-local inherited-value basis; they add no retained per-node field, cache or heap buffer. Parser/style latency and allocation impact were not measured. Existing bounded flex-layout contexts remain as described in [Flexbox layout evidence](flex-layout.md).

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout order -- --nocapture` passed: 22 layout and 63 style tests selected by the filter, including parser, cascade and layout coverage.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed: workspace all-target checks, unit/doc/example tests and strict Clippy. All 291 interactive-demo tests and both native-render example tests passed; one live HTTPS test was ignored by design.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; all seven tracked traces matched their fixtures. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/package-preview-macos.sh` built and validated the current-source ad-hoc signed preview. LaunchServices could not start it (`kLSServerCommunicationErr`); CUA launched the exact bundle by path in standard mode. A small press/release drag selected the second radio and `Left` selected the first. The text input showed focus, but CUA text typing and paste did not change its value. Reload restored the fixture. This was not an `--verify-interactions` run or an order-specific pixel check; physical keyboard and IME acceptance remain unverified.
- No external-browser comparison, native CSS pixel capture or style-latency/allocation measurement was run for this slice.
