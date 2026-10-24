# CSS `white-space: pre` evidence

Acrolium now supports the CSS Text Level 3 `pre` mode for inline text. It preserves spaces and tabs, treats LF as a forced line break, preserves trailing spaces (which can overflow), and suppresses soft wrapping, including `overflow-wrap:anywhere`. The `<pre>` user-agent style selects this mode; an author declaration can override it. Tabs advance to default eight-space stops measured from the nearest block container’s content edge and using that block’s space width. The author `tab-size` property, `pre-wrap` and `break-spaces` remain unsupported. The behavior follows the [CSS Text Level 3 white-space property](https://www.w3.org/TR/css-text-3/#white-space-property) within those limits.

The deterministic layout tests cover preserved leading/interior/trailing spaces, default tab stops from the block edge across inline descendants and after forced breaks, blank lines, trailing LF, `<br>`, spaces-only text nodes, inherited and overridden mode, referenced carriage returns, overflow behavior and the interaction with `overflow-wrap:anywhere`. `tests/fixtures/basic.html` and its trace pin the CPU layout output. The native author-CSS fixture shows preserved spaces, tab stops and a forced line break with system shaping.

## Native visual comparison

The original author-CSS capture is [`author-css-500x520-before-pre.png`](native-render/author-css-500x520-before-pre.png); the capture after adding `pre` but before adding the tab-stop example is [`author-css-500x520-before-tabs.png`](native-render/author-css-500x520-before-tabs.png). Both are 1000×1040 physical pixels at backing scale 2. The comparison used strict same-size alignment, white alpha compositing, no resizing, and a per-channel difference threshold of 3. It reports 26,137 changed pixels (2.5132%), mean absolute error 3.9742, SSIM 0.967049, edge F1 0.841388 and edge changed ratio 0.015413. The difference is expected: the fixture adds two visible lines and shifts later content down. It is not a pixel-equivalence claim.

The complete report, normalized images, overlay, heatmaps, edge maps and masks for this comparison are retained in [`pre-white-space-diff`](native-render/pre-white-space-diff/). Its audit input points to the immutable before-tabs capture so the recorded input hash remains reproducible.

## Default tab-stop comparison

The before-tabs capture above and the current [`author-css-500x520.png`](native-render/author-css-500x520.png) capture are both 1000×1040 pixels. Using the same strict comparison settings, the tab-stop change reports 7,024 changed pixels (0.6754%), mean absolute error 0.5876, SSIM 0.987706, edge F1 0.980916 and edge changed ratio 0.002005. The expected change adds the visible word after a tab and moves it to the next stop. The full report and referenced visual artifacts are in [`pre-tab-stops-diff`](native-render/pre-tab-stops-diff/).

These metrics characterize the two fixture comparisons; they do not establish cross-platform shaping, general CSS conformance or live input delivery. `CARGO_NET_OFFLINE=true ACRO_UPDATE_NATIVE_EVIDENCE=1 CARGO_BUILD_JOBS=1 ./scripts/native-render-smoke.sh` captured all nine native frames and updated their local baselines. A later smoke without the update flag confirmed the checked-in frames matched.
