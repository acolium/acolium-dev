# CSS cursor evidence

## Contract

The implementation follows the predefined keyword grammar in the [CSS Basic User Interface Module Level 3 cursor property](https://www.w3.org/TR/css-ui-3/#cursor). It accepts every predefined keyword except `none`: `auto`, `default`, `context-menu`, `help`, `pointer`, `progress`, `wait`, `cell`, `crosshair`, `text`, `vertical-text`, `alias`, `copy`, `move`, `no-drop`, `not-allowed`, `grab`, `grabbing`, the eight directional resize keywords, `ew-resize`, `ns-resize`, `nesw-resize`, `nwse-resize`, `col-resize`, `row-resize`, `all-scroll`, `zoom-in` and `zoom-out`.

The value is inherited and `auto` is initial. The existing link user-agent style supplies `pointer`; author declarations can override it. Ordered scene hit testing chooses the cursor from the topmost painted box, text or image. `auto` resolves to `text` over selectable text and Acrolium's supported editable text inputs, and to `default` over other boxes or images. The interaction controller applies the established viewport inset and scroll transform before the macOS adapter selects the native icon.

Cursor image URLs and `none` are unsupported. URL lists are ignored as a whole, and no cursor resource fetch or window cursor-visibility state is retained. Cursor selection does not affect activation, selection, focus or page event dispatch.

## Before and after

Before this change, only `auto`, `default`, `pointer` and `text` parsed and reached native cursor selection. The other predefined values were rejected. Now every supported predefined keyword has a style value, interaction value and Winit cursor-icon mapping.

## Verification

- The parser test checks every supported keyword, ASCII-insensitive parsing, and rejection of `none`, image URL lists, multi-keyword lists and unknown values.
- Style tests preserve cursor inheritance, the user-agent link pointer and author overrides.
- Scene and interaction tests preserve each cursor through hit records and topmost hit testing, and verify the controller's native-style mapping for each value. The macOS adapter test checks all 34 icon mappings, including the existing link-to-pointer mapping.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo test --locked -p acro-style -p acro-layout -p acro-scene -p acro-interaction -p acro-platform-macos` passed: 192 style, 158 layout, 25 scene, 45 interaction and 13 macOS adapter tests.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` passed the workspace/example tests, strict Clippy, formatting and local policy gates, including all 121 interactive-demo tests. An earlier run hit one transient worker-queue test failure; the isolated retry and complete rerun passed.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` passed; the deterministic render trace matched its fixture.
- `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo bench --locked -p acro-layout --bench flex_layout` reported `ComputedStyle=284` bytes and `TextFragment=104` bytes. This benchmark does not exercise cursor selection and makes no cursor latency claim.
- `cargo run --locked -p acro-platform-macos --example interactive_demo -- --verify-interactions` launched. CUA could not bind to the native demo window, and the process logged a LaunchServices/HiServices connection error before it was stopped; no live pointer movement or native cursor appearance was verified.

These tests validate deterministic mapping, not live native cursor delivery on physical input.
