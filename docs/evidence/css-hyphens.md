# CSS Text `hyphens` subset

Acrolium implements a bounded explicit soft-hyphen subset of CSS Text Level 3. The supported inherited values are `none` and `manual`; `manual` is the initial value. `hyphens:none` suppresses line-break opportunities introduced by U+00AD SOFT HYPHEN. In simple left-to-right text, `manual` accounts for a shaped U+2010 HYPHEN only when the planner selects the U+00AD opportunity, then emits that glyph as a separate layout fragment.

The generated glyph is outside the DOM text resource and `CopyTextNode` list. Copy therefore retains the original U+00AD, and text selection remains mapped to original source ranges. The generated fragment has a pointer hit region but is excluded from text selection; a link target is carried through the fragment when the source text belongs to a link.

The current implementation does not emit a generated glyph for `white-space:nowrap`, `overflow-wrap:anywhere|break-word`, `word-break:break-all`, `line-break:anywhere`, or a text node with a right-to-left bidi run. In those cases, it keeps the pre-existing Unicode opportunity behavior. Soft hyphens are planned within one text resource only; editable input and textarea value layout use a separate path. `hyphens:auto`, language dictionaries, `hyphenate-character`, RTL glyph placement, shaping across adjacent DOM text nodes and broad CSS Text conformance remain unsupported. An unsupported `hyphens:auto` declaration is ignored by the CSS parser.

## Deterministic evidence

- `acro-style` tests parser keywords, inheritance, `initial`, `unset`, unsupported `auto`, the sparse override lookup and memory-capacity accounting.
- `acro-text` tests planner fit with the visible hyphen width, suppression under `none`, emergency-wrap exclusions, malformed widths and preservation of source ranges.
- `acro-layout` uses a deterministic measurer whose U+00AD advance is zero and U+2010 advance is eight CSS pixels. At a 24px width, `manual` emits a separate U+2010 only on the selected break, retains the original copy source, and `none` keeps the unbroken source on one line without a generated fragment.
- The 2026-11-05 `line_planner` benchmark run reports, for the synthetic 4 KiB source, baseline/manual medians of 189.429/176.312 µs with 103,772 retained scratch bytes; for the synthetic 64 KiB source, 4,791.271/3,937.979 µs with 1,660,252 retained scratch bytes. Both modes report the same line count in these fixtures. These single-run synthetic planner measurements are workload characterization only; they do not establish a product performance improvement or layout/render latency.

The normative property definition is [CSS Text Module Level 3 §5.3](https://www.w3.org/TR/css-text-3/#hyphenation). The current behavior is narrower than that specification.
