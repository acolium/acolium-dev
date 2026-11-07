# Display-text source sharing

Ordinary DOM text and broken-image alternative text must stay complete because they feed page extent, hit geometry, text selection and copy. Truncating them to the control render prefix would make scrollable text unreachable. Before this change, text nodes and attribute values used `Box<str>` ownership, document snapshots copied those strings, and layout copied each visible text node or image `alt` source into a separate `String` in `TextResources`.

`NodeKind::Text` and `Attribute::value` now hold immutable `Arc<str>` values. Cloned document snapshots share those payloads, and text layout moves cheap `Arc` handles into its resource table for ordinary text nodes and image `alt` attributes. Sources remain complete and existing source ranges do not change. `RenderOutput::memory_stats()` counts shared payload bytes under text resources and subtracts the same bytes from its DOM subtotal, so the combined retained-memory estimate counts them once.

The deterministic checks include:

- DOM snapshot pointer-identity assertions for text and `alt` storage, followed by mutations that leave the snapshot values unchanged.
- A 66,500-byte ordinary paragraph whose layout retains a complete source, confirms a text fragment and copy source, and increases the source allocation's `Arc` count by one rather than creating a second payload.
- Broken-image `alt` rendering and copy coverage that confirms layout shares the attribute allocation.
- An engine memory-ledger regression that confirms the shared ordinary-text and `alt` payload bytes are counted once.
- Focused command: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test -p acro-dom -p acro-text -p acro-layout -p acro-engine --lib --locked` (78 DOM, 34 text, 183 layout and 49 engine tests passed).

The optimized `unicode_layout` benchmark's 65,536-byte Latin case measured 11,132.614 µs/layout before the change and 10,704.828 and 10,971.244 µs/layout in two runs after it. The 4,096-byte Latin case measured 518.965 µs before and 503.645 and 509.005 µs after. CJK, mixed-bidi, combining/emoji and URL cases varied in both directions. These synthetic single-before/two-after runs use a fixed measurer and support no general latency claim. No allocator-call or process-RSS measurement was run.

The new optimized `document_snapshots` benchmark compares `Document::clone()` at 12 KiB and 8,000,000 bytes. Each of seven samples clones the document 100 times, and the median per-clone time is reported. The baseline source is commit `d368a563e4fe48510ba5387310a79bf016166ad5`; the changed source is commit `b571bfd2e58902aa230a60cefd90fbacd50bd0f0`. Rust 1.87.0 measured 0.298 and 619.034 µs/clone before the change, and 0.042 and 0.233 µs/clone after it, respectively. The runs used separate temporary source trees and separate `CARGO_TARGET_DIR` values to prevent artifact reuse.

Command shape for each revision:

```sh
CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 CARGO_TARGET_DIR=<isolated-target> \
  cargo +1.87.0 bench --manifest-path <revision>/Cargo.toml \
  -p acro-dom --bench document_snapshots --locked
```

This measures synthetic snapshot-clone latency. It does not measure layout latency, allocator calls, peak memory or process RSS.

This change removes duplicate immutable source payloads from DOM snapshots and layout resources. It does not reduce the complete shaping, glyph, line-fragment, hit-region or selection work required by the current full-document layout; those costs still grow with content even when the viewport is small. The existing 8 MiB DOM logical string limit remains the source bound. No viewport windowing contract or native interaction measurement was added.
