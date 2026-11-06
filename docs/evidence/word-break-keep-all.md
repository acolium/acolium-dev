# CSS `word-break: keep-all` evidence

## Scope

The inherited `word-break` subset accepts `normal`, `keep-all` and `break-all`. `keep-all` suppresses Unicode soft-wrap opportunities between adjacent typographic letter units, and between eligible non-letter typographic character units with UAX #14 classes `NU`, `AL`, `AI` or `ID`. Other opportunities, including those around spaces and punctuation, remain available. Under `overflow-wrap: normal`, the planner can relax a suppressed opportunity when no other acceptable break fits the line. `anywhere` and `break-word` retain their existing emergency wrapping; `white-space: nowrap` still suppresses soft wraps.

The implementation follows [CSS Text Level 3 §5.1](https://www.w3.org/TR/css-text-3/#word-break-property) and [§5.4](https://www.w3.org/TR/css-text-3/#overflow-wrap-property) within one text node. A bounded layout lookahead also keeps a trailing `keep-all` token together when it continues through adjacent inline text resources whose computed `word-break` and wrapping values match. This path is limited to `overflow-wrap:normal`, `white-space:normal`, no text transform, zero letter/word spacing and inline boundaries with no layout-affecting contribution. It scans at most 64 nodes and 512 UTF-8 bytes, stops at a non-keep-all grapheme separator, and falls back on incompatible styles, atomic/layout-affecting inline content or budget exhaustion. Planner extension is disabled when an existing shaping cluster crosses the source-token boundary. It does not add general cross-text-node break opportunities. The classifier uses Unicode 16.0 General_Category data from `unicode-general-category 1.1.0` and the repository's Unicode 15.0 `unicode-linebreak 0.1.5` data. Extended grapheme clusters are used as the bounded typographic-character approximation; dictionary breaks remain unsupported. The dependency is `no_std`, has no transitive dependencies, and adds no per-text retained or per-opportunity allocation. Its generated lookup-table source is 210,035 bytes; this source-file size is not a final binary-size measurement.

For `word-break:normal`, layout also preserves the joined-text boundary result between adjacent inline text resources when their wrapping styles match, `overflow-wrap` and `white-space` are `normal`, text is untransformed, letter/word spacing are zero, and the inline boundary adds no layout width. A bounded query combines at most 512 UTF-8 bytes and asks the line-break engine whether that exact boundary is already a soft-wrap opportunity: valid UAX #14 breaks remain available, while a proven non-break does not acquire a synthetic resource-boundary break. Before placing the first resource fragment of a token after an existing soft break, bounded lookahead measures compatible following text and accounts for the token when the line planner chooses its placement. It scans at most 64 nodes and 512 UTF-8 bytes, and abstains before scanning text beyond that byte limit. Incompatible styles and layout-affecting or atomic inline content also make it abstain. Over-cap joined-text boundary context retains the pre-existing fallback behavior. CSS Text Level 3 says inline box boundaries do not themselves introduce soft-wrap opportunities; it leaves `word-break`, `overflow-wrap` and `line-break` behavior at differing inline boundaries undefined in [§5.5](https://www.w3.org/TR/css-text-3/#line-breaking-details). This implementation chooses the bounded matching-context behavior above and does not claim arbitrary cross-text-node conformance.

## Correctness evidence

With Rust 1.87.0, the focused command `RUSTUP_TOOLCHAIN=1.87.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 cargo +1.87.0 test -p acro-text -p acro-style -p acro-layout --locked` passed 40 text, 216 style and 194 layout tests. Cases cover mixed Latin/CJK and Hangul, letter/number/mark/punctuation classification, ordinary-overflow relaxation, terminal-line width, `anywhere`, `nowrap`, mandatory breaks, source coverage, inherited style and supplied shaping-cluster boundaries. Layout geometry confirms that `keep-all` retains the CJK sequence when a preceding space is an acceptable break. The current workspace run passed 297 `acro-layout` tests; the width-40 cross-node regression confirms a CJK token split across adjacent text and `<span>` resources moves together while a following whitespace resource remains a valid separator. Additional tests cover lookahead limits, emergency wrapping and style boundaries.

On 2026-11-06, Rust 1.95.0 focused tests passed for the normal-word joined/split comparison, the prefixed split-token placement regression, short and over-cap CJK boundary opportunities, the 512-byte query abstention, the `acro-text` CSS-context query, all ten `word_break` layout tests, and eleven grapheme-related layout tests. The prefixed geometry case confirms that a Latin token split across two inline resources moves to the next line as a whole, matching joined text. The full local gate passed workspace checks, tests and doc-tests, `interactive_demo` 304/304, `native_render` 2/2, and strict Clippy.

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

The `inline_formatting` benchmark was extended with `cross-node-word-break-normal` (4,465 source bytes, 288 text fragments). Before implementation, one invocation reported medians of 910.192 µs/layout for mixed-inline, 321.802 for normal, 426.512 for keep-all and 234.592 for break-all graphemes. The same seven-sample/24-layout protocol on optimized Rust 1.95.0, macOS 14.7.1 arm64, reported these after-state medians (µs/layout):

| Workload | Source bytes / fragments | Before | After, broad tracking 1 | After, broad tracking 2 | After, narrowed tracking | After, token preflight |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mixed-inline | 35,854 / 768 | 910.192 | 938.876 | 941.315 | 940.289 | 932.710 |
| cross-node-word-break-normal | 4,465 / 288 | 321.802 | 328.272 | 320.230 | 332.982 | 350.826 |
| cross-node-keep-all | 5,139 / 384 | 426.512 | 447.644 | 449.529 | 421.109 | 396.095 |
| cross-node-break-all-graphemes | 3,764 / 256 | 234.592 | 227.762 | 224.986 | 223.744 | 216.152 |

The two broad-tracking runs preceded a source-level narrowing that avoids storing this context for unrelated wrap modes. Initial token preflight runs measured 408.449 and 411.901 µs/layout for `cross-node-word-break-normal`; after adding a conservative ASCII-alphanumeric fast path, the recorded value was 350.826 µs/layout. These synthetic measurements vary across invocations and include no allocation or RSS profile; they support no performance claim.

On 2026-11-07, under the original 512-byte normal-preflight budget, the `inline_formatting` benchmark measured an over-cap split-token workload with twelve 520-byte ASCII tokens (6,637 source bytes, 36 text fragments). The bounded-abstention path measured 705.994 µs/layout; the same seven-sample/24-layout run measured normal, mixed-inline, keep-all and break-all workloads at 364.470, 944.805, 398.748 and 212.548 µs/layout. This synthetic after-state run has no matched before-state or allocation/RSS profile and supports no performance claim.

After correcting source-byte accounting for preflight normalization and sharing the inline-ancestor traversal budget under the same 512-byte cap, a rerun on 2026-11-07 measured the over-cap workload at 709.619 µs/layout and normal, mixed-inline, keep-all and break-all at 366.927, 938.774, 400.946 and 218.220 µs/layout. These are separate synthetic after-state medians with no matched before-state or allocation/RSS profile and support no performance claim.

The 520-byte-token geometry regression showed that the 512-byte budget abstained and placed the first split token character on a different line from joined text. The normal-only lookahead budget is now 1,024 source bytes; the complete 520-byte token is measured within that bound and the regression requires joined/split geometry to match. Larger words still abstain before partial-token measurement. The benchmark was renamed to `cross-node-word-break-normal-520-byte-token`; the updated run is recorded below.

After the 1,024-byte budget change, a seven-sample/24-layout `inline_formatting` run measured the 520-byte-token workload at 756.145 µs/layout and normal, mixed-inline, keep-all and break-all at 370.607, 946.463, 412.253 and 222.897 µs/layout. This synthetic after-state run has no matched before-state or allocation/RSS profile and supports no performance claim.

## Limits

This feature does not establish complete CSS Text conformance, language-specific line breaking, dictionary-based segmentation, arbitrary cross-text-node boundary behavior, intrinsic sizing, system shaping quality or native pixel and input behavior. The cross-node lookahead and normal-boundary query deliberately fall back outside their bounded compatible subsets; normal preflight still abstains beyond its 1,024-byte source budget. The Unicode data versions differ between General_Category and line-break lookup tables.
