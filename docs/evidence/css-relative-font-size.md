# CSS font-size evidence

The bounded `font-size` subset accepts pixel lengths, unitless zero, non-negative percentages and `em`, plus the seven absolute-size keywords `xx-small`, `x-small`, `small`, `medium`, `large`, `x-large` and `xx-large`. Percentages and `em` resolve against the inherited parent computed font size. Absolute keywords resolve to the existing finite `ComputedStyle::font_size` scalar, independent of the parent size.

Acrolium uses a fixed `medium` baseline of 16px and the CSS Fonts Level 3 scaling guidance: `xx-small` 3/5, `x-small` 3/4, `small` 8/9, `medium` 1, `large` 6/5, `x-large` 3/2 and `xx-large` 2. The specification permits user agents to tune these factors; the fixed baseline and table are Acrolium’s implementation choice. Relative-size keywords `larger` and `smaller`, `xxx-large`, `rem`, other relative units and non-finite `f32` results remain unsupported.

Style tests cover parsing and case handling, the keyword table, inheritance, cascade order and importance, invalid values and existing relative sizing. Layout verifies `x-large` resolves to 24px and affects measured text width. No computed-style fields, per-node storage, cache or scratch buffer were added. Parser and style-resolution latency were not benchmarked. Existing render fixtures do not specifically exercise the font-size keyword table.

## Verification

- `CARGO_NET_OFFLINE=true cargo test -p acro-style font_size -- --nocapture` passed six style/parser tests, including all seven keywords and their cascade behavior.
- `CARGO_NET_OFFLINE=true cargo test -p acro-layout absolute_font_size_keyword_reaches_text_layout_metrics -- --nocapture` passed.
- `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` exited 0, including workspace and example tests, all 206 interactive-demo tests, strict Clippy, formatting and the no-hosted-CI guard.
- `./scripts/render-smoke.sh` matched all three CPU trace fixtures.
- `./scripts/native-render-smoke.sh` passed nine visual baselines, zoomed overlay, block-scroll and single-axis clip pixel probes, with tracked evidence unchanged. The native fixtures do not specifically exercise absolute font-size keywords.
- `git diff --check` passed.

No external-browser comparison, font-size keyword-specific native capture, parser/style latency benchmark or physical-input acceptance was performed. The full CSS Fonts module and browser conformance remain outside this slice.

The supported lengths and scaling guidance refer to [CSS Fonts Level 3, `font-size`](https://www.w3.org/TR/css-fonts-3/#font-size-prop).
