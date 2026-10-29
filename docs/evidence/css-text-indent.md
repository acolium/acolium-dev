# CSS `text-indent` evidence

## Target and limits

This slice implements inherited `text-indent` for supported block containers and table cells. It accepts signed CSS absolute lengths or absolute-length `calc()` sums/differences converted to pixels, percentages and unitless zero. Percentages resolve against the block container's content-box inline size. Only the first formatted line is indented; later soft-wrapped lines and lines following `<br>` start at the normal content edge.

The implementation omits `hanging` and `each-line`, relative units and calc forms outside the absolute-length sum/difference subset, text in flex containers, other writing modes, and full CSS Text Level 3 conformance. The property definition is in [CSS Text Level 3](https://www.w3.org/TR/css-text-3/#text-indent-property).

## Before and after

The author-CSS fixture's existing `#lede` declaration now includes `text-indent: 24px`. In the updated native capture, the first formatted line moves right by 24 CSS pixels while following lines retain their previous start position. No extra paragraph or downstream content was added.

The before and after captures have the same 1,000×1,040 pixel dimensions. The visual comparison found 11,393 changed pixels out of 1,040,000 (1.0955%), mean absolute error 0.9715, SSIM 0.981294 and edge F1 0.95660. Changed regions were concentrated around the intended first-line glyphs. The comparison used the prior committed author-CSS frame and the new current-head capture without resizing.

## Deterministic coverage

- Parser tests accept positive and negative pixel/percentage values and unitless zero. They reject unsupported relative units, `hanging`, and non-finite values.
- Cascade tests cover inherited pixel and percentage values, explicit zero reset, a negative override, and omission of an invalid declaration.
- Layout tests cover positive pixel and percentage indentation, negative indentation, a soft-wrap reset, a `<br>` reset, and a table-cell first line.
- The computed-style render traces were regenerated for `basic`, `flex-gap-percent` and `textarea`. Removing the new default `text_indent: Length(0.0)` field from each output makes it byte-for-byte equal to the prior committed trace.
- The CSS fixture passed the strict lexical scan with balanced delimiters and no lexical errors; the scanner's grammar status was `UNKNOWN`, so this is not a full CSS grammar validation.

## Memory and timing observations

On macOS arm64 with Rust 1.87.0, the `flex_layout` benchmark measured `ComputedStyle` at 300 bytes before this change and 308 bytes afterward, an 8-byte increase per style record. `TextFragment` remained 104 bytes. `StyleTree::memory_usage` uses `size_of::<ComputedStyle>()`, so this record growth is included in its reported style storage.

The existing block-layout cases with 8, 32 and 128 items reported medians of 1.902/4.401/13.541 microseconds before the change and 1.895/4.536/13.875 microseconds afterward. Those cases do not exercise `text-indent`; the timings are recorded observations, not a speed claim or a text-indent latency measurement. Allocator overhead and process RSS were not measured.

## Verification

`CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style -p acro-layout --locked` passed 213 style and 188 layout tests. The full `./scripts/check-local.sh` gate passed using Rust 1.87.0, offline dependencies, one build job and one test thread. `cargo +1.87.0 fmt --all -- --check`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed; native rendering matched all nine checked-in baselines. `git diff --check` and `./scripts/assert-no-ci.sh` passed.

A fresh GPT-6 Luna High reviewer inspected source commit `73dd48bd5b550e1289e9fe4191b4ba1daa6c8272` against parent `3267fab` and found no actionable source findings. The reviewer requested this architecture/testing documentation. The reviewer did not rerun tests or capture pixels.

The packaged preview remains listed as running, but a CUA attach to `dev.acrolium.preview` timed out after 60 seconds. The renderer capture is separate evidence and does not establish native pointer, keyboard, clipboard or text-entry acceptance.
