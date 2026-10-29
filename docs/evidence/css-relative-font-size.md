# CSS font-size evidence

The bounded `font-size` subset accepts CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels, unitless zero, non-negative percentages and `em`, plus the seven absolute-size keywords `xx-small`, `x-small`, `small`, `medium`, `large`, `x-large` and `xx-large`, and the relative-size keywords `larger` and `smaller`. Percentages and `em` resolve against the inherited parent computed font size. Absolute keywords resolve to the existing finite `ComputedStyle::font_size` scalar, independent of the parent size. Relative keywords select the adjacent entry after rounding the parent size to the nearest value in Acrolium’s seven-entry table; exact ties select the smaller entry. When stepping beyond the `xx-small` or `xx-large` boundary, Acrolium extrapolates from the parent size by the adjacent endpoint ratio (4/5 for `smaller` below the table and 4/3 for `larger` above it). Other out-of-range relative values use the nearest endpoint entry before stepping.

Acrolium uses a fixed `medium` baseline of 16px and the CSS Fonts Level 3 scaling guidance: `xx-small` 3/5, `x-small` 3/4, `small` 8/9, `medium` 1, `large` 6/5, `x-large` 3/2 and `xx-large` 2. The specification permits user agents to tune these factors; the fixed baseline and table are Acrolium’s implementation choice. `xxx-large`, `rem`, and other relative units remain unsupported. A relative result outside the finite `f32` range leaves the inherited or earlier computed value in place.

Style tests cover parsing and case handling, the absolute keyword table, nearest-entry rounding, ties, table bounds, inheritance, cascade order and importance, invalid values and existing relative sizing. Layout verifies `x-large` resolves to 24px and that both relative keywords affect measured text width. No computed-style fields, per-node storage, cache or scratch buffer were added. Parser and style-resolution latency were not benchmarked. Existing render fixtures do not specifically exercise the font-size keyword table.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-style font_size -- --nocapture` passed seven style/parser tests, including both relative keywords and their cascade behavior.
- `CARGO_NET_OFFLINE=true cargo test -p acro-layout relative_font_size_keywords_reach_text_layout_metrics -- --nocapture` passed.
- `CARGO_NET_OFFLINE=true cargo test -p acro-layout absolute_font_size_keyword_reaches_text_layout_metrics -- --nocapture` passed.
- `CARGO_NET_OFFLINE=true cargo +1.87.0 check --workspace --all-targets` passed; the seven style font-size tests and focused relative-size layout test also passed on Rust 1.87.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0, including workspace and example tests, all 206 interactive-demo tests, strict Clippy, formatting and the no-hosted-CI guard.
- `./scripts/render-smoke.sh` matched all three CPU trace fixtures.
- The native render smoke from the preceding absolute-keyword slice passed its nine visual baselines, zoomed overlay, block-scroll and single-axis clip pixel probes. In this slice, `./scripts/native-render-smoke.sh` exited before app launch because LaunchServices reported that its server process was unavailable; direct binary launch emitted HIServices connection errors and was interrupted. No new native captures were produced.
- `git diff --check` passed.

No external-browser comparison, font-size keyword-specific native capture, parser/style latency benchmark or physical-input acceptance was performed. The full CSS Fonts module and browser conformance remain outside this slice.

The supported lengths and scaling guidance refer to [CSS Fonts Level 3, `font-size`](https://www.w3.org/TR/css-fonts-3/#font-size-prop).
