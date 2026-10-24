# Focused text-input range selection

## Contract

The focused trusted-fixture `type=text` input keeps a UTF-8 caret/focus offset and an optional UTF-8 selection anchor in document-owned sidecars. Both offsets stay on extended-grapheme boundaries. Shift+Left/Right extends by one grapheme, and Shift+Home/End extends to the value start/end; the anchor remains fixed as the focus crosses it. Unshifted Left/Right collapses a selection toward the corresponding edge, while Home/End moves to a value endpoint and clears the selection. Backspace/Delete remove a selected range before falling back to the neighboring grapheme; committed text replaces the range. Keydown dispatch precedes the default action. Each complete edit dispatches one bubbling, composed, cancelable `beforeinput` with `data`, `inputType` and `isComposing: false` before its default action. `preventDefault()` suppresses that action. Changed edits dispatch one bubbling, composed, non-cancelable `input` after mutation; unchanged or prevented edits do not dispatch `input`. Caret and selection movement dispatch neither edit event. Replacing a selection with its existing text collapses the selection without dispatching `input`. In the macOS demo, Copy reads the focused input's ordered selected UTF-8 range from the current retained document snapshot before considering page-text or image-alt-text selections; a collapsed or invalid/stale input selection preserves the existing fallback order.

The layout emits one selection rectangle for the single-line input's visible shaped prefix and clips it to the content box. Paint places a light-blue fill behind the input text. Caret and selection-anchor offsets share one lazily grown per-node vector, cloned with document snapshots and extended when nodes are added. DOM memory statistics account for the capacity of both offset fields. The script bridge does not expose `selectionStart` or `selectionEnd`.

## Before and after

Before this slice, Shift+Home/End moved the caret to a value endpoint and discarded any selection. They now extend the selection while preserving its anchor; unshifted Home/End still collapses to the endpoint. Shift+Left/Right creates and extends a visible range, horizontal movement collapses it, and edits replace the range while preserving the existing document payload and per-input render limits.

The demo's Copy command now extracts a focused text input's selected substring, in either selection direction, ahead of stale page-text or image selections. A missing range or a document-generation mismatch falls back to the existing page-text then image-alt-text behavior. The operation reads the retained UI snapshot and does not rebuild the scene; delivery through the native system clipboard is a separate platform behavior.

The browser task-runner tests place the caret after a family-emoji grapheme, then verify Shift+Home, Shift+End, unshifted Home and End preserve the UTF-8 value and expected selection direction/range. A prevented Shift+Home or Shift+End leaves both caret and selection unchanged. The movement dispatches no `beforeinput` or `input` events.

## Verification

The Shift+Home/End update passed `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-browser text_input` (15 focused tests), `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh`, and `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`. The workspace gate includes example tests, strict Clippy, formatting and the local no-hosted-CI policy check; render smoke matched its deterministic trace. `git diff --check` and `./scripts/assert-no-ci.sh` passed. No native input or performance benchmark was run for this update.

The interactive demo built and started with `--verify-interactions`, logging its initial scene, target map, resize and focus events. The app inventory exposed no bindable demo window, and its duplicate bundle identifier made direct CUA app binding ambiguous. No physical key event or changed-pixel capture was observed, so native keyboard and selection acceptance remain open. No performance benchmark was run; the combined caret/selection state is included in `DomMemoryStats` accounting.

The focused-input Copy update passed `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test --locked -p acro-platform-macos --example interactive_demo` (98 tests), `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh`, and `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`. Tests cover forward/reverse ranges, precedence over existing page-text and image selections, no-range and stale-generation fallback, and unchanged pipeline rebuild count. These deterministic checks exercise clipboard text extraction only; native clipboard delivery was not observed.

## Limits

This is a host-controlled keyboard subset for one focused single-line fixture input. Copy extraction from an input selection is covered by the deterministic demo model, but native clipboard delivery remains unverified in this environment. Pointer-drag and double-click selection, caret blinking, horizontal text scrolling, IME/composition, paste, general `InputEvent` construction, selection DOM APIs, forms and general `HTMLInputElement` behavior remain unsupported. External-page scripts remain disabled.
