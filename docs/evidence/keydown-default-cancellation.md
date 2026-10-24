# Trusted-fixture keydown default cancellation

## Contract

The trusted-fixture `keydown` event is cancelable and exposes `cancelable`, `defaultPrevented` and `preventDefault()`. `ScriptRuntime::dispatch_key_down_with_outcome` reports listener presence, cancellation and listener errors separately. The legacy `dispatch_key_down` method retains its boolean listener-presence result and maps listener exceptions to `ScriptError::EvaluationFailed`.

`PageTaskRunner` consumes the detailed result for its worker-owned text-input defaults. A prevented `ArrowLeft`, `ArrowRight`, `Home` or `End` keydown skips caret movement. A prevented `Backspace` or `Delete` skips grapheme deletion and the resulting `input` event. For trusted fixture button and checkbox activation, the demo submits a typed keyboard-activation task carrying its target and `Enter` or `Space` key. A prevented `Enter` suppresses its following activation click; a prevented `Space` remains pending across the matching keyup and suppresses that activation click. The runner clears the marker on unrelated tasks, and pointer clicks remain distinct and dispatch normally. Suppression happens before checkbox pre-activation and click listeners. The macOS fixture worker uses detailed keydown dispatch. Callbacks returning only `()` or a legacy boolean result preserve uncanceled defaults.

## Evidence

`acro-script` tests verify the frozen event fields, cancellation state before and after `preventDefault()`, preservation of cancellation when a listener throws, execution of later listeners, detailed error reporting and legacy error mapping. `acro-browser` tests dispatch prevented `ArrowRight`, `Backspace` and `Delete` tasks and verify the value, caret and input status remain unchanged. Task-runner tests cover prevented `Enter`, prevented `Space` across a matching keyup without checkbox pre-activation, allowed activation, and pointer-click behavior after a prevented keydown. The interactive-demo tests verify that Enter queues keydown before its tagged activation and Space queues keyup before its tagged activation.

On 2026-10-24, the packaged macOS preview was launched and exercised with native-app GUI automation. `Tab` focused the fixture button; `Return` hid the button, and after reload `Space` hid it and updated the status to “Keyboard button activated.” This confirms the packaged demo's Enter/Space activation route through the native window and worker. The fixture does not call `preventDefault()`, so the automated run does not verify native canceled-keydown behavior or physical keyboard delivery.

The focused command `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 cargo +1.87.0 test -p acro-script -p acro-browser --locked` passed after the keydown-cancellation implementation: 66 script tests, 79 browser unit tests, 10 navigation URL tests and 12 stylesheet-reference tests. The keyboard-activation follow-up passed 83 browser unit tests, 10 navigation URL tests and 12 stylesheet-reference tests; full workspace and interactive-demo counts are recorded in the current handover.

## Limits

The keydown event is sent to the fixture worker asynchronously. Cancellation currently reaches only the trusted fixture button and checkbox activation click; UI-owned Tab traversal, Enter link navigation, other UI key defaults, separately delivered native text commits and composition do not consume this result. A keydown-to-IME-commit association is unsupported. This evidence does not claim full UI Events conformance or native keyboard acceptance. See the [UI Events keydown definition](https://www.w3.org/TR/uievents/#keydown).
