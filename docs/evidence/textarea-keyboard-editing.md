# Textarea keyboard editing evidence

## Supported contract

Trusted fixture `<textarea>` elements expose clean and dirty live values. A clean value derives from descendant text with line endings normalized to LF; a script `.value` assignment stores a bounded dirty value and leaves child text unchanged. The wrapper exposes `value`, `readOnly`, `selectionStart`, `selectionEnd`, `selectionDirection` and `setSelectionRange()`. Selection APIs report UTF-16 code-unit offsets while DOM state remains grapheme-safe UTF-8; script offsets snap to a valid grapheme boundary.

Focused controls render multiline text, clipped caret and selection geometry and support pointer caret placement. Home and End move to the current hard LF-separated line boundaries. Up and Down move by grapheme column across hard lines and retain the preferred column when a short line clamps the caret. Shift+Up/Down extends the current selection. Enter dispatches cancelable `beforeinput` with `inputType` `insertLineBreak`, null `data` and `isComposing: false`; cancellation skips the default insertion. A changed insertion dispatches one `input` afterward. Disabled controls reject interaction defaults; readonly controls remain selectable and reject editing. CSS `:read-write` and `:read-only` reflect the supported textarea mutability state.

## Deterministic coverage

- `acro-dom`: textarea navigation across hard lines, Home/End, selection extension, preferred-column retention after short-line clamping, caret reset, line-break edits and memory accounting.
- `acro-script`: normalized `.value` reads/writes without child mutation, readonly reflection, UTF-16 selection properties and grapheme-safe offsets.
- `acro-layout`: live multiline values, row/column sizing, clipped caret/selection geometry and caret placement at hard-line endpoints.
- `acro-browser`: keydown cancellation, Enter event fields and order, beforeinput cancellation, readonly suppression, and Backspace behavior.
- `acro-style`: mutable and readonly textarea selectors including disabled fieldset and first-legend behavior.

For the reviewed keyboard commit `479d848ff48a3e2a6d16c42e6214067583535a5e`, seven focused DOM textarea tests and the focused textarea mutability-selector regression passed. The full `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/check-local.sh` gate and `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/render-smoke.sh` passed. The exact GPT-6 Luna High review against `da374e2f1d9ec2bf454b3236a88a16e2511189ea` found no actionable findings.

## Limits

Vertical movement follows hard LF-separated lines even when layout wraps text into additional visual rows. Soft-wrap Up/Down, native physical keyboard/pointer acceptance, composition/IME, horizontal textarea scrolling, general page scripts, full form behavior, and full CSS 3.0/ES2026 conformance are not established. The preferred grapheme column is capacity-accounted; navigation latency and allocator/RSS have not been benchmarked.
