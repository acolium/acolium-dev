# DOM and HTML growth path

The first parser intentionally supports only a useful structural subset, but its boundary is permanent: parser state produces mutations on a document-owned DOM arena.

The current tree stores `parent`, `first_child`, `last_child`, and `next_sibling` as compact IDs. Appending children is O(1) without allocating a vector per element. Attribute/text payloads own compact boxed strings so their capacity does not retain tokenizer scratch space.

The tree builder now creates one implied `html`, `head`, and `body` element for every input, reuses those nodes when explicit wrapper tags appear, and keeps their attributes. It routes common head-only elements into `head`, recovers nested/open paragraphs when a new paragraph or common block element begins, and closes an open list item when a sibling `li` starts in the nearest `ul` or `ol`. Nested list scopes stay independent. Table handling implies missing `tbody`, `tr`, and `colgroup` elements, closes sibling cells/rows, keeps nested tables within cells, and applies table scope to section, row, cell, caption, and column-group end tags. Whitespace-only character runs directly in table structure stay in place; non-whitespace runs and inappropriate elements are inserted before the nearest open table while maintaining source order. Duplicate attributes use the first value for an ASCII case-insensitive name. `<style>` uses raw-text handling, `<script>` recognizes the script-data escaped and double-escaped transitions needed to keep inner `</script>`-looking text from closing early, and `<title>`/`<textarea>` use RCDATA handling: markup-looking text is retained, character references decode, and only a case-insensitive appropriate end tag exits the mode. Script contents are not executed. Textarea discards one initial line break, including CRLF. Numeric character references replace null, surrogate, and out-of-range values and apply the HTML C1 replacement table. Named references use the longest match from a sorted static table generated from Python's `html.entities.html5` using `python3 scripts/generate-html-entities.py`; text and attribute contexts follow the ambiguity rule. The source table is documented by Python as the [WHATWG HTML named character-reference set](https://html.spec.whatwg.org/entities.json). This remains a bounded subset rather than the complete table insertion-mode and foster-parenting algorithms; script execution is not implemented.

Anchor `href` values remain decoded DOM attributes. The current style/layout/scene path provides the default blue underline and text hit regions for anchors with `href`; URL resolution, activation and navigation are not part of this parser/rendering slice.

## Planned standards growth
1. Replace the initial tokenizer branches with explicit WHATWG tokenizer states.
2. Align numeric-reference error handling with the WHATWG tokenizer states.
3. Add the remaining insertion modes, foster parenting, template modes, foreign content, and parser scripting hooks.
4. Add namespaces and interned tag/attribute atoms once measurements justify a shared string table.
5. Introduce mutation/version counters required by incremental style/layout invalidation.

These changes stay inside `acro-html` and `acro-dom`; layout and paint consume stable DOM identities rather than parser internals.
