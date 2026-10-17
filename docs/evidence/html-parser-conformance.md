# HTML parser conformance evidence

This record covers the original bounded tokenizer/tree work delivered on `codex/renderer-cache-memory`, the typed image-format validation slice, and later parser hardening through PR #8. Parser behavior is grounded in the [WHATWG HTML parsing algorithm](https://html.spec.whatwg.org/multipage/parsing.html); this does not claim full parser or image-loading lifecycle conformance.

## Implemented behavior and deterministic evidence

| Area | Behavior exercised | Evidence |
| --- | --- | --- |
| HTML ASCII whitespace | Only TAB, LF, FF, CR and SPACE delimit tokenizer names/values; U+000B remains part of attribute names and unquoted values and cannot terminate RCDATA/script end-tag candidates. A byte-domain test checks all 256 possible byte values. | `html_ascii_whitespace_is_exactly_the_five_html_bytes`, `rcdata_and_script_end_tags_reject_vertical_tab_delimiters`, and `vertical_tab_stays_inside_attribute_names_and_unquoted_values` in `crates/acro-html/src/lib.rs`. |
| Comment termination | Abrupt empty comments (`<!-->`, `<!--->`) and incorrectly closed `--!>` comments end at the standard-defined terminator, so following elements are tokenized. | `tests/fixtures/comment-termination.html` and `comment_abrupt_closures_resume_parsing_after_the_comment` in `crates/acro-html/src/lib.rs`. |
| EOF tag recovery | A bare `</` at end-of-input emits its two literal characters into the current text flow instead of dropping them. | `end_tag_open_at_eof_is_retained_as_text` in `crates/acro-html/src/lib.rs`. |
| Tag-open/end-tag-open recovery | `<` starts a tag only before ASCII alpha; other tested tag-open inputs emit literal `<` and reconsume the following data. After `</`, ASCII whitespace and other invalid characters enter omitted bogus-comment handling, `>` is ignored, and EOF preserves the opener as text. Table-context coverage verifies the malformed closer does not change the open-element stack or fostered source order. | `tag_open_non_alpha_characters_are_reconsumed_as_data`, `end_tag_open_ascii_whitespace_enters_bogus_comment_handling`, `end_tag_open_non_alpha_cases_do_not_close_the_open_element`, and `bogus_end_tag_input_in_table_context_preserves_foster_order` in `crates/acro-html/src/lib.rs`. |
| Foster insertion work | A 256-run malformed-table case preserves source order while parser-local predecessor reuse reduces sibling-list scans from 256 scans / 32,896 traversed links to one scan / one link when an existing sibling precedes the table. | `large_foster_parent_work_uses_one_initial_sibling_scan` in `crates/acro-html/src/lib.rs`; compact sibling links and validated insertion cursor in `crates/acro-dom/src/lib.rs`. |
| RCDATA | `<title>` and `<textarea>` keep markup-looking source as text, decode character references, close only on the appropriate case-insensitive end-tag candidate, consume the remaining source when unclosed, and textarea drops one initial LF/CR/CRLF. | `tests/fixtures/rcdata.html`; `title_*`, `textarea_*`, and `unclosed_title_*` tests in `crates/acro-html/src/lib.rs`; commit `5979df7`. |
| Script data | Escaped and double-escaped transitions; a matching `</script>` inside double-escaped content remains text; end-tag matching is ASCII case-insensitive; `</scriptx>` and `</script=...>` do not close the element; `-->` returns to the correct state. | `tests/fixtures/script-data.html`; `script_*` tests in `crates/acro-html/src/lib.rs`; commit `679b476`. |
| Table insertion | Non-whitespace text and misplaced phrasing content are inserted before the nearest table in source order; whitespace-only runs stay in table structure; `&nbsp;` is treated as non-whitespace for this rule. | `tests/fixtures/table-foster.html`; `table_fixture_foster_parents_inappropriate_content_and_bounds_nested_tables` in `crates/acro-html/src/lib.rs`; commit `ba8fe92`. |
| Table scope | Nested tables remain inside cells; a new table outside a cell closes the previous table context; implied `tbody`, `tr`, and `colgroup` elements are present; table section, row, cell, caption, and column-group end tags are scoped to the open table. | `table_fixture_*` and `table_columns_*` tests in `crates/acro-html/src/lib.rs`; commit `ba8fe92`. |
| Malformed-table invariant seeds | Twelve fixed malformed fragments and 64 reproducibly generated 32-token sequences preserve reachable, acyclic DOM child/sibling links and keep table sections, rows, cells and columns under their expected structural parents. The generator uses a fixed local linear-congruential sequence and has no external dependency. | `malformed_table_seed_corpus_preserves_tree_links_and_table_ancestry` in `crates/acro-html/src/lib.rs`; current local verification is recorded in the agent handover. |
| DOM insertion order | `Document::insert_before` preserves sibling order, updates parent first/last links as needed, inserts at the requested sibling boundary, and rejects a reference from another parent. | `insert_before_preserves_sibling_order_and_rejects_wrong_parent` in `crates/acro-dom/src/lib.rs`; commit `ba8fe92`. |
| Numeric references | Null, surrogate, and out-of-range inputs become U+FFFD; all 32 C1 values use the HTML replacement table; other tested control references and noncharacters pass through; semicolon omission remains supported. | `numeric_*` tests in `crates/acro-html/src/lib.rs`. |
| Named references | Longest matching prefixes, multi-codepoint replacements, semicolonless text references, and ASCII alphanumeric/equals ambiguity in attributes are covered. | `named_*` and `semicolonless_*` tests in `crates/acro-html/src/lib.rs`. |
| Image format boundary | A declared PNG/JPEG format must match the encoded signature, including when a source key already exists; mismatch does not add a resource. Existing encoded/decoded bounds and immutable resource behavior remain in force. | `declared_image_format_must_match_the_encoded_signature` in `crates/acro-image/src/lib.rs`; current API `ImageResourcesBuilder::push_encoded_with_format`. |

