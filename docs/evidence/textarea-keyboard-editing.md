# Textarea keyboard editing evidence

## Supported contract

Trusted fixture `<textarea>` elements expose clean and dirty live values. A clean value derives from descendant text with line endings normalized to LF; a script `.value` assignment stores a bounded dirty value and leaves child text unchanged. The wrapper exposes `value`, `readOnly`, `selectionStart`, `selectionEnd`, `selectionDirection` and `setSelectionRange()`. Selection APIs report UTF-16 code-unit offsets while DOM state remains grapheme-safe UTF-8; script offsets snap to a valid grapheme boundary.

Focused controls render multiline text, clipped caret and selection geometry and support pointer caret placement. Home and End move to the current hard LF-separated line boundaries. Up and Down choose the nearest grapheme caret stop on the adjacent visual row, including rows created by soft wrapping, while retaining preferred physical X when a short row clamps the caret. Shift+Up/Down extends the current selection. The demo supplies a candidate from the currently rendered rows; the page runner applies it before the keydown microtask checkpoint only when the document revision still matches. Stale or unavailable geometry uses the hard-line default. Enter dispatches cancelable `beforeinput` with `inputType` `insertLineBreak`, null `data` and `isComposing: false`; cancellation skips the default insertion. A changed insertion dispatches one `input` afterward. Disabled controls reject interaction defaults; readonly controls remain selectable and reject editing. CSS `:read-write` and `:read-only` reflect the supported textarea mutability state.

## Deterministic coverage

- `acro-dom`: textarea navigation across hard lines, Home/End, selection extension, preferred-column retention after short-line clamping, caret reset, line-break edits and memory accounting.
- `acro-script`: normalized `.value` reads/writes without child mutation, readonly reflection, UTF-16 selection properties and grapheme-safe offsets.
- `acro-layout` and `acro-interaction`: live multiline values, row/column sizing, clipped caret/selection geometry, caret placement at hard-line endpoints, visual-row Up/Down targets, retained physical X and bounded row fallback.
- `acro-browser`: keydown cancellation, Enter event fields and order, beforeinput cancellation, readonly suppression, Backspace behavior, visual-candidate application before microtasks, and stale-revision fallback.
- `interactive_demo`: current rendered-row selection, visual caret movement, and later keyup replay in order.
- `acro-style`: mutable and readonly textarea selectors including disabled fieldset and first-legend behavior.

## Large-value rendering bounds

Layout retains only the first 4,096 UTF-8 bytes of a grapheme-safe textarea prefix per non-empty control. Clean defaults that need CR/CRLF normalization use a layout-only accessor that stops after that prefix instead of allocating a complete normalized copy; dirty values and simple clean defaults are borrowed. The full `.value` accessor remains complete. Deterministic DOM and layout tests cover a CRLF split across text nodes, grapheme-safe truncation and a large normalized default whose layout source stays within the render cap. This is a structural memory bound, not an allocator/RSS or latency benchmark; text beyond the render prefix is not currently laid out.

For keyboard editing commit `479d848ff48a3e2a6d16c42e6214067583535a5e`, seven focused DOM textarea tests and the focused textarea mutability-selector regression passed; its exact GPT-6 Luna High review found no actionable findings. Visual-row commit `d79f331a2408cae41cf98db0dac64a8f76e4501c`, parent `b911d77bc7ae1ce75e07592859d9e73a2e80526c`, passed the full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` gate with all 134 interactive-demo tests, `CARGO_NET_OFFLINE=true ./scripts/render-smoke.sh`, and `CARGO_NET_OFFLINE=true ./scripts/native-render-smoke.sh` (all nine image baselines matched, tracked evidence unchanged). Its exact GPT-6 Luna High review found no actionable findings. Preview packaging and formatting/no-CI/diff checks also passed. CUA reported the preview process running, but its accessibility bridge timed out twice; no manual keyboard observation was made.

## Limits

Vertical movement follows adjacent visual rows when current geometry is available, including soft wraps; unavailable or stale candidates use the hard-line fallback. Internal textarea scrolling, physical keyboard and trackpad/mouse acceptance, OS text-input/IME delivery, horizontal textarea scrolling, general page scripts, full form behavior, and full CSS 3.0/ES2026 conformance are not established. The preferred physical X is capacity-accounted; navigation latency and allocator/RSS have not been benchmarked.
