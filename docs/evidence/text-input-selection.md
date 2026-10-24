# Focused text-input range selection

## Contract

The focused trusted-fixture `type=text` input keeps a UTF-8 caret/focus offset and an optional UTF-8 selection anchor in document-owned sidecars. Both offsets stay on extended-grapheme boundaries. Shift+Left/Right extends the range, unshifted Left/Right collapses it toward the corresponding edge, and Home/End collapse to a value endpoint. Backspace/Delete remove a selected range before falling back to the neighboring grapheme; committed text replaces the range. Keydown dispatch precedes the default action. Each complete edit dispatches one bubbling, composed, cancelable `beforeinput` with `data`, `inputType` and `isComposing: false` before its default action. `preventDefault()` suppresses that action. Changed edits dispatch one bubbling, composed, non-cancelable `input` after mutation; unchanged or prevented edits do not dispatch `input`. Caret and selection movement dispatch neither edit event. Replacing a selection with its existing text collapses the selection without dispatching `input`.

The layout emits one selection rectangle for the single-line input's visible shaped prefix and clips it to the content box. Paint places a light-blue fill behind the input text. Caret and selection-anchor offsets share one lazily grown per-node vector, cloned with document snapshots and extended when nodes are added. DOM memory statistics account for the capacity of both offset fields. The script bridge does not expose `selectionStart` or `selectionEnd`.

## Before and after

Before this slice, text inputs supported caret movement, adjacent-grapheme deletion and committed-text insertion. Shift+Left/Right now creates a visible range, horizontal movement collapses it, and edits replace the range while preserving the existing document payload and per-input render limits.

## Verification

The final implementation head passed `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh`, which runs workspace/example tests, strict Clippy, formatting and the local no-hosted-CI policy check. `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh` matched its deterministic render trace. Focused DOM, task-runner, layout, paint and macOS key-mapping tests passed. `git diff --check` and `./scripts/assert-no-ci.sh` passed.

The interactive demo built and started with `--verify-interactions`, logging its initial scene, target map, resize and focus events. The app inventory exposed no bindable demo window, and its duplicate bundle identifier made direct CUA app binding ambiguous. No physical key event or changed-pixel capture was observed, so native keyboard and selection acceptance remain open. No performance benchmark was run; the combined caret/selection state is included in `DomMemoryStats` accounting.

## Limits

This is a host-controlled keyboard subset for one focused single-line fixture input. Pointer-drag and double-click selection, caret blinking, horizontal text scrolling, IME/composition, paste, general `InputEvent` construction, selection DOM APIs, forms and general `HTMLInputElement` behavior remain unsupported. External-page scripts remain disabled.
