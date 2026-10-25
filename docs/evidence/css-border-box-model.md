# CSS border and box-model evidence

## Supported behavior

The embedded CSS subset accepts one to four `border-style` values (`none`, `hidden` or `solid`) with standard top/right/bottom/left expansion, plus all four per-side style longhands. It accepts one uniform `border-color` (a color accepted by the existing parser or `currentColor`), one to four `border-width` values, and four per-side width longhands; widths accept non-negative pixel lengths, unitless zero, and `thin`/`medium`/`thick` mapped to 1px/3px/5px. Invalid declaration values are ignored atomically. `none` and `hidden` both use zero used widths and emit no paint on their sides; hidden's collapsed-table conflict behavior remains unsupported. The bounded uniform `border` shorthand and supported border radii are described in [CSS border shorthand evidence](css-border-shorthand.md) and [CSS border-radius evidence](css-border-radius.md). Per-side colors, border side shorthands and other border styles are not implemented. The initial style is `none`; when a solid border has no explicit width, the implementation uses 3 CSS pixels for the CSS `medium` default.

The original border slice added block boxes, block images and structural table cells. PR #10 later reuses the same `Border` representation and paint path for the supported wrapped inline-box and decorated inline-image subset; see [inline formatting evidence](inline-formatting.md). This is still not full CSS inline/table border behavior: direction-dependent inline edges, empty decorated inline boxes, per-side colors, border collapse/spacing and complete block-in-inline splitting remain unsupported.

The box-model and collapse behavior is a bounded implementation of the [CSS 2.2 box model and border properties](https://www.w3.org/TR/CSS22/box.html), with `currentColor` resolved from the final cascaded text color as defined by [CSS Backgrounds and Borders](https://www.w3.org/TR/css-backgrounds-3/). Non-replaced block content width accounts for horizontal padding and used borders, and the border box includes those widths. Block images and structural table cells carry the same border data to paint. Nonzero top/bottom borders stop the corresponding supported parent/child or bottom-edge margin collapse; any nonzero border prevents an empty block from collapsing through. This does not claim full CSS box sizing, border-style, inline formatting, or table-border conformance.

Paint emits each visible box background followed immediately by that box's border as up to four non-overlapping `FillRect` strips, preserving layout/tree order between box fragments. This prevents an ancestor border from being emitted after a later descendant background when relative positioning causes overlap. The existing rectangle path carries those commands through the scene and GPU layers. Rounded boxes carry a fixed four-side solid mask; the GPU ring emits only selected contour segments using fixed stack geometry buffers. A corner segment belongs to the nearer side at its angular midpoint; CSS Backgrounds and Borders Level 3 leaves joins between differing border styles undefined. No per-frame side buffer is allocated. A box with zero used border widths emits no border commands; both `none` and `hidden` have zero used widths.

This is still a simplified paint model rather than the complete CSS painting/stacking algorithm. Box fragments are emitted before the later image/text phases, and there are no stacking contexts or z-index model yet. The review-order regression fixes the border/background inversion introduced by the two-pass border implementation; it does not promote the display list to full CSS Appendix E conformance.

## Deterministic evidence

- `borders_are_non_inherited_and_current_color_resolves_after_cascade` checks the supported style cascade and default non-inheritance.
- `parses_solid_border_style_explicit_widths_and_uniform_color` checks four-side width expansion and atomic rejection of unsupported/invalid values.
- `expands_border_style_values_and_parses_each_side_longhand` checks one-to-four-value expansion, all side longhands, and invalid-value rejection.
- `per_side_border_styles_cascade_with_shorthands_and_importance` checks source order, `!important`, and per-side used widths.
- `per_side_border_styles_only_add_solid_sides_to_box_geometry` checks block content and border-box geometry with mixed solid/hidden/none sides.
- `per_side_border_styles_reach_rectangular_and_rounded_paint` checks exact rectangular strips and rounded-ring side masks.
- `rounded_border_emits_only_selected_side_segments` and `rounded_border_corner_segments_split_at_each_angular_bisector` check bounded allocation behavior and deterministic corner ownership in the GPU geometry path.
- `solid_borders_contribute_to_block_box_and_content_geometry` checks the content/padding/border/margin coordinates with distinct values on every side.
- `table_cell_borders_reduce_content_area_and_increase_row_height` checks table-cell content origin and used row height.
- `parent_child_top_margins_collapse_only_when_adjoining`, `parent_bottom_margin_collapses_with_its_last_block_child`, and `empty_block_margins_collapse_through_nested_margin_chains` check border collapse boundaries.
- `solid_box_borders_emit_non_overlapping_fill_rectangles` checks all four generated paint strips and their coordinates.
- `parent_border_paints_before_descendant_background` checks that each parent's border is emitted before a later descendant box background.
- Later inline-formatting tests pin wrapped inline fragments, per-fragment background/border order and decorated inline-image border geometry using the same representation.
- `ComputedStyle` measured 132 bytes in the arm64 build at the border commit, compared with 108 bytes in the pre-border evidence. Later percentage-width state raised the recorded arm64 measurement to 140 bytes. These are target observations, not cross-platform Rust layout guarantees.

The device-independent trace smoke checks style/layout/paint integration. The border implementation initially changed the checked trace only by adding border fields; later PR #10 features add their own recorded trace fields as documented elsewhere. No fresh native pixel evidence is claimed for the PR #10 border/inline head: the development host's native launcher failed before a current-head capture completed.

## Verification history

Focused implementation checks included:

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-style
CARGO_NET_OFFLINE=true cargo test -p acro-layout
CARGO_NET_OFFLINE=true cargo test -p acro-paint solid_box_borders_emit_non_overlapping_fill_rectangles
```

A temporary style unit-test probe printed the 132-byte `ComputedStyle` measurement and was removed afterward. The later `parent_border_paints_before_descendant_background` regression was added by reviewer commit `e5e5c8bcbb5fc7b31f6fbe5fb2d1cc2114bdaaa5`; that reviewer commit was source-reviewed but was not executed in the reviewer environment. Historical implementation-head results are not a substitute for rerunning the final review head; the current agent handover records the required final verification boundary.
