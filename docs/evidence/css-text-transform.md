# CSS `text-transform` — bounded Unicode 17 uppercase evidence

## Scope

The current [CSS Text Level 3 Candidate Recommendation Draft](https://www.w3.org/TR/css-text-3/#text-transform-property) defines `text-transform` as inherited, with initial value `none`. The property is presentational: it does not alter underlying content and must not change plain-text copy. The W3C's current published version is the 2026-08-14 Candidate Recommendation Draft.

Acrolium supports a bounded subset:

- `none` and `uppercase`, plus CSS-wide `initial`, `inherit` and `unset`.
- Ordinary DOM text uses generated Unicode 17.0.0 default per-scalar full uppercase mappings before shaping and line planning. The table is generated with Rust 1.95.0, checks `char::UNICODE_VERSION`, and is checked in so runtime output does not vary with the compiler's Unicode tables. The official [Unicode 17.0.0 UCD](https://www.unicode.org/Public/17.0.0/ucd/) includes `UnicodeData.txt` and `SpecialCasing.txt`; the latter records both multi-character and conditional mappings.
- Original DOM text remains the source for script-visible content, copy and source selection. Text hit regions carry separate original-source and rendered-source byte ranges. Shaped and fallback caret/selection geometry maps rendered clusters or graphemes back to original source graphemes; several rendered cells from one expansion remain one caret and selection unit. Copy reads the original text.
- Expansion cells remain atomic at emergency wrapping boundaries such as `overflow-wrap:anywhere` and `word-break:break-all`.
- A transformed resource retains a rendered string only when the full mapping fits the 4 MiB per-resource and 16 MiB per-collection rendered-byte budgets. Sparse source/rendered checkpoints are retained when byte lengths change or a non-ASCII mapping could change grapheme boundaries; they are capped at 1 MiB per collection. If a transformation would exceed any budget, that resource keeps its original source and is not transformed.
- Text-control values and placeholders are not transformed by layout.

This is not full CSS Text Level 3 casing. Contextual or language-specific casing and `lowercase`, `capitalize`, `full-width` and `full-size-kana` remain unsupported. The implementation does not claim full CSS Text conformance.

## Deterministic evidence

- `acro-style` parser coverage accepts the supported keywords case-insensitively and omits unsupported transforms. Cascade coverage checks inheritance, CSS-wide behavior, source order, invalid values and `!important`.
- `acro-text` verifies `aßﬀé` → `ASSFFÉ`, source/rendered range mapping, Unicode 17 mapping validation, sparse checkpoints, memory accounting, atomic fallback on crosswalk budget exhaustion, and the equal-byte-count mapping `α` + U+0345 → `ΑΙ` where one source grapheme becomes two rendered graphemes.
- `acro-layout` verifies that both length-changing and grapheme-boundary-changing mappings stay together for both emergency wrap modes. `acro-interaction`, `acro-scene` and `acro-engine` verify shaped and unshaped source caret offsets, selection geometry, original-text copy, rendered display and hit geometry.
- The targeted six-crate suite passed on Rust 1.87.0 and 1.95.0. `cargo check --workspace --all-targets`, the workspace unit tests, and example tests passed on Rust 1.95.0. Two example tests timed out in one rerun under concurrent load and passed when rerun individually with one test thread. Strict workspace Clippy with `-D warnings` passed.
- Formatting, `git diff --check` and the no-hosted-CI guard passed. No native screenshot or pixel comparison was obtained, and no allocation, latency or RSS benchmark was run.

These tests establish the bounded source and interaction contracts; they do not establish full CSS Text conformance, native rendered pixels or performance improvements.