## Historical commands and results

Before the PR #5 review commits:

- `CARGO_NET_OFFLINE=true cargo test -p acro-html` — passed, 31 unit tests and 0 doc tests.
- `CARGO_NET_OFFLINE=true cargo test -p acro-dom -p acro-html` — passed after the table/DOM changes, 5 DOM tests and 29 HTML tests at that intermediate head.
- `CARGO_NET_OFFLINE=true cargo test -p acro-image` — passed, 6 unit tests and 0 doc tests.
- `python3 scripts/generate-html-entities.py && git diff --exit-code -- crates/acro-html/src/named_character_references.rs` — passed; regeneration did not change the generated table.
- `cargo fmt --all` and `git diff --check` were run at the author head.

PR #7 added foster-cursor boundary cases; `CARGO_NET_OFFLINE=true cargo test -p acro-html` passed all 39 unit tests and 0 doc tests at that implementation head. PR #8 added the comment/EOF cases; the author recorded `CARGO_NET_OFFLINE=true cargo test -p acro-html` passing all 41 tests at the PR #8 implementation head before later review-only documentation changes.

These are commit-scoped results. Later reviewer commits must be rechecked at the final head; do not silently extend historical execution evidence to unexecuted changes.

## Limits and review findings

The parser still uses a deliberately bounded tokenizer/tree-builder subset. It does not implement every HTML insertion mode, active formatting element reconstruction, the complete foster-parenting insertion-location algorithm, comments in the DOM, foreign content, template behavior, parser scripting hooks or script execution. The tests establish only the listed contracts and structural invariants; the deterministic malformed-table seed corpus does not substitute for html5lib/browser conformance suites or a coverage-guided fuzzer.

The PR #5 handover incorrectly said Rust's `u8::is_ascii_whitespace` includes vertical tab. Rust's documented byte predicate already uses the WHATWG five-character set and excludes U+000B; the new regressions passed before the refactor. The parser-owned predicate names that set explicitly and pins RCDATA, script, attribute-name and unquoted-value boundaries without claiming a behavior change.

General `Document::insert_before` still scans linearly for an unknown predecessor. Parser-driven foster insertion caches its checked predecessor for the current `(parent, table)` pair; the measured workload records one initial scan and then constant-time insertions, with no permanent per-node storage expansion. PR #7 adds nested parent/table turnover and long-whitespace regressions. These cases do not prove the complete WHATWG foster-parenting algorithm or all malformed-table workloads.

## PR #8 comment and EOF recovery

The prior comment scanner stopped only at `-->`, so `<!-->`, `<!--->`, and `--!>` could consume later markup through end-of-file. PR #8 resumes after each of those standard-defined terminations while still omitting comment nodes from the DOM. The fixture verifies that three following paragraphs remain in source order.

PR #8 also retains `</` as text when end-of-input arrives in the end-tag-open state and routes the recovered bytes through the shared text insertion path, including table foster handling.

The data-state tag-open/end-tag-open transitions above now follow the covered WHATWG cases, but this is **not** complete tokenizer conformance. Tag-name parsing, processing-instruction/declaration handling, comment token states, and the remaining tokenizer/tree-builder states are still a bounded subset. The tests deliberately omit comment nodes and establish only that tested bogus-comment input cannot be misinterpreted as an end tag or disturb table foster order.

No coverage-guided fuzz harness or fuzz target is currently claimed; `cargo fuzz --version` reported that the `fuzz` subcommand is unavailable. The deterministic malformed-table seed corpus checks only DOM-link and structural-parent invariants. The image decoder still accepts caller-provided encoded bytes synchronously. The repository has no URL resolver, network loader, response MIME parser, bounded asynchronous decode scheduler, browser event loop, or page-resource lifecycle to connect to this format-validation boundary. No asynchronous or browser-level loading claim is made.
