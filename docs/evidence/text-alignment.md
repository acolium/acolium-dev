# Text alignment evidence

## Supported slice

The previous inline flow placed fragments from the content edge. At this earlier alignment revision,
the change supported inherited `text-align` values `left`, `center`, `right`, `start` and `end`,
retaining logical values in computed style. Layout resolved `start` to the left content edge and `end`
to the right content edge under the current horizontal LTR model; CSS `direction` and vertical writing
modes were not implemented. The property applied to block content widths. Alignment was computed per
completed line relative to the block's own content edges, not the viewport. Physical values followed
[CSS 2.2, section 16.2](https://www.w3.org/TR/CSS22/text.html#propdef-text-align); logical values
followed [CSS Text Module Level 3, section 6.1](https://www.w3.org/TR/css-text-3/#text-align-property).

At line completion, layout computes the remaining content width and shifts the line's existing text
and image fragments in place. It does not alter fragment widths, line metrics, cursor progression or
source ranges. Wrapping happens before alignment, so each wrapped line is aligned independently.
Nested block containers inherit their computed value; inline descendants stay on their containing
block's active alignment. Left/start alignment adds no fragment scan or scratch allocation.
Center/right/end alignment scans the current line's text and image fragment ranges, with no new heap
storage. When a line has no positive free width, layout leaves its fragments at the content start so
visible overflow remains left-anchored.

The inherited `text-align-last` subset accepts `auto`, `left`, `center`, `right`, `start`, `end` and
`justify`.
`auto` follows the block's `text-align` value, with `justify` resolving to start as described below.
The supported `text-align` shorthand resets it to `auto`, and later declarations follow normal cascade
order. Explicit values affect a block's final line and the line immediately before a mandatory break;
earlier soft-wrapped lines keep `text-align`, except unexpandable justified lines use
`text-align-last` as described below. Layout classifies mandatory breaks in reusable line-planner records, then shifts the selected text, image and
inline-box fragments in place. Hit geometry follows those fragments; source ranges, wrapping, widths
and line metrics remain unchanged. The mandatory-break field uses existing padding, so
`PlannedTextLine` remains 12 bytes in this build. Flex-container text continues to use `text-align`.

The current `ComputedStyle` record size was not measured for this addition; Rust layout sizes remain
target-specific and are not cross-platform guarantees.

An optimized `acro-layout` benchmark used the same synthetic Latin source, 320-pixel content width,
fixed measurer and iteration/sample policy for each alignment. Styles are computed before timing, so
the samples isolate layout and line-fragment positioning. One run on arm64 macOS 14.7.1 with Rust
1.95.0 produced:

| Alignment | Source bytes | Text fragments | Median µs per layout |
| --- | ---: | ---: | ---: |
| left | 4,096 | 519 | 482.854 |
| center | 4,096 | 519 | 486.447 |
| right | 4,096 | 519 | 481.314 |
| left | 65,536 | 8,295 | 9,922.864 |
| center | 65,536 | 8,295 | 9,926.510 |
| right | 65,536 | 8,295 | 9,955.474 |

These single-run medians show similar times for the three alignments in these synthetic workloads.
They do not establish a general performance threshold or cover real font shaping, allocator counts,
retained capacity, RSS or native GPU rendering. The original benchmark printer converted seconds
to milliseconds while labeling the output microseconds; values in this table are corrected to
microseconds, and the benchmark now performs the correct conversion.

At that earlier revision, `text-align` was limited to `left`, `center`, `right`, `start` and `end`;
the current horizontal LTR model maps `start` and `end` to the left and right edges. The
`text-align-last` subset supports `auto|left|center|right|start|end` on block flow and table cells.
`match-parent`, CSS `direction`, vertical writing modes and full inline formatting remain
unsupported. Invalid values are ignored atomically and do not replace a valid inherited or cascaded
value.

## Fixtures and correctness evidence

- `tests/fixtures/text-alignment.html` combines a 40-pixel block, centered mixed text/image content
  that wraps, and a right-aligned sibling block. `acro-layout` verifies the exact x-coordinates for
  the first centered line, image, next centered line and right-aligned text.
- `tests/fixtures/selector-combinators.html` is the multi-feature page for the preceding selector
  slice, combining nested ancestry, specificity, child-only matching and inherited style values.
  A separate generated large-sheet test forces the selective index and verifies ancestor matching
  after candidate filtering.
- Style tests cover case-insensitive `start`/`end` parsing, inherited logical and physical computed
  values, and an inline declaration overriding a stylesheet declaration. Layout tests verify
  that `start` and `end` place fragments at the current LTR line edges.
- `text-align-last` tests cover inherited values, invalid-value fallback, `auto`, final soft-wrapped lines,
  mandatory `<br>`/LF breaks, nested block boundaries, table cells, flex-container text, and
  text/image/inline-box fragment alignment. The line planner labels mandatory line endings without
  increasing its 12-byte planned-line record.

Verification performed:

```sh
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout -- --nocapture
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench unicode_layout
cargo fmt --all -- --check
```

The full local gate passed, including 29 style tests, 53 layout tests, all other workspace/doc tests,
Clippy and the no-hosted-CI assertion. The deterministic render trace matches after updating only
`ComputedStyle`'s default `text_align: Left` debug metadata; all non-style trace lines were compared
and were unchanged. The benchmark completed with the values above. The fixture proves CPU layout
coordinates; native pixel capture was not produced in this run and no native image baseline was
changed. The prior native smoke attempt in this work session failed before capture because
LaunchServices returned `NSOSStatusErrorDomain -10822`.

## `text-align-last` addition

The CSS parser tests cover all six supported values, case-insensitivity and ignored unsupported
keywords. Cascade tests cover inherited values, shorthand reset, declaration order, selector
specificity, overrides and invalid declaration fallback. Layout
tests pin normal alignment on earlier soft wraps, explicit last alignment at block end and before
`<br>`/preserved LF breaks, nested blocks, table cells, flex-container exclusion and `auto`. They also
verify that a decorated inline image and its box move with the selected text line. A planner regression
checks mandatory-break classification and confirms `PlannedTextLine` remains 12 bytes.

Verification on the current revision:

```sh
RUSTUP_TOOLCHAIN=1.87.0 CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-text -p acro-style -p acro-layout --locked --quiet
```

The focused packages passed 36 text-planner, 215 style and 189 layout tests. The full local gate passed
workspace, example, documentation and Clippy checks with the no-hosted-CI guard. Render smoke initially
reported the new default `text_align_last: Auto` field in its computed-style debug traces; after updating
the three expected traces, smoke passed. Before updating them, normalization that removed only that new
field showed that all other deterministic trace output was identical. No native pixel capture or native
input acceptance was performed for this property.

## Collapsed word-space justification

`text-align:justify` is now parsed and inherited for the bounded horizontal LTR block-flow path. On
eligible non-final soft-wrapped lines, layout distributes positive remaining inline width evenly across
consumed collapsed U+0020 separators. In supported block flow, unexpandable lines use
`text-align-last`; its `auto` value resolves `justify` to start. Final lines and lines before mandatory
breaks also use `text-align-last`. Explicit `text-align-last:justify` distributes collapsed spaces on
those final and forced-break lines, and lines without a usable separator are centered. The supported
text-align shorthand still resets
`text-align-last` to `auto` in cascade order. See [CSS Text Level 3, text alignment](https://www.w3.org/TR/css-text-3/#text-align-property).

The layout records each consumed separator in a reusable per-pass vector, then shifts later text and
image fragments and adjusts inline-box fragments at line completion. Link hit regions inherit the
positioned text geometry. Source ranges, shaping clusters, line breaks and fragment widths are
unchanged. The implementation excludes preserved-whitespace lines, flex-container content, lines
containing bidirectional runs, vertical writing modes and language-specific inter-character or
cursive justification. A bounded `text-justify` subset is described below.

Parser/cascade tests cover case-insensitive `justify`, rejection of unsupported values, inheritance
and the shorthand reset. Layout tests cover positive distribution, final and forced-line alignment,
no-space/no-free-space fallback, `pre-wrap`, flex fallback and bidi fallback. A paint regression checks
that an inline background grows across its justified gap, an inline image moves with the expanded gap,
and a link hit region includes the enlarged inter-word gap. The peak capacity of the opportunity vector
is included in layout scratch-memory accounting.

The optimized `text_justify` benchmark uses a fixed measurer, 320-pixel content width and identical
synthetic Latin sources for the left and justify cases. One run on arm64 macOS 14.7.1 with Rust 1.87.0
produced:

| Alignment | Source bytes | Text fragments | Justification scratch bytes | Median µs per layout |
| --- | ---: | ---: | ---: | ---: |
| left | 4,096 | 512 | 0 | 480.505 |
| justify | 4,096 | 512 | 16 | 487.039 |
| left | 32,768 | 4,096 | 0 | 4,478.791 |
| justify | 32,768 | 4,096 | 16 | 4,526.458 |

These single-run measurements show roughly one percent overhead for this synthetic workload, not a
general latency result. The scratch values report vector capacity and exclude allocator overhead,
transient allocations elsewhere in layout, RSS, real font shaping and native rendering. The focused
style/layout/paint suites passed 216/191/39 tests. Native pixel capture and physical pointer/caret
acceptance were not performed; the paint test verifies generated hit geometry only.

## Explicit last-line justification

The inherited CSS Text Level 3 `text-align-last:justify` value distributes positive remaining width
over consumed collapsed U+0020 separators on final lines and lines before mandatory breaks. It leaves
ordinary soft-wrapped lines under `text-align`. If an affected line has no usable separator, layout
centers its inline content; `text-align-last:auto` with `text-align:justify` still resolves to start.
The supported shorthand continues to reset the longhand to `auto` in cascade order. These rules cover
the existing horizontal LTR block-flow path and reuse the same line-scoped opportunity vector.

Style tests cover case-insensitive parsing, explicit overrides and inheritance. Layout tests verify
multiple collapsed gaps, `<br>` alignment, centering a word with no separator, unchanged earlier
soft-wrapped lines, and the `auto` fallback. A paint test verifies inline-background width, image
position, and link-hit coverage across the expanded last-line gap.

The `text_justify` benchmark was extended with a `last-justify` case using the same fixed-measurer
Latin workloads. Before support, the parser ignored `text-align-last:justify`; afterward, the final
line expands its collapsed spaces. One before/after run on arm64 macOS 14.7.1 with Rust 1.87.0
produced:

| Case | Source bytes | Scratch bytes before/after | Median µs before/after |
| --- | ---: | ---: | ---: |
| last-justify | 4,096 | 0 / 16 | 479.510 / 480.440 |
| last-justify | 32,768 | 0 / 16 | 4,502.146 / 4,475.572 |

These single-run medians include normal benchmark noise and establish no general latency claim. The
reported 16-byte scratch value is opportunity-vector capacity; it excludes allocator metadata, other
layout allocations, RSS, real font shaping and native rendering. Native pixel capture and physical
pointer/caret acceptance were not performed. This subset follows [CSS Text Level 3 §§6.3 and
6.4.3](https://www.w3.org/TR/css-text-3/).

## `text-align:justify-all`

The CSS Text Level 3 `justify-all` value sets both computed alignment values to `justify`. The
existing line-fragment path therefore distributes collapsed U+0020 gaps on eligible non-final
soft-wrapped lines and on final or mandatory-break lines. Lines without a usable gap retain the
existing centered fallback. A later `text-align-last` declaration overrides the last-line value; a
later ordinary `text-align` value resets it to `auto`. The value inherits as both computed values.

Parser tests cover mixed-case input. Style tests verify inheritance of both computed values and
cascade order against `text-align-last` and ordinary `text-align`. Layout tests pin soft-wrap,
final-line, `<br>`-terminated and unexpandable-line coordinates. No layout code, retained state or
scratch storage was added for this value; it selects the already measured alignment paths
above. These checks cover the same bounded horizontal LTR block-flow behavior and exclusions, not
complete CSS Text conformance. No benchmark was rerun because the value adds no new layout operation.
Native pixel and physical input acceptance were not performed for this value.

## Bounded `text-justify` values

The inherited CSS Text Level 3 `text-justify` subset accepts `auto`, `none`, `inter-word` and
`inter-character`; the legacy `distribute` keyword computes to `inter-character`. `auto` and
`inter-word` retain the existing horizontal LTR word-separator method. `none` removes justification
opportunities supplied by collapsed U+0020 separators whose source text inherits or specifies that
value. The opportunity follows its source text node across inline boundaries, so an inline
`text-justify:auto` or `inter-word` override can re-enable only the separators it owns. When `none`
leaves a justified line without an eligible separator, the existing `text-align-last` fallback aligns
it; explicit `text-align-last:justify` centers unexpandable lines.

Parser/style tests cover stylesheet cascade, inheritance through element and text nodes, inline
overrides, `initial|inherit|unset`, unsupported values and sparse override accounting. Layout tests
cover `none` and `inter-word` soft lines, final and forced lines, and mixed inline ownership where a
disabled separator stays fixed while an enabled one expands. No generated content, source range,
copy text, line break or line metric changes. The style values use a sorted `StyleTree` sidecar;
`ComputedStyle` remains unchanged. Pending collapsed spaces carry one ownership bit, and the existing
opportunity vector remains the only line-expansion scratch.

The current CSS Text Level 3 Candidate Recommendation Draft dated 14 August 2026 marks the
`text-justify` property at-risk. W3C defines this term as a feature that may be dropped if it cannot be
interoperably implemented in time; it does not necessarily mean the feature will be dropped. This
Acrolium subset is not full justification conformance. See [CSS Text Level 3 §6.4 and §6.4.1](https://www.w3.org/TR/css-text-3/#text-justify-property).

The optimized `text_justify` benchmark now includes `none-justify`. A pre-change run and a post-change
run on this arm64 macOS environment with Rust 1.95.0 measured:

| Case | Source bytes | Pre-change µs/layout | Post-change µs/layout | Post-change scratch bytes |
| --- | ---: | ---: | ---: | ---: |
| left | 4,096 | 5,249.575 | 5,253.906 | 0 |
| justify | 4,096 | 5,271.697 | 5,266.820 | 16 |
| last-justify | 4,096 | 5,260.218 | 5,263.208 | 16 |
| none-justify | 4,096 | not available | 5,251.393 | 0 |
| left | 32,768 | 305,955.073 | 306,109.218 | 0 |
| justify | 32,768 | 306,046.291 | 306,296.281 | 16 |
| last-justify | 32,768 | 306,163.781 | 306,204.354 | 16 |
| none-justify | 32,768 | not available | 305,997.270 | 0 |

Each cell is one seven-sample median over the benchmark's fixed-measurer workload. The none-specific
row is post-change characterization because the pre-change parser ignored `text-justify`. These
synthetic timings are noisy and establish no general latency or allocation claim. The printed scratch
metric covers only `Flow` opportunity-vector capacity; it excludes the sorted style sidecar's capacity,
allocator metadata, RSS, real shaping and native rendering.

## Bounded `inter-character` / `distribute` values

`inter-character` and its `distribute` alias expand positive remaining width equally across
opportunities between adjacent shaping clusters when all of these conditions hold: the fragment has
one left-to-right shaped run, its non-empty clusters cover the complete fragment source contiguously,
each cluster starts and ends on a grapheme boundary, and no cluster contains zero-width formatting
text. A cluster can cover multiple graphemes, so a shaping ligature remains indivisible. If the
shaper returns multiple runs, gaps, malformed ranges, or boundaries that split a grapheme, layout
creates no character opportunities and uses the normal unexpandable-line alignment fallback.

The current slice creates opportunities only inside one shaped text fragment. It does not expand
collapsed spaces or cross DOM text-node, inline-style, bidi-run, or script-specific boundaries. It
does not provide `inter-character` spacing for unshaped fallback text. Paint carries the selected
extra advance through the existing fragment spacing field; shaped rendering and text hit geometry
apply it between the same cluster groups. The resulting hit regions, caret stops, selection
rectangles and copied source remain based on the original text ranges.

Parser/style tests verify case-insensitive parsing, inheritance and canonical equivalence of
`inter-character` and `distribute`. Layout tests cover CJK cluster distribution and keep an `fi`
ligature intact when no eligible boundary exists. Interaction tests verify pointer caret and
selection geometry after shaped spacing; a layout-to-paint regression verifies that the spacing value
reaches both draw commands and text hit regions.

The optimized `text_justify` benchmark compares a fixed-measurer Latin path with the paired
shaped-measurer Japanese `shaped-left` and `inter-character` cases. One arm64 macOS run with Rust
1.95.0 reported:

| Case | Source bytes | Text fragments | Opportunity capacity bytes | Median µs/layout |
| --- | ---: | ---: | ---: | ---: |
| shaped-left | 4,095 | 35 | 0 | 669.619 |
| inter-character | 4,095 | 35 | 512 | 736.255 |
| shaped-left | 32,766 | 274 | 0 | 21,855.521 |
| inter-character | 32,766 | 274 | 512 | 22,347.271 |

Each median is one seven-sample run. The synthetic shaper assigns one glyph cluster per scalar and
does not model real font shaping, glyph caching, native rendering, allocator churn or RSS. These
samples characterize the exercised path and establish no general latency claim.

The fragment-count review added a paired synthetic case made from repeated inline `<span>日本</span>`
elements, producing 682 and 5,461 text fragments on one line. The benchmark ran before and after
restricting each fragment's character-opportunity count to its sorted position slice. On this arm64
macOS environment with Rust 1.95.0, one seven-sample run for each version reported:

| Case | Source bytes | Text fragments | Before µs/layout | After µs/layout |
| --- | ---: | ---: | ---: | ---: |
| fragmented-shaped-left | 4,092 | 682 | 693.666 | 690.854 |
| fragmented-inter-character | 4,092 | 682 | 1,041.958 | 789.281 |
| fragmented-shaped-left | 32,766 | 5,461 | 5,810.084 | 5,963.458 |
| fragmented-inter-character | 32,766 | 5,461 | 22,964.125 | 6,847.875 |

The before and after runs used the same synthetic benchmark workload; only the fragment-counting
algorithm differed. These measurements characterize those two one-line inputs. They do not establish
a general latency claim or model browser workloads, allocator churn, native rendering, or RSS.

The corrected one-text-run CJK fixture was also inspected in the current-source macOS preview. Its
rendered spacing and pointer selection are recorded in [native CUA evidence](native-accessibility.md#current-source-cua-acceptance); this is synthesized UI acceptance, not physical-device input or a real-font performance benchmark.
