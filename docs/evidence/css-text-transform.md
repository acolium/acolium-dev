# CSS `text-transform` — bounded Unicode uppercase and full-width evidence

## Scope

The current [CSS Text Level 3 Candidate Recommendation Draft](https://www.w3.org/TR/css-text-3/#text-transform-property) defines `text-transform` as inherited, with initial value `none`. The property is presentational: it does not alter underlying content and must not change plain-text copy. The W3C's current published version is the 2026-08-14 Candidate Recommendation Draft, which lists `full-width` and `full-size-kana` as at-risk features. Its mapping rule uses Unicode `<wide>` and `<narrow>` decomposition mappings; see [UAX #11](https://www.unicode.org/reports/tr11/) and the [Unicode 17.0.0 UCD](https://www.unicode.org/Public/17.0.0/ucd/).

Acrolium supports a bounded subset:

- `none`, `uppercase` and standalone `full-width`, plus CSS-wide `initial`, `inherit` and `unset`. Multiple transform keywords are not accepted.
- Ordinary DOM text uses generated Unicode 17.0.0 default per-scalar full uppercase mappings before shaping and line planning. The table is generated with Rust 1.95.0, checks `char::UNICODE_VERSION`, and is checked in so runtime output does not vary with the compiler's Unicode tables. The official [Unicode 17.0.0 UCD](https://www.unicode.org/Public/17.0.0/ucd/) includes `UnicodeData.txt` and `SpecialCasing.txt`; the latter records both multi-character and conditional mappings.
- `full-width` maps printable ASCII U+0021–U+007E to U+FF01–U+FF5E and applies the Unicode 17.0.0 `<wide>` reverse and `<narrow>` forward decomposition mappings to 131 non-ASCII code points. U+0020 remains unchanged, as do characters without one of these mappings. The preserved-whitespace U+0020 → U+3000 rule is not implemented.
- Original DOM text remains the source for script-visible content, copy and source selection. Text hit regions carry separate original-source and rendered-source byte ranges. Shaped and fallback caret/selection geometry maps rendered clusters or graphemes back to original source graphemes; several rendered cells from one expansion remain one caret and selection unit. Copy reads the original text.
- Expansion cells remain atomic at emergency wrapping boundaries such as `overflow-wrap:anywhere` and `word-break:break-all`.
- A transformed resource retains a rendered string only when the full mapping fits the 4 MiB per-resource and 16 MiB per-collection rendered-byte budgets. Sparse source/rendered checkpoints are retained when byte lengths change or a non-ASCII mapping could change grapheme boundaries; they are capped at 1 MiB per collection. If a transformation would exceed any budget, that resource keeps its original source and is not transformed.
- Text-control values and placeholders are not transformed by layout.

This is not full CSS Text Level 3 conformance. Contextual or language-specific casing, `lowercase`, `capitalize`, preserved-space transformation, `full-size-kana`, combined transform keywords and other CSS Text behavior remain unsupported.

The generated mapping table comes from Unicode 17.0.0 UCD `UnicodeData.txt` at [the official download](https://www.unicode.org/Public/17.0.0/ucd/UnicodeData.txt), SHA-256 `2e1efc1dcb59c575eedf5ccae60f95229f706ee6d031835247d843c11d96470c`. Reproduce it by downloading that file, checking the hash with `shasum -a 256`, compiling `scripts/generate_unicode_full_width.rs` with Rust 1.95.0, and passing the file path to the resulting executable. The generator rejects duplicate or multi-scalar mappings. The derived Unicode data's copyright and permission notice is in [UNICODE_LICENSE_V3.txt](../../LICENSES/UNICODE_LICENSE_V3.txt).

## Deterministic evidence

- `acro-style` parser coverage accepts the supported keywords case-insensitively and omits unsupported transforms. Cascade coverage checks inheritance, CSS-wide behavior, source order, invalid values and `!important`.
- `acro-text` verifies `aßﬀé` → `ASSFFÉ`, all 94 printable ASCII full-width mappings, representative mappings for currency, half-width kana/voicing, Hangul and symbols, unchanged spaces/unmapped characters, source/rendered grapheme ranges, sparse checkpoints, memory accounting and whole-source fallback on budget exhaustion. It also covers `α` + U+0345 → `ΑΙ`, where one source grapheme becomes two rendered graphemes despite equal byte and scalar counts.
- `scripts/generate_unicode_full_width.rs` tests mapping direction from both decomposition tags and rejects duplicate or multi-scalar entries. The generated 131-entry table matches the checked-in file byte-for-byte when regenerated from the pinned UCD download and recorded SHA-256.
- `acro-layout` verifies uppercase expansion remains atomic for both emergency wrap modes, Unicode full-width text uses rendered measurement and wraps at transformed width, and input placeholders remain unchanged. `acro-interaction`, `acro-scene` and `acro-engine` verify shaped and fallback source-grapheme carets, selection geometry, original-text copy, rendered display and interactive link hit geometry.
- The targeted seven-package suite passed on Rust 1.87.0 and 1.95.0. The serial `scripts/check-local.sh` gate passed on Rust 1.95.0, including workspace checks, unit and doc tests, example tests and strict Clippy with `-D warnings`.
- Formatting, `git diff --check` and the no-hosted-CI guard passed. No native screenshot or pixel comparison was obtained, and no allocation, latency or RSS benchmark was run.

These tests establish the bounded source and interaction contracts; they do not establish full CSS Text conformance, native rendered pixels or performance improvements.
