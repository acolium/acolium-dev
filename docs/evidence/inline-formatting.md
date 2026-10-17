# Inline formatting subset

## Supported behavior

The style parser accepts the non-inherited `vertical-align` keywords `baseline`, `top`, and
`bottom`. Replaced inline images use the bottom of their outer border box as the default baseline.
`top` and `bottom` align an image's outer border box to the top and bottom of the current line box.
Horizontal image margins, padding, and supported solid borders participate in its inline geometry.

Styled non-replaced inline elements produce one `BoxFragment` per visible line when they have a
background or solid border. Horizontal margins, padding, and border edges affect line placement.
The left margin/border/padding appears on the first fragment; the right margin/border/padding
appears on the final fragment. Top/bottom borders and padding follow each line fragment, while
the existing line-height calculation remains based on text and replaced inline metrics. This
matches the CSS 2.2 inline-box distinction between horizontal box edges and line-height, and its
rule that inline boxes split across lines ([visual formatting](https://www.w3.org/TR/CSS22/visuren.html#inline-boxes),
[inline non-replaced metrics](https://www.w3.org/TR/CSS22/visudet.html#inline-non-replaced)).

The layout traversal remains iterative. Text fragments keep their existing source byte ranges,
shaped-cluster references, bidi-selected line order, and shared baseline contract. Inline contexts
and pending image-alignment records use reusable vectors scoped to the current layout pass. The
two `LayoutOutput` peak-capacity metrics count vector buffer bytes only; they exclude vector
headers, allocator metadata, and output fragment storage.

## Deliberate limits

This is not full CSS inline formatting. `vertical-align: top|bottom` is applied to replaced inline
images, not to non-replaced inline wrappers. Other values such as `middle`, `sub`, `super`, lengths,
and percentages are ignored. Inline top/bottom margins, inline relative positioning, inline width
and height, floats, inline-block layout, direction-dependent edge selection, empty decorated
inline boxes, and complete block-in-inline splitting remain unsupported. The inline style parser
does not add border shorthands or per-side border declarations.

The minimum-width first-word case deliberately allows an unbreakable word to overflow after
moving the inline start edge to a fresh line. It does not split shaped clusters or invent an
additional break opportunity.

## Deterministic coverage

- `parses_bounded_vertical_align_keywords` and `vertical_align_defaults_and_does_not_inherit`
  pin accepted values, baseline default, and non-inheritance.
- `inline_images_apply_box_edges_and_baseline_top_bottom_alignment` checks image content and outer
  box geometry, horizontal margins/padding/borders, and baseline/top/bottom positions.
- `inline_image_box_tracks_centered_line_alignment` checks that an inline image's decorated box
  moves by the same line-alignment offset as its image content.
- `inline_boxes_fragment_across_lines_with_start_and_end_edges` checks two-line backgrounds,
  start/end border edges, text x positions, and active-context capacity reporting.
- `inline_box_start_edge_moves_before_an_unfittable_first_word` checks a decorated inline start
  edge that initially leaves too little room for the first word.
- `inline_box_fragments_paint_each_wrapped_line_and_its_open_edges` checks background and border
  command counts and ordering.

`tests/fixtures/basic.trace` changes only by adding the default `vertical_align: Baseline` field to
computed-style debug output. After removing that field from the generated trace, it matches the
previous fixture byte-for-byte; paint command count remains 18 and recorded geometry is unchanged.

## Mixed inline workload measurement

The benchmark parses and styles a 35,854-byte document before timing. Its repeated content mixes
18px and 12px text, Hebrew and Japanese, a combining sequence, an emoji ZWJ sequence, decorated
inline spans, and 96 padded/bordered 8×8 images with top alignment. A fixed character-count
measurer avoids system font variability. Each run warms twice, then takes seven samples averaging
24 layouts each; the reported time is the median sample.

The matched before revision is `c4e22ab63fbe195a62d2bdf18963306ae576c1e7` (Stage 2, before inline
formatting). The after measurement used that revision plus the Stage 3 working-tree implementation
recorded by this evidence. Both runs used macOS 14.7.1 arm64, `rustc 1.95.0`, release benchmark
profile, and the same benchmark source/input.

| Observation | Stage 2 before | Inline formatting after |
| --- | ---: | ---: |
| Text fragments | 768 | 768 |
| Box fragments | 3 | 271 |
| Image fragments | 96 | 96 |
| Peak inline-context vector buffer | not instrumented | 352 bytes |
| Peak image-alignment vector buffer | not instrumented | 160 bytes |
| Median microseconds per layout | 648.343 | 659.923 |

The run adds 268 box fragments and reports 512 bytes across the two measured scratch buffers.
Layout time was 1.79% higher in this paired run. This is one local synthetic observation, not a
stable regression estimate or a browser-wide performance claim. The benchmark does not measure
real shaping, allocation counts, total retained layout memory, allocator overhead, RSS, or native
pixels.

Reproduce the after measurement with:

```sh
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench inline_formatting
```

## Native evidence boundary

No native screenshot or pixel comparison is claimed for this implementation. The earlier native
launcher attempt in this session failed at LaunchServices with `NSOSStatusErrorDomain -10822`;
platform-neutral layout and paint tests are the evidence for this slice. Existing baseline captures
do not establish pixels for the new inline fragments.
