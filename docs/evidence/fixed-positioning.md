# Fixed positioning evidence

## Supported slice

The parser recognizes `position:fixed` and the physical `inset` shorthand and logical inset aliases.
It keeps fixed positioning only for finite, definite-size, non-replaced block elements that are
direct children of `html` or `body`, with zero margins and the initial min/max constraints. At least
one finite inset is required on each axis; supported values are `auto`, finite absolute lengths,
spaced absolute-length `calc()` values, and simple finite percentages. Left/right percentages
resolve against the viewport width; top/bottom percentages resolve against the viewport height.
Absolute and relative percentage insets and mixed length-percentage `calc()` remain unsupported.
Unresolvable percentage results fall back atomically to static positioning before layout. Intrinsic
sizing, nested fixed descendants, replaced/table/inline targets and arbitrary containing blocks also
fall back to static positioning.

The fixed subtree and its root ancestors must not use the currently unsupported opacity-group or
block-scrollport combinations. Transforms, containment and general stacking contexts are not
implemented, so the current support is restricted to the direct-root shape. Unsupported geometry
falls back atomically before layout rather than entering the fixed paint range.

Accepted roots resolve in the initial viewport coordinate space, independent of `html`/`body`
relative visual translation and document scroll. They do not advance the parent flow cursor, consume
flex space or contribute to page width, height or scroll ranges. Their following siblings retain
normal flow. Fixed content paints after page content, including supported absolute siblings. Page
outlines remain in the page range; fixed outlines remain in the fixed range even though outlines
are collected in a later paint pass.

The scene retains fixed hit/text boundaries separately from browser chrome. Fixed boxes, links,
text selection and caret/selection overlays use the viewport position with the page zoom transform
and zero page-scroll translation. Hit testing uses the same viewport coordinates after document
scroll. Browser chrome remains the terminal viewport overlay and retains its existing command and
text limits. CSS Positioned Layout Level 3 defines fixed positioning relative to the fixed
containing block, usually the layout viewport, and describes containing-block changes caused by
ancestors such as transforms and containment ([specification](https://www.w3.org/TR/css-position-3/));
those ancestor cases are intentionally outside this direct-root subset.

## Correctness evidence

- Style tests cover fixed `left`/`top` and `right`/`bottom`, inset-side metadata, unsupported
  dimensions/targets/subtrees, nested fixed fallback, and fallback under root opacity or scrolling.
- Style and layout tests cover physical/logical percentage insets, cascade, end-edge selection,
  horizontal/vertical viewport bases, resize-dependent resolution and static fallback when finite
  percentage arithmetic overflows or underflows its finite `f32` result range.
- Layout tests cover viewport anchoring despite root relative offsets, flow and page-extent
  exclusion, fixed paint-tail ordering, and fixed descendants of supported roots.
- Paint tests assert that page outlines precede the fixed marker, fixed outlines follow it, and
  page opacity-outline sidecars still point at the moved page outline commands.
- Scene tests cover fixed and page links at nonzero page scroll and fixed text hit ordering,
  including a percentage-inset fixed link.
- The `fixed-position.html` render trace includes root translation, an absolute page child, an
  outlined fixed block, left/top and right/bottom percentage-fixed blocks, a fixed link, an over-tall
  fixed block and following normal-flow content.
- The optimized `unicode_layout --positioning-only` benchmark measures direct-root fixed siblings
  using absolute-length left/top, percentage left/top, and percentage right/bottom insets at 4, 16,
  64, 256 and 1,024 blocks. Parsing and style computation are outside the timed region; each median
  covers seven samples.

These are deterministic CPU and render-trace checks. The native window was not exercised for this
slice, and the trace does not establish pixel equivalence or physical pointer/keyboard delivery.
This bounded feature does not establish CSS 3.0 conformance or product readiness.

## Verification record

The fixed style/layout percentage tests, fixed link scene test, focused crate tests, render smoke and
full local gate passed. The full `RUST_TEST_THREADS=1 CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0
./scripts/check-local.sh` gate includes workspace tests/doctests, examples, strict Clippy, formatting
and the no-hosted-CI guard. The optimized positioning-only benchmark also completed on Rust 1.87.0.
Final formatting, diff and no-CI checks passed. After the user unlocked the Mac, the interactive demo
still emitted a HIServices XPC connection error and presented no window; the packaged native-render
smoke failed with LaunchServices `kLSServerCommunicationErr (-10822)`. Native pixels and physical
input remain unverified.

One optimized positioning-only benchmark run measured these direct-root siblings:

| Fixed block count | Length left/top µs/layout | Percentage left/top µs/layout | Percentage right/bottom µs/layout |
| ---: | ---: | ---: | ---: |
| 4 | 1.512 | 1.566 | 1.514 |
| 16 | 3.339 | 3.710 | 3.616 |
| 64 | 9.953 | 11.770 | 11.760 |
| 256 | 37.021 | 49.646 | 49.416 |
| 1,024 | 147.021 | 212.666 | 215.395 |

At 1,024 fixed siblings, percentage layout took 0.213–0.215 ms in this synthetic run. The rising
relative cost reflects repeated sparse metadata resolution in layout and paint ordering; these
single-host numbers are diagnostics, not page-level latency evidence. The benchmark excludes
parsing, style computation, rendering, allocator/RSS observations and native interaction.
