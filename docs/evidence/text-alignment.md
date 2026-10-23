# Text alignment evidence

## Supported slice

The previous inline flow placed fragments from the content edge. This change supports inherited
`text-align` values `left`, `center`, `right`, `start` and `end`, retaining logical values in computed
style. Layout resolves `start` to the left content edge and `end` to the right content edge under the
current horizontal LTR model; CSS `direction` and vertical writing modes are not implemented. The
property is applied to block content widths. Alignment is computed per completed line relative
to the block's own content edges, not the viewport. Physical values follow [CSS 2.2, section 16.2](https://www.w3.org/TR/CSS22/text.html#propdef-text-align); logical
values follow [CSS Text Module Level 3, section 6.1](https://www.w3.org/TR/css-text-3/#text-align-property).

At line completion, layout computes the remaining content width and shifts the line's existing text
and image fragments in place. It does not alter fragment widths, line metrics, cursor progression or
source ranges. Wrapping happens before alignment, so each wrapped line is aligned independently.
Nested block containers inherit their computed value; inline descendants stay on their containing
block's active alignment. Left/start alignment adds no fragment scan or scratch allocation.
Center/right/end alignment scans the current line's text and image fragment ranges, with no new heap
storage. When a line has no positive free width, layout leaves its fragments at the content start so
visible overflow remains left-anchored.

`ComputedStyle` remains 100 bytes on the measured arm64 target: the enum occupies existing padding.
This is a target observation, not a cross-platform Rust layout guarantee.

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

Supported values are limited to `left`, `center`, `right`, `start` and `end` under the current horizontal
LTR model. `justify`, CSS `direction`, vertical writing modes, text-align-last and full inline formatting
remain unsupported. Invalid values are ignored atomically and do not replace a valid inherited or cascaded value.

## Fixtures and correctness evidence

- `tests/fixtures/text-alignment.html` combines a 40-pixel block, centered mixed text/image content
  that wraps, and a right-aligned sibling block. `acro-layout` verifies the exact x-coordinates for
  the first centered line, image, next centered line and right-aligned text.
- `tests/fixtures/selector-combinators.html` is the multi-feature page for the preceding selector
  slice, combining nested ancestry, specificity, child-only matching and inherited style values.
  A separate generated large-sheet test forces the selective index and verifies ancestor matching
  after candidate filtering.
- Style tests cover case-insensitive `start`/`end` parsing, rejection of `justify`, inherited logical and
  physical computed values, and an inline declaration overriding a stylesheet declaration. Layout tests verify
  that `start` and `end` place fragments at the current LTR line edges.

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
