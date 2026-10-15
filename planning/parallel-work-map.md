# Parallel work map

Independent agents should prefer ownership by contract boundary.

- HTML/DOM: tokenizer, tree builder, DOM mutation and compact storage.
- CSS/style: syntax, selectors, cascade and invalidation metadata.
- Layout: formatting-context algorithms and fragment geometry.
- Text: shaping, fallback, bidi, line breaking and glyph cache.
- Paint/scene: display-list semantics, damage and retained-scene diffs.
- macOS platform/GPU: event loop, windowing, Metal, capture and input.
- Network/cache: URL/HTTP/TLS/resource loading and bounded caches.
- JS/Web platform: syntax/VM/GC separately from WebIDL/bindings/APIs.
- Browser model/UI: tabs/history/bookmarks/session state separately from page engine.
- Test/performance: fixtures, fuzz harnesses, benchmark scenarios and memory accounting.

Agents should avoid modifying another boundary merely for convenience. If a contract must change, land the smallest contract commit first so dependent work can rebase cleanly.
