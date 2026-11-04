# CSS `word-break: keep-all` evidence

## Scope

The inherited `word-break` subset accepts `normal`, `keep-all` and `break-all`. `keep-all` suppresses Unicode soft-wrap opportunities between adjacent typographic letter units, and between eligible non-letter typographic character units with UAX #14 classes `NU`, `AL`, `AI` or `ID`. Other opportunities, including those around spaces and punctuation, remain available. Under `overflow-wrap: normal`, the planner can relax a suppressed opportunity when no other acceptable break fits the line. `anywhere` and `break-word` retain their existing emergency wrapping; `white-space: nowrap` still suppresses soft wraps.

The implementation follows [CSS Text Level 3 §5.1](https://www.w3.org/TR/css-text-3/#word-break-property) and [§5.4](https://www.w3.org/TR/css-text-3/#overflow-wrap-property) within one text node. A bounded layout lookahead also keeps a trailing `keep-all` token together when it continues through adjacent inline text resources whose computed `word-break` and wrapping values match. This path is limited to `overflow-wrap:normal`, `white-space:normal`, no text transform, zero letter/word spacing and inline boundaries with no layout-affecting contribution. It scans at most 64 nodes and 512 UTF-8 bytes, stops at a non-keep-all grapheme separator, and falls back on incompatible styles, atomic/layout-affecting inline content or budget exhaustion. Planner extension is disabled when an existing shaping cluster crosses the source-token boundary. It does not add general cross-text-node break opportunities. The classifier uses Unicode 16.0 General_Category data from `unicode-general-category 1.1.0` and the repository's Unicode 15.0 `unicode-linebreak 0.1.5` data. Extended grapheme clusters are used as the bounded typographic-character approximation; dictionary breaks remain unsupported. The dependency is `no_std`, has no transitive dependencies, and adds no per-text retained or per-opportunity allocation. Its generated lookup-table source is 210,035 bytes; this source-file size is not a final binary-size measurement.

## Correctness evidence

With Rust 1.87.0, the focused command `RUSTUP_TOOLCHAIN=1.87.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo +1.87.0 test -p acro-text -p acro-style -p acro-layout --locked` passed 40 text, 216 style and 194 layout tests. Cases cover mixed Latin/CJK and Hangul, letter/number/mark/punctuation classification, ordinary-overflow relaxation, terminal-line width, `anywhere`, `nowrap`, mandatory breaks, source coverage, inherited style and supplied shaping-cluster boundaries. Layout geometry confirms that `keep-all` retains the CJK sequence when a preceding space is an acceptable break. The current workspace run passed 297 `acro-layout` tests; the width-40 cross-node regression confirms a CJK token split across adjacent text and `<span>` resources moves together while a following whitespace resource remains a valid separator. Additional tests cover lookahead limits, emergency wrapping and style boundaries.

## Performance evidence

`RUSTUP_TOOLCHAIN=1.87.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 bench --locked -p acro-text --bench line_planner` ran on macOS arm64. The benchmark uses 24 iterations per sample at 4 KiB and 2 at 64 KiB, with seven samples and reused scratch. One run produced:

| Fixture | Source | Mode | Median | Lines | Retained capacity |
| --- | ---: | --- | ---: | ---: | ---: |
| unbreakable Latin | 4 KiB | normal | 80.571 µs | 1 | 98,352 bytes |
| unbreakable Latin | 4 KiB | keep-all | 81.873 µs | 1 | 98,352 bytes |
| mixed CJK/Hangul/Latin | 4 KiB | normal | 139.960 µs | 54 | 65,552 bytes |
| mixed CJK/Hangul/Latin | 4 KiB | keep-all | 206.175 µs | 93 | 66,320 bytes |
| unbreakable Latin | 64 KiB | normal | 1,309.354 µs | 1 | 1,572,912 bytes |
| unbreakable Latin | 64 KiB | keep-all | 1,278.958 µs | 1 | 1,572,912 bytes |
| mixed CJK/Hangul/Latin | 64 KiB | normal | 3,016.791 µs | 852 | 1,048,852 bytes |
| mixed CJK/Hangul/Latin | 64 KiB | keep-all | 3,549.979 µs | 1,489 | 1,061,140 bytes |

The unbreakable Latin workload shows no material `keep-all` cost in this run. In mixed text, `keep-all` took 47.3% longer at 4 KiB and 17.7% longer at 64 KiB, and emitted more line records because it preserves word-like CJK/Hangul sequences when normal opportunities are available. The additional retained capacity matches the larger line output; the planner adds no fallback-opportunity vector. These synthetic one-scalar cluster fixtures do not use system shaping and do not establish general page performance, allocator calls, RSS or native interaction latency.

The separate `acro-layout` inline-formatting benchmark now includes `cross-node-keep-all` (5,139 source bytes, 384 text fragments). A seven-sample run measured 293.329 µs/layout; an exact-SHA review invocation measured 285.895 µs/layout. Before the benchmark output header was corrected, one run measured 286.871 µs/layout for that workload and 674.137 µs/layout for the 35,854-byte, 768-fragment mixed-inline fixture; the corrected-header run measured 711.100 µs/layout for mixed-inline. These are separate synthetic after-state runs with no before-state cross-node baseline, so they do not support a performance claim.

## Limits

This feature does not establish complete CSS Text conformance, language-specific line breaking, dictionary-based segmentation, general cross-text-node opportunities, intrinsic sizing, system shaping quality or native pixel and input behavior. The cross-node lookahead deliberately falls back outside its bounded compatible subset. The Unicode data versions differ between General_Category and line-break lookup tables.
