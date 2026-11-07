# Block relative-positioning evidence

## Supported slice

The style subset recognizes `position: static|relative` and `left`, `right`, `top` and `bottom`
with CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels,
unitless zero or `auto`. Absolute lengths convert to CSS pixels. For
the current left-to-right subset, a specified `left` wins; otherwise a specified `right` offsets
in the negative x direction. A specified `top` wins; otherwise a specified `bottom` offsets in
the negative y direction. `static` ignores all four offsets. Percentages, relative units, and
other position values are ignored. CSS 2.2 defines relative positioning as an offset
from the box's normal-flow position while leaving later flow as if the box were not offset
([W3C CSS 2.2, section 9.4.3](https://www.w3.org/TR/CSS22/visuren.html#relative-positioning)).

Layout applies the resolved offsets to block boxes, block images, and descendant output while
leaving flow cursors and sibling slots unchanged. Nested offsets accumulate in the active block
stack. Boxes receive the current offset when emitted; text and inline images receive it when a line
is finalized; block images and their alternate text are offset once at emission. This avoids
rescanning each descendant subtree when nested relative blocks close. The final visible-extents scan
includes translated output, so shifted content can enlarge the reported page dimensions. The change
adds two resolved `f32` offsets to `ComputedStyle`, measured at 108 bytes total on arm64 (100 bytes
at the preceding text-alignment commit). Four optional cascade values are held in stack-local
scratch during style resolution. Layout keeps only one prior offset pair per active block context
rather than recording offsets for each fragment.

Absolute, fixed, sticky and inline positioning are not implemented. Percentages, direction-aware
left/right resolution, stacking order, clipping and scroll containers are outside this slice.
Overflow and wrapping are still computed from normal-flow coordinates before relative translation.

## Correctness evidence

- `tests/fixtures/relative-position.html` exercises nested x/y offsets, nested text, a following
  normal-flow sibling and a separately translated block below it.
- `acro-style` tests cover parsing `auto`, signed/zero CSS absolute-length offsets, invalid
  position values, cascade precedence and static reset.
- `acro-layout` verifies nested box and text coordinates, right/bottom negative translations,
  unchanged normal-flow y for a following sibling, visible extents, and a block image plus its
  alternate text at translated coordinates.
- The final local deterministic render smoke and full local gate are recorded below. The native app
  launcher failed before capture with LaunchServices `-10822`; a direct executable attempt emitted
  HIServices connection errors and did not complete a capture. No native baseline was changed.

## Nested-depth measurement

The optimized `acro-layout` benchmark generated nested `<div>` elements with a single text leaf.
It parsed the document and computed styles before timing layout, used a 320-pixel viewport and a
fixed text measurer, and compared static elements with relative elements each offset by one pixel in
x. One optimized run on arm64 macOS 14.7.1 with Rust 1.95.0 produced:

| Nesting depth | Text fragments | Layout boxes | Static median µs/layout | Relative median µs/layout |
| ---: | ---: | ---: | ---: | ---: |
| 4 | 1 | 6 | 1.595 | 1.564 |
| 16 | 1 | 18 | 2.745 | 2.727 |
| 64 | 1 | 66 | 8.083 | 8.130 |
| 256 | 1 | 258 | 63.146 | 63.187 |
| 1,024 | 1 | 1,026 | 843.271 | 849.354 |

In a run before the accumulated-offset change, relative depth 1,024 measured 1,204.458 µs versus
937.062 µs for static blocks. Two runs after the change measured relative depth 1,024 at 808.979 and
849.354 µs, against 807.604 and 843.271 µs for static blocks in those respective runs. The latest
relative case is 0.72% slower than its static case. These are single-run synthetic observations, not
a general performance claim; they do not measure allocator counts, peak/retained memory, RSS, real
font shaping or native rendering. Each active block context stores one previous x/y offset pair, so
deeply nested documents still retain the existing depth-proportional block stack plus eight bytes
of offset state per active block.

## Verification performed

```sh
CARGO_NET_OFFLINE=true cargo test -p acro-layout relative_ -- --nocapture
CARGO_NET_OFFLINE=true cargo test -p acro-style -p acro-layout -- --nocapture
CARGO_NET_OFFLINE=true cargo bench -p acro-layout --bench unicode_layout
CARGO_NET_OFFLINE=true ./scripts/check-local.sh
CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh
cargo fmt --all -- --check
git diff --check
./scripts/assert-no-ci.sh
```

The two focused relative-layout tests passed. The style and layout suites passed with 31 and 55
tests, respectively. The benchmark completed after the accumulated-offset change. The full workspace
gate and deterministic trace smoke passed. The native app launcher failed before capture with
LaunchServices `-10822`; the direct executable logged HIServices connection-invalid errors and was
interrupted after it produced no new captures. No native pixel claim or baseline change is made.
