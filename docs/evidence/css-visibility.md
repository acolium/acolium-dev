# CSS visibility evidence

## Supported contract

Acrolium supports inherited `visibility: visible|hidden`, with `visible` as the initial value. Hidden boxes continue to participate in normal-flow layout and page-extent calculation. Their box backgrounds, borders, images, text, hit targets, link focus targets, selection targets and copied text are suppressed. A descendant can set `visibility:visible` to restore its own rendered and interactive content. The special HTML canvas-background propagation rule is described below. `visibility:collapse`, CSS-wide keywords and accessibility-tree effects are outside this subset.

This follows the `visibility` definition in the [CSS Display Module Level 3](https://www.w3.org/TR/css-display-3/#visibility-property): the property is inherited, hidden boxes still affect layout, visible descendants may override a hidden ancestor, and invisible boxes cannot be interacted with. The current implementation has no full accessibility tree or speech output to verify those separate effects. The special HTML canvas-background rule remains in effect: a `visibility:hidden` body still generates boxes, so its background is propagated to the canvas under [CSS Backgrounds and Borders Module Level 3](https://www.w3.org/TR/css-backgrounds-3/#special-backgrounds). A style regression pins that case.

## Deterministic and native evidence

The style parser regression accepts `visible` and `hidden` and ignores `collapse`. Cascade coverage pins the initial value, inheritance and a visible descendant override. The paint regression verifies hidden block geometry remains in layout, following content stays after that geometry, hidden backgrounds/text/links produce no draw or hit data, hidden text is omitted from copy sources, and an explicitly visible descendant remains paintable and hittable. A canvas-background regression verifies a hidden body still supplies its background to the canvas. `tests/fixtures/author-css.html` includes the same visible/hidden combination for native pixel capture.

## Verification

The author-CSS native frame is 1000×1040 physical pixels at backing scale 2. Compared with the pre-visibility capture, the visual diff is `similar`: 2,193 pixels changed (0.2109%), MAE 0.2140, SSIM 0.99461 and edge F1 0.95815. The combined changed-pixel bounds are `[1,509,371,571]` in exclusive coordinates. The diff shows the visible descendant text; the hidden parent's magenta background and hidden text do not appear. Images were compared without resizing, with padding normalization and white alpha compositing. The comparator report and artifacts are in [`visibility-diff`](native-render/visibility-diff/).

The current author-CSS frame has 49 paint commands, 4 renderer draw calls, 48,816 used vertex-buffer bytes and 73,016 uploaded bytes; GPU capacity is 8,419,968 bytes. The prior overflow-only frame had 42 commands and 3 draws. The fixture now also includes visible preformatted text and a tab-stop example, so these counts are fixture-specific evidence rather than a performance result. Its whitespace and forced-line-break rendering comparison is recorded in [CSS `white-space: pre` evidence](css-white-space-pre.md).

Verification: `CARGO_NET_OFFLINE=true ./scripts/check-local.sh` passed workspace tests, strict Clippy, formatting and local policy gates; this head included 97 layout, 50 style and 9 paint tests. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched the updated default-style trace. `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed all nine native frames after explicitly updating the author-CSS baseline, then passed again without updating tracked evidence. Native image capture verifies rendering, not live pointer, keyboard or clipboard delivery.
