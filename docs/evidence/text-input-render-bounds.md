# Text-input render bounds

Layout uses `Document::text_input_render_value_cow` for supported single-line text inputs. Dirty values and clean defaults with no CR/LF in the 4,096-byte render prefix are borrowed. When a clean default needs CR/LF removal, the accessor materializes only the bounded normalized prefix and at most one four-byte scalar probe; public `.value` reads still return the complete sanitized value. Layout also avoids acquiring a text-control render value when the control is not handled by the current inline layout path.

The layout regression uses a large CR/LF-heavy clean default and verifies a normalized temporary prefix of 4,096 bytes with capacity no greater than 4,100 bytes, complete `.value` behavior, and only eight visible source characters for a `size=4` input. A separate case checks a combining mark immediately after the prefix and after a removed line break. Clean and dirty fast-path cases verify borrowing.

Two optimized local runs of the synthetic `unicode_layout` workload measured 0.843–0.854 µs/layout for a 12-byte raw value and 127.786–141.765 µs/layout for a 65,536-byte CR/LF-heavy raw value. The benchmark uses a fixed text measurer and has no matched pre-change baseline; it establishes no speedup. Allocator calls, process RSS, native typing and real-page workloads were not measured.

Ordinary DOM text nodes and broken-image alternative text remain complete layout sources because they contribute to page extent, hit geometry and copy behavior. The document's 8 MiB logical string-payload limit bounds their input, but temporary layout duplication and process RSS are not separately measured. See the [performance charter](../performance/00-performance-charter.md).
