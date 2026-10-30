# Fixed positioning evidence

## Supported slice

The parser recognizes `position:fixed` and the existing physical `inset` shorthand and logical
inset aliases. It keeps fixed positioning only for finite, definite-size, non-replaced block
elements that are direct children of `html` or `body`, with zero margins and the initial min/max
constraints. At least one finite CSS absolute-length inset is required on each axis; `auto` and
spaced absolute-length `calc()` values use the existing bounded value grammar. Percentages,
intrinsic sizing, nested fixed descendants, replaced/table/inline targets and arbitrary containing
blocks fall back to static positioning.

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
- Layout tests cover viewport anchoring despite root relative offsets, flow and page-extent
  exclusion, fixed paint-tail ordering, and fixed descendants of supported roots.
- Paint tests assert that page outlines precede the fixed marker, fixed outlines follow it, and
  page opacity-outline sidecars still point at the moved page outline commands.
- Scene tests cover fixed and page links at nonzero page scroll and fixed text hit ordering.
- The `fixed-position.html` render trace includes root translation, an absolute page child, an
  outlined fixed block, a fixed link, an over-tall fixed block and following normal-flow content.

These are deterministic CPU and render-trace checks. The native window was not exercised for this
slice, and the trace does not establish pixel equivalence or physical pointer/keyboard delivery.
This bounded feature does not establish CSS 3.0 conformance or product readiness.

## Verification record

The focused fixed-style, layout, paint and scene tests passed. `RUST_TEST_THREADS=1
CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 ./scripts/check-local.sh` completed workspace tests and
doctests, example tests, and strict Clippy without a reported failure. The workspace included 231
layout, 66 paint, 53 scene and 277 style tests; the macOS platform suite passed 50 tests and ignored
one live-HTTPS test, and the interactive-demo example passed 273 tests. The standalone
`CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets --locked --
-D warnings`, `cargo +1.87.0 fmt --all -- --check`, `./scripts/assert-no-ci.sh` and `git diff --check`
commands also passed. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` matched
all checked-in traces, including `fixed-position.trace`.

`native-render-smoke.sh` could not launch its app because macOS LaunchServices returned
`kLSServerCommunicationErr (-10822)`. Directly running the built example reported a HIServices XPC
connection failure and did not complete captures; that process was interrupted. No native pixel,
physical input or cross-browser result is claimed.
