# Unicode line-break boundary contract

`acro-text::line_break_opportunities` exposes permitted and mandatory line-break positions as
UTF-8 byte offsets into the original string. The API is independent of `ShapedRun` boundaries and
does not split, copy or reshape text. `plan_text_lines` is a pure planning helper that consumes
complete shaped-cluster ranges plus their advances, rejecting any opportunity crossed by a
cluster from any supplied run. A crossed mandatory break rejects the input because satisfying it
would require splitting a cluster. It returns logical source ranges; callers must reorder visual
bidi runs within each selected line afterward.

The convenience `plan_text_lines` call allocates sorted-cluster, prefix-width, cluster-boundary
and output vectors. Break opportunities are consumed as a monotonic iterator rather than
collected into a fifth vector. `plan_text_lines_with_scratch` accepts caller-owned reusable
storage; `TextLinePlanScratch::retained_capacity_bytes` reports its Rust vector-buffer capacity,
and `trim_to_fit` drops unused capacity. Scratch retains capacity for the largest input until
trimmed or dropped.

The implementation uses `unicode-linebreak` 0.1.5, whose generated property data targets Unicode
15.0. It implements the default Unicode Line Breaking Algorithm described by [Unicode Standard
Annex #14](https://www.unicode.org/reports/tr14/); language-specific tailoring and dictionary
breaking are not provided. The dependency always includes the end-of-text mandatory opportunity.

The planner chooses the last fitting allowed break, honors mandatory breaks even when they
overflow, and reports overflow when no allowed break fits. If a line has no fitting allowed
opportunity, it takes the first legal allowed opportunity to guarantee progress; an unbreakable
Latin token with no internal opportunity remains intact and overflows. Cluster metrics must cover
all source bytes, may overlap across shaping runs, and must have finite non-negative advances.
Leading/trailing Unicode whitespace stays in output source ranges but is excluded from fit width,
matching this renderer's collapsed-whitespace subset without losing source bytes.

Deterministic tests cover CJK wrapping, opening/closing punctuation prohibitions, combining-mark
and emoji ZWJ clusters, a long URL, an unbreakable Latin token, mixed-direction source ordering,
mandatory newlines, repeated narrow breaks, line-edge whitespace, overlapping clusters from
multiple runs, overflow reporting and exact once-only byte-range coverage.

## CSS `line-break` subset

The current CSS Text Level 3 Candidate Recommendation Draft lists `auto|loose|normal|strict|anywhere`
with initial value `auto` ([property definition](https://www.w3.org/TR/css-text-3/#line-break-property)).
The parser accepts all five values, and the property inherits. `initial` resets to `auto`; `inherit`
and `unset` use the inherited value. The current 14 August 2026 draft marks writing-system-specific
line-breaking adjustments as at risk. `auto` retains the existing Unicode 15.0 baseline. The
implemented `normal`/`loose`/`strict` distinctions cover the two required CJK hyphen-like boundaries
and the listed CJK centered-punctuation subset below.

`line-break:loose` adds the bounded CSS Text allowances before Unicode line-break classes `CJ`
and `IN`, before the supported Japanese iteration marks, and before U+2010/U+2013 when the previous
grapheme's base has class `ID` or is treated as `ID` by `word-break:break-all`. For Chinese or
Japanese writing systems, it also allows breaks before U+30FB, U+FF1A, U+FF1B, U+FF65, U+203C,
U+2047, U+2048, U+2049, U+FF01, and U+FF1F. The Unicode baseline forbids the tested boundaries
before these marks; `auto`, `normal`, `strict`, and `loose` with an unknown writing system retain
that baseline. Other centered punctuation, prefix and suffix tailoring remain unsupported.
`word-break:keep-all` suppresses the added opportunities between keep-all units; `nowrap` suppresses
soft wrapping. The helper evaluates prior grapheme context in one forward pass. Word joiner,
non-breaking glue and zero-width joiner prohibitions remain intact, and layout still rejects a
candidate crossed by a supplied shaping cluster. The current planner's opportunities remain local
to each text resource.

For U+301C WAVE DASH and U+30A0 KATAKANA-HIRAGANA DOUBLE HYPHEN, `normal` and `loose` allow a break
before the character only for a Chinese or Japanese writing system; `strict` and other/unknown
writing systems forbid it. Writing-system context follows the nearest HTML `lang` attribute through
the existing iterative style traversal. The bounded classifier supports `zh`/`ja` when no script
subtag is present, and `Hant|Hans|Hani|Hanb|Bopo|Jpan|Hrkt|Hira|Kana` script subtags for any primary
language before extension/private-use subtags. The bounded classifier accepts at most 64 ASCII
bytes, a 2–8 letter primary subtag, and nonempty 1–8 character alphanumeric subtags; it validates
extension/private-use sequence completeness and rejects repeated extension singletons. It does not
validate IANA registry membership or every BCP 47 ordering/uniqueness rule. Tags that fail these
checks, as well as non-ASCII and overlong tags, map to unknown. This context is retained as a sorted
`NodeId` sidecar, included in `StyleMemoryStats`, rather than a new `ComputedStyle` field. The rule
currently applies only when both adjacent characters occur in one text resource; opportunities
spanning adjacent DOM text nodes remain unsupported.

The planner regressions cover both CJK hyphen-like characters and all ten supported centered marks,
unchanged `auto`, allowed and forbidden modes, unknown writing systems, nonbreaking
`WJ`/`GL`/`ZWJ`, mandatory breaks and shaped-cluster atomicity. Style tests cover inherited `zh`,
`zh-Hans`, `zh-Latn`, `ko-Hani`, `ja-Jpan`, `fr-Kana`, unknown, empty and overlong tags. Layout tests
verify inherited Chinese/Japanese context, Latin-script and strict-mode suppression, and wrapping
before every supported centered mark.

`line-break:anywhere` adds a soft-wrap opportunity at each grapheme boundary, including around
punctuation and word-joiner characters, while mandatory Unicode breaks remain mandatory. It
overrides `word-break:keep-all` suppression. `white-space:nowrap` still suppresses soft wrapping,
and the line planner continues to reject candidates crossed by any supplied shaping cluster. A
layout regression confirms that `line-break:anywhere` can choose a later fitting punctuation
boundary than `overflow-wrap:anywhere`; another keeps a base and two combining marks together
across three adjacent text resources.

The cross-resource grapheme guard also applies to the soft-wrapping `pre-line`, `pre-wrap`, and
`break-spaces` modes when `line-break:anywhere` is active. `pre` and `nowrap` do not soft-wrap. A
regression verifies that a base and two combining marks split across inline resources stay on one
line under all three modes.

The optimized `acro-text` line-planner benchmark ran on Darwin arm64 with Rust 1.95.0 and compared
reused scratch for the same punctuation-rich synthetic fixture (3,292 graphemes at 4 KiB; 52,646 at
64 KiB). The seven-sample
medians were 134.137 µs (`auto`) versus 467.406 µs (`anywhere`) for the 4 KiB fixture, and
2,656.438 µs versus 9,687.125 µs for the 64 KiB fixture. Both cases emitted 36/37 and 565/579 lines,
respectively. This measures planner work with synthetic cluster advances, not full layout, font
shaping, allocator traffic, or page latency; the increased candidate count is an opt-in cost signal,
not a general performance claim.

The `loose` regression uses the rules above in deterministic planner and layout tests. The updated
line-planner benchmark also times `loose` on the existing punctuation-rich fixture; because that
fixture contains no supported loose-only boundary, its result characterizes the additional
classification pass rather than dense loose-mode wrapping. In the same seven-sample reused-scratch
run, `auto`/`loose` measured 135.319/266.141 µs at 4 KiB and 2,685.521/4,571.688 µs at 64 KiB; both
modes emitted 37 and 579 lines, respectively. This shows the extra scan cost on this synthetic
fixture, not dense loose-mode wrapping or full-page latency, and does not support a general
performance claim.

The current `line_planner` benchmark also measures `line-break:normal` with the CJK writing-system
context and with unknown context on repeated `漢〜字゠漢`. On Darwin 23.6.0 arm64 with Rust 1.95.0,
seven-sample medians were 209.073 versus 98.851 µs for 4,098 bytes (1,366 clusters, 24 iterations)
and 4,248.562 versus 2,125.500 µs for 65,538 bytes (21,846 clusters, 2 iterations). The larger
case emitted 456 lines for CJK and 460 for unknown context; the smaller case emitted 29 for both.
This fixture exposes the additional classification scan, not application latency or a matched
before/after improvement. The same run's `flex_layout` bench reported `ComputedStyle` at 344 bytes;
the writing-system context is stored outside that record. This is a current-tree observation, not a
before/after style-pass comparison. The sorted sidecar has at most one 4-byte `NodeId` per document
node (256 KiB of logical entries at the 65,536-node cap); vector capacity is accounted separately.

The optimized `line_planner` benchmark also compares `line-break:loose` with Chinese/Japanese and
unknown writing-system contexts on repeated `漢・字`. A before/after run on Darwin 23.6.0 arm64,
Rust 1.95.0, used 7-sample medians with 24 iterations at 4 KiB and 2 at 64 KiB:

| Source bytes | Clusters | Context | Before µs | After µs | Lines before/after |
| ---: | ---: | --- | ---: | ---: | ---: |
| 4,098 | 1,366 | Chinese/Japanese | 183.132 | 227.408 | 29 / 29 |
| 4,098 | 1,366 | unknown | 177.095 | 181.557 | 29 / 29 |
| 65,538 | 21,846 | Chinese/Japanese | 3,479.938 | 4,894.375 | 456 / 456 |
| 65,538 | 21,846 | unknown | 3,491.104 | 3,425.396 | 456 / 456 |

The CSV's opportunity count for these rows is the Unicode baseline count and excludes the new CSS
candidate. The CJK-specific samples took longer after the additional candidates were enabled, while
the unknown-context samples remained close to their before values. This synthetic planner workload
characterizes added candidate work; it is not a full layout or page-latency result and supports no
general performance claim.

The benchmark then used one fixture containing all ten supported centered marks for both runs. The
before run used the current implementation with only U+30FB enabled; the after run enabled the
remaining nine marks as well. It used the same 7-sample medians and iteration counts:

| Source bytes | Clusters | Context | Before µs | After µs | Lines before/after |
| ---: | ---: | --- | ---: | ---: | ---: |
| 4,098 | 1,366 | Chinese/Japanese | 196.733 | 229.436 | 29 / 29 |
| 4,098 | 1,366 | unknown | 185.806 | 186.495 | 29 / 29 |
| 65,538 | 21,846 | Chinese/Japanese | 3,800.354 | 4,694.521 | 456 / 456 |
| 65,538 | 21,846 | unknown | 3,542.771 | 3,544.459 | 456 / 456 |

These synthetic CJK rows took longer after the additional nine marks were enabled. They characterize
the expanded candidate workload only and do not establish a general layout or page-latency result.

`acro-layout` now consumes the planner. It shapes logical bidi segments to derive cluster advances,
adds zero-width grapheme guards when shaped glyph clusters do not cover a full grapheme, and plans
source ranges before applying `unicode-bidi` visual ordering inside each selected line. Exact
prepared shaped segments are reused; line-partial segments are shaped at their selected ranges.
Unshaped test/development measurers use approximate grapheme-weighted widths. Links retain the
original source ranges across fragments. When a text node begins partway across an existing line,
the first planner line uses the remaining width and later lines use the full content width. If no
legal first-line break fits, layout closes the current line and replans at full width. Layout
currently collapses only the five ASCII CSS whitespace bytes (`\t`, `\n`, `\f`, `\r`, and space),
normalizing each to one planner space without changing byte offsets. Non-breaking space is preserved
as content. Other language-conditioned line-breaking rules, opportunities spanning adjacent text
resources, dictionary breaking and full CSS Text white-space modes remain unsupported.

## Integrated layout benchmark

`crates/acro-layout/benches/unicode_layout.rs` times complete `layout_document` calls with a
deterministic, unshaped `TextMeasurer`. It prebuilds DOM/style, includes 2 warmups, 7 samples and 24
iterations for 4 KiB inputs or 8 for 64 KiB inputs, and reports the median. The before run used
commit `67f891b` (the same harness and optimized Cargo bench profile, with a temporary benchmark
target); the after run used the integrated implementation on this branch. Timing includes cluster
planning and layout fragment construction, but excludes parsing, style computation and real font
shaping. This is a single-host microbenchmark, not an application latency target.

Host: MacBookPro18,3, macOS 14.7.1 (Darwin 23.6.0), arm64, Rust 1.95.0.

| Workload | Bytes | Fragments before | Fragments after | Before median µs/layout | After median µs/layout |
| --- | ---: | ---: | ---: | ---: | ---: |
| Latin prose | 4,096 | 563 | 563 | 152 | 467 |
| Latin prose | 65,536 | 8,978 | 8,978 | 2,506 | 10,279 |
| CJK | 4,095 | 1 | 35 | 51 | 255 |
| CJK | 65,535 | 1 | 547 | 803 | 5,449 |
| Mixed bidi | 4,096 | 618 | 618 | 246 | 545 |
| Mixed bidi | 65,534 | 9,892 | 9,892 | 4,022 | 10,911 |
| Combining/emoji | 4,096 | 443 | 443 | 114 | 372 |
| Combining/emoji | 65,533 | 7,085 | 7,085 | 1,884 | 7,921 |
| Long URL/token | 4,096 | 76 | 189 | 155 | 446 |
| Long URL/token | 65,536 | 1,214 | 3,034 | 2,449 | 9,718 |

The measured layout path costs more in this synthetic harness, from about 2.2× to 6.8× by case;
absolute medians range from 255 to 10,911 µs. CJK and URL fragment counts increase because the
new path selects Unicode opportunities instead of keeping the entire no-space token together. The
benchmark does not measure allocation counts, retained scratch capacity, allocator bytes, RSS,
variance or the cost of real font shaping. `LayoutTextScratch` and planner scratch are scoped to
one layout pass and reused within it, then dropped; no process-global planner cache was introduced.

The original benchmark printer multiplied seconds by 1,000 while labeling its output microseconds.
The table above corrects those recorded medians by a factor of 1,000; the underlying timed samples,
before/after ratios, fragment counts and host are unchanged. The benchmark printer now converts
seconds to microseconds with a factor of 1,000,000.

## Native visual comparison

The Stage 3 native images from commit `67f891b` were compared with the refreshed Stage 4 evidence
at the original 840×1040 / 640×960 dimensions using `visual-diff-skill` 0.2.0, strict size matching
and default thresholds. Eight of nine frames are pixel-identical. The single change was inspected
directly before the explicit evidence update:

| Frame | Changed pixels | SSIM | Edge F1 | Review |
| --- | ---: | ---: | ---: | --- |
| `links-420x520` | 0.903388% | 0.973160 | 0.680478 | Added CJK text, a combining-mark word and a wrapping URL; link fragments and hit regions are visible. One installed fallback face retains 23,278,008 bytes, within the existing 32 MiB cap. |

The other eight frames (`author-css`, all three `basic` sizes, `images`, `lists` and both tall-page
captures) remain exact pixel matches. The tall capture's 872.615px content height and line wrapping
are unchanged. The added link fixture's Unicode breaks are selected from shaped cluster advances
and legal Unicode opportunities; source, cluster, inline-boundary and zero-width tests pin legal
boundaries and progress. Native images were explicitly refreshed, then ordinary native smoke passed
with the updated baselines and no further tracked pixel changes. Native timings/cache counters are
not stable benchmark evidence. The added CJK fixture loads a large but bounded fallback face; this
cost is reported rather than treated as a free compatibility improvement.

Benchmark command:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench unicode_layout
```

## Planner benchmark

`crates/acro-text/benches/line_planner.rs` measures synthetic shaped-cluster inputs for Latin
prose, CJK, mixed bidi, combining/emoji clusters, and a long URL/token at approximately 4 KiB
and 64 KiB. Advances are deterministic synthetic widths, not platform font measurements. Each
case uses seven samples and reports the median; the harness uses 24 iterations per sample for
small inputs and 2 for large inputs. It compares the pre-change convenience implementation, the
current convenience API, and the current reused-scratch API on the same machine and optimized
Cargo bench profile. The 4 KiB CJK and combining/emoji inputs are slightly larger because the
harness keeps complete UTF-8 clusters.

Host: MacBookPro18,3, macOS 14.7.1 (Darwin 23.6.0), arm64, Rust 1.95.0. Results are descriptive
for this host and fixture only; individual sample dispersion was not recorded, and the small
per-case timing differences do not establish a general speedup.

| Workload | Bytes | Baseline median µs | Current convenience µs | Reused scratch µs | Baseline workspace lower bound B | Reused scratch retained B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Latin prose | 4,096 | 105.552 | 105.026 | 103.878 | 156,512 | 99,072 |
| CJK | 4,098 | 124.741 | 116.779 | 114.510 | 70,280 | 35,896 |
| Mixed bidi | 4,096 | 81.250 | 72.993 | 72.061 | 107,068 | 71,388 |
| Combining/emoji | 4,096 | 54.549 | 52.571 | 51.762 | 38,412 | 20,028 |
| Long URL/token | 4,096 | 94.181 | 94.839 | 93.901 | 154,688 | 99,072 |
| Latin prose | 65,536 | 2,286.729 | 2,170.771 | 2,176.438 | 2,503,632 | 1,585,152 |
| CJK | 65,538 | 2,853.771 | 2,667.146 | 2,687.500 | 1,123,944 | 574,136 |
| Mixed bidi | 65,536 | 1,710.917 | 1,581.521 | 1,534.979 | 1,712,736 | 1,142,128 |
| Combining/emoji | 65,542 | 1,254.479 | 1,174.104 | 1,172.896 | 615,036 | 320,668 |
| Long URL/token | 65,536 | 2,078.458 | 1,932.479 | 1,896.771 | 2,474,688 | 1,585,152 |

The baseline workspace number is a source-derived lower bound for the old sorted-cluster,
prefix-width, cluster-boundary and collected-opportunity vectors; it excludes the returned line
vector, vector headers and allocator overhead. The reused-scratch number is the measured sum of
`Vec::capacity() * size_of::<T>()` for all scratch vectors, including line output, and likewise
excludes allocator overhead. The after-change working lower bound is 24 bytes per supplied
cluster because validated source offsets use `u32` and opportunities are streamed. The benchmark
does not measure allocation counts, allocator usable bytes, peak RSS or font-shaping cost.
Reusable scratch retains its measured capacity until trimmed or dropped, so its intended future
owner is a bounded layout pass rather than a process-global cache.

Benchmark command run at the pre-change and after-change heads:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-text --bench line_planner
```

## CSS Text line-break loose prefix opportunities

CSS Text Level 3 §5.2 allows breaks after characters with Unicode line-break class PR and East
Asian Width A, F or W when the writing system is Chinese or Japanese. The implementation uses the
Unicode 15.0 line-break data pinned by unicode-linebreak 0.1.5 and the matching Unicode 15.0
EastAsianWidth.txt property data. Scanning the pinned PR code points and intersecting the official
width values yields these nine eligible characters:

| Character | Code point | UAX #14 | East Asian Width | Unicode baseline after character |
| --- | --- | --- | --- | --- |
| ¤ | U+00A4 | PR | A | Forbidden |
| ± | U+00B1 | PR | A | Forbidden |
| € | U+20AC | PR | A | Forbidden |
| № | U+2116 | PR | A | Forbidden |
| ﹩ | U+FE69 | PR | W | Forbidden |
| ＄ | U+FF04 | PR | F | Forbidden |
| ￡ | U+FFE1 | PR | F | Forbidden |
| ￥ | U+FFE5 | PR | F | Forbidden |
| ￦ | U+FFE6 | PR | F | Forbidden |

Four negative PR controls are outside the CSS width set: $ U+0024, £ U+00A3 and ¥ U+00A5 have
East Asian Width Na, while ₩ U+20A9 has width H. Each remains without an added break after the
character. Planner tests also verify that the Unicode baseline is unchanged in unknown writing
systems and in auto/normal/strict modes, that following NBSP/WJ/ZWJ characters suppress the added
boundary, and that a supplied shaping cluster cannot be split. The layout fixture places 漢＄
together on the first line only for Japanese loose mode; unknown language, auto, normal and strict
retain the baseline placement.

The matched benchmark ran on MacBookPro18,3, macOS 14.7.1 (Darwin 23.6.0), arm64, Rust 1.95.0, in
the optimized Cargo bench profile. It used seven samples, 24 iterations for 4 KiB and 2 for 64 KiB,
with the same repeated fixture containing all nine eligible and four negative PR characters.
Line counts and scratch capacities were identical before and after. The CJK loose path costs more
in this prefix-dense synthetic fixture, while the unknown-writing-system control is stable. This
is a targeted regression signal, not a page-latency or general performance claim.

| Context | Source bytes | Before median µs | After median µs | Lines before/after | Retained scratch bytes before/after |
| --- | ---: | ---: | ---: | ---: | ---: |
| CJK loose | 4,098 | 189.005 | 222.701 | 30 / 30 | 37,376 / 37,376 |
| Unknown loose | 4,098 | 186.830 | 186.901 | 30 / 30 | 37,376 / 37,376 |
| CJK loose | 65,536 | 3,708.750 | 4,431.500 | 480 / 480 | 597,736 / 597,736 |
| Unknown loose | 65,536 | 3,624.625 | 3,622.271 | 480 / 480 | 597,736 / 597,736 |

Benchmark command: CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 bench -p acro-text
--bench line_planner.

The benchmark measures the line planner with deterministic scalar advances. It does not measure
system shaping, allocations beyond retained scratch capacity, allocator/RSS, or application
latency. The rule adds a per-grapheme candidate check for CJK loose; reconsider its cost if broader
performance evidence shows it matters on representative documents.

Property references: [CSS Text Level 3 §5.2](https://www.w3.org/TR/css-text-3/#line-break-property),
[Unicode 15.0 EastAsianWidth.txt](https://www.unicode.org/Public/15.0.0/ucd/EastAsianWidth.txt),
and [Unicode 15.0 LineBreak.txt](https://www.unicode.org/Public/15.0.0/ucd/LineBreak.txt).

## CSS Text line-break loose suffix opportunities

CSS Text Level 3 §5.2 permits breaks before characters with Unicode line-break class PO and East
Asian Width A, F or W for Chinese and Japanese writing systems. Enumerating the 38 PO scalars in the
Unicode 15.0 line-break table and intersecting the official Unicode 15.0 East Asian Width property
data gives these ten eligible characters:

| Character | Code point | UAX #14 | East Asian Width | Unicode baseline before character |
| --- | --- | --- | --- | --- |
| ° | U+00B0 | PO | A | Forbidden |
| ‰ | U+2030 | PO | A | Forbidden |
| ′ | U+2032 | PO | A | Forbidden |
| ″ | U+2033 | PO | A | Forbidden |
| ‵ | U+2035 | PO | A | Forbidden |
| ℃ | U+2103 | PO | A | Forbidden |
| ℉ | U+2109 | PO | A | Forbidden |
| ﹪ | U+FE6A | PO | W | Forbidden |
| ％ | U+FF05 | PO | F | Forbidden |
| ￠ | U+FFE0 | PO | F | Forbidden |

Four negative PO controls fall outside the required widths: % U+0025 and ¢ U+00A2 have width Na;
٪ U+066A and ‱ U+2031 have width N. They retain the baseline without an added break before the
character. The planner regression checks all ten eligible boundaries against the Unicode baseline,
confirms that only CJK loose mode adds them, and checks the four negative controls, unknown writing
systems, auto/normal/strict modes, preceding NBSP/WJ/ZWJ suppression, and shaped-cluster atomicity.
The layout regression wraps `漢％字` before the fullwidth percent sign only for Japanese loose mode.

The matched optimized benchmark used one repeated fixture with all ten eligible and four negative
PO characters. Darwin 23.6.0 arm64 / Rust 1.95.0, seven-sample medians, 24 iterations at 4 KiB and 2
at 64 KiB. The before measurements ran with this suffix tailoring disabled; the after measurements
ran with it enabled:

| Context | Source bytes | Before median µs | After median µs | Lines before/after | Retained scratch bytes before/after |
| --- | ---: | ---: | ---: | ---: | ---: |
| CJK loose | 4,097 | 199.000 | 235.188 | 30 / 30 | 37,016 / 37,016 |
| Unknown loose | 4,097 | 192.167 | 197.905 | 30 / 30 | 37,016 / 37,016 |
| CJK loose | 65,538 | 3,824.041 | 4,642.438 | 474 / 474 | 592,176 / 592,176 |
| Unknown loose | 65,538 | 3,718.125 | 3,734.854 | 474 / 474 | 592,176 / 592,176 |

Benchmark command for both runs: `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 bench
-p acro-text --bench line_planner`. The synthetic fixture is suffix-dense and uses deterministic
scalar advances. The benchmark does not measure system shaping, allocator/RSS, or application
latency and supports no general performance claim.

Property references: [CSS Text Level 3 §5.2](https://www.w3.org/TR/css-text-3/#line-break-property),
[Unicode 15.0 EastAsianWidth.txt](https://www.unicode.org/Public/15.0.0/ucd/EastAsianWidth.txt),
and [Unicode 15.0 LineBreak.txt](https://www.unicode.org/Public/15.0.0/ucd/LineBreak.txt).

## Correctness verification

The final Stage 4 source passed:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench unicode_layout
```

`check-local.sh` completed workspace `cargo check`, tests, Clippy with `-D warnings`, formatting
and the no-hosted-CI assertion. It ran 182 unit tests across the workspace with no failures. The
targeted layout/text run contained 42 layout tests and 18 text tests, including the new first-line
width API and both adjacent-inline-node regressions. The first regression initially failed with
`["a", "日本語"]` instead of `["a日本", "語"]`; using the remaining width corrected it. A second
case ensures that when no legal first-line break fits, the text moves to a fresh line and is
replanned with the full content width.

The render trace remains unchanged. Native capture succeeded in explicit update mode, then normal
native smoke passed against all nine refreshed baselines and renderer invariants without further
tracked evidence changes. `git diff --check` and `./scripts/assert-no-ci.sh` passed. The final
benchmark was run with the command above; it is synthetic and does not establish real-font shaping,
allocation or RSS performance.
