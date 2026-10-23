# Stylesheet response-set evidence

`acro-browser::StylesheetResponseSet` is a bounded response-publication seam for the stylesheet candidates produced by `discover_stylesheet_references`. Each entry is bound to its link `NodeId` and the `NavigationGeneration` captured when the set was created. It accepts one completion per discovered reference, rejects callbacks carrying another generation or an unknown link, and keeps successful sources in discovery order even when completions arrive in a different order.

Only 2xx responses with a `text/css` media type and valid UTF-8 are published. A declared charset is accepted only when it is UTF-8/UTF8; other encodings are explicitly unsupported. HTTP failures, unrelated media types, unsupported charsets, invalid UTF-8 and responses that exceed the remaining aggregate byte budget produce visible per-link failure states and retain no source body. The set contains at most 32 entries and retains no more than 1 MiB of source text. Tests cover order, generation/link identity, one-shot completion, status/type/charset/UTF-8 failures and the aggregate byte boundary.

Content-Type parameters are scanned with quoted-string awareness, so semicolons inside an unrelated quoted parameter do not change the media type or charset interpretation.

The set receives an already materialized body. It cannot bound transport buffering, decompression, redirects, request concurrency or timeouts and must not be treated as a network loader. No external request or native render path was exercised by these tests. Network workers still need bounded streaming and decompression before they create a response body, and the application still needs to feed loaded sources into style/layout/paint and invalidate stale scenes safely.
