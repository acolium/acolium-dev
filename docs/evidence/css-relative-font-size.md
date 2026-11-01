# CSS font-size evidence

The bounded `font-size` subset accepts CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels, unitless zero, non-negative percentages, `em` and `rem`, plus the seven absolute-size keywords `xx-small`, `x-small`, `small`, `medium`, `large`, `x-large` and `xx-large`, the relative-size keywords `larger` and `smaller`, and exact case-insensitive CSS-wide `initial`, `inherit` and `unset`. `initial` uses the existing 16px `medium` baseline; `inherit` and `unset` copy the parent computed size, falling back to 16px at the root. CSS-wide keywords must be the complete value; combinations and `revert|revert-layer` remain unsupported. Percentages and `em` resolve against the inherited parent computed font size. `rem` resolves against the computed font size of the document element; when the root element's own `font-size` uses `rem`, it resolves against the 16px initial font size. This unit is supported here only for `font-size`, and remains unsupported in other properties and inside `calc()`. Absolute keywords resolve to the existing finite `ComputedStyle::font_size` scalar, independent of the parent size. Relative keywords select the adjacent entry after rounding the parent size to the nearest value in Acrolium’s seven-entry table; exact ties select the smaller entry. When stepping beyond the `xx-small` or `xx-large` boundary, Acrolium extrapolates from the parent size by the adjacent endpoint ratio (4/5 for `smaller` below the table and 4/3 for `larger` above it). Other out-of-range relative values use the nearest endpoint entry before stepping.

Acrolium uses a fixed `medium` baseline of 16px and the CSS Fonts Level 3 scaling guidance: `xx-small` 3/5, `x-small` 3/4, `small` 8/9, `medium` 1, `large` 6/5, `x-large` 3/2 and `xx-large` 2. The specification permits user agents to tune these factors; the fixed baseline and table are Acrolium’s implementation choice. `xxx-large` and relative units other than `rem` in `font-size` remain unsupported. A relative result outside the finite `f32` range leaves the inherited or earlier computed value in place.

Style tests cover parsing and case handling, `initial|inherit|unset` root fallback and inherited sizing, `rem` root initial-basis and explicit-root resolution, independent parent/root bases, source/declaration order and importance, overflow and negative rejection, the absolute keyword table, nearest-entry rounding, ties, table bounds and inheritance. Layout verifies CSS-wide reset and inherited sizes reach fragment measurement, `rem` reaches text metrics, `x-large` resolves to 24px and both relative keywords affect measured text width. The `font-size-rem.html` render trace captures 30px text from a 20px root. The existing `ComputedStyle` record and per-node storage remain unchanged; a scalar root-font-size value lives only during the style pass. Parser and style-resolution latency were not benchmarked.

## Verification

### Root-relative `rem` slice

- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout font_size -- --nocapture` passed 10 style and 7 layout tests, including root-rem initial-basis, root-resize, cascade, invalid-value and measured-fragment coverage.
- `CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/render-smoke.sh` matched the new `font-size-rem.trace` alongside the existing traces.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` exited 0: workspace all-target check, unit/doc/example tests and strict Clippy passed; the network-dependent HTTPS test remained ignored.
- `cargo +1.95.0 fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.
- No font-size-specific native capture or external-browser comparison was performed.

### CSS-wide keyword slice

- `CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout font_size -- --nocapture` passed 9 style/parser and 6 layout tests, including exact keyword parsing, root fallback, inheritance, cascade precedence, line-height ordering and fragment metrics.
- `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` completed successfully: workspace unit/doc tests, example tests and strict Clippy passed. One live HTTPS test was ignored because it requires network access.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched all seven CPU layout traces.
- `cargo fmt --all -- --check`, `git diff --check` and `./scripts/assert-no-ci.sh` passed.

### Existing font-size subset

- `CARGO_NET_OFFLINE=true cargo test -p acro-style font_size -- --nocapture` passed seven style/parser tests, including both relative keywords and their cascade behavior.
- `CARGO_NET_OFFLINE=true cargo test -p acro-layout relative_font_size_keywords_reach_text_layout_metrics -- --nocapture` passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-layout absolute_font_size_keyword_reaches_text_layout_metrics -- --nocapture` passed.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 check --workspace --all-targets` passed; the seven style font-size tests and focused relative-size layout test also passed on Rust 1.87.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0, including workspace and example tests, all 206 interactive-demo tests, strict Clippy, formatting and the no-hosted-CI guard.
- `./scripts/render-smoke.sh` matched all three CPU trace fixtures.
- The native render smoke from the preceding absolute-keyword slice passed its nine visual baselines, zoomed overlay, block-scroll and single-axis clip pixel probes. That attempt exited before app launch because LaunchServices reported that its server process was unavailable; direct binary launch emitted HIServices connection errors and was interrupted. No new native captures were produced for that slice.
- `git diff --check` passed.

No external-browser comparison, font-size keyword-specific native capture, parser/style latency benchmark or physical-input acceptance was performed. The full CSS Fonts module and browser conformance remain outside this slice.

The supported lengths and scaling guidance refer to [CSS Fonts Level 3, `font-size`](https://www.w3.org/TR/css-fonts-3/#font-size-prop) and [CSS Values and Units Level 3 §5.1.1](https://www.w3.org/TR/css-values-3/#font-relative-lengths).
