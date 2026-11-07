# CSS Display CSS-wide values evidence

## Supported behavior

The current `display` subset accepts `none`, `inline`, `block` and `flex`. CSS Display Level 3 defines the initial display value as `inline` and the property as non-inherited ([display property](https://www.w3.org/TR/css-display-3/#display-property)). CSS Cascading and Inheritance Level 3 defines `unset` as `initial` for non-inherited properties and defines explicit `inherit` as the parent element's computed value, with the initial value used when no parent element exists ([CSS-wide defaulting](https://www.w3.org/TR/css3-cascade/#defaulting)).

Acrolium therefore maps exact case-insensitive `initial|unset` to `inline`; exact `inherit` copies the parent element's computed display and uses `inline` on the root element. The property remains non-inherited unless `inherit` is explicitly specified. Mixed keywords, other unsupported display values, `revert` and `revert-layer` are ignored atomically.

## Deterministic coverage

The parser test `parses_display_css_wide_values_as_exact_case_insensitive_keywords` covers keyword case, supported display values and rejection of mixed or unsupported values. The cascade test `display_css_wide_values_follow_initial_unset_inherit_and_cascade` covers root fallback, parent-computed inheritance, initial/unset, source order, stylesheet and inline `!important`, invalid-declaration omission and inheritance of `none`. The layout test `display_initial_and_unset_reach_inline_layout` confirms both reset values reach inline flow.

## Performance and limits

The implementation reuses `ComputedStyle.display` and the existing `Display` enum. It adds one scalar to the style-pass-local inherited-value basis, with no retained per-node field, cache, or new heap buffer. No style-latency or allocation benchmark was run, so no performance improvement is claimed. Other CSS Display values and formatting models, including `flow-root`, `contents`, tables, grid, multicolumn, and two-keyword display syntax, remain unsupported.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout display_css_wide -- --nocapture` passed: 2 style/parser tests.
- `CARGO_NET_OFFLINE=true cargo test -p acro-layout display_initial_and_unset_reach_inline_layout -- --nocapture` passed: 1 layout test.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed workspace checks, unit/doc/example tests and strict Clippy; the live HTTPS test was ignored by design.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed; all seven tracked traces matched their fixtures. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- No native pixel capture, external-browser comparison or style-latency/allocation measurement was run for this slice.
