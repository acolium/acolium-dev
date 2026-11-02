# CSS `text-transform` — bounded ASCII uppercase evidence

## Scope

The current [CSS Text Level 3 Candidate Recommendation Draft](https://www.w3.org/TR/css-text-3/#text-transform-property) defines `text-transform` as inherited, with initial value `none`. The property is presentational: it does not alter underlying content and must not change plain-text copy. The W3C's current published version is the 2026-08-14 Candidate Recommendation Draft.

Acrolium currently supports a narrower subset:

- `none` and `uppercase`, plus CSS-wide `initial`, `inherit` and `unset`.
- Uppercase maps only ASCII `a` through `z` to `A` through `Z` in ordinary DOM text before shaping and line planning. Every non-ASCII byte remains unchanged.
- Original DOM text remains the source for source ranges, selection/copy lookup, and script-visible content. A distinct rendered source is used for display; the unshaped WGPU fallback reads that rendered source.
- The mapping preserves byte length and every non-ASCII byte. `TextResourcesBuilder::push_transformed_shared()` rejects any rendered string outside that exact mapping, so existing byte offsets remain valid.
- Retained rendered bytes are reported in `TextResourceStats::rendered_source_bytes` and `TextResourceMemoryStats::rendered_source_capacity_bytes`, and included in `accounted_bytes()`.
- Text-state input and textarea values and placeholders are not transformed by layout.

This does not provide full CSS Text Level 3 casing. Non-ASCII Unicode case mappings, conditional or language-specific rules, length-changing mappings, `lowercase`, `capitalize`, `full-width` and `full-size-kana` remain unsupported.

## Deterministic evidence

- `acro-style` parser coverage accepts the supported keywords case-insensitively and omits unsupported transforms. Cascade coverage checks inherited values, CSS-wide behavior, source order, invalid values and `!important`.
- `acro-text` coverage verifies original/rendered source access, byte-identical offsets, mapping rejection and retained rendered-byte accounting.
- `acro-scene` coverage uses a deterministic measurer to prove that uppercase changes measured width, while the original `aﬀ` source remains available to the copy node and link hit geometry remains interactive.
- The focused scene regression failed before implementation: untransformed width was 16px where the ASCII-uppercase display width was 24px. It passes after implementation.
- The full local check script passed workspace checks, tests, examples and strict Clippy on Rust 1.95.0. Focused style, text-resource and scene regressions passed. Rust 1.87 was not run for this slice.
- Formatting, `git diff --check` and the no-hosted-CI guard passed. No native screenshot or pixel comparison was obtained, and no allocation, latency or RSS benchmark was run.

The test suite covers the bounded source and interaction contracts; it does not establish full CSS Text conformance or native rendered pixels.
