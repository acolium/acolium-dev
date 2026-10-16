# HTML parser conformance evidence

This record covers the bounded tokenizer and table-tree improvements delivered in the Stage 6–8 commits on `codex/renderer-cache-memory`, plus the first typed image-format validation slice from Stage 9. Parser behavior is grounded in the [WHATWG HTML parsing algorithm](https://html.spec.whatwg.org/multipage/parsing.html); this does not claim full parser or image-loading lifecycle conformance.

## Implemented behavior and deterministic evidence

| Area | Behavior exercised | Evidence |
| --- | --- | --- |
| Script data | Escaped and double-escaped transitions; a matching `</script>` inside double-escaped content remains text; end-tag matching is ASCII case-insensitive; `</scriptx>` and `</script=...>` do not close the element; `-->` returns to the correct state. | `tests/fixtures/script-data.html`; `script_*` tests in `crates/acro-html/src/lib.rs`; commit `679b476`. |
| Table insertion | Non-whitespace text and misplaced phrasing content are inserted before the nearest table in source order; whitespace-only runs stay in table structure; `&nbsp;` is treated as non-whitespace for this rule. | `tests/fixtures/table-foster.html`; `table_fixture_foster_parents_inappropriate_content_and_bounds_nested_tables` in `crates/acro-html/src/lib.rs`; commit `ba8fe92`. |
| Table scope | Nested tables remain inside cells; a new table outside a cell closes the previous table context; implied `tbody`, `tr`, and `colgroup` elements are present; table section, row, cell, caption, and column-group end tags are scoped to the open table. | `table_fixture_*` and `table_columns_*` tests in `crates/acro-html/src/lib.rs`; commit `ba8fe92`. |
| DOM insertion order | `Document::insert_before` preserves first/last child links, inserts at the requested sibling boundary, and rejects a reference from another parent. | `insert_before_preserves_sibling_order_and_rejects_wrong_parent` in `crates/acro-dom/src/lib.rs`; commit `ba8fe92`. |
| Numeric references | Null, surrogate, and out-of-range inputs become U+FFFD; all 32 C1 values use the HTML replacement table; other tested control references and noncharacters pass through; semicolon omission remains supported. | `numeric_*` tests in `crates/acro-html/src/lib.rs`. |
| Named references | Longest matching prefixes, multi-codepoint replacements, semicolonless text references, and ASCII alphanumeric/equals ambiguity in attributes are covered. | `named_*` and `semicolonless_*` tests in `crates/acro-html/src/lib.rs`. |
| Image format boundary | A declared PNG/JPEG format must match the encoded signature, including when a source key already exists; mismatch does not add a resource. Existing encoded/decoded bounds and immutable resource behavior remain in force. | `declared_image_format_must_match_the_encoded_signature` in `crates/acro-image/src/lib.rs`; current API `ImageResourcesBuilder::push_encoded_with_format`. |

## Commands and results

- `CARGO_NET_OFFLINE=true cargo test -p acro-html` — passed, 31 unit tests and 0 doc tests.
- `CARGO_NET_OFFLINE=true cargo test -p acro-dom -p acro-html` — passed after the table/DOM changes, 5 DOM tests and 29 HTML tests.
- `CARGO_NET_OFFLINE=true cargo test -p acro-image` — passed, 6 unit tests and 0 doc tests.
- `python3 scripts/generate-html-entities.py && git diff --exit-code -- crates/acro-html/src/named_character_references.rs` — passed; regeneration did not change the generated table.
- `cargo fmt --all` — run after source changes.
- `git diff --check` — passed after the Stage 7 table/DOM changes.

## Limits

The parser still uses a deliberately bounded tree-builder subset. It does not implement every HTML insertion mode, active formatting element reconstruction, foster-parenting insertion-location edge case, comments in the DOM, foreign content, or script execution. The tests establish the listed contracts and do not substitute for a full html5lib or browser conformance suite.

The image decoder still accepts caller-provided encoded bytes synchronously. The repository has no URL resolver, network loader, response MIME parser, bounded decode scheduler, browser event loop, or page-resource lifecycle to connect to this format-validation boundary. No asynchronous or browser-level loading claim is made.
