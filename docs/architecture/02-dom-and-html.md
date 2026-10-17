# DOM and HTML growth path

The parser intentionally supports only a useful structural subset, but its boundary is permanent: parser state produces mutations on a document-owned DOM arena.

The current tree stores `parent`, `first_child`, `last_child`, and `next_sibling` as compact IDs. Appending children is O(1) without allocating a vector per element. Attribute/text payloads own compact boxed strings so their capacity does not retain tokenizer scratch space. General `Document::insert_before` finds an unknown predecessor with a linear sibling scan. Foster parenting keeps the most recently inserted `(parent, table, predecessor)` tuple in parser-local state and uses a checked O(1) insertion API only while that predecessor is still adjacent to the same table. This bounds repeated insertion before one table to an initial predecessor scan plus constant work per inserted node without adding per-node DOM storage. Deterministic regressions cover sibling-table turnover, nested parent/table changes, and long table-whitespace runs followed by repeated fostered text.

The tree builder creates one implied `html`, `head`, and `body` element for every input, reuses those nodes when explicit wrapper tags appear, and keeps their attributes. It routes common head-only elements into `head`, recovers nested/open paragraphs when a new paragraph or common block element begins, and closes an open list item when a sibling `li` starts in the nearest `ul` or `ol`. Nested list scopes stay independent. Table handling implies missing `tbody`, `tr`, and `colgroup` elements, closes sibling cells/rows, keeps nested tables within cells, and applies table scope to section, row, cell, caption, and column-group end tags. Whitespace-only character runs directly in table structure stay in place; non-whitespace runs and inappropriate elements are inserted before the nearest open table while maintaining source order. Duplicate attributes use the first value for an ASCII case-insensitive name.

`<style>` uses raw-text handling. `<script>` recognizes the script-data escaped and double-escaped transitions needed to keep inner `</script>`-looking text from closing early. `<title>`/`<textarea>` use RCDATA handling: markup-looking text is retained, character references decode, and only a case-insensitive appropriate end tag exits the mode. Textarea discards one initial LF, CR, or CRLF. Script contents are not executed.

Comments are omitted from the compact DOM, but their terminators still control where tokenization resumes. The tokenizer recognizes abrupt empty-comment closures (`<!-->` and `<!--->`) and the incorrectly closed `--!>` form so following markup is not swallowed. In data state, a `<` begins a start tag only when followed by an ASCII letter; the `<!`, `</`, and `<?` openers retain their declaration, end-tag, and comment-like handling, while any other next character is reconsumed as data after a literal `<`. After `</`, only an ASCII letter begins an end tag, `>` is ignored as a missing-name token, EOF emits literal `</`, and any other character is consumed through `>` as an omitted bogus comment. Regressions cover ASCII whitespace, `!`, `>`, non-breaking space, EOF, non-alpha tag-open input, and table foster order. These cases pin only the covered transitions, not the complete tokenizer state machine.

Numeric character references replace null, surrogate, and out-of-range values and apply the HTML C1 replacement table. Named references use the longest match from a sorted static table generated from Python's `html.entities.html5` using `python3 scripts/generate-html-entities.py`; text and attribute contexts follow the semicolonless ambiguity rule. The source table is documented by Python as the [WHATWG HTML named character-reference set](https://html.spec.whatwg.org/entities.json).

Tokenizer byte-level whitespace decisions share one HTML ASCII whitespace predicate for TAB, LF, FF, CR and SPACE. U+000B VERTICAL TAB is not a delimiter: it remains in attribute names and unquoted values, and does not close RCDATA or script elements. Deterministic regressions cover these token boundaries.

This remains a bounded tokenizer/tree-builder subset rather than the complete WHATWG parsing algorithm. Full insertion modes, active formatting reconstruction, template modes, foreign content, parser scripting hooks and many foster-parenting edge cases are also unimplemented.

Anchor `href` values remain decoded DOM attributes. The current style/layout/scene path provides the default blue underline and text hit regions for anchors with `href`; URL resolution, activation and navigation are not part of this parser/rendering slice.

## Planned standards growth

1. Continue replacing tokenizer shortcuts with explicit WHATWG states and exact character transitions, including tag-name, processing-instruction, declaration, and broader bogus-comment behavior, while retaining regression coverage for the implemented tag-open/end-tag-open transitions.
2. Align remaining parse-error/numeric-reference edge behavior with the WHATWG tokenizer.
3. Add the remaining insertion modes, active formatting reconstruction, foster-parenting edge cases, template modes, foreign content, and parser scripting hooks.
4. Broaden malformed-table corpus/property/fuzz coverage and remaining foster-insertion-location cases while preserving the measured no-quadratic repeated-insertion invariant of the current parser-local predecessor fast path. A bounded local corpus now checks DOM-link and table-parent invariants; it is not a standards oracle or coverage-guided fuzzer.
5. Add namespaces and interned tag/attribute atoms once measurements justify a shared string table.
6. Introduce mutation/version counters required by incremental style/layout invalidation.

These changes stay inside `acro-html` and `acro-dom`; layout and paint consume stable DOM identities rather than parser internals.
