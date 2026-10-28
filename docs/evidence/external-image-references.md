# External image reference discovery evidence

`acro-browser::discover_image_references` discovers connected HTML `<img src>` candidates in document tree order. It performs no fetch, MIME validation, decode or render update. Since the parser does not retain namespace data or implement foreign content, discovery conservatively skips `<svg>` and `<math>` subtrees, including valid HTML integration-point descendants.

Each accepted reference keeps two separate values: the exact authored `src` string used by layout and image resources, and its canonical credential-free HTTPS URL. URL resolution strips surrounding HTML ASCII whitespace as required for a valid URL potentially surrounded by spaces ([HTML Standard URL terminology](https://html.spec.whatwg.org/multipage/urls-and-fetching.html#valid-url-potentially-surrounded-by-spaces)). A reference is retained only when its resolved origin matches the page origin. Exact duplicate authored source keys are returned once.

Discovery considers at most 64 elements with a present `src`, rejects authored keys over the shared 4 KiB image-resource limit, uses `NavigationUrl`'s 8 KiB canonical URL limit, and stops before accepted canonical URL bytes would exceed 64 KiB in aggregate. Traversal is iterative and checks no more than the document's bounded node count; it visits only nodes reachable from the document root, so detached images are excluded. The URL-byte counter does not include vector capacity, `Arc`/URL metadata or other allocator overhead.

Empty and whitespace-only values, invalid or unsupported URLs, embedded credentials, and cross-origin URLs are rejected. Only `src` is considered; `srcset`, `<picture>`, CSS image URLs, network requests, response policy and decoding remain outside this API. The base URL uses the current bounded resolver's first direct `<base href>` child of the HTML `<head>` subset.

## Before and after

Before this API, the browser crate had no bounded image-reference discovery contract. It now returns authored-source/canonical-URL pairs that a later loader can validate again before transport. This does not establish browser-level asynchronous image loading.

## Deterministic coverage

`crates/acro-browser/tests/image_references.rs` checks authored-key preservation, whitespace-trimmed resolution and order; empty, invalid, credentialed and cross-origin rejection; duplicate keys, ignored `srcset` and detached images; exact acceptance at the 4 KiB source and 64 KiB aggregate URL limits; and rejection beyond the source, candidate and aggregate URL budgets. These tests establish discovery behavior only, not network, decode, rendering or native application behavior.
