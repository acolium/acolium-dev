# CSS-wide `flex-basis` values

The supported `flex-basis` subset now accepts exact case-insensitive `initial`, `unset` and `inherit` values. `initial` and `unset` resolve to `auto`; explicit `inherit` copies the parent element's computed `FlexBasis`, with `auto` as the root fallback. The property remains non-inherited by default. Existing `auto`, nonnegative CSS absolute-length, zero and percentage values are unchanged; `content`, intrinsic sizing and the wider `width` value grammar remain unsupported. The `flex` shorthand is unchanged.

The parser tests retain the existing value and malformed-input cases while checking exact CSS-wide values and case folding. Cascade tests verify parent-computed percentage inheritance, root fallback, reset values, default non-inheritance, declaration order, `!important` and longhand/shorthand ordering. A layout test verifies an inherited length basis changes the existing flex item's width and that reset values use its explicit width. The cascade value reuses the existing computed-style field and passes through the style-pass-local inherited-value basis; it adds no retained style field, cache or heap buffer.

The CSS defaults follow [CSS Flexible Box Layout Level 1, §7.2.3](https://www.w3.org/TR/css-flexbox-1/#flex-basis-property), and explicit defaulting follows [CSS Cascading and Inheritance Level 3, §7.3](https://www.w3.org/TR/css3-cascade/#defaulting). These deterministic parser, cascade and layout tests do not establish external-browser interoperability, native pixel equivalence or style-pass latency/allocation behavior.

## Verification

- `CARGO_NET_OFFLINE=true cargo +1.87.0 test --locked -p acro-style -p acro-layout flex_basis -- --nocapture` passed: 4 style and 7 layout tests selected.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited successfully. The complete workspace tests, example tests and strict Clippy passed; 291 interactive-demo tests and 57 macOS platform tests passed, and the live HTTPS test was ignored by design.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/render-smoke.sh` passed; all seven traces matched their fixtures. `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

No native CSS pixel capture, external-browser comparison or style latency/allocation benchmark was run for this change.
