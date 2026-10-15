# DOM and HTML growth path

The first parser intentionally supports only a useful structural subset, but its boundary is permanent: parser state produces mutations on a document-owned DOM arena.

The current tree stores `parent`, `first_child`, `last_child`, and `next_sibling` as compact IDs. Appending children is O(1) without allocating a vector per element. Attribute/text payloads own compact boxed strings so their capacity does not retain tokenizer scratch space.

## Planned standards growth
1. Replace the initial tokenizer branches with explicit WHATWG tokenizer states.
2. Add character references without chained temporary string replacements.
3. Add insertion modes, implied elements, foster parenting, template modes, foreign content, and parser scripting hooks.
4. Add namespaces and interned tag/attribute atoms once measurements justify a shared string table.
5. Introduce mutation/version counters required by incremental style/layout invalidation.

These changes stay inside `acro-html` and `acro-dom`; layout and paint consume stable DOM identities rather than parser internals.
