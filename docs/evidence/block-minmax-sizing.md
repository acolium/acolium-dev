# Block min/max sizing and overflow behavior evidence

## Supported contract

- `width`, `min-width` and `max-width` accept non-negative CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels and unitless zero; width constraints also accept percentages resolved against the containing block's content width. `width:auto` uses the supported block auto-width calculation. `height`, `min-height` and `max-height` accept non-negative CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels and unitless zero; `height:auto` remains content-based, and percentage heights are unsupported. Only the max properties accept `none`. Unsupported or negative values are ignored.
- Non-replaced block content dimensions are clamped after their tentative used size is calculated. A minimum larger than a maximum wins.
- `box-sizing: content-box|border-box` applies to supported block and replaced-image dimensions and min/max constraints. For `border-box`, layout subtracts the used padding and border edges from the specified size and floors the inner size at zero. Normal-flow block `width:auto` uses the supported available-width calculation, `height:auto` remains content-based, and replaced-image auto dimensions use intrinsic sizing where available. `box-sizing` does not change those base automatic-size calculations, while min/max constraints still bound the resulting size.
- Replaced images use the CSS 2.2 intrinsic-ratio constraint table when both dimensions are automatic and a positive intrinsic size is available. When one dimension is explicit, the dimension and its ratio-derived counterpart are constrained independently; when both are explicit, each is constrained independently.
- A nonzero `min-height` prevents the supported parent/last-child bottom margin-collapse edge; parent/first-child top margins may still collapse. A max-height constraint does not change the computed `height:auto` collapse condition.
- With default `overflow:visible`, descendants remain paintable beyond a max-constrained block. `overflow:hidden|auto|scroll` on supported block and flex containers clips descendants to the padding box, while normal-flow sizing and following-block placement continue to use the container's used dimensions. The [CSS overflow clipping evidence](css-overflow-clipping.md) covers how clipped extents, painting and interaction share those bounds. Nested scroll containers and scroll ranges are not implemented.
- Min/max sizing is not applied to non-replaced inline boxes. Percentage heights, writing modes and intrinsic auto sizing for blocks are outside this subset. The separate decoded-raster `<img>` `object-fit:fill|contain|cover|none|scale-down` and `object-position` subset is recorded in [CSS object-fit evidence](css-object-fit.md); it does not change block sizing. Table-cell widths still use the equal-column table subset.

The sizing rules are based on [CSS 2.2, sections 10.4 and 10.7](https://www.w3.org/TR/CSS22/visudet.html#min-max-widths). Its replaced-element constraint table preserves intrinsic ratios in the both-dimensions-automatic case and gives minimum values precedence when a maximum is smaller. Box conversions follow the [CSS Basic User Interface Module Level 3 `box-sizing` definition](https://www.w3.org/TR/css-ui-3/#box-sizing). Margin-collapse boundaries follow [CSS 2.2, section 8.3.1](https://www.w3.org/TR/CSS22/box.html#collapsing-margins).

## Before and after

Before the min/max slice, layout ignored min/max declarations and reported viewport width as the page width even when emitted content extended farther right. Before overflow clipping, all descendants remained visible and contributed their emitted extents.

After this slice, deterministic fixtures establish:

- `min-width:120px; max-width:30px` produces a 120px content box and a 120px page width in a 100px viewport;
- `height:10px; min-height:50px; max-height:30px` produces a 50px content box;
- a `max-height:8px` parent retains a 20px child, places the following block at the parent's 8px bottom, and reports the child's bottom in page height;
- a fixed 8px height likewise keeps a 20px child outside normal-flow sizing, and the reported page height includes that overflow;
- the intrinsic 32×16 image is constrained to 16×8 by max-width/max-height, expanded to 64×32 by min-width, and a width-attribute image with max-height is constrained to 64×16;
- nonzero min-height allows the first child's top margin to collapse outward but keeps the last child's bottom margin inside the parent.

Fixtures: [`block-minmax.html`](../../tests/fixtures/block-minmax.html), [`image-minmax.html`](../../tests/fixtures/image-minmax.html) and [`minheight-margin.html`](../../tests/fixtures/minheight-margin.html).

## Cost and verification limits

The four min/max `ComputedStyle` fields increased its measured size from 76 to 100 bytes on the target used by that earlier change, or 24 bytes per stored element. The later overflow field size and clip-context costs are recorded in [CSS overflow clipping evidence](css-overflow-clipping.md). Final horizontal extent adds one allocation-free linear scan over emitted layout fragments. No layout speedup is claimed; allocator/RSS and multi-document retained-memory effects are not measured.

`CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed at the verified head, including workspace checks, tests, Clippy and the no-CI assertion. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed after the expected `ComputedStyle` trace-schema update. The non-style lines of `tests/fixtures/basic.trace` were identical before and after. Native capture was attempted and stopped before capture with `NSOSStatusErrorDomain Code=-10822` (`kLSServerCommunicationErr`); no canonical image was updated. The platform-neutral geometry and style tests are the primary evidence, and native pixel appearance remains unverified.
