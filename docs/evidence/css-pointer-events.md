# CSS `pointer-events` evidence

## Target and contract

This slice supports the CSS Basic User Interface Level 4 `pointer-events` subset for HTML-generated boxes, text fragments and image fragments. The inherited property accepts `auto` and `none`; `auto` is the initial and user-agent value. Unsupported values, including SVG-only keywords, are ignored by the bounded parser.

`none` removes only that generated record from pointer target, link and cursor hit scans. A descendant whose computed value is `auto` remains targetable. Text selection continues to use geometric text regions, as CSS UI specifies for selection gestures; image selection follows the topmost pointer-enabled hit record. Focused input caret geometry remains independent of the CSS pointer-target policy, and the normal input gesture path first resolves and verifies the focused control as the pointer target. These guarantees apply to Acrolium's current retained-scene subset; they do not claim complete CSS UI hit-testing or SVG behavior. The normative reference is [CSS Basic User Interface Module Level 4, pointer-events control](https://www.w3.org/TR/css-ui-4/#pointer-events-control).

## Before and after

Before this slice, every generated hit record participated in pointer targeting, even when its computed CSS value should disable pointer targeting. The style and layout stages now carry the computed value into paint hit records. The scene skips disabled records in pointer-oriented target, link and cursor searches, and exposes a pointer-filtered image geometry query to the image selection controller. Text selection retains its geometric region query so a `none` box remains selectable. The interactive demo resolves labels through the filtered scene target so an untargetable label does not steal the underlying target; a targetable descendant remains its own target.

The `basic.trace` and `flex-gap-percent.trace` fixtures were regenerated because their diagnostic `Debug` output now includes the new default `pointer_events: Auto` fields. Their layout coordinates, dimensions, content size and paint-command count remain unchanged. The basic fixture still reports 26 paint commands.

## Deterministic coverage

- The parser accepts `auto` and `none` case-insensitively and rejects unsupported keywords.
- Style tests cover the inherited `auto` initial value, author overrides and inheritance through the cascade.
- Layout and paint carry the value to generated box, text and image hit records.
- Scene tests verify that a `none` overlay falls through to an underlying link/cursor/target, an `auto` descendant remains targetable, pointer-filtered image queries see through a disabled overlay, and raw text/image geometry plus text-input caret geometry remain independently queryable.
- Interaction tests verify pointer text selection remains available over disabled text and pointer image selection ignores a disabled image while geometric queries still resolve it.
- Interactive-demo coverage verifies pointer routing through a disabled label and to an explicitly targetable descendant.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed, including workspace and example tests, strict Clippy, formatting and the no-hosted-CI guard.
- `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` passed with both updated trace fixtures. `./scripts/assert-no-ci.sh` passed.

The first render-smoke attempt found only the expected `Debug` field additions; after refreshing both fixtures, the smoke script passed. Normal host access launched the native interactive demo and it rendered the `index.html` route; the UI automation service timed out attaching to the window (`-10005`), so no native pointer or keyboard input was observed. No pixel capture was needed because the change only filters hit scans and leaves layout/paint generation unchanged.

## Memory and timing observations

On the measured Apple arm64 target, the current record sizes are `ComputedStyle` 300 bytes, `BoxFragment` 116 bytes, `TextFragment` 104 bytes, `ImageFragment` 56 bytes and `HitTestItem` 80 bytes. `ComputedStyle` and `TextFragment` match the pre-slice measurements. A temporary legacy-shaped `HitTestItem` comparison also measured 80 bytes, so the `pointer_enabled` flag fit existing enum padding on this target. `BoxFragment` and `ImageFragment` sizes are recorded as current values; no pre-slice comparison was captured for them. These are Rust layout observations for one target, not cross-platform ABI guarantees or RSS measurements.

Two optimized `input_workload` runs with 100,000 all-enabled hit records measured pointer-miss p50 at 357.625 and 387.584 microseconds (p95 415.500 and 412.500 microseconds), and pointer-after-scroll p50 at 159.542 and 141.708 microseconds (p95 294.958 and 331.292 microseconds). There is no matched pre-change latency baseline, and the samples vary; this evidence supports no speed or latency claim. No new cache or reusable buffer was added. Allocator overhead, RSS, cross-target record sizes and native pointer input against a visible application were not measured by these probes.

## Limitations

This implementation is limited to HTML `auto|none` values and the existing scene's generated hit records. It does not implement SVG pointer-event values, paint-order-dependent hit testing, all CSS UI hit-testing details, accessibility-tree behavior or a complete browser conformance claim.
