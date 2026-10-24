# CSS `white-space: break-spaces` evidence

The inherited CSS Text Level 3 subset accepts `white-space: break-spaces`. It preserves tabs, U+0020 spaces and Unicode `Zs` separators other than U+00A0 NO-BREAK SPACE, creates soft-wrap opportunities after each preserved space or tab and each such separator, and counts them at line edges when selecting a fitting break. U+00A0 remains nonbreaking. LF remains a forced break. Chosen breaks remain on grapheme and supplied shaped-cluster boundaries. `overflow-wrap: anywhere` and `word-break: break-all` continue to supply their existing emergency opportunities.

The deterministic line-planner test covers a sequence of adjacent spaces, trailing spaces and source-range coverage. The layout test verifies per-space wrapping, trailing-space line width, a Unicode em space, and the distinct hanging behavior of `pre-wrap`. The mode adds no retained layout fields or new scratch buffer; planner output and text fragments can still grow with the number of selected lines. No performance or native pixel benchmark was run for this change.

This implementation follows the [CSS Text Level 3 `white-space` property](https://www.w3.org/TR/css-text-3/#white-space-property). The `tab-size` property, language tailoring, intrinsic sizing and broader CSS Text conformance remain unsupported.
