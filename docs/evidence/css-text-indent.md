# CSS `text-indent` evidence

## Target and limits

This slice implements inherited `text-indent` for supported block containers and table cells. It accepts signed CSS absolute lengths, standalone `em`/`rem`, bounded `calc()` sums/differences with absolute lengths, `em`/`rem` and percentage terms, standalone percentages, unitless zero, and the composable `hanging` and `each-line` modifiers. Calculations contain 1–20 terms and require CSS whitespace around `+`/`-`; nested calculations, multiplication and division are rejected. Relative-length terms resolve against the declaration element's final computed font size before inheritance. Percentage terms remain unresolved until layout, where they resolve against each block container's content-box inline size; the mixed computed value retains its resolved length and percentage as separate components. Without modifiers, the first formatted line is indented; `each-line` also indents the first line after a forced break; `hanging` indents lines after the first; and the combination leaves first and post-forced-break lines flush while indenting soft-wrapped lines. The modifier selection and line widths are shared across text resources within the supported block flow.

The implementation omits calc forms outside the bounded sum/difference subset, text in flex containers, other writing modes, and full CSS Text Level 3 conformance. The property definition is in [CSS Text Level 3](https://www.w3.org/TR/css-text-3/#text-indent-property).

## Before and after

The author-CSS fixture's existing `#lede` declaration now includes `text-indent: 24px`. In the updated native capture, the first formatted line moves right by 24 CSS pixels while following lines retain their previous start position. No extra paragraph or downstream content was added.

The before and after captures have the same 1,000×1,040 pixel dimensions. The visual comparison found 11,393 changed pixels out of 1,040,000 (1.0955%), mean absolute error 0.9715, SSIM 0.981294 and edge F1 0.95660. Changed regions were concentrated around the intended first-line glyphs. The comparison used the prior committed author-CSS frame and the new current-head capture without resizing.

## Deterministic coverage

- Parser tests accept signed absolute lengths and percentages, unitless zero, standalone `em`/`rem`, and bounded relative/mixed-percentage `calc()` terms. They cover the 1- and 20-term bounds, reject 21 terms, nested calculations, multiplication, division, malformed operators and unsupported flags, and retain finite-value checks.
- Cascade tests cover final-font-size resolution regardless of declaration order, `em` and `rem`, mixed calculations, negative results, `!important`, computed-pixel inheritance, percentage preservation, explicit zero reset and overflow fallback to an earlier valid declaration.
- Layout tests cover positive pixel and percentage indentation, negative indentation, relative and mixed percentage calculations, each-line/hanging modifier composition, soft and forced line boundaries, wraps across inline text resources, and block/table-cell percentage bases. `tests/fixtures/font-relative-text-indent.html` and its checked-in trace pin the 30px first-line shift and subsequent full-width wrapping; `scripts/render-smoke.sh` reproduces and compares that trace.
- The computed-style render traces were regenerated for `basic`, `flex-gap-percent` and `textarea`. Removing the new default `text_indent: Length(0.0)` field from each output makes it byte-for-byte equal to the prior committed trace.
- The CSS fixture passed the strict lexical scan with balanced delimiters and no lexical errors; the scanner's grammar status was `UNKNOWN`, so this is not a full CSS grammar validation.

## Memory and timing observations

On macOS arm64 with Rust 1.87.0, the `flex_layout` benchmark measured `ComputedStyle` at 300 bytes before this change and 308 bytes afterward, an 8-byte increase per style record. `TextFragment` remained 104 bytes. `StyleTree::memory_usage` uses `size_of::<ComputedStyle>()`, so this record growth is included in its reported style storage.

The existing block-layout cases with 8, 32 and 128 items reported medians of 1.902/4.401/13.541 microseconds before the change and 1.895/4.536/13.875 microseconds afterward. Those cases do not exercise `text-indent`; the timings are recorded observations, not a speed claim or a text-indent latency measurement. Allocator overhead and process RSS were not measured.

## Verification

`CARGO_NET_OFFLINE=true cargo +1.87.0 test -p acro-style -p acro-layout --locked` passed 213 style and 188 layout tests. The full `./scripts/check-local.sh` gate passed using Rust 1.87.0, offline dependencies, one build job and one test thread. `cargo +1.87.0 fmt --all -- --check`, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` passed; native rendering matched all nine checked-in baselines. `git diff --check` and `./scripts/assert-no-ci.sh` passed.

A fresh GPT-6 Luna High reviewer inspected the earlier pixel-length source commit `73dd48bd5b550e1289e9fe4191b4ba1daa6c8272` against parent `3267fab` and found no actionable source findings. The reviewer requested this architecture/testing documentation. The reviewer did not rerun tests or capture pixels.

The font-relative increment adds parser, cascade, layout and render-trace coverage described above. No native pixel capture was made for this increment; the prior capture documents only the original 24px declaration.

### Font-relative increment verification (2026-11-02)

`CARGO_NET_OFFLINE=true cargo +1.95.0 test --locked -p acro-style -p acro-layout text_indent -- --nocapture` passed four style and two layout tests. The first complete local gate had one failure in the timing-sensitive `retained_fixture_document_starts_a_worker_that_wakes_and_runs_delegated_action` example test; that case passed alone, and a full retry passed with exit code 0. The retry included formatting, workspace check, unit and documentation tests, example tests, and strict Clippy. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed.

The sandboxed `native-render-smoke.sh` launch initially failed with LaunchServices `kLSServerCommunicationErr` (-10822). Its elevated retry passed ten visual baselines, the zoom overlay and block-scroll probe, and reported tracked evidence unchanged. In the existing Acrolium Preview app, native clicks opened the bundled local details route and the Back control returned to the demo. A CUA keyboard-text attempt focused the demo input but did not change its value, so native text entry was not verified. No native pixel capture or relative-indent-specific performance measurement was made for this increment.

The packaged preview remains listed as running, but a CUA attach to `dev.acrolium.preview` timed out after 60 seconds. The renderer capture is separate evidence and does not establish native pointer, keyboard, clipboard or text-entry acceptance.

### `each-line` increment (2026-11-05)

The parser accepts `each-line` before or after the supported length/percentage value, case-insensitively, and rejects duplicates or unsupported `hanging`. The computed-style flag inherits with `text-indent`; a declaration without the modifier resets it. Layout re-applies the resolved indent only after mandatory breaks in the active supported block or table cell. Soft-wraps do not reapply it. No new native capture was made, so this increment has deterministic layout evidence only.

`ComputedStyle` now exposes `text_indent_each_line`; downstream code using exhaustive struct literals must provide the new field. The public `TextTransform` enum remains unchanged. This source-compatibility cost is recorded for the next API review before a stable release.

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo bench --locked -p acro-layout --bench flex_layout` reported `ComputedStyle` at 336 bytes before and 340 bytes after the change; `BoxFragment` (120), `TextFragment` (120) and `ImageFragment` (80) were unchanged. The measured block-layout medians for 8/32/128 items were 2.466/6.119/19.250 microseconds before and 2.470/6.161/19.375 microseconds on the repeated post-change run. A first post-change sample had a 13.573-microsecond result for `flex-wrap-gap-percent` with 32 items; the explicit repeat measured 7.854 microseconds, close to the 7.885-microsecond baseline. The benchmark does not exercise `text-indent`, so these noisy synthetic timings support no performance claim. The four-byte computed-style growth corresponds to 256 KiB of logical record payload at the 65,536-element limit, excluding vector capacity and allocator overhead.

`CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.95.0 test --locked -p acro-style -p acro-layout` passed 706 tests. `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` passed workspace checks, unit and documentation tests, example tests and strict Clippy; the example suite included 304 passing `interactive_demo` tests and 2 passing `native_render` tests. The first `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` run stopped at `basic.trace` because the new computed-style boolean changed the trace schema. After regenerating the script's 23 trace fixtures, the smoke passed. A comparison against the parent commit confirmed every trace change was only `text_indent_each_line: false`. Formatting, `git diff --check` and the no-hosted-CI guard passed. The pointer-focus replay test passed once in this full gate; its earlier focused and full-gate rerun history is recorded in [`NEXT_AGENT_PLAN.md`](../agents/NEXT_AGENT_PLAN.md).

### `hanging` increment (2026-11-05)

The parser accepts `hanging` and `each-line` in any order with one supported length-percentage value, including a bounded `calc()`, and rejects duplicate modifiers or multiple values. Both inherited flags remain in the existing computed-style model. Layout leaves the first line flush for `hanging`, indents soft-wrapped lines, and applies the combined modifiers so forced-break lines stay flush while soft wraps indent. Tests cover hanging alone, the combined case, `<br>`, a later soft wrap, and a wrap crossing inline text resources. The semantics follow the current [CSS Text Level 3 `text-indent` definition](https://www.w3.org/TR/css-text-3/#text-indent-property); other writing modes and unsupported block contexts remain out of scope.

Focused parser and layout text-indent tests passed; the second full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` gate exited 0 with 401 style and 308 layout tests. The first full gate passed tests and failed later in strict Clippy because `layout_text` retained an argument used only through recursion. After removing that obsolete argument, the second gate passed. `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and a final `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed. All 23 changed trace fixtures were compared against the parent; each difference was only `text_indent_hanging: false`.

The `flex_layout` benchmark reported `ComputedStyle` at 340 bytes, `BoxFragment` and `TextFragment` at 120 bytes, and `ImageFragment` at 80 bytes. Its block medians for 8/32/128 items were 2.504/6.286/19.729 microseconds; the cases do not exercise `text-indent`, so no latency or performance claim follows. The hanging flag fit existing computed-style padding, leaving the previously measured 340-byte record unchanged. No native capture was made for this increment. At the end of the work, CUA reported no native apps because the Mac was locked and automatic unlock could not unlock it; native pointer, keyboard, VoiceOver/accessibility-tree actions, text entry, IME and clipboard acceptance therefore remain unverified.

### Percentage-calculation increment (2026-11-05)

`calc()` now accepts bounded sums and differences containing percentage, absolute-length, `em` and `rem` terms. The existing 1–20 term limit and CSS whitespace rules remain; nested calculations, multiplication, division, malformed operators, non-finite values, and percentage values that cannot be represented by the computed `f32` are rejected. Length terms resolve using the declaration element's final computed font sizes, while the percentage stays available through inheritance and resolves against each consuming block or table-cell content width. The public `ComputedStyle` record gains a supplemental percentage scalar for mixed values; downstream exhaustive struct literals must provide this field.

The focused `text_indent` filters passed 5/5 style tests and 6/6 layout tests. The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 ./scripts/check-local.sh` gate exited 0: it passed the all-target workspace check, unit and documentation tests, strict all-target Clippy, and example tests, including 304 `interactive_demo` and 2 `native_render` tests. One existing live HTTPS test remained ignored. The separately focused `pointer_focus_waits_for_transition_result_before_replaying_input` test passed 1/1; this is an additional rerun after the prior recorded history in the handover.

`CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` reported that render traces match fixtures. All 23 updated trace fixtures differ from the parent only by `text_indent_percentage_component: 0.0`. `cargo +1.95.0 fmt --all -- --check`, `git diff --check`, and `./scripts/assert-no-ci.sh` passed. CUA again reported no native apps because the Mac was locked; no native interaction or accessibility acceptance was obtained for this increment.

The `flex_layout` benchmark reported `ComputedStyle` at 344 bytes, `BoxFragment` and `TextFragment` at 120 bytes, and `ImageFragment` at 80 bytes. Block medians for 8/32/128 items were 2.604/6.484/21.083 microseconds. These cases do not exercise `text-indent`, so they establish the record size only and support no indentation latency or performance claim. No matched before/after performance benchmark was run.
