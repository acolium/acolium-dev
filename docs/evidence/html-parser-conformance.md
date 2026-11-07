# HTML parser conformance evidence

This record covers the bounded tokenizer/tree work from the early renderer branches through PR #10, including typed image-format validation, tokenizer recovery, table/foster handling and the current active-formatting reconstruction subset. Parser behavior is grounded in the [WHATWG HTML parsing algorithm](https://html.spec.whatwg.org/multipage/parsing.html); this does not claim full HTML parser or browser loading conformance.

## Implemented behavior and deterministic evidence

| Area | Behavior exercised | Evidence |
| --- | --- | --- |
| HTML ASCII whitespace | Only TAB, LF, FF, CR and SPACE delimit tokenizer names/values; U+000B remains part of attribute names and unquoted values and cannot terminate RCDATA/script end-tag candidates. A byte-domain test checks all 256 possible byte values. | `html_ascii_whitespace_is_exactly_the_five_html_bytes`, `rcdata_and_script_end_tags_reject_vertical_tab_delimiters`, `vertical_tab_stays_inside_attribute_names_and_unquoted_values`. |
| Comment termination | Abrupt empty comments (`<!-->`, `<!--->`) and incorrectly closed `--!>` comments end at the covered terminator so following markup is tokenized. | `tests/fixtures/comment-termination.html`, `comment_abrupt_closures_resume_parsing_after_the_comment`. |
| EOF/tag-open recovery | Bare `</` at EOF is preserved as text; non-alpha tag-open and invalid end-tag-open cases follow the covered data/bogus-comment transitions without disturbing tested foster order. | `end_tag_open_at_eof_is_retained_as_text`, `tag_open_non_alpha_characters_are_reconsumed_as_data`, `end_tag_open_*`, `bogus_end_tag_input_in_table_context_preserves_foster_order`. |
| Foster insertion work | Repeated insertion before one table preserves order while the parser-local checked predecessor fast path avoids repeated sibling scans for the measured workload. | `large_foster_parent_work_uses_one_initial_sibling_scan`; compact DOM insertion tests. |
| RCDATA/script data | `<title>`/`<textarea>` and the implemented script escaped/double-escaped transitions preserve the tested text/end-tag behavior. | `tests/fixtures/rcdata.html`, `tests/fixtures/script-data.html`, related `title_*`, `textarea_*`, `script_*` tests. |
| Table recovery/scope | Implied sections/rows/colgroups, nested tables, scoped end tags, whitespace handling and fostered inappropriate content are covered by deterministic cases. | `table_fixture_*`, `table_columns_*`, malformed-table seed corpus. |
| Active formatting subset | Character runs and covered phrasing starts reconstruct stale formatting entries at the implemented points. Attributes are preserved; the Noah's Ark cap retains at most three equivalent tag/attribute entries per marker scope with attribute-order-independent comparison. Markers isolate table cells/captions and `applet`, `marquee`, `object`, `template` scopes; simple misnested formatting end tags update the list/open stack as covered. | `active_formatting_*`, `formatting_markers_prevent_scope_elements_from_leaking`, related PR #10 parser tests. |
| Malformed-table invariant seeds | Twelve fixed malformed fragments and 64 reproducibly generated 32-token sequences preserve reachable, acyclic DOM links and expected table structural ancestry. | `malformed_table_seed_corpus_preserves_tree_links_and_table_ancestry`. |
| Character references | Numeric null/surrogate/out-of-range/C1 behavior and longest named-reference matching with semicolonless ambiguity are covered. | `numeric_*`, `named_*`, `semicolonless_*`; generated named-reference table. |
| Image format boundary | A declared PNG/JPEG format must match the encoded signature, including when a source key already exists. | `declared_image_format_must_match_the_encoded_signature`; `ImageResourcesBuilder::push_encoded_with_format`. |

## Active-formatting scope and performance boundary

PR #10's formatting-list work is deliberately a compatibility slice. It does **not** implement the adoption agency algorithm, every insertion-mode-specific reconstruction point, full template behavior or complete formatting-element scope semantics. Nested anchors and other cases that depend on adoption-agency behavior must not be inferred from the simple misnesting tests.

The Noah's Ark cap bounds equivalent entries but does not by itself bound total active-formatting-list length: distinct formatting elements/attribute sets can continue to append. Adding an entry currently scans the current marker scope, and equivalence compares attribute sets without assuming attribute order. This is finite and deterministic for finite input, but adversarial long runs of distinct formatting elements can create increasing parser work and have not yet been benchmarked for asymptotic/allocator impact. Before broadening the active-formatting algorithm, add an adversarial timing/capacity corpus and preserve the compact DOM/parser-local ownership model.

## Historical verification

Earlier implementation heads recorded passing `acro-html`, DOM and image tests, regeneration of the named-reference table, formatting and diff checks. PR #7/PR #8 added foster and tokenizer/comment/EOF cases; PR #10 adds the formatting reconstruction/marker cases. These results are commit-scoped. Reviewer-only documentation commits must be rechecked at the final head; historical executions are not automatically final-head verification.

## Limits and review findings

The parser remains a deliberately bounded tokenizer/tree-builder subset. It does not implement every tokenizer state/insertion mode, the adoption agency algorithm, every active-formatting reconstruction point, the complete foster-parenting insertion-location algorithm, comment nodes, foreign content, full template insertion modes, parser scripting hooks or script execution. The deterministic malformed-table corpus checks structural invariants only and does not substitute for html5lib/browser conformance suites or a coverage-guided fuzzer.

General `Document::insert_before` still scans linearly for an unknown predecessor. Parser-driven foster insertion caches its checked predecessor for the current `(parent, table)` pair and has focused regressions for turnover and long whitespace/foster cases; this does not prove every malformed-table workload.

No coverage-guided fuzz harness is currently claimed. General web URL resolution, arbitrary subresource transport and a browser event loop remain incomplete. The application has narrower URL and response-policy paths for main documents and linked stylesheets; these do not establish general resource loading. PR #10 **does** add a bounded page image resource handoff above the synchronous decoder: `PageResourceOwner` owns per-navigation request state, encoded-byte reservations, at most two external decode leases, cancellation/stale-completion rejection and immutable snapshot publication. That substrate accepts already-fetched bytes and does not itself fetch URLs, create workers or prove asynchronous browser image loading. See [page resource evidence](page-resources.md).
