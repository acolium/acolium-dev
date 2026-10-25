# CSS `user-select` evidence

## Target and contract

This slice implements text selection for CSS Basic User Interface Level 4 `user-select:auto|text|none`. `auto` is the initial value. The property is non-inherited in the cascade; its used `auto` value follows a parent's used `none` state and otherwise resolves to selectable text. Explicit `text` restores selection below a `none` ancestor. `contain`, `all`, editable-host exceptions and pseudo-elements are outside this subset. The normative reference is [CSS Basic User Interface Module Level 4, content selection](https://www.w3.org/TR/css-ui-4/#content-selection).

`none` blocks a selection start within its range and excludes the range's text from selection rectangles and copied text. A nonselectable text range remains in geometric hit data, so it does not redirect pointer targeting and prevents a press from falling through to unrelated text. Pressing such a range leaves an existing selection intact. `pointer-events:none` remains independent and selectable text remains selectable when `user-select` allows it. Focused text inputs keep their separate editing and caret path.

## Before and after

Before this slice, all generated page text participated in text selection and copy. The cascade now resolves the supported values, layout retains the per-source selection flag, paint carries it into geometric text hit regions, and interaction skips disabled ranges for caret hits, selection overlays and copied characters. Explicit `text` descendants remain selectable, and pointer target records are unchanged.

## Deterministic coverage

- The parser accepts case-insensitive `auto`, `text` and `none`, and ignores unsupported `contain` and `all` values.
- Style tests cover the `auto` initial value, following a parent's used `none` state, explicit `text` descendant override, invalid-value omission and `!important` precedence.
- Layout tests verify the policy reaches copy sources and text fragments and leaves the focused input caret path enabled.
- Paint tests verify disabled text retains a geometric hit region with selection disabled.
- Interaction tests drag across disabled text, verify selection rectangles and copy omit its characters, confirm the pointer target remains the disabled text node, and verify pressing it preserves an existing selection. An all-disabled document cannot be selected with Select All.
- The existing pointer-events regression continues to verify that `pointer-events:none` text can still be selected.
- The focused style/layout/paint/scene/interaction test suites passed before the final local gate; final gate status is recorded in the handover.

## Performance observations

One optimized `input_workload` run with 100,000 all-selectable text regions measured drag p50/p95/p99 at 251.417/325.209/525.625 microseconds and copy at 690.125/719.375/740.209 microseconds. There is no matched drag/copy baseline, so these samples support no latency claim. The `ComputedStyle` and `TextFragment` record sizes remain 300 and 104 bytes on the measured Apple arm64 build. `CopyTextNode` grows from 12 to 16 bytes, a four-byte increase per logical copy source; the 65,536-node document limit bounds that payload increase to 256 KiB before vector spare capacity and allocator overhead. Current `TextHitRegion` size is 64 bytes; no prior measurement is recorded. No new cache or scratch allocation was added, and cross-target/RSS effects were not measured.

## Verification limits

No native pointer/text-selection gesture or pixel capture was performed for this slice. CPU tests verify the selection rectangles and copy result; they do not establish physical mouse acceptance. This subset does not claim complete CSS UI or browser conformance.
