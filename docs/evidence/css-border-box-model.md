# Solid border and box-model evidence

## Supported behavior

The embedded CSS subset accepts one `border-style` value (`none` or `solid`), one uniform `border-color` (a color accepted by the existing parser or `currentColor`), and one to four `border-width` values (non-negative pixel lengths or unitless zero). Invalid declaration values are ignored atomically. The `border` shorthand, per-side style/color properties, other border styles, border radii, and inline box borders are not implemented. The initial style is `none`; when a solid border has no explicit width, the implementation uses 3 CSS pixels for the CSS `medium` default.

The box-model and collapse behavior is a bounded implementation of the [CSS 2.2 box model and border properties](https://www.w3.org/TR/CSS22/box.html), with `currentColor` resolved from the final cascaded text color as defined by [CSS Backgrounds and Borders](https://www.w3.org/TR/css-backgrounds-3/). Non-replaced block content width accounts for horizontal padding and used borders, and the border box includes those widths. Block images and structural table cells carry the same border data to paint. Nonzero top/bottom borders stop the corresponding supported parent/child or bottom-edge margin collapse; any nonzero border prevents an empty block from collapsing through. This does not claim full CSS box sizing, border-style, or table-border conformance.

Paint emits each border as up to four non-overlapping `FillRect` strips. The existing rectangle path carries those commands through the scene and GPU layers. No renderer-specific border primitive or per-side allocation is introduced. A box without a visible solid border emits no border commands.

## Deterministic evidence

- `borders_are_non_inherited_and_current_color_resolves_after_cascade` checks the supported style cascade and default non-inheritance.
- `parses_solid_border_style_explicit_widths_and_uniform_color` checks four-side width expansion and atomic rejection of unsupported/invalid values.
- `solid_borders_contribute_to_block_box_and_content_geometry` checks the content/padding/border/margin coordinates with distinct values on every side.
- `table_cell_borders_reduce_content_area_and_increase_row_height` checks table-cell content origin and used row height.
- `parent_child_top_margins_collapse_only_when_adjoining`, `parent_bottom_margin_collapses_with_its_last_block_child`, and `empty_block_margins_collapse_through_nested_margin_chains` check border collapse boundaries.
- `solid_box_borders_emit_non_overlapping_fill_rectangles` checks all four generated paint strips and their coordinates.
- `ComputedStyle` measured 132 bytes in the current arm64 build, compared with 108 bytes in the pre-border evidence. The added `Border` storage accounts for 24 bytes per style. This is a target observation, not a cross-platform layout guarantee.

The device-independent trace smoke still checks style/layout/paint integration. The `basic.html` trace changes only because its `BoxFragment` and `ComputedStyle` debug snapshots now include border fields; its 18 paint-command count and recorded geometry remain unchanged. No native pixel evidence is claimed for this border implementation: the earlier native launcher attempt failed at LaunchServices with `NSOSStatusErrorDomain -10822`, before a capture was produced.

## Verification

The focused checks passed during implementation:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-paint solid_box_borders_emit_non_overlapping_fill_rectangles
```

A temporary style unit-test probe printed the 132-byte `ComputedStyle` measurement and was removed immediately afterward. The complete workspace gate and render trace smoke are recorded in the current agent handover after final verification.
